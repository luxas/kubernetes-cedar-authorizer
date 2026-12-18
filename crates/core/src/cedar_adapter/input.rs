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

    /// Whether the conditions read an unknown whose path starts with `prefix` (for example `resource.stored`).
    pub fn reads(&self, prefix: &str) -> bool {
        let text = self.policies.to_string();
        self.unknowns
            .iter()
            .any(|(path, uid)| path.starts_with(prefix) && text.contains(&uid.to_string()))
    }

    pub fn into_policies(self) -> PolicySet {
        self.policies
    }

    /// Residual policies with no unknowns, of a `k8s::User` getting a `core::pods`.
    #[cfg(test)]
    pub(crate) fn of_policies(policies: PolicySet) -> Self {
        Self {
            policies,
            unknowns: HashMap::new(),
            principal_type: "k8s::User".parse().unwrap(),
            action: r#"k8s::Action::"get""#.parse().unwrap(),
            resource_type: "core::pods".parse().unwrap(),
        }
    }

    /// The forbid policies among the residual policies.
    pub fn forbids(&self) -> Vec<PolicyId> {
        self.policies
            .as_ref()
            .policies()
            .filter(|p| p.effect() == cedar_policy_core::ast::Effect::Forbid)
            .map(|p| PolicyId::from(AsRef::<str>::as_ref(p.id())))
            .collect()
    }
}

impl Display for Residuals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.policies, f)
    }
}

