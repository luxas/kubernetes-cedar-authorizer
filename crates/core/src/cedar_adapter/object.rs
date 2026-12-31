//! A Kubernetes object, as JSON, in Cedar's entity JSON, directed by the types of the schema: what a conditions
//! review evaluates a condition on.
//!
//! - A field the schema does not declare is dropped: no policy can read it. A field that is JSON `null` or missing
//!   is left out, also where the schema says it is required, so that `has` is false for it, as CEL's `has` is on the
//!   object; reading it is an error.
//! - A field of the wrong JSON type, and a number that is not an integer, is an error: the review then fails closed.
//!   One exception: a field the schema declares as an int-or-string or a quantity (`meta::V1IntOrString`,
//!   `meta::V1Quantity`, both strings in the schema) may be a JSON number, as the API server writes a numeric
//!   `targetPort`; it is that number's decimal text.
//! - A field of an entity type (`meta::V1ObjectMeta`) is a child entity. Its id is the SHA-256, in hex, of the
//!   canonical JSON of its content, so that two children of equal content are the same entity and `==` compares their
//!   content (the fields the schema declares; the others are dropped, so `==` ignores them). The id holds no value of
//!   the object: an evaluation error names the entity by its id, and the API server returns that error to the client
//!   that made the write. An entity type with tags is a map (`meta::StringToStringMap`): its `keys` are the keys of the
//!   JSON object and each value is a tag.

use std::collections::HashSet;

use cedar_policy_core::ast::{EntityType, Name};
use cedar_policy_core::validator::json_schema::{self, EntityTypeKind, Fragment, TypeVariant};
use cedar_policy_core::validator::types::{Attributes, EntityKind, Type};
use cedar_policy_core::validator::{RawName, ValidatorSchema};
use serde_json::{json, Map, Value as Json};
use sha2::{Digest, Sha256};

use super::resource_types::referenced_name;

/// The common types of the generated schema whose value Kubernetes writes as a string or as a number.
const NUMERIC_STRING_TYPES: [&str; 2] = ["meta::V1IntOrString", "meta::V1Quantity"];

/// Where the schema declares an int-or-string or a quantity: the attributes of an entity type (by their path below
/// it, through the records and sets written in the entity type) and the entity types whose tags are one. Read once
/// from the schema, since its resolved types no longer tell these strings from the others.
/// shortcut: a record common type is not looked into; the generated schema declares these fields on entity types.
#[derive(Clone, Debug, Default)]
pub(super) struct NumericStrings {
    attributes: HashSet<(String, Vec<String>)>,
    tags: HashSet<String>,
}

impl NumericStrings {
    pub(super) fn load(fragment: &Fragment<RawName>) -> Self {
        let mut numeric = Self::default();
        for (ns_name, ns) in &fragment.0 {
            let is_numeric = |ty: &json_schema::Type<RawName>| {
                referenced_name(ty, ns_name)
                    .is_some_and(|name| NUMERIC_STRING_TYPES.contains(&name.to_string().as_str()))
            };
            for (id, entity_type) in &ns.entity_types {
                let EntityTypeKind::Standard(standard) = &entity_type.kind else {
                    continue;
                };
                let name = Name::unqualified_name(id.clone())
                    .qualify_with_name(ns_name.as_ref())
                    .to_string();
                if standard.tags.as_ref().is_some_and(is_numeric) {
                    numeric.tags.insert(name.clone());
                }
                let mut pending = vec![(&standard.shape.0, Vec::new())];
                while let Some((ty, path)) = pending.pop() {
                    match ty {
                        _ if is_numeric(ty) => {
                            numeric.attributes.insert((name.clone(), path));
                        }
                        json_schema::Type::Type {
                            ty: TypeVariant::Record(record),
                            ..
                        } => {
                            for (attribute, declared) in &record.attributes {
                                let mut path = path.clone();
                                path.push(attribute.to_string());
                                pending.push((&declared.ty, path));
                            }
                        }
                        // The elements of a set have the path of the set (`Set<meta::V1Quantity>`).
                        json_schema::Type::Type {
                            ty: TypeVariant::Set { element },
                            ..
                        } => pending.push((element, path)),
                        _ => {}
                    }
                }
            }
        }
        numeric
    }
}

