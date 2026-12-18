//! A Kubernetes object, as JSON, in Cedar's entity JSON, directed by the types of the schema: what a conditions
//! review evaluates a condition on.
//!
//! - A field the schema does not declare is dropped: no policy can read it. A field that is JSON `null` or missing
//!   is left out, also where the schema says it is required, so that `has` is false for it, as CEL's `has` is on the
//!   object; reading it is an error.
//! - A field of the wrong JSON type, and a number that is not an integer, is an error: the review then fails closed.
//! - A field of an entity type (`meta::V1ObjectMeta`) is a child entity. Its id is the SHA-256, in hex, of the
//!   canonical JSON of its content, so that two children of equal content are the same entity and `==` compares their
//!   content (the fields the schema declares; the others are dropped, so `==` ignores them). The id holds no value of
//!   the object: an evaluation error names the entity by its id, and the API server returns that error to the client
//!   that made the write. An entity type with tags is a map (`meta::StringToStringMap`): its `keys` are the keys of the
//!   JSON object and each value is a tag.

use cedar_policy_core::ast::EntityType;
use cedar_policy_core::validator::types::{Attributes, EntityKind, Type};
use cedar_policy_core::validator::ValidatorSchema;
use serde_json::{json, Map, Value as Json};
use sha2::{Digest, Sha256};

/// Converts objects, and keeps the child entities it made.
pub(super) struct Converter<'s> {
    schema: &'s ValidatorSchema,
    pub(super) children: Vec<Json>,
}

impl<'s> Converter<'s> {
    pub(super) fn new(schema: &'s ValidatorSchema) -> Self {
        Self {
            schema,
            children: Vec::new(),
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
            Type::String => Json::String(object.as_str().ok_or_else(wrong)?.to_string()),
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
            if let Some(value) =
                self.value(field, &attribute.attr_type, &format!("{path}.{name}"))?
            {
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
        match declared.tag_type() {
            Some(tag_type) => {
                let mut tags = Map::new();
                for (key, value) in fields {
                    let tag_path = format!("{path}[{key}]");
                    let tag = self
                        .value(value, tag_type, &tag_path)?
                        .ok_or_else(|| format!("{tag_path}: null"))?;
                    tags.insert(key.clone(), tag);
                }
                let mut attrs = Map::new();
                if declared.attr("keys").is_some() {
                    attrs.insert("keys".to_string(), json!(fields.keys().collect::<Vec<_>>()));
                }
                content.insert("attrs".to_string(), Json::Object(attrs));
                content.insert("tags".to_string(), Json::Object(tags));
            }
            None => {
                let attrs = self.record(fields, declared.attributes(), path)?;
                content.insert("attrs".to_string(), attrs);
            }
        }
        let digest = Sha256::digest(canonical(&Json::Object(content.clone())).as_bytes());
        let id: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let uid = json!({"type": entity_type.to_string(), "id": id});
        if !self.children.iter().any(|child| child["uid"] == uid) {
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
        let mut converter = Converter::new(validator_schema);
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
}
