//! Turns the engine's data about a request into what the fork evaluates, and evaluates it: an entity for each
//! known object, a `meta::UnknownString` entity for each string attribute that the schema rewrite turned into an
//! entity, and an entity of a generated id, without data, for each unknown object. The map from the path of each
//! unknown to its id comes with the residual policies.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Display;

use cedar_policy_core::ast::{Eid, EntityType, EntityUID, Literal, Name, Value};
use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
use cedar_policy_core::tpe::request::PartialRequest;
use cedar_policy_core::tpe::value::PartialRecord;
use cedar_policy_core::validator::ValidatorSchema;
use smol_str::{SmolStr, ToSmolStr};
use uuid::Uuid;

use super::{ConditionFormat, PolicySet, RequestKind};
use crate::decision::PolicyId;
use crate::k8s_authorizer::{AuthorizerError, SubjectAccessReviewCondition};
use crate::names::{ENTITY_UNKNOWNSTRING, MAP_STRINGSTRINGSET};
use crate::partial_input::{Attr, EntityData, PartialInput};

/// The answer of the policies to one action.
pub enum DetailedDecision {
    // If the request is denied with this non-empty enum, then at least one deny rule matched
    Deny(Vec<PolicyId>),
    // If we got to conditional, then either we got a conditional deny policy and at least some true or conditional allow policies.
    Conditional(Box<Residuals>),
    // If we are allowed, then we know that there were no deny policies that were either true or residual that did not fold to false,
    // AND we had at least one allow policy that was always true.
    Allow(Vec<PolicyId>),
    // No allow rule matched
    NoOpinion,
}

/// The residual policies of a conditional answer, with what they are about: the path of each unknown and the types
/// of the request.
pub struct Residuals {
    policies: PolicySet,
    unknowns: HashMap<String, EntityUID>,
    principal_type: EntityType,
    action: EntityUID,
    resource_type: EntityType,
}

impl Residuals {
    /// The conditions of a SubjectAccessReview, in the format the engine was built with.
    pub fn conditions(
        &self,
        format: ConditionFormat,
    ) -> Result<Vec<SubjectAccessReviewCondition>, AuthorizerError> {
        format.write(&self.policies, &self.unknowns)
    }

    pub fn policies(&self) -> &PolicySet {
        &self.policies
    }

    /// The id that stands for each unknown, by its path (for example `resource.stored.v1`).
    pub fn unknowns(&self) -> &HashMap<String, EntityUID> {
        &self.unknowns
    }

    /// The types of the request, as the symbolic compiler needs them.
    pub fn request_env(&self) -> cedar_policy::RequestEnv {
        cedar_policy::RequestEnv::new(
            self.principal_type.clone().into(),
            self.action.clone().into(),
            self.resource_type.clone().into(),
        )
    }

    pub fn into_policies(self) -> PolicySet {
        self.policies
    }
}

impl Display for Residuals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.policies, f)
    }
}

