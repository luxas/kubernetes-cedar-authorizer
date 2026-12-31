//! Turns the engine's data about a request into what the fork evaluates, and evaluates it: an entity for each
//! known object, a `meta::UnknownString` entity for each string attribute that the schema rewrite turned into an
//! entity, and an entity of a generated id, without data, for each unknown object. The map from the path of each
//! unknown to its id comes with the residual policies.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Display;

use cedar_policy_core::ast::{Eid, EntityType, EntityUID, Literal, Name, Value};
use cedar_policy_core::entities::Schema as _;
use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
use cedar_policy_core::tpe::request::PartialRequest;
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
    ) -> Result<Built, AuthorizerError> {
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

        let code_schema = cedar_policy_core::validator::CoreSchema::new(schema.as_ref().as_ref());
        let action_entity = PartialEntity {
            uid: action_entity_uid.clone(),
            attrs: None,
            ancestors: Some(
                code_schema
                    .action(&action_entity_uid)
                    .ok_or_else(|| {
                        AuthorizerError::Evaluation(format!(
                            "the schema has no action {}",
                            input.action
                        ))
                    })?
                    .ancestors()
                    .cloned()
                    .collect(),
            ),
            tags: None,
        };

        let req = PartialRequest::new(
            principal_entity_uid.clone().into(),
            action_entity_uid.clone(),
            resource_entity_uid.clone().into(),
            None, // TODO: Username might be populated here in the future.
            schema.as_ref().as_ref(),
        )?;

        // Note: There must be no duplicate UIDs in the entities, as we do not deduplicate them.
        // As of writing, no such duplicate entities between principal and resource is known.
        let entities = PartialEntities::from_entities(
            principal
                .entities
                .into_iter()
                .chain(resource.entities)
                .chain(std::iter::once((action_entity_uid.clone(), action_entity)))
                .map(|(uid, entity)| {
                    debug_entity(&entity);
                    (uid, entity)
                }),
            schema.as_ref().as_ref(),
        )?;
        Ok(Built {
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
        let Built {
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
struct Built {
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
    entities: HashMap<EntityUID, PartialEntity>,
    unknowns: HashMap<String, EntityUID>,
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
            PartialEntity {
                uid: uid.clone(),
                attrs,
                ancestors: None,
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

fn debug_entity(entity: &PartialEntity) {
    match cedar_policy_core::ast::Entity::new(
        entity.uid.clone(),
        entity
            .attrs
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, v.into())),
        HashSet::new(),
        entity
            .ancestors
            .clone()
            .unwrap_or_default()
            .into_iter()
            .collect(),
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

    use super::DetailedDecision;
    use crate::cedar_adapter::{PolicySet, RequestKind, Schema, SchemaFormat};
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

    fn user(extra: &[(&str, &[&str])]) -> EntityData {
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

    /// The `extra` of a user is a map entity: `hasTag` and `getTag` read its keys and values.
    #[test]
    fn a_policy_reads_the_extra_of_the_user() {
        let policies = policies(
            r#"permit(principal is k8s::User, action == k8s::nonresource::Action::"get", resource)
when { principal.extra.hasTag("scopes") && principal.extra.getTag("scopes").contains("a") };"#,
        );
        let decide = |extra: &[(&str, &[&str])]| {
            policies
                .evaluate(&get(user(extra), healthz()), RequestKind::NonResource)
                .unwrap()
        };
        assert!(matches!(
            decide(&[("scopes", &["b", "a"])]),
            DetailedDecision::Allow(_)
        ));
        assert!(matches!(
            decide(&[("scopes", &["b"])]),
            DetailedDecision::NoOpinion
        ));
        assert!(matches!(
            decide(&[("other", &["a"])]),
            DetailedDecision::NoOpinion
        ));
        assert!(matches!(decide(&[]), DetailedDecision::NoOpinion));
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
                &get(user(&[]), Attr::UnknownString),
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
        let mut input = get(user(&[]), healthz());
        input.action = "nosuchverb".to_string();
        assert!(matches!(
            policies("").evaluate(&input, RequestKind::NonResource),
            Err(AuthorizerError::Evaluation(m)) if m == "the schema has no action nosuchverb"
        ));
    }
}
