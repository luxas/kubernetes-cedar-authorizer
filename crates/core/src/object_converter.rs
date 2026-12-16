//! Schema-directed conversion of Kubernetes object JSON to Cedar attribute JSON.
//!
//! What the authorizer needs of it: the record it makes of an object at admission time is consistent
//! with what was known at authorization time (checked on the shape corpus in `tests/kubernetes_shapes.rs`).
//!
//! The types are read from the Cedar schema itself, so the converter and the schema cannot drift.
//! Object fields the schema does not declare are dropped: policies cannot see them. A declared field
//! of the wrong JSON type is an error, and the caller fails closed.
//!
//! An attribute of an entity type (as the schema generator types nested objects, such as
//! `meta::V1ObjectMeta`) becomes a child entity. Its id is `@conditional-request/<type>/<digest>`, the
//! digest the SHA-256 of the canonical JSON of its attributes and tags, so that two children of equal
//! content are the same entity: `==` between two such values compares their content. An entity type
//! with tags is a map (`meta::StringToStringMap`): its `keys` are the keys of the JSON object, and each
//! value is a tag.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// A type of the Cedar schema, as far as object conversion needs it.
#[derive(Debug, Clone, PartialEq)]
pub enum SchemaType {
    String,
    Long,
    Boolean,
    Set(Box<SchemaType>),
    /// Attributes with their type and whether they are required; `open` records keep undeclared fields.
    Record {
        attributes: Vec<(String, SchemaType, bool)>,
        open: bool,
    },
    /// An entity type (fully qualified). Its shape and tags are read from the schema when an object is
    /// converted, since the types of a schema may refer to each other in a cycle.
    Entity(String),
}

/// A field that could not be converted: wrong JSON type, or a missing required attribute.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectConversionError(pub String);

impl std::fmt::Display for ObjectConversionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The common types and entity shapes of a schema in Cedar's JSON schema format.
pub struct SchemaTypes {
    /// fully qualified common type name -> schema JSON node
    common_types: HashMap<String, Value>,
    /// fully qualified entity type name -> shape node
    entity_shapes: HashMap<String, Value>,
    /// fully qualified entity type name -> type node of its tags, for entity types with tags
    entity_tags: HashMap<String, Value>,
}

/// The prefix of the ids of child entities.
pub const CHILD_ENTITY_ID_PREFIX: &str = "@conditional-request/";