/// Converts objects, and keeps the child entities it made.
pub(super) struct Converter<'s> {
    schema: &'s ValidatorSchema,
    numeric: &'s NumericStrings,
    pub(super) children: Vec<Json>,
    /// The uids of `children`.
    uids: HashSet<String>,
    /// The entity type being converted and the path below it; its tags when the path is `None`.
    within: Vec<(String, Option<Vec<String>>)>,
}

impl<'s> Converter<'s> {
    pub(super) fn new(schema: &'s ValidatorSchema, numeric: &'s NumericStrings) -> Self {
        Self {
            schema,
            numeric,
            children: Vec::new(),
            uids: HashSet::new(),
            within: Vec::new(),
        }
    }

    /// Whether the value being converted is declared as an int-or-string or a quantity.
    fn numeric_string_here(&self) -> bool {
        match self.within.last() {
            Some((entity_type, Some(path))) => self
                .numeric
                .attributes
                .contains(&(entity_type.clone(), path.clone())),
            Some((entity_type, None)) => self.numeric.tags.contains(entity_type),
            None => false,
        }
    }

    /// `object` as a value of type `ty`; `None` to leave the attribute out (`null`).
    pub(super) fn value(
        &mut self,
        object: &Json,
        ty: &Type,
        path: &str,
    ) -> Result<Option<Json>, String> {
        if object.is_null() {
            return Ok(None);
        }
        let wrong = || format!("{path}: expected {ty}, got {object}");
        Ok(Some(match ty {
            Type::String => match object {
                Json::Number(n) if self.numeric_string_here() => Json::String(n.to_string()),
                _ => Json::String(object.as_str().ok_or_else(wrong)?.to_string()),
            },
            Type::Long => json!(object.as_i64().ok_or_else(wrong)?),
            Type::Bool(_) => json!(object.as_bool().ok_or_else(wrong)?),
            Type::Set {
                element_type: Some(element),
            } => {
                let items = object.as_array().ok_or_else(wrong)?;
                let mut set = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let path = format!("{path}[{i}]");
                    set.push(
                        self.value(item, element, &path)?
                            .ok_or_else(|| format!("{path}: null in a set"))?,
                    );
                }
                Json::Array(set)
            }
            Type::Record { attrs, .. } => {
                self.record(object.as_object().ok_or_else(wrong)?, attrs, path)?
            }
            Type::Entity(EntityKind::Entity(lub)) => match lub.get_single_entity() {
                Some(entity_type) => self.entity(object, entity_type, path)?,
                None => return Err(format!("{path}: {ty} is not one entity type")),
            },
            _ => return Err(format!("{path}: the type {ty} is not converted")),
        }))
    }

    /// The declared fields of `fields`.
    fn record(
        &mut self,
        fields: &Map<String, Json>,
        declared: &Attributes,
        path: &str,
    ) -> Result<Json, String> {
        let mut record = Map::new();
        for (name, attribute) in declared.iter() {
            let Some(field) = fields.get(name.as_str()) else {
                continue;
            };
            if let Some((_, Some(within))) = self.within.last_mut() {
                within.push(name.to_string());
            }
            let value = self.value(field, &attribute.attr_type, &format!("{path}.{name}"));
            if let Some((_, Some(within))) = self.within.last_mut() {
                within.pop();
            }
            if let Some(value) = value? {
                record.insert(name.to_string(), value);
            }
        }
        Ok(Json::Object(record))
    }

    /// `object` as a child entity of `entity_type`, and the reference to it.
    fn entity(
        &mut self,
        object: &Json,
        entity_type: &EntityType,
        path: &str,
    ) -> Result<Json, String> {
        let fields = object
            .as_object()
            .ok_or_else(|| format!("{path}: expected an object for {entity_type}, got {object}"))?;
        let declared = self
            .schema
            .get_entity_type(entity_type)
            .ok_or_else(|| format!("{path}: the schema has no entity type {entity_type}"))?;
        let mut content = Map::new();
        let tags_within = (entity_type.to_string(), None);
        let attributes_within = (entity_type.to_string(), Some(Vec::new()));
        match declared.tag_type() {
            Some(tag_type) => {
                let mut tags = Map::new();
                self.within.push(tags_within);
                for (key, value) in fields {
                    let tag_path = format!("{path}[{key}]");
                    let tag = self
                        .value(value, tag_type, &tag_path)
                        .and_then(|tag| tag.ok_or_else(|| format!("{tag_path}: null")));
                    let tag = match tag {
                        Ok(tag) => tag,
                        Err(error) => {
                            self.within.pop();
                            return Err(error);
                        }
                    };
                    tags.insert(key.clone(), tag);
                }
                self.within.pop();
                let mut attrs = Map::new();
                if declared.attr("keys").is_some() {
                    // Sorted, so that the id of the map does not depend on the order of the keys of the object.
                    let mut keys: Vec<&String> = fields.keys().collect();
                    keys.sort();
                    attrs.insert("keys".to_string(), json!(keys));
                }
                content.insert("attrs".to_string(), Json::Object(attrs));
                content.insert("tags".to_string(), Json::Object(tags));
            }
            None => {
                self.within.push(attributes_within);
                let attrs = self.record(fields, declared.attributes(), path);
                self.within.pop();
                content.insert("attrs".to_string(), attrs?);
            }
        }
        let digest = Sha256::digest(canonical(&Json::Object(content.clone())).as_bytes());
        let id: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let uid = json!({"type": entity_type.to_string(), "id": id});
        if self.uids.insert(format!("{entity_type}/{id}")) {
            let mut child = content;
            child.insert("uid".to_string(), uid.clone());
            child.insert("parents".to_string(), json!([]));
            self.children.push(Json::Object(child));
        }
        Ok(json!({ "__entity": uid }))
    }
}