impl PolicySet {
    /// Evaluates the policies on what is known of the request.
    pub fn evaluate(
        &self,
        input: &PartialInput,
        kind: RequestKind,
    ) -> Result<DetailedDecision, AuthorizerError> {
        let action_entity_uid: EntityUID = match kind {
            RequestKind::Resource => format!(r#"k8s::Action::"{}""#, input.action).parse()?,
            RequestKind::NonResource => {
                format!(r#"k8s::nonresource::Action::"{}""#, input.action).parse()?
            }
        };
        let schema = self.schema();

        let mut principal = Encoder::new(HashSet::new());
        let principal_entity_uid = principal.entity(&input.principal, true)?;
        let mut resource = Encoder::new(schema.rewritten_attributes(kind));
        let resource_entity_uid = resource.entity(&input.resource, true)?;

        let req = PartialRequest::new_with_concrete_context(
            principal_entity_uid.clone().into(),
            action_entity_uid.clone(),
            resource_entity_uid.clone().into(),
            None, // TODO: Username might be populated here in the future.
            schema.as_ref().as_ref(),
        )?;

        // Note: There must be no duplicate UIDs in the entities, as we do not deduplicate them.
        // As of writing, no such duplicate entities between principal and resource is known.
        // The action entities are the ones of the schema.
        let validator_schema: &ValidatorSchema = schema.as_ref().as_ref();
        let entities = principal
            .entities
            .into_values()
            .chain(resource.entities.into_values())
            .map(|entity| {
                debug_entity(&entity);
                entity.into_partial(validator_schema)
            })
            .collect::<Result<Vec<_>, AuthorizerError>>()?;
        let entities = PartialEntities::from_entities(entities.into_iter(), validator_schema)?;

        let untyped_resp = self.tpe(&req, &entities)?;

        Ok(match untyped_resp.decision()? {
            super::residual::Decided::Allow(ids) => DetailedDecision::Allow(ids),
            super::residual::Decided::Deny(ids) => DetailedDecision::Deny(ids),
            super::residual::Decided::NoOpinion => DetailedDecision::NoOpinion,
            super::residual::Decided::Conditional(policies) => {
                DetailedDecision::Conditional(Box::new(Residuals {
                    policies,
                    unknowns: prefixed("principal", principal.unknowns)
                        .chain(prefixed("resource", resource.unknowns))
                        .collect(),
                    principal_type: principal_entity_uid.entity_type().clone(),
                    action: action_entity_uid,
                    resource_type: resource_entity_uid.entity_type().clone(),
                }))
            }
        })
    }
}

/// The entities of one entity of the request and of what it refers to, and the ids of its unknowns by path.
struct Encoder {
    /// The attributes of the top-level entity whose string values are `meta::UnknownString` entities.
    rewritten: HashSet<&'static str>,
    entities: HashMap<EntityUID, Built>,
    unknowns: HashMap<String, EntityUID>,
}

/// An entity as the encoder builds it: what it knows of its attributes and tags, or none of them.
struct Built {
    uid: EntityUID,
    attrs: Option<BTreeMap<SmolStr, Value>>,
    tags: Option<BTreeMap<SmolStr, Value>>,
}

impl Built {
    /// An entity with neither attributes nor tags is wholly unknown; any other is a concrete entity, made partial
    /// by the pin (its unset optional attributes are absent, its ancestors none).
    fn into_partial(self, schema: &ValidatorSchema) -> Result<PartialEntity, AuthorizerError> {
        match (self.attrs, self.tags) {
            (None, None) => Ok(PartialEntity::new(
                self.uid,
                PartialRecord::unknown(),
                None,
                PartialRecord::unknown(),
                schema,
            )?),
            (attrs, tags) => {
                let entity = cedar_policy_core::ast::Entity::new(
                    self.uid,
                    attrs
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(k, v)| (k, v.into())),
                    HashSet::new(),
                    HashSet::new(),
                    tags.unwrap_or_default()
                        .into_iter()
                        .map(|(k, v)| (k, v.into())),
                    cedar_policy_core::extensions::Extensions::all_available(),
                )?;
                Ok(PartialEntity::from_entity(entity, schema)?)
            }
        }
    }
}

impl Encoder {
    fn new(rewritten: HashSet<&'static str>) -> Self {
        Self {
            rewritten,
            entities: HashMap::new(),
            unknowns: HashMap::new(),
        }
    }

    fn entity(&mut self, data: &EntityData, top_level: bool) -> Result<EntityUID, AuthorizerError> {
        let attrs = data
            .attrs
            .as_ref()
            .map(|attrs| {
                attrs
                    .iter()
                    .map(|(key, value)| {
                        let rewritten = top_level && self.rewritten.contains(key.as_str());
                        Ok((key.to_smolstr(), self.value(key, value, rewritten)?))
                    })
                    .collect::<Result<BTreeMap<_, _>, AuthorizerError>>()
            })
            .transpose()?;
        Ok(self.insert(parse_type(&data.entity_type)?, attrs, None))
    }

    /// `path` is the path of the value below the top-level entity.
    fn value(
        &mut self,
        path: &str,
        value: &Attr,
        rewritten: bool,
    ) -> Result<Value, AuthorizerError> {
        Ok(match value {
            Attr::String(s) if rewritten => {
                let attrs = BTreeMap::from([(SmolStr::new("value"), string(s))]);
                self.insert(parse_type(ENTITY_UNKNOWNSTRING)?, Some(attrs), None)
                    .into()
            }
            Attr::String(s) => string(s),
            Attr::StringSet(set) => {
                Value::set_of_lits(set.iter().map(|s| Literal::String(s.to_smolstr())), None)
            }
            Attr::StringSetMap(map) => {
                let keys =
                    Value::set_of_lits(map.keys().map(|k| Literal::String(k.to_smolstr())), None);
                let tags = map
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.to_smolstr(),
                            Value::set_of_lits(
                                v.iter().map(|s| Literal::String(s.to_smolstr())),
                                None,
                            ),
                        )
                    })
                    .collect();
                self.insert(
                    parse_type(MAP_STRINGSTRINGSET)?,
                    Some(BTreeMap::from([(SmolStr::new("keys"), keys)])),
                    Some(tags),
                )
                .into()
            }
            Attr::Record(fields) => Value::record(
                fields
                    .iter()
                    .map(|(key, value)| {
                        Ok((
                            key.to_smolstr(),
                            self.value(&format!("{path}.{key}"), value, false)?,
                        ))
                    })
                    .collect::<Result<BTreeMap<_, _>, AuthorizerError>>()?,
                None,
            ),
            Attr::UnknownString => self.unknown(path, ENTITY_UNKNOWNSTRING)?.into(),
            Attr::UnknownEntity(entity_type) => self.unknown(path, entity_type)?.into(),
        })
    }

    fn insert(
        &mut self,
        entity_type: Name,
        attrs: Option<BTreeMap<SmolStr, Value>>,
        tags: Option<BTreeMap<SmolStr, Value>>,
    ) -> EntityUID {
        let uid = new_uid(entity_type);
        self.entities.insert(
            uid.clone(),
            Built {
                uid: uid.clone(),
                attrs,
                tags,
            },
        );
        uid
    }

    /// An entity of a generated id that is not in the entities: everything about it is unknown.
    fn unknown(&mut self, path: &str, entity_type: &str) -> Result<EntityUID, AuthorizerError> {
        let uid = new_uid(parse_type(entity_type)?);
        self.unknowns.insert(path.to_string(), uid.clone());
        Ok(uid)
    }
}