impl SchemaTypes {
    pub fn from_schema_json(schema_json: &Value) -> SchemaTypes {
        let mut common_types = HashMap::new();
        let mut entity_shapes = HashMap::new();
        let mut entity_tags = HashMap::new();
        for (namespace, body) in schema_json.as_object().into_iter().flatten() {
            let qualified = |name: &str| {
                if namespace.is_empty() {
                    name.to_string()
                } else {
                    format!("{namespace}::{name}")
                }
            };
            for (name, node) in body
                .get("commonTypes")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                common_types.insert(qualified(name), node.clone());
            }
            for (name, node) in body
                .get("entityTypes")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                // an entity type without a shape has no attributes
                let shape = match &node["shape"] {
                    Value::Null => json!({"type": "Record", "attributes": {}}),
                    shape => shape.clone(),
                };
                entity_shapes.insert(qualified(name), shape);
                if !node["tags"].is_null() {
                    entity_tags.insert(qualified(name), node["tags"].clone());
                }
            }
        }
        SchemaTypes {
            common_types,
            entity_shapes,
            entity_tags,
        }
    }

    fn resolve(&self, node: &Value, namespace: &str) -> Result<SchemaType, ObjectConversionError> {
        let type_name = node["type"]
            .as_str()
            .ok_or_else(|| ObjectConversionError(format!("untyped schema node {node}")))?;
        match type_name {
            "String" => Ok(SchemaType::String),
            "Long" => Ok(SchemaType::Long),
            "Boolean" | "Bool" => Ok(SchemaType::Boolean),
            "Set" => Ok(SchemaType::Set(Box::new(
                self.resolve(&node["element"], namespace)?,
            ))),
            "Record" => {
                let mut attributes = Vec::new();
                for (name, attribute) in node["attributes"].as_object().into_iter().flatten() {
                    let required = attribute
                        .get("required")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    attributes.push((name.clone(), self.resolve(attribute, namespace)?, required));
                }
                Ok(SchemaType::Record {
                    attributes,
                    open: node["additionalAttributes"].as_bool().unwrap_or(false),
                })
            }
            "EntityOrCommon" | "Entity" | "CommonType" => {
                let name = node["name"]
                    .as_str()
                    .ok_or_else(|| ObjectConversionError("type without a name".into()))?;
                match name.strip_prefix("__cedar::").unwrap_or(name) {
                    "String" => return Ok(SchemaType::String),
                    "Long" => return Ok(SchemaType::Long),
                    "Bool" | "Boolean" => return Ok(SchemaType::Boolean),
                    _ => {}
                }
                let local = if namespace.is_empty() {
                    name.to_string()
                } else {
                    format!("{namespace}::{name}")
                };
                // as Cedar resolves a name: in the namespace first, then as written; a common type
                // before an entity type
                for candidate in [local, name.to_string()] {
                    if type_name != "Entity" {
                        if let Some(common_type) = self.common_types.get(&candidate) {
                            let common_namespace = candidate
                                .rsplit_once("::")
                                .map(|(prefix, _)| prefix)
                                .unwrap_or("");
                            return self.resolve(common_type, common_namespace);
                        }
                    }
                    if type_name != "CommonType" && self.entity_shapes.contains_key(&candidate) {
                        return Ok(SchemaType::Entity(candidate));
                    }
                }
                Err(ObjectConversionError(format!("cannot resolve type {name}")))
            }
            other => Err(ObjectConversionError(format!(
                "unsupported schema type {other}"
            ))),
        }
    }

    /// The record type of the attributes of an entity type (fully qualified, such as `core::configmaps`).
    pub fn entity_shape(&self, entity_type: &str) -> Result<SchemaType, ObjectConversionError> {
        let shape = self
            .entity_shapes
            .get(entity_type)
            .ok_or_else(|| ObjectConversionError(format!("no entity type {entity_type}")))?;
        let namespace = entity_type
            .rsplit_once("::")
            .map(|(prefix, _)| prefix)
            .unwrap_or("");
        self.resolve(shape, namespace)
    }

    /// The type at a path of attributes below an entity type (`["stored", "v1", "metadata"]`): `None` if some
    /// attribute on the way is not declared, or is not a record or an entity where the path goes on. Used to decide
    /// which requirements of a selector the schema can express.
    pub fn path_type(&self, entity_type: &str, path: &[&str]) -> Option<SchemaType> {
        if path.is_empty() {
            return None;
        }
        self.path_type_of_entity(entity_type, path)
    }

    /// The type at `path` below an entity type, through records and entity-typed attributes; with an empty path the
    /// entity type itself.
    pub fn path_type_of_entity(&self, entity_type: &str, path: &[&str]) -> Option<SchemaType> {
        let mut current = SchemaType::Entity(entity_type.to_string());
        for name in path {
            let attributes = match current {
                SchemaType::Record { attributes, .. } => attributes,
                SchemaType::Entity(entity) => match self.entity_shape(&entity).ok()? {
                    SchemaType::Record { attributes, .. } => attributes,
                    _ => return None,
                },
                _ => return None,
            };
            current = attributes
                .into_iter()
                .find(|(attribute, _, _)| attribute == name)
                .map(|(_, schema_type, _)| schema_type)?;
        }
        Some(current)
    }

    /// The type of one attribute of an entity type; `Ok(None)` if the entity type does not declare it.
    /// An error if the shape of the entity type cannot be resolved: that is not "undeclared", and a
    /// caller that took it so would hide the object from every policy.
    pub fn attribute_type(
        &self,
        entity_type: &str,
        attribute: &str,
    ) -> Result<Option<SchemaType>, ObjectConversionError> {
        match self.entity_shape(entity_type)? {
            SchemaType::Record { attributes, .. } => Ok(attributes
                .into_iter()
                .find(|(name, _, _)| name == attribute)
                .map(|(_, schema_type, _)| schema_type)),
            _ => Err(ObjectConversionError(format!(
                "the shape of {entity_type} is not a record"
            ))),
        }
    }
}

impl SchemaTypes {
    /// The type of the tags of an entity type; `Ok(None)` if it has none.
    pub fn entity_tags(
        &self,
        entity_type: &str,
    ) -> Result<Option<SchemaType>, ObjectConversionError> {
        let Some(tags) = self.entity_tags.get(entity_type) else {
            return Ok(None);
        };
        let namespace = entity_type
            .rsplit_once("::")
            .map(|(prefix, _)| prefix)
            .unwrap_or("");
        self.resolve(tags, namespace).map(Some)
    }