/// JSON with the keys of every object sorted and no whitespace.
fn canonical(value: &Json) -> String {
    match value {
        Json::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Json::String(key.clone()), canonical(&fields[key])))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Json::Array(items) => {
            let inner: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", inner.join(","))
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use cedar_policy_core::validator::ValidatorSchema;
    use serde_json::json;

    use super::Converter;
    use crate::cedar_adapter::{Schema, SchemaFormat};

    const SCHEMA: &str = r#"
        entity Map = { "keys": Set<String> } tags String;
        entity Meta = { "name"?: String, "labels"?: Map, "generation"?: Long };
        entity Object = {
            "metadata": Meta,
            "replicas"?: Long,
            "paused"?: Bool,
            "ports"?: Set<{ "port": Long, "name"?: String }>,
        };
    "#;

    fn convert(
        object: serde_json::Value,
    ) -> Result<(serde_json::Value, Vec<serde_json::Value>), String> {
        let schema = Schema::parse(SCHEMA, SchemaFormat::Cedar).unwrap();
        let validator_schema: &ValidatorSchema = schema.as_ref();
        let ty = validator_schema
            .get_entity_type(&"Object".parse().unwrap())
            .unwrap()
            .attributes()
            .clone();
        let numeric = super::NumericStrings::load(schema.get_fragment());
        let mut converter = Converter::new(validator_schema, &numeric);
        let fields = object.as_object().unwrap().clone();
        let value = converter.record(&fields, &ty, "object")?;
        Ok((value, converter.children))
    }

    #[test]
    fn the_declared_fields_are_converted_by_their_types() {
        let (value, children) = convert(json!({
            "metadata": {"name": "o", "labels": {"team": "a"}, "uid": "dropped"},
            "replicas": 3, "paused": false,
            "ports": [{"port": 80, "name": "http", "protocol": "TCP"}],
            "status": {"dropped": true},
        }))
        .unwrap();
        assert_eq!(value["replicas"], 3);
        assert_eq!(value["paused"], false);
        assert_eq!(value["ports"], json!([{"port": 80, "name": "http"}]));
        assert!(value.get("status").is_none());
        let meta_id = &value["metadata"]["__entity"];
        assert_eq!(meta_id["type"], "Meta");
        let meta = children.iter().find(|c| &c["uid"] == meta_id).unwrap();
        assert_eq!(meta["attrs"]["name"], "o");
        assert!(meta["attrs"].get("uid").is_none());
        let labels = children.iter().find(|c| c["uid"]["type"] == "Map").unwrap();
        assert_eq!(labels["attrs"]["keys"], json!(["team"]));
        assert_eq!(labels["tags"], json!({"team": "a"}));
    }

    /// `null` and a missing field are left out, so that `has` is false for them.
    #[test]
    fn null_is_left_out() {
        let (value, _) = convert(json!({"metadata": {"name": null}, "replicas": null})).unwrap();
        assert!(value.get("replicas").is_none());
        let (missing, _) = convert(json!({})).unwrap();
        assert_eq!(missing, json!({}));
    }

    #[test]
    fn a_field_of_another_type_is_an_error() {
        for object in [
            json!({"replicas": "3"}),
            json!({"replicas": 1.5}),
            json!({"paused": "false"}),
            json!({"metadata": "o"}),
            json!({"metadata": {"labels": {"team": 1}}}),
            json!({"metadata": {"labels": {"team": null}}}),
            json!({"ports": [null]}),
            json!({"ports": {"port": 80}}),
        ] {
            assert!(convert(object.clone()).is_err(), "{object}");
        }
    }

    /// Two children of equal content are one entity, so `==` compares content.
    #[test]
    fn equal_content_is_one_entity() {
        let (a, children) = convert(json!({"metadata": {"name": "o"}})).unwrap();
        let (b, _) = convert(json!({"metadata": {"name": "o"}})).unwrap();
        let (c, _) = convert(json!({"metadata": {"name": "p"}})).unwrap();
        assert_eq!(a["metadata"], b["metadata"]);
        assert_ne!(a["metadata"], c["metadata"]);
        assert_eq!(children.len(), 1);
    }

    /// A field declared as an int-or-string or a quantity may be a JSON number, which is its decimal text; a plain
    /// string field may not.
    #[test]
    fn an_int_or_string_may_be_a_number() {
        let schema = Schema::parse(
            r#"namespace meta {
  type V1IntOrString = String;
  type V1Quantity = String;
  entity StringToV1QuantityMap = { "keys": Set<String> } tags V1Quantity;
}
entity Port = { "name"?: String, "targetPort"?: meta::V1IntOrString, "limits"?: meta::StringToV1QuantityMap,
               "validValues"?: Set<meta::V1Quantity>, "names"?: Set<String> };"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        let validator_schema: &ValidatorSchema = schema.as_ref();
        let numeric = super::NumericStrings::load(schema.get_fragment());
        let port = |object: serde_json::Value| {
            let mut converter = Converter::new(validator_schema, &numeric);
            let value = converter.value(
                &object,
                &cedar_policy_core::validator::types::Type::Entity(
                    cedar_policy_core::validator::types::EntityKind::Entity(
                        cedar_policy_core::validator::types::EntityLUB::single_entity(
                            "Port".parse().unwrap(),
                        ),
                    ),
                ),
                "port",
            )?;
            Ok::<_, String>((value, converter.children))
        };
        let (_, children) = port(json!({"targetPort": 8080, "limits": {"cpu": 1.5}})).unwrap();
        let port_entity = children
            .iter()
            .find(|c| c["uid"]["type"] == "Port")
            .unwrap();
        assert_eq!(port_entity["attrs"]["targetPort"], "8080");
        let limits = children
            .iter()
            .find(|c| c["uid"]["type"] == "meta::StringToV1QuantityMap")
            .unwrap();
        assert_eq!(limits["tags"]["cpu"], "1.5");
        let (_, children) = port(json!({"validValues": [1, "2Gi"]})).unwrap();
        assert_eq!(children[0]["attrs"]["validValues"], json!(["1", "2Gi"]));
        assert!(port(json!({"names": [1]})).is_err());
        let (_, children) = port(json!({"targetPort": "http"})).unwrap();
        assert_eq!(children[0]["attrs"]["targetPort"], "http");
        assert!(port(json!({"name": 8080})).is_err());
    }
}
