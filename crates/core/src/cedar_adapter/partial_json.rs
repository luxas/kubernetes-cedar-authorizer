//! The partial entities of a request, read from the entity JSON that `input`'s encoder writes: Cedar's entity JSON,
//! in which an attribute may instead be the marker `{ "__extn": { "fn": "partial", "arg": <state> } }`, with the
//! state `present` (it exists, its value is unknown), `absent` or `unknown` (whether it exists is unknown). Cedar's
//! partial entities have no JSON form, so this module builds them with Cedar's own types: a record is read field by
//! field, and `PartialEntity::new` fills in each declared field it does not list from the schema (present if it is
//! required, unknown if not). An entity without `attrs` has unknown attributes, without `parents` unknown ancestors,
//! and every tag is unknown.

use std::collections::HashSet;

use cedar_policy_core::ast::EntityUID;
use cedar_policy_core::entities::json::err::JsonDeserializationErrorContext;
use cedar_policy_core::entities::json::{EntityUidJson, ValueParser};
use cedar_policy_core::entities::SchemaType;
use cedar_policy_core::evaluator::RestrictedEvaluator;
use cedar_policy_core::extensions::Extensions;
use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
use cedar_policy_core::tpe::value::{AttrState, PartialRecord};
use cedar_policy_core::validator::types::{Attributes, Type};
use cedar_policy_core::validator::ValidatorSchema;
use serde_json::{json, Map, Value as Json};
use smol_str::SmolStr;

use crate::k8s_authorizer::AuthorizerError;

/// The marker of `state` in place of a value.
pub(super) fn marker(state: &str) -> Json {
    json!({ "__extn": { "fn": "partial", "arg": state } })
}

/// The partial entities of `entities`, a list of entity JSON with markers.
pub(super) fn partial_entities(
    entities: Vec<Json>,
    schema: &ValidatorSchema,
) -> Result<PartialEntities, AuthorizerError> {
    let entities = entities
        .into_iter()
        .map(|e| entity(e, schema))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PartialEntities::from_entities(
        entities.into_iter(),
        schema,
    )?)
}

fn entity(json: Json, schema: &ValidatorSchema) -> Result<PartialEntity, AuthorizerError> {
    let Json::Object(mut fields) = json else {
        return Err(error("an entity that is not an object"));
    };
    let uid = euid(fields.remove("uid").unwrap_or(Json::Null))?;
    let entity_type = schema.get_entity_type(uid.entity_type()).ok_or_else(|| {
        AuthorizerError::Evaluation(format!("the entity type of {uid} is not in the schema"))
    })?;
    let attrs = match fields.remove("attrs") {
        None => PartialRecord::unknown(),
        Some(Json::Object(attrs)) => record(attrs, entity_type.attributes(), &uid)?,
        Some(_) => return Err(error("attributes that are not an object")),
    };
    let ancestors = match fields.remove("parents") {
        None => None,
        Some(Json::Array(parents)) => Some(
            parents
                .into_iter()
                .map(euid)
                .collect::<Result<HashSet<_>, _>>()?,
        ),
        Some(_) => return Err(error("parents that are not a list")),
    };
    if let Some(key) = fields.keys().next() {
        return Err(AuthorizerError::Evaluation(format!(
            "the entity {uid} has the key {key}, which is not read"
        )));
    }
    Ok(PartialEntity::new(
        uid,
        attrs,
        ancestors,
        PartialRecord::unknown(),
        schema,
    )?)
}

/// A record of values and markers, of the declared fields `declared`. A field marked `unknown` is left out.
fn record(
    fields: Map<String, Json>,
    declared: &Attributes,
    uid: &EntityUID,
) -> Result<PartialRecord, AuthorizerError> {
    let mut out = Vec::new();
    for (key, value) in fields {
        let key = SmolStr::from(key);
        let ty = declared
            .get_attr(&key)
            .map(|at| at.attr_type.as_ref())
            .ok_or_else(|| {
                AuthorizerError::Evaluation(format!(
                    "{uid} has the attribute {key}, which the schema does not declare"
                ))
            })?;
        let state = match (state_of(&value), ty, value) {
            // Concrete data could only be a marker where the declared record has an `__extn` field.
            (Some(_), Type::Record { attrs, .. }, _) if attrs.get_attr("__extn").is_some() => {
                return Err(AuthorizerError::Evaluation(format!(
                    "the attribute {key} of {uid} is a marker where the schema declares a field __extn"
                )))
            }
            (Some(state), _, _) => match state? {
                AttrState::Unknown => continue,
                state => state,
            },
            (None, Type::Record { attrs, .. }, Json::Object(inner)) => {
                AttrState::PartialRecord(record(inner, attrs, uid)?)
            }
            (None, ty, value) => AttrState::Value(concrete(value, ty, uid, &key)?),
        };
        out.push((key, state));
    }
    Ok(out.into_iter().collect())
}

/// The state that `value` states, if it is a marker.
fn state_of(value: &Json) -> Option<Result<AttrState, AuthorizerError>> {
    let escape = value.as_object().filter(|o| o.len() == 1)?.get("__extn")?;
    if escape.get("fn")?.as_str()? != "partial" {
        return None;
    }
    Some(match escape.get("arg")?.as_str() {
        Some("present") => Ok(AttrState::Present),
        Some("absent") => Ok(AttrState::Absent),
        Some("unknown") => Ok(AttrState::Unknown),
        _ => Err(error("a marker of an unknown state")),
    })
}