fn string(s: &str) -> Value {
    Literal::String(s.to_smolstr()).into()
}

fn parse_type(entity_type: &str) -> Result<Name, AuthorizerError> {
    entity_type.parse().map_err(|_| {
        AuthorizerError::UnexpectedSchemaShape(format!("{entity_type} is not an entity type name"))
    })
}

fn new_uid(entity_type: Name) -> EntityUID {
    EntityUID::from_components(
        EntityType::EntityType(entity_type),
        Eid::new(Uuid::new_v4().to_smolstr()),
        None,
    )
}

fn prefixed(
    top_level: &'static str,
    unknowns: HashMap<String, EntityUID>,
) -> impl Iterator<Item = (String, EntityUID)> {
    unknowns
        .into_iter()
        .map(move |(path, uid)| (format!("{top_level}.{path}"), uid))
}

fn debug_entity(entity: &Built) {
    match cedar_policy_core::ast::Entity::new(
        entity.uid.clone(),
        entity
            .attrs
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, v.into())),
        HashSet::new(),
        HashSet::new(),
        entity
            .tags
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, v.into())),
        cedar_policy_core::extensions::Extensions::all_available(),
    ) {
        Ok(entity) => match entity.to_json_value() {
            Ok(s) => println!("{}", serde_json::to_string_pretty(&s).unwrap()),
            Err(e) => println!("Error: {e:?}"),
        },
        Err(e) => println!("Error: {e:?}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use super::{DetailedDecision, PolicySet, RequestKind};
    use crate::cedar_adapter::{Schema, SchemaFormat};
    use crate::partial_input::{Attr, EntityData, PartialInput};

    fn decide(policy: &str, principal: EntityData) -> DetailedDecision {
        let schema = Schema::parse(
            include_str!("../../../../tests/testfiles/simple.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies = PolicySet::from_str(policy, Arc::new(schema)).unwrap();
        let input = PartialInput {
            principal,
            action: "get".to_string(),
            resource: EntityData::new(
                "k8s::nonresource::NonResourceURL",
                [("path", Attr::String("/healthz".to_string()))],
            ),
        };
        policies.evaluate(&input, RequestKind::NonResource).unwrap()
    }

    fn user(uid: Option<&str>) -> EntityData {
        let mut user = EntityData::new(
            "k8s::User",
            [
                ("username", Attr::String("lucas".to_string())),
                ("groups", Attr::StringSet(Default::default())),
                ("extra", Attr::StringSetMap(BTreeMap::new())),
            ],
        );
        user.set("uid", uid.map(|uid| Attr::String(uid.to_string())));
        user
    }

    /// The attributes of a known entity are all known: an optional attribute it does not have is absent, not
    /// unknown. So a policy about it decides, and does not leave a residual.
    #[test]
    fn a_known_entity_does_not_have_the_attributes_it_does_not_list() {
        let policy =
            "permit(principal is k8s::User, action, resource) when { !(principal has uid) };";
        assert!(matches!(
            decide(policy, user(None)),
            DetailedDecision::Allow(_)
        ));
        assert!(matches!(
            decide(policy, user(Some("u-1"))),
            DetailedDecision::NoOpinion
        ));
        // Nothing is known of the anonymous user: the policy is residual.
        assert!(matches!(
            decide(policy, EntityData::unknown_attrs("k8s::User")),
            DetailedDecision::Conditional(_)
        ));
    }
}