    /// Checks that every entity type `schema_type` reaches resolves, and that each entity type with
    /// tags declares no attribute other than `keys: Set<String>`: an object converted to it could not
    /// fill another one. An error names the first type that fails, so the caller can refuse the schema
    /// at start instead of failing on the first object.
    pub fn check_reachable(&self, schema_type: &SchemaType) -> Result<(), ObjectConversionError> {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = vec![schema_type.clone()];
        while let Some(next) = pending.pop() {
            match next {
                SchemaType::String | SchemaType::Long | SchemaType::Boolean => {}
                SchemaType::Set(element) => pending.push(*element),
                SchemaType::Record { attributes, .. } => {
                    pending.extend(attributes.into_iter().map(|(_, t, _)| t))
                }
                SchemaType::Entity(name) => {
                    if !seen.insert(name.clone()) {
                        continue;
                    }
                    let shape = self
                        .entity_shape(&name)
                        .map_err(|error| ObjectConversionError(format!("{name}: {error}")))?;
                    if let Some(tags) = self.entity_tags(&name)? {
                        let SchemaType::Record { attributes, .. } = &shape else {
                            unreachable!("an entity shape is a record")
                        };
                        for (attribute, attribute_type, _) in attributes {
                            if attribute != "keys"
                                || *attribute_type != SchemaType::Set(Box::new(SchemaType::String))
                            {
                                return Err(ObjectConversionError(format!(
                                    "{name}: an entity type with tags may declare only keys: Set<String>, not {attribute}"
                                )));
                            }
                        }
                        pending.push(tags);
                    }
                    pending.push(shape);
                }
            }
        }
        Ok(())
    }

    /// Convert `object` like [`convert_object`], and an attribute of an entity type to a child entity,
    /// added to `children` as Cedar entity JSON (once per uid).
    pub fn convert_with_entities(
        &self,
        schema_type: &SchemaType,
        object: &Value,
        path: &str,
        dropped: &mut Vec<String>,
        children: &mut Vec<Value>,
    ) -> Result<Option<Value>, ObjectConversionError> {
        convert(Some(self), children, schema_type, object, path, dropped)
    }

    fn convert_entity(
        &self,
        entity_type: &str,
        object: &Value,
        path: &str,
        dropped: &mut Vec<String>,
        children: &mut Vec<Value>,
    ) -> Result<Value, ObjectConversionError> {
        let fields = object.as_object().ok_or_else(|| {
            ObjectConversionError(format!("{path}: expected object, got {object}"))
        })?;
        let shape = self.entity_shape(entity_type)?;
        let (attributes, tags) = match self.entity_tags(entity_type)? {
            Some(tag_type) => {
                // a map: the keys of the object are `keys`, each value a tag. A value that does not
                // fit, null included, is an error: a dropped value would make `hasTag` false.
                let mut tags = Map::new();
                for (key, value) in fields {
                    let tag_path = format!("{path}[{key}]");
                    // a label or annotation value is a JSON string: a number is not read as one here
                    if value.is_null() || (tag_type == SchemaType::String && !value.is_string()) {
                        return Err(ObjectConversionError(format!(
                            "{tag_path}: expected a {tag_type:?} value, got {value}"
                        )));
                    }
                    let converted =
                        convert(Some(self), children, &tag_type, value, &tag_path, dropped)?
                            .ok_or_else(|| {
                                ObjectConversionError(format!("{tag_path}: no value"))
                            })?;
                    tags.insert(key.clone(), converted);
                }
                let mut attributes = Map::new();
                let SchemaType::Record {
                    attributes: declared,
                    ..
                } = &shape
                else {
                    unreachable!("an entity shape is a record")
                };
                if declared.iter().any(|(name, _, _)| name == "keys") {
                    attributes.insert("keys".into(), json!(fields.keys().collect::<Vec<_>>()));
                }
                (Value::Object(attributes), Some(Value::Object(tags)))
            }
            None => {
                let attributes = convert(Some(self), children, &shape, object, path, dropped)?
                    .unwrap_or_else(|| json!({}));
                (attributes, None)
            }
        };
        let mut content = json!({"attrs": attributes});
        if let Some(tags) = &tags {
            content["tags"] = tags.clone();
        }
        let digest: String = Sha256::digest(canonical(&content).as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let id = format!("{CHILD_ENTITY_ID_PREFIX}{entity_type}/{digest}");
        let uid = json!({"type": entity_type, "id": id});
        if !children.iter().any(|child| child["uid"] == uid) {
            let mut child = json!({"uid": uid, "attrs": content["attrs"], "parents": []});
            if let Some(tags) = tags {
                child["tags"] = tags;
            }
            children.push(child);
        }
        Ok(json!({"__entity": {"type": entity_type, "id": id}}))
    }
}

/// JSON with the keys of every object sorted, and no whitespace.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&fields[key])))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", inner.join(","))
        }
        other => other.to_string(),
    }
}