impl PolicySet {
    /// The request and the entities of what is known of the request, with the encoders of the principal and of the
    /// resource (their unknowns by path).
    fn request_and_entities(
        &self,
        input: &PartialInput,
        kind: RequestKind,
    ) -> Result<BuiltRequest, AuthorizerError> {
        let action_entity_uid: EntityUID = match kind {
            RequestKind::Resource => format!(r#"k8s::Action::"{}""#, input.action).parse()?,
            RequestKind::NonResource => {
                format!(r#"k8s::nonresource::Action::"{}""#, input.action).parse()?
            }
        };
        let schema = self.schema();

        let mut principal = Encoder::new(HashSet::new());
        let principal_entity_uid = principal.entity(&input.principal)?;
        let mut resource = Encoder::new(schema.rewritten_attributes(kind));
        let resource_entity_uid = resource.entity(&input.resource)?;

        // An action the schema does not have is an error of the request.
        let validator_schema: &ValidatorSchema = schema.as_ref().as_ref();
        if validator_schema.get_action_id(&action_entity_uid).is_none() {
            return Err(AuthorizerError::Evaluation(format!(
                "the schema has no action {}",
                input.action
            )));
        }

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
        Ok(BuiltRequest {
            req,
            entities,
            resource: resource.unknowns,
            principal_entity_uid,
            action_entity_uid,
            resource_entity_uid,
        })
    }

    /// Whether a policy that reads resource.request or resource.stored can apply to this request whatever the
    /// object holds: asked when the request cannot have its object built (the connect options of a connect
    /// subresource are records).
    pub fn reads_an_object_not_built(
        &self,
        input: &PartialInput,
        kind: RequestKind,
    ) -> Result<bool, AuthorizerError> {
        let built = self.request_and_entities(input, kind)?;
        Ok(self.reads_an_object_not_built_in(&built.req, &built.entities))
    }

    /// Evaluates the policies on what is known of the request.
    pub fn evaluate(
        &self,
        input: &PartialInput,
        kind: RequestKind,
    ) -> Result<DetailedDecision, AuthorizerError> {
        let BuiltRequest {
            req,
            entities,
            resource,
            principal_entity_uid,
            action_entity_uid,
            resource_entity_uid,
        } = self.request_and_entities(input, kind)?;

        let untyped_resp = self.tpe(&req, &entities)?;

        Ok(match untyped_resp.decision()? {
            super::residual::Decided::Allow(ids) => DetailedDecision::Allow(ids),
            super::residual::Decided::Deny(ids) => DetailedDecision::Deny(ids),
            super::residual::Decided::NoOpinion => DetailedDecision::NoOpinion,
            super::residual::Decided::Conditional(policies) => {
                DetailedDecision::Conditional(Box::new(Residuals {
                    policies,
                    // The principal's attributes are all known, or all unknown without a path (any user).
                    unknowns: prefixed("resource", resource).collect(),
                    principal_type: principal_entity_uid.entity_type().clone(),
                    action: action_entity_uid,
                    resource_type: resource_entity_uid.entity_type().clone(),
                }))
            }
        })
    }
}

/// What is built of a request: the request, the entities, and the unknowns of the resource by path (the principal has
/// none).
struct BuiltRequest {
    req: PartialRequest,
    entities: PartialEntities,
    resource: HashMap<String, EntityUID>,
    principal_entity_uid: EntityUID,
    action_entity_uid: EntityUID,
    resource_entity_uid: EntityUID,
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

    /// The top-level entity of `data`.
    fn entity(&mut self, data: &EntityData) -> Result<EntityUID, AuthorizerError> {
        let attrs = data
            .attrs
            .as_ref()
            .map(|attrs| {
                attrs
                    .iter()
                    .map(|(key, value)| {
                        let rewritten = self.rewritten.contains(key.as_str());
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
    use crate::k8s_authorizer::AuthorizerError;
    use crate::partial_input::{Attr, EntityData, PartialInput};

    fn policies(text: &str) -> PolicySet {
        let schema = Schema::parse(
            include_str!("../../../../demo/e2e.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        PolicySet::from_str(text, Arc::new(schema)).unwrap()
    }

    fn get(principal: EntityData, path: Attr) -> PartialInput {
        PartialInput {
            principal,
            action: "get".to_string(),
            resource: EntityData::new("k8s::nonresource::NonResourceURL", [("path", path)]),
        }
    }

    fn healthz() -> Attr {
        Attr::String("/healthz".to_string())
    }

    fn decide(policy: &str, principal: EntityData) -> DetailedDecision {
        policies(policy)
            .evaluate(&get(principal, healthz()), RequestKind::NonResource)
            .unwrap()
    }

    fn user(uid: Option<&str>) -> EntityData {
        let mut user = user_with_extra(&[]);
        user.set("uid", uid.map(|uid| Attr::String(uid.to_string())));
        user
    }

    fn user_with_extra(extra: &[(&str, &[&str])]) -> EntityData {
        EntityData::new(
            "k8s::User",
            [
                ("username", Attr::String("lucas".to_string())),
                ("groups", Attr::StringSet(Default::default())),
                (
                    "extra",
                    Attr::StringSetMap(
                        extra
                            .iter()
                            .map(|(k, v)| {
                                (k.to_string(), v.iter().map(|s| s.to_string()).collect())
                            })
                            .collect::<BTreeMap<_, _>>(),
                    ),
                ),
            ],
        )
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

    /// A known entity has known ancestors, and the schemas declare none: `principal in` another entity is false.
    /// This is the one answer the move to this Cedar changes on purpose. Before, the ancestors of a known entity
    /// were unknown, and such a policy was a condition on a generated id that the API server cannot resolve.
    #[test]
    fn a_known_user_is_in_no_other_entity() {
        for policy in [
            r#"permit(principal is k8s::User, action, resource) when { principal in k8s::User::"someone-else" };"#,
            r#"permit(principal in k8s::User::"someone-else", action, resource);"#,
        ] {
            assert!(
                matches!(decide(policy, user(None)), DetailedDecision::NoOpinion),
                "{policy}"
            );
        }
        // So a forbid on it does not apply either, and the permit beside it allows.
        let policy = r#"permit(principal, action, resource);
forbid(principal, action, resource) when { principal in k8s::User::"someone-else" };"#;
        assert!(matches!(
            decide(policy, user(None)),
            DetailedDecision::Allow(_)
        ));
    }

    /// Nothing is known of a wholly unknown principal (the anonymous user), not even its ancestors: a forbid on
    /// `principal in` another entity stays a condition, and never lets the permit beside it allow.
    #[test]
    fn a_wholly_unknown_principal_may_be_in_another_entity() {
        let policy = r#"permit(principal, action, resource);
forbid(principal, action, resource) when { principal in k8s::User::"someone-else" };"#;
        assert!(matches!(
            decide(policy, EntityData::unknown_attrs("k8s::User")),
            DetailedDecision::Conditional(_)
        ));
    }

    /// A permit whose evaluation errors (an overflow) is an error of the request: it neither allows nor is dropped.
    #[test]
    fn a_permit_that_errors_is_an_error() {
        let policies = policies(
            "permit(principal is k8s::User, action, resource) when { 9223372036854775807 + 1 > 0 };",
        );
        assert!(policies
            .evaluate(&get(user(None), healthz()), RequestKind::NonResource)
            .is_err());
    }

    /// A residual permit that is false whatever its unknowns are does not allow and is no condition.
    #[test]
    fn a_residual_permit_that_folds_to_false_is_no_opinion() {
        let policies = policies(
            r#"permit(principal, action == k8s::nonresource::Action::"get", resource)
when { if resource.path == "/a" then false else false };"#,
        );
        assert!(matches!(
            policies
                .evaluate(
                    &get(user(None), Attr::UnknownString),
                    RequestKind::NonResource
                )
                .unwrap(),
            DetailedDecision::NoOpinion
        ));
    }

    /// The `extra` of a user is a map entity: `hasTag` and `getTag` read its keys and values.
    #[test]
    fn a_policy_reads_the_extra_of_the_user() {
        let policy = r#"permit(principal is k8s::User, action == k8s::nonresource::Action::"get", resource)
when { principal.extra.hasTag("scopes") && principal.extra.getTag("scopes").contains("a") };"#;
        let answer = |extra: &[(&str, &[&str])]| decide(policy, user_with_extra(extra));
        assert!(matches!(
            answer(&[("scopes", &["b", "a"])]),
            DetailedDecision::Allow(_)
        ));
        assert!(matches!(
            answer(&[("scopes", &["b"])]),
            DetailedDecision::NoOpinion
        ));
        assert!(matches!(
            answer(&[("other", &["a"])]),
            DetailedDecision::NoOpinion
        ));
        assert!(matches!(answer(&[]), DetailedDecision::NoOpinion));
    }

    /// The residuals carry the types of the request, as the symbolic compiler needs them.
    #[test]
    fn the_residuals_carry_the_types_of_the_request() {
        let policies = policies(
            r#"permit(principal, action == k8s::nonresource::Action::"get", resource)
when { resource.path == "/healthz" };"#,
        );
        let DetailedDecision::Conditional(residuals) = policies
            .evaluate(
                &get(user(None), Attr::UnknownString),
                RequestKind::NonResource,
            )
            .unwrap()
        else {
            panic!("a request for any path is conditional on the path");
        };
        let env = residuals.request_env();
        assert_eq!(env.principal().to_string(), "k8s::User");
        assert_eq!(
            env.action().to_string(),
            r#"k8s::nonresource::Action::"get""#
        );
        assert_eq!(
            env.resource().to_string(),
            "k8s::nonresource::NonResourceURL"
        );
        assert_eq!(
            residuals.unknowns().keys().collect::<Vec<_>>(),
            vec!["resource.path"]
        );
    }

    /// An action the schema does not have is an error of the request, not a panic.
    #[test]
    fn an_action_the_schema_does_not_have_is_an_error() {
        let mut input = get(user(None), healthz());
        input.action = "nosuchverb".to_string();
        assert!(matches!(
            policies("").evaluate(&input, RequestKind::NonResource),
            Err(AuthorizerError::Evaluation(m)) if m == "the schema has no action nosuchverb"
        ));
    }
}