fn concrete(
    value: Json,
    ty: &Type,
    uid: &EntityUID,
    key: &SmolStr,
) -> Result<cedar_policy_core::ast::Value, AuthorizerError> {
    let schema_type = SchemaType::try_from(ty.clone())
        .map_err(|_| AuthorizerError::Evaluation(format!("the attribute {key} has no type")))?;
    let extensions = Extensions::all_available();
    let expr = ValueParser::new(extensions)
        .val_into_restricted_expr(value, Some(&schema_type), &|| {
            JsonDeserializationErrorContext::EntityAttribute {
                uid: uid.clone(),
                attr: key.clone(),
            }
        })
        .map_err(|e| AuthorizerError::Evaluation(e.to_string()))?;
    RestrictedEvaluator::new(extensions)
        .interpret(expr.as_borrowed())
        .map_err(|e| AuthorizerError::Evaluation(e.to_string()))
}

fn euid(json: Json) -> Result<EntityUID, AuthorizerError> {
    let uid: EntityUidJson = serde_json::from_value(json)?;
    uid.into_euid(&|| JsonDeserializationErrorContext::EntityUid)
        .map_err(|e| AuthorizerError::Evaluation(e.to_string()))
}

fn error(what: &str) -> AuthorizerError {
    AuthorizerError::Evaluation(format!("the partial entity JSON has {what}"))
}

/// Adapted from the tests of Cedar's own reader of this format (`partial_json_tests` in `tpe/entities/json.rs` of
/// cedar-policy/cedar@ea938ca), for the parts this reader keeps: each marker state, nested records, ancestors, and
/// malformed input, which is an error and never read as known.
#[cfg(test)]
mod tests {
    use cedar_policy_core::ast::EntityUID;
    use cedar_policy_core::extensions::Extensions;
    use cedar_policy_core::tpe::entities::PartialEntity;
    use cedar_policy_core::tpe::value::AttrState;
    use cedar_policy_core::validator::ValidatorSchema;
    use serde_json::{json, Value as Json};

    use super::marker;

    fn schema() -> ValidatorSchema {
        ValidatorSchema::from_cedarschema_str(
            r#"entity U { name: String, nick?: String, meta: { a: Long, b?: Long }, odd?: { __extn: Long } } tags Long;
               action a appliesTo { principal: U, resource: U };"#,
            Extensions::all_available(),
        )
        .unwrap()
        .0
    }

    fn alice() -> EntityUID {
        r#"U::"alice""#.parse().unwrap()
    }

    fn read(entity: Json) -> Result<PartialEntity, String> {
        super::partial_entities(vec![entity], &schema())
            .map(|entities| entities.get(&alice()).unwrap().clone())
            .map_err(|e| e.to_string())
    }

    fn alice_with(attrs: Json) -> Json {
        json!({ "uid": {"type": "U", "id": "alice"}, "attrs": attrs, "parents": [] })
    }

    #[test]
    fn each_marker_is_read_as_its_state() {
        for (state, want) in [
            ("present", AttrState::Present),
            ("absent", AttrState::Absent),
            ("unknown", AttrState::Unknown),
        ] {
            let entity = read(alice_with(
                json!({"name": "a", "nick": marker(state), "meta": {"a": 1}}),
            ))
            .unwrap();
            assert_eq!(entity.attrs().attr("nick"), &want, "{state}");
        }
    }

    #[test]
    fn a_nested_record_is_read_field_by_field() {
        let entity = read(alice_with(
            json!({"name": "a", "meta": {"a": 1, "b": marker("present")}}),
        ))
        .unwrap();
        let AttrState::PartialRecord(meta) = entity.attrs().attr("meta") else {
            panic!("{:?}", entity.attrs().attr("meta"))
        };
        assert!(matches!(meta.attr("a"), AttrState::Value(_)));
        assert_eq!(meta.attr("b"), &AttrState::Present);
        // A required field the data does not list is present; an optional one is unknown.
        let entity = read(alice_with(json!({"meta": {"a": 1}}))).unwrap();
        assert_eq!(entity.attrs().attr("name"), &AttrState::Present);
        assert_eq!(entity.attrs().attr("nick"), &AttrState::Unknown);
    }

    #[test]
    fn ancestors_are_unknown_only_without_parents() {
        let entity = read(alice_with(json!({"name": "a", "meta": {"a": 1}}))).unwrap();
        assert_eq!(entity.ancestors().map(|a| a.len()), Some(0));
        let entity = read(json!({ "uid": {"type": "U", "id": "alice"} })).unwrap();
        assert!(entity.ancestors().is_none());
    }

    #[test]
    fn malformed_input_is_an_error() {
        let name = json!({"name": "a", "meta": {"a": 1}});
        let with = |key: &str, value: Json| {
            let mut e = alice_with(name.clone());
            e[key] = value;
            e
        };
        for (what, entity) in [
            (
                "a marker of an unknown state",
                alice_with(json!({"name": marker("maybe"), "meta": {"a": 1}})),
            ),
            (
                "tags, which the encoder never writes",
                with("tags", json!({"t": 1})),
            ),
            ("an unknown top-level key", with("other", json!(1))),
            (
                "a marker where the schema declares a field __extn",
                alice_with(json!({"name": "a", "meta": {"a": 1}, "odd": marker("present")})),
            ),
            (
                "an attribute the schema does not declare",
                alice_with(json!({"name": "a", "meta": {"a": 1}, "x": 1})),
            ),
            (
                "an __extn record without an arg, which is no marker and no value",
                alice_with(json!({"name": {"__extn": {"fn": "partial"}}, "meta": {"a": 1}})),
            ),
            (
                "a value of the wrong type",
                alice_with(json!({"name": 1, "meta": {"a": 1}})),
            ),
            (
                "attributes that are not an object",
                with("attrs", json!([])),
            ),
            ("parents that are not a list", with("parents", json!({}))),
            (
                "an entity type the schema does not have",
                json!({"uid": {"type": "V", "id": "v"}}),
            ),
        ] {
            assert!(read(entity).is_err(), "{what}");
        }
    }
}