/// A set of `{key, value}` records: how a `map[string]string` is typed when no key is declared.
fn is_key_value_pair(schema_type: &SchemaType) -> bool {
    matches!(schema_type, SchemaType::Record { attributes, open: false }
        if attributes.len() == 2
            && attributes.iter().any(|(name, _, _)| name == "key")
            && attributes.iter().any(|(name, _, _)| name == "value"))
}

/// Convert `object` to the Cedar JSON value of type `schema_type`. `Ok(None)` means "omit the
/// attribute" (JSON null). Undeclared fields of records are dropped, and their paths are added to
/// `dropped`, unless the record is open.
pub fn convert_object(
    schema_type: &SchemaType,
    object: &Value,
    path: &str,
    dropped: &mut Vec<String>,
) -> Result<Option<Value>, ObjectConversionError> {
    convert(None, &mut Vec::new(), schema_type, object, path, dropped)
}

/// `schema_types` is needed for an attribute of an entity type; without it such an attribute is an
/// error.
fn convert(
    schema_types: Option<&SchemaTypes>,
    children: &mut Vec<Value>,
    schema_type: &SchemaType,
    object: &Value,
    path: &str,
    dropped: &mut Vec<String>,
) -> Result<Option<Value>, ObjectConversionError> {
    if object.is_null() {
        return Ok(None);
    }
    let mismatch = |expected: &str| {
        ObjectConversionError(format!("{path}: expected {expected}, got {object}"))
    };
    match schema_type {
        SchemaType::String => match (object.as_str(), object.as_i64()) {
            (Some(string), _) => Ok(Some(json!(string))),
            // int-or-string fields
            (None, Some(number)) => Ok(Some(json!(number.to_string()))),
            _ => Err(mismatch("string")),
        },
        SchemaType::Boolean => object
            .as_bool()
            .map(|boolean| Some(json!(boolean)))
            .ok_or_else(|| mismatch("bool")),
        SchemaType::Long => object
            .as_i64()
            .map(|number| Some(json!(number)))
            .ok_or_else(|| mismatch("integer")),
        SchemaType::Set(element) if object.is_object() && is_key_value_pair(element) => {
            let mut pairs = Vec::new();
            for (key, value) in object.as_object().into_iter().flatten() {
                // a null map value carries no information: skip the pair
                match convert(
                    schema_types,
                    children,
                    &SchemaType::String,
                    value,
                    &format!("{path}[{key}]"),
                    dropped,
                )? {
                    Some(converted) => pairs.push(json!({"key": key, "value": converted})),
                    None => dropped.push(format!("{path}[{key}] (null)")),
                }
            }
            Ok(Some(Value::Array(pairs)))
        }
        SchemaType::Set(element) => {
            let array = object.as_array().ok_or_else(|| mismatch("array"))?;
            let mut elements = Vec::new();
            for (index, item) in array.iter().enumerate() {
                match convert(
                    schema_types,
                    children,
                    element,
                    item,
                    &format!("{path}[{index}]"),
                    dropped,
                )? {
                    Some(converted) => elements.push(converted),
                    None => return Err(mismatch("non-null set element")),
                }
            }
            Ok(Some(Value::Array(elements)))
        }
        SchemaType::Record { attributes, open } => {
            let fields = object.as_object().ok_or_else(|| mismatch("object"))?;
            let mut record = Map::new();
            for (name, value) in fields {
                match attributes
                    .iter()
                    .find(|(attribute, _, _)| attribute == name)
                {
                    Some((_, attribute_type, _)) => {
                        if let Some(converted) = convert(
                            schema_types,
                            children,
                            attribute_type,
                            value,
                            &format!("{path}.{name}"),
                            dropped,
                        )? {
                            record.insert(name.clone(), converted);
                        }
                    }
                    None if *open => {
                        record.insert(name.clone(), value.clone());
                    }
                    None => dropped.push(format!("{path}.{name}")),
                }
            }
            for (name, attribute_type, required) in attributes {
                if *required && !record.contains_key(name) {
                    // an absent set or map is the empty one (Kubernetes treats a nil and an empty
                    // list or map alike); any other required attribute must be there
                    let empty = match attribute_type {
                        SchemaType::Set(_) => Some(json!([])),
                        SchemaType::Entity(entity_type) => match schema_types {
                            Some(types) if types.entity_tags(entity_type)?.is_some() => {
                                Some(types.convert_entity(
                                    entity_type,
                                    &json!({}),
                                    &format!("{path}.{name}"),
                                    dropped,
                                    children,
                                )?)
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some(empty) = empty else {
                        return Err(ObjectConversionError(format!(
                            "{path}: missing required attribute {name}"
                        )));
                    };
                    record.insert(name.clone(), empty);
                }
            }
            Ok(Some(Value::Object(record)))
        }
        SchemaType::Entity(entity_type) => match schema_types {
            Some(types) => types
                .convert_entity(entity_type, object, path, dropped, children)
                .map(Some),
            None => Err(ObjectConversionError(format!(
                "{path}: the entity type {entity_type} needs the schema"
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(attributes: Vec<(&str, SchemaType, bool)>) -> SchemaType {
        SchemaType::Record {
            attributes: attributes
                .into_iter()
                .map(|(name, schema_type, required)| (name.to_string(), schema_type, required))
                .collect(),
            open: false,
        }
    }

    #[test]
    fn undeclared_fields_are_dropped_and_recorded() {
        let schema_type = record(vec![
            ("name", SchemaType::String, false),
            ("replicas", SchemaType::Long, false),
        ]);
        let mut dropped = Vec::new();
        let converted = convert_object(
            &schema_type,
            &json!({"name": "a", "replicas": 3, "status": {"x": 1}}),
            "request",
            &mut dropped,
        )
        .unwrap();
        assert_eq!(converted, Some(json!({"name": "a", "replicas": 3})));
        assert_eq!(dropped, ["request.status"]);
    }

    #[test]
    fn a_declared_field_of_the_wrong_type_is_an_error() {
        let schema_type = record(vec![("replicas", SchemaType::Long, false)]);
        let mut dropped = Vec::new();
        assert!(convert_object(
            &schema_type,
            &json!({"replicas": "three"}),
            "request",
            &mut dropped
        )
        .is_err());
        assert!(convert_object(&schema_type, &json!([1]), "request", &mut dropped).is_err());
        assert!(convert_object(&SchemaType::Boolean, &json!(1), "request", &mut dropped).is_err());
    }

    #[test]
    fn a_missing_required_attribute_is_an_error_and_null_is_omitted() {
        let schema_type = record(vec![
            ("name", SchemaType::String, true),
            ("note", SchemaType::String, false),
        ]);
        let mut dropped = Vec::new();
        assert!(
            convert_object(&schema_type, &json!({"note": "x"}), "request", &mut dropped).is_err()
        );
        assert_eq!(
            convert_object(
                &schema_type,
                &json!({"name": "a", "note": null}),
                "request",
                &mut dropped
            )
            .unwrap(),
            Some(json!({"name": "a"}))
        );
        assert_eq!(
            convert_object(&schema_type, &Value::Null, "request", &mut dropped).unwrap(),
            None
        );
    }

    #[test]
    fn sets_strings_and_key_value_pairs() {
        let mut dropped = Vec::new();
        let strings = SchemaType::Set(Box::new(SchemaType::String));
        assert_eq!(
            convert_object(&strings, &json!(["a", 80]), "ports", &mut dropped).unwrap(),
            Some(json!(["a", "80"]))
        );
        assert!(convert_object(&strings, &json!(["a", null]), "ports", &mut dropped).is_err());
        let pairs = SchemaType::Set(Box::new(record(vec![
            ("key", SchemaType::String, true),
            ("value", SchemaType::String, true),
        ])));
        assert_eq!(
            convert_object(&pairs, &json!({"owner": "alice"}), "labels", &mut dropped).unwrap(),
            Some(json!([{"key": "owner", "value": "alice"}]))
        );
    }

    #[test]
    fn schema_types_resolve_common_types_across_namespaces() {
        let schema_json = json!({
            "meta": {"commonTypes": {"Labels": {"type": "Record", "attributes": {"owner": {"type": "EntityOrCommon", "name": "String", "required": false}}}}},
            "core": {"entityTypes": {"configmaps": {"shape": {"type": "Record", "attributes": {
                "name": {"type": "EntityOrCommon", "name": "String", "required": false},
                "labels": {"type": "EntityOrCommon", "name": "meta::Labels", "required": false}}}}}}
        });
        let schema_types = SchemaTypes::from_schema_json(&schema_json);
        assert_eq!(
            schema_types.attribute_type("core::configmaps", "name"),
            Ok(Some(SchemaType::String))
        );
        assert_eq!(
            schema_types.attribute_type("core::configmaps", "labels"),
            Ok(Some(record(vec![("owner", SchemaType::String, false)])))
        );
        assert_eq!(
            schema_types.attribute_type("core::configmaps", "missing"),
            Ok(None)
        );
        assert!(schema_types.entity_shape("core::secrets").is_err());
        assert!(schema_types
            .attribute_type("core::secrets", "name")
            .is_err());
    }

    #[test]
    fn a_long_from_a_float_is_an_error() {
        for value in [json!(1.5), json!(3.0), json!(1e3)] {
            assert!(
                convert_object(&SchemaType::Long, &value, "p", &mut vec![]).is_err(),
                "{value}"
            );
        }
    }

    #[test]
    fn set_of_long_and_set_of_records_resolve_from_the_schema() {
        let schema_json = json!({"ns": {"entityTypes": {"E": {"shape": {"type": "Record", "attributes": {
            "ports": {"type": "Set", "element": {"type": "EntityOrCommon", "name": "Long"}, "required": false},
            "labels": {"type": "Set", "element": {"type": "Record", "attributes": {
                "key": {"type": "EntityOrCommon", "name": "String"}, "value": {"type": "EntityOrCommon", "name": "String"}}}, "required": false}}}}}}});
        let schema_types = SchemaTypes::from_schema_json(&schema_json);
        let ports = schema_types
            .attribute_type("ns::E", "ports")
            .unwrap()
            .unwrap();
        assert_eq!(ports, SchemaType::Set(Box::new(SchemaType::Long)));
        assert_eq!(
            convert_object(&ports, &json!([80, 443]), "p", &mut vec![]).unwrap(),
            Some(json!([80, 443]))
        );
        let labels = schema_types
            .attribute_type("ns::E", "labels")
            .unwrap()
            .unwrap();
        assert_eq!(
            convert_object(&labels, &json!({"a": "b"}), "l", &mut vec![]).unwrap(),
            Some(json!([{"key": "a", "value": "b"}]))
        );
    }

    #[test]
    fn a_schema_in_the_global_namespace_resolves() {
        let schema_json = json!({"": {"commonTypes": {"C": {"type": "Record", "attributes": {"a": {"type": "EntityOrCommon", "name": "String"}}}},
            "entityTypes": {"E": {"shape": {"type": "Record", "attributes": {"c": {"type": "EntityOrCommon", "name": "C", "required": false}}}}}}});
        let schema_types = SchemaTypes::from_schema_json(&schema_json);
        assert!(schema_types.entity_shape("E").is_ok());
        assert!(schema_types.attribute_type("E", "c").unwrap().is_some());
    }

    #[test]
    fn a_shape_with_a_type_the_converter_cannot_resolve_is_an_error_not_undeclared() {
        // an entity-typed attribute and an extension type: neither can be converted from object JSON
        for unresolvable in [
            json!({"type": "EntityOrCommon", "name": "User"}),
            json!({"type": "Extension", "name": "ipaddr"}),
        ] {
            let schema_json = json!({
                "core": {"entityTypes": {"configmaps": {"shape": {"type": "Record", "attributes": {
                    "odd": unresolvable,
                    "request": {"type": "Record", "attributes": {}, "required": false}}}}}}
            });
            let schema_types = SchemaTypes::from_schema_json(&schema_json);
            assert!(schema_types.entity_shape("core::configmaps").is_err());
            // `request` is declared: the answer must not be "undeclared"
            assert!(schema_types
                .attribute_type("core::configmaps", "request")
                .is_err());
        }
    }
}
