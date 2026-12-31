//! Turns the engine's data about a request into the partial entities of the pin, and evaluates the policies on
//! them. An attribute that is not known is the pin's marker `present` (it exists, its value is unknown); an
//! attribute that the data does not list is the marker `absent`, so a known entity has exactly the attributes it
//! lists. The residual policies read what is unknown through the request's paths (`resource.request.v1`, ...).

use std::collections::{BTreeMap, HashSet};
use std::fmt::Display;

use cedar_policy_core::ast::{
    BinaryOp, Eid, EntityType, EntityUID, Expr, ExprKind, Literal, Name, Value, Var,
};
use cedar_policy_core::entities::TCComputation;
use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
use cedar_policy_core::tpe::request::PartialRequest;
use cedar_policy_core::validator::types::{Attributes, EntityKind, Type};
use cedar_policy_core::validator::ValidatorSchema;
use serde_json::{json, Map, Value as Json};
use smol_str::ToSmolStr;
use uuid::Uuid;

use super::object::Converter;
use super::partial_json::marker;
use super::{ConditionFormat, PolicySet, RequestKind};
use crate::decision::PolicyId;
use crate::k8s_authorizer::{AuthorizerError, SubjectAccessReviewCondition};
use crate::names::MAP_STRINGSTRINGSET;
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

/// The residual policies of a conditional answer, with the types of the request. The residuals read what is
/// unknown through the paths of the request (`resource.stored.v1`).
pub struct Residuals {
    policies: PolicySet,
    present: Vec<Vec<String>>,
    principal_type: EntityType,
    action: EntityUID,
    resource_type: EntityType,
    /// The namespace entity of the request when its id is known (`k8s::Namespace::"ns"` on the generated schema).
    namespace: Option<EntityUID>,
}

impl Residuals {
    /// The conditions of a SubjectAccessReview, in the format the engine was built with.
    pub fn conditions(
        &self,
        format: ConditionFormat,
    ) -> Result<Vec<SubjectAccessReviewCondition>, AuthorizerError> {
        format.write(&self.policies)
    }

    /// The types of the request, as the symbolic compiler needs them.
    pub fn request_env(&self) -> cedar_policy::RequestEnv {
        cedar_policy::RequestEnv::new(
            self.principal_type.clone().into(),
            self.action.clone().into(),
            self.resource_type.clone().into(),
        )
    }

    /// The paths below `resource` (without it) of the objects that exist and are not known, such as
    /// `["stored", "v1"]`: the residuals read them, and a partial evaluation knew that they exist.
    pub fn present_paths(&self) -> &[Vec<String>] {
        &self.present
    }

    /// The residuals with the namespace entity of the request named by its path, `resource.namespace`, where partial
    /// evaluation left its id (`k8s::Namespace::"ns".name` is `resource.namespace.name`). Both are the same entity in
    /// this request, and a conditions review fills its attributes from the looked-up Namespace.
    pub fn with_the_namespace_by_its_path(self) -> Result<Self, AuthorizerError> {
        let Some(namespace) = &self.namespace else {
            return Ok(self);
        };
        let policies = self.policies.map_conditions(|e| {
            with_literals(e, &|uid| {
                (uid == namespace)
                    .then(|| Expr::get_attr(Expr::var(Var::Resource), "namespace".into()))
            })
        })?;
        Ok(Self { policies, ..self })
    }

    /// Whether a residual reads an attribute or a tag of an entity literal (`k8s::Namespace::"other".name`,
    /// `k8s::User::"alice".username`), also as a branch of an `if`: an entity of which the request knows only the id,
    /// and which is not its namespace, which
    /// [`Self::with_the_namespace_by_its_path`] names by its path. No condition can evaluate it: a conditions review
    /// looks up the namespace of the request only, and the CEL of a literal names no variable of a
    /// ValidatingAdmissionPolicy.
    /// shortcut: such a write is answered NoOpinion; upgrade when a policy needs another namespace than the request's.
    pub fn read_an_unknown_entity(&self) -> bool {
        self.policies.as_ref().policies().any(|policy| {
            policy
                .non_scope_constraints()
                .is_some_and(|expr| reads_an_attribute_of(expr, may_be_a_literal))
        })
    }

    /// The entity type of the resource of the request.
    pub fn resource_type(&self) -> String {
        self.resource_type.to_string()
    }

    /// Whether the conditions read below `path` (for example `resource.stored`), which is then not known.
    pub fn reads(&self, path: &str) -> bool {
        path.strip_prefix("resource.")
            .is_some_and(|attr| self.policies.reads_resource_attr(attr))
    }

    pub fn into_policies(self) -> PolicySet {
        self.policies
    }

    /// Residual policies of a `k8s::User` getting a `core::pods`, with no object known to exist.
    #[cfg(test)]
    pub(crate) fn of_policies(policies: PolicySet) -> Self {
        Self {
            policies,
            present: Vec::new(),
            principal_type: "k8s::User".parse().unwrap(),
            action: r#"k8s::Action::"get""#.parse().unwrap(),
            resource_type: "core::pods".parse().unwrap(),
            namespace: None,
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
    /// The request and the entities of what is known of the request, and the paths of the unknowns of the resource.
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
        let validator_schema: &ValidatorSchema = schema.as_ref().as_ref();

        // An action the schema does not have is an error of the request.
        if validator_schema.get_action_id(&action_entity_uid).is_none() {
            return Err(AuthorizerError::Evaluation(format!(
                "the schema has no action {}",
                input.action
            )));
        }

        let mut encoder = Encoder::new(validator_schema);
        let (principal_entity_uid, _) = encoder.entity(&input.principal)?;
        let (resource_entity_uid, present) = encoder.entity(&input.resource)?;
        let namespace = namespace_entity(validator_schema, &input.resource);

        let req = PartialRequest::new_with_concrete_context(
            principal_entity_uid.clone().into(),
            action_entity_uid.clone(),
            resource_entity_uid.clone().into(),
            None, // TODO: Username might be populated here in the future.
            validator_schema,
        )?;

        // The action entities are the ones of the schema.
        let entities = encoder.into_entities()?;
        Ok(BuiltRequest {
            req,
            entities,
            present,
            namespace,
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
            present,
            namespace,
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
                // Partial evaluation names the request's principal and resource by their uids; the residuals read
                // them as the variables, so that a condition is about the request's paths.
                let policies = policies.map_conditions(|e| {
                    with_variables(e, &principal_entity_uid, &resource_entity_uid)
                })?;
                DetailedDecision::Conditional(Box::new(Residuals {
                    policies,
                    present,
                    principal_type: principal_entity_uid.entity_type().clone(),
                    action: action_entity_uid,
                    resource_type: resource_entity_uid.entity_type().clone(),
                    namespace,
                }))
            }
        })
    }
}

/// A request of which everything is known, as a conditions review has it: the principal, the action, and the
/// resource with the objects of the write.
pub struct ConcreteInput {
    request: cedar_policy::Request,
    entities: cedar_policy::Entities,
}

impl ConcreteInput {
    /// Evaluates a condition: a residual policy in Cedar's JSON policy format, as the conditions of a conditional
    /// answer have it. True if the policy is satisfied; an error if its text is not a policy or evaluating it fails.
    /// The policy is alone in its set, so that its own error is seen.
    pub fn evaluate(&self, condition: &str) -> Result<bool, String> {
        let json: Json = serde_json::from_str(condition).map_err(|e| e.to_string())?;
        let policy =
            cedar_policy::Policy::from_json(Some(cedar_policy::PolicyId::new("condition")), json)
                .map_err(|e| e.to_string())?;
        let policies =
            cedar_policy::PolicySet::from_policies([policy]).map_err(|e| e.to_string())?;
        let response =
            cedar_policy::Authorizer::new().is_authorized(&self.request, &policies, &self.entities);
        if let Some(error) = response.diagnostics().errors().next() {
            return Err(error.to_string());
        }
        let satisfied = response.diagnostics().reason().next().is_some();
        Ok(satisfied)
    }
}

impl PolicySet {
    /// The request of a conditions review. Its data must be known: an unknown value is an error. `namespace` is the
    /// `metadata` of the looked-up Namespace of the request: the namespace entity of the generated schema has it and
    /// its name as attributes; without it, the entity has none, and reading one is an error.
    pub fn concrete_input(
        &self,
        input: &PartialInput,
        namespace: Option<&Json>,
    ) -> Result<ConcreteInput, AuthorizerError> {
        let action: EntityUID = format!(r#"k8s::Action::"{}""#, input.action).parse()?;
        let schema = self.schema();
        let validator_schema: &ValidatorSchema = schema.as_ref().as_ref();
        if validator_schema.get_action_id(&action).is_none() {
            return Err(AuthorizerError::Evaluation(format!(
                "the schema has no action {}",
                input.action
            )));
        }
        let mut encoder = Encoder::new(validator_schema);
        encoder.concrete = Some(Converter::new(validator_schema, schema.numeric_strings()));
        encoder.namespace =
            namespace_entity(validator_schema, &input.resource).zip(namespace.cloned());
        let (principal, _) = encoder.entity(&input.principal)?;
        let (resource, _) = encoder.entity(&input.resource)?;
        let mut entities = encoder.entities;
        entities.extend(encoder.concrete.map(|c| c.children).unwrap_or_default());
        // Without the schema: the converter typed the objects by it, and an attribute a policy reads that the data
        // lacks is an error of that policy, not of the whole review. A record with the single key `__entity` or
        // `__extn` would be read as an escape; the converter copies declared attributes only, so only a schema that
        // declares an attribute of that name can make one, and reading it is then an error (closed).
        let entities = cedar_policy::Entities::from_json_value(Json::Array(entities), None)
            .map_err(|e| AuthorizerError::Evaluation(e.to_string()))?;
        let request = cedar_policy::Request::new(
            principal.into(),
            action.into(),
            resource.into(),
            cedar_policy::Context::empty(),
            None,
        )
        .map_err(|e| AuthorizerError::Evaluation(e.to_string()))?;
        Ok(ConcreteInput { request, entities })
    }
}

/// The entities of the request, as the pin's partial entity JSON, and the maps of string sets (the `extra` of a
/// user), which are concrete entities: their tags are all known. Or, for a conditions review, as Cedar's entity JSON
/// of a request of which everything is known (`concrete`): no markers, and the objects converted by the schema.
struct Encoder<'s> {
    schema: &'s ValidatorSchema,
    concrete: Option<Converter<'s>>,
    entities: Vec<Json>,
    maps: Vec<cedar_policy_core::ast::Entity>,
    /// The entities of which only the uid is known (the namespace of the generated schema), each listed once.
    stubs: HashSet<EntityUID>,
    /// For a conditions review, the namespace entity of the request and the `metadata` of its Namespace.
    namespace: Option<(EntityUID, Json)>,
    /// The paths of the `present` markers of the top-level entity being encoded.
    present: Vec<Vec<String>>,
    path: Vec<String>,
}

/// What is built of a request: the request, the entities, and the paths of the `present` markers of the resource.
struct BuiltRequest {
    req: PartialRequest,
    entities: PartialEntities,
    present: Vec<Vec<String>>,
    /// The namespace entity of the request when its id is known.
    namespace: Option<EntityUID>,
    principal_entity_uid: EntityUID,
    action_entity_uid: EntityUID,
    resource_entity_uid: EntityUID,
}

impl<'s> Encoder<'s> {
    fn new(schema: &'s ValidatorSchema) -> Self {
        Self {
            schema,
            concrete: None,
            entities: Vec::new(),
            maps: Vec::new(),
            stubs: HashSet::new(),
            namespace: None,
            present: Vec::new(),
            path: Vec::new(),
        }
    }

    /// The top-level entity of `data`, and the paths of its `present` markers. With attributes, it is known: it has
    /// the attributes it lists and no ancestors. Without, nothing is known of it.
    fn entity(
        &mut self,
        data: &EntityData,
    ) -> Result<(EntityUID, Vec<Vec<String>>), AuthorizerError> {
        let entity_type = parse_type(&data.entity_type)?;
        let uid = new_uid(entity_type);
        let mut entity = Map::new();
        entity.insert("uid".to_string(), uid_json(&uid));
        if let Some(attrs) = &data.attrs {
            let declared = self
                .schema
                .get_entity_type(uid.entity_type())
                .map(|t| t.attributes().clone())
                .unwrap_or_default();
            entity.insert("attrs".to_string(), self.record(attrs, &declared)?);
            entity.insert("parents".to_string(), json!([]));
        } else if self.concrete.is_some() {
            return Err(AuthorizerError::Evaluation(format!(
                "nothing is known of the {}",
                data.entity_type
            )));
        }
        self.entities.push(Json::Object(entity));
        Ok((uid, std::mem::take(&mut self.present)))
    }

    /// A record of known fields: every field the type declares and the data does not list is absent.
    fn record(
        &mut self,
        fields: &BTreeMap<String, Attr>,
        declared: &Attributes,
    ) -> Result<Json, AuthorizerError> {
        let mut record = Map::new();
        if self.concrete.is_none() {
            for key in declared.keys() {
                if !fields.contains_key(key.as_str()) {
                    record.insert(key.to_string(), marker("absent"));
                }
            }
        }
        for (key, value) in fields {
            let ty = declared.get_attr(key).map(|at| at.attr_type.as_ref());
            self.path.push(key.clone());
            let value = self.value(value, ty);
            self.path.pop();
            if let Some(value) = value? {
                record.insert(key.clone(), value);
            }
        }
        Ok(Json::Object(record))
    }

    /// The value of an attribute; `None` leaves it out (an object that is `null`).
    fn value(&mut self, value: &Attr, ty: Option<&Type>) -> Result<Option<Json>, AuthorizerError> {
        Ok(Some(match value {
            Attr::String(s) => match ty.and_then(single_entity_type) {
                // A string where the schema declares an entity (the namespace of the generated schema): the
                // entity of that type with the string as its id, of which nothing else is known. A type that the
                // schema gives no parent types (a Kubernetes namespace is in nothing) has known, empty ancestors,
                // so that `in` folds; else its ancestors are unknown.
                Some(entity_type) => {
                    let uid =
                        EntityUID::from_components(entity_type.clone(), Eid::new(s.as_str()), None);
                    if self.stubs.insert(uid.clone()) {
                        let no_parents = self
                            .schema
                            .ancestors(entity_type)
                            .is_some_and(|mut parents| parents.next().is_none());
                        let entity = match (&self.concrete, no_parents) {
                            // Its attributes are not known: reading one is an error.
                            (Some(_), _) => json!({
                                "uid": uid_json(&uid),
                                "attrs": self.looked_up(&uid)?,
                                "parents": [],
                            }),
                            (None, true) => json!({ "uid": uid_json(&uid), "parents": [] }),
                            (None, false) => json!({ "uid": uid_json(&uid) }),
                        };
                        self.entities.push(entity);
                    }
                    json!({ "__entity": uid_json(&uid) })
                }
                None => Json::String(s.clone()),
            },
            Attr::StringSet(set) => Json::Array(set.iter().cloned().map(Json::String).collect()),
            Attr::StringSetMap(map) if self.concrete.is_some() => {
                let uid = new_uid(parse_type(MAP_STRINGSTRINGSET)?);
                self.entities.push(json!({
                    "uid": uid_json(&uid),
                    "attrs": { "keys": map.keys().collect::<Vec<_>>() },
                    "parents": [],
                    "tags": map,
                }));
                json!({ "__entity": uid_json(&uid) })
            }
            Attr::StringSetMap(map) => {
                let uid = new_uid(parse_type(MAP_STRINGSTRINGSET)?);
                let keys =
                    Value::set_of_lits(map.keys().map(|k| Literal::String(k.to_smolstr())), None);
                let tags = map.iter().map(|(k, v)| {
                    (
                        k.to_smolstr(),
                        Value::set_of_lits(v.iter().map(|s| Literal::String(s.to_smolstr())), None)
                            .into(),
                    )
                });
                self.maps.push(cedar_policy_core::ast::Entity::new(
                    uid.clone(),
                    [("keys".into(), keys.into())],
                    Default::default(),
                    Default::default(),
                    tags,
                    cedar_policy_core::extensions::Extensions::all_available(),
                )?);
                json!({ "__entity": uid_json(&uid) })
            }
            Attr::Record(fields) => match ty {
                Some(Type::Record { attrs, .. }) => {
                    let attrs = attrs.clone();
                    self.record(fields, &attrs)?
                }
                _ => {
                    let empty = Attributes::default();
                    self.record(fields, &empty)?
                }
            },
            Attr::UnknownString | Attr::UnknownEntity(_) | Attr::MaybeUnknownEntity(_)
                if self.concrete.is_some() =>
            {
                return Err(AuthorizerError::Evaluation(format!(
                    "{} is not known",
                    self.path.join(".")
                )))
            }
            Attr::UnknownString | Attr::UnknownEntity(_) => {
                self.present.push(self.path.clone());
                marker("present")
            }
            // Whether it exists is not known either: a residual keeps its `has`, and it is no present path.
            Attr::MaybeUnknownEntity(_) => marker("unknown"),
            Attr::Object(object) => {
                let path = self.path.join(".");
                let (Some(converter), Some(ty)) = (self.concrete.as_mut(), ty) else {
                    return Err(AuthorizerError::Evaluation(format!(
                        "resource.{path}: an object where no object is converted"
                    )));
                };
                return converter
                    .value(object, ty, &format!("resource.{path}"))
                    .map_err(AuthorizerError::Evaluation);
            }
        }))
    }

    /// The attributes of the namespace entity `uid` of a conditions review: its `name` and `metadata`, as its type
    /// declares them, from the looked-up Namespace. None for another entity, or without a lookup.
    fn looked_up(&mut self, uid: &EntityUID) -> Result<Json, AuthorizerError> {
        let mut attrs = Map::new();
        let (Some((namespace, metadata)), Some(converter)) = (&self.namespace, &mut self.concrete)
        else {
            return Ok(Json::Object(attrs));
        };
        if namespace != uid {
            return Ok(Json::Object(attrs));
        }
        let declared = self
            .schema
            .get_entity_type(uid.entity_type())
            .map(|t| t.attributes().clone())
            .unwrap_or_default();
        let name = Json::String(AsRef::<str>::as_ref(uid.eid()).to_string());
        for (key, value) in [("name", &name), ("metadata", metadata)] {
            let Some(ty) = declared.get_attr(key) else {
                continue;
            };
            let path = format!("resource.namespace.{key}");
            if let Some(value) = converter
                .value(value, &ty.attr_type, &path)
                .map_err(AuthorizerError::Evaluation)?
            {
                attrs.insert(key.to_string(), value);
            }
        }
        Ok(Json::Object(attrs))
    }

    fn into_entities(self) -> Result<PartialEntities, AuthorizerError> {
        let mut entities = super::partial_json::partial_entities(self.entities, self.schema)?;
        let maps = self
            .maps
            .into_iter()
            .map(|e| Ok((e.uid().clone(), PartialEntity::from_entity(e, self.schema)?)))
            .collect::<Result<Vec<_>, AuthorizerError>>()?;
        entities.add_entities(maps.into_iter(), self.schema, TCComputation::ComputeNow)?;
        Ok(entities)
    }
}

/// `expr` with the uid of the principal and of the resource replaced by the variables.
fn with_variables(expr: &Expr, principal: &EntityUID, resource: &EntityUID) -> Expr {
    with_literals(expr, &|uid| {
        if uid == resource {
            Some(Expr::var(Var::Resource))
        } else if uid == principal {
            Some(Expr::var(Var::Principal))
        } else {
            None
        }
    })
}

/// `expr` with each entity literal for which `to` gives an expression replaced by it.
fn with_literals(expr: &Expr, to: &impl Fn(&EntityUID) -> Option<Expr>) -> Expr {
    let map = |e: &Expr| with_literals(e, to);
    match expr.expr_kind() {
        ExprKind::Lit(lit) => match lit {
            Literal::EntityUID(uid) => to(uid),
            _ => None,
        }
        .unwrap_or_else(|| Expr::val(lit.clone())),
        ExprKind::And { left, right } => Expr::and(map(left), map(right)),
        ExprKind::Or { left, right } => Expr::or(map(left), map(right)),
        ExprKind::BinaryApp { op, arg1, arg2 } => Expr::binary_app(*op, map(arg1), map(arg2)),
        ExprKind::ExtensionFunctionApp { fn_name, args } => {
            Expr::call_extension_fn(fn_name.clone(), args.iter().map(map).collect())
        }
        ExprKind::GetAttr { expr, attr } => Expr::get_attr(map(expr), attr.clone()),
        ExprKind::HasAttr { expr, attr } => Expr::has_attr(map(expr), attr.clone()),
        ExprKind::ExtHasAttr { expr, attrs } => Expr::extended_has_attr(map(expr), attrs.clone()),
        ExprKind::If {
            test_expr,
            then_expr,
            else_expr,
        } => Expr::ite(map(test_expr), map(then_expr), map(else_expr)),
        ExprKind::Is { expr, entity_type } => Expr::is_entity_type(map(expr), entity_type.clone()),
        ExprKind::Like { expr, pattern } => Expr::like(map(expr), pattern.clone()),
        ExprKind::Record(attrs) => Expr::record(attrs.iter().map(|(k, v)| (k.clone(), map(v))))
            .expect("the keys of a record are unique"),
        ExprKind::Set(items) => Expr::set(items.iter().map(map)),
        ExprKind::UnaryApp { op, arg } => Expr::unary_app(*op, map(arg)),
        ExprKind::Var(var) => Expr::var(*var),
        ExprKind::Slot(slot) => Expr::slot(*slot),
        ExprKind::Unknown(unknown) => Expr::unknown(unknown.clone()),
    }
    .with_maybe_source_loc(expr.source_loc().cloned())
}

/// Whether `expr` reads an attribute or a tag of an expression for which `of` holds.
fn reads_an_attribute_of(expr: &Expr, of: impl Fn(&Expr) -> bool) -> bool {
    expr.subexpressions().any(|e| match e.expr_kind() {
        // (`has a.b`, `ExtHasAttr`, is desugared when the policies are loaded, so a residual has none)
        ExprKind::GetAttr { expr, .. } | ExprKind::HasAttr { expr, .. } => of(expr),
        ExprKind::BinaryApp {
            op: BinaryOp::GetTag | BinaryOp::HasTag,
            arg1,
            ..
        } => of(arg1),
        _ => false,
    })
}

/// An expression whose value may be an entity literal: one, or an `if` with one in a branch.
fn may_be_a_literal(expr: &Expr) -> bool {
    match expr.expr_kind() {
        ExprKind::Lit(Literal::EntityUID(_)) => true,
        ExprKind::If {
            then_expr,
            else_expr,
            ..
        } => may_be_a_literal(then_expr) || may_be_a_literal(else_expr),
        _ => false,
    }
}

/// `resource.namespace`.
fn is_the_namespace(expr: &Expr) -> bool {
    match expr.expr_kind() {
        ExprKind::GetAttr { expr, attr } => {
            attr == "namespace" && matches!(expr.expr_kind(), ExprKind::Var(Var::Resource))
        }
        _ => false,
    }
}

/// Whether `resource.namespace` occurs anywhere in a `cedar` condition: on the generated schema, the namespace entity,
/// which a conditions review fills from the looked-up Namespace. Anywhere, not only as the direct operand of an
/// attribute read: `(if c then resource.namespace else ...) has metadata` reads it too, and leaving the entity without
/// attributes there would make a forbid guarded by `has` not apply. False for a text that is no policy.
pub fn reads_the_namespace(condition: &str) -> bool {
    let Ok(policy) = serde_json::from_str::<cedar_policy_core::est::Policy>(condition) else {
        return false;
    };
    policy
        .try_into_ast_policy(None)
        .is_ok_and(|policy| policy.condition().subexpressions().any(is_the_namespace))
}

/// `resource.namespaceMetadata`, read or tested with `has`.
fn is_namespace_metadata(expr: &Expr) -> bool {
    match expr.expr_kind() {
        ExprKind::GetAttr { expr, attr } | ExprKind::HasAttr { expr, attr } => {
            attr == "namespaceMetadata" && matches!(expr.expr_kind(), ExprKind::Var(Var::Resource))
        }
        _ => false,
    }
}

/// Whether a `cedar` condition reads or tests `resource.namespaceMetadata`, which a conditions review fills from the
/// looked-up Namespace. A text that is no policy counts as reading it, so that the review looks the Namespace up
/// rather than leave it out.
pub fn reads_the_namespace_metadata(condition: &str) -> bool {
    let Ok(policy) = serde_json::from_str::<cedar_policy_core::est::Policy>(condition) else {
        return true;
    };
    policy.try_into_ast_policy(None).map_or(true, |policy| {
        policy
            .condition()
            .subexpressions()
            .any(is_namespace_metadata)
    })
}

/// The namespace entity of `resource`, when its `namespace` is a known string and its type declares an entity there
/// (`k8s::Namespace::"ns"` on the generated schema).
fn namespace_entity(schema: &ValidatorSchema, resource: &EntityData) -> Option<EntityUID> {
    let Some(Attr::String(namespace)) = resource.attrs.as_ref()?.get("namespace") else {
        return None;
    };
    let entity_type = parse_type(&resource.entity_type).ok()?;
    let declared = schema.get_entity_type(&EntityType::EntityType(entity_type))?;
    let ty = &declared.attributes().get_attr("namespace")?.attr_type;
    let namespace_type = single_entity_type(ty)?;
    Some(EntityUID::from_components(
        namespace_type.clone(),
        Eid::new(namespace.as_str()),
        None,
    ))
}

fn single_entity_type(ty: &Type) -> Option<&EntityType> {
    match ty {
        Type::Entity(EntityKind::Entity(lub)) => lub.get_single_entity(),
        _ => None,
    }
}

fn uid_json(uid: &EntityUID) -> Json {
    json!({ "type": uid.entity_type().to_string(), "id": uid.eid().escaped().to_string() })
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use super::{DetailedDecision, PolicySet, RequestKind};
    use crate::cedar_adapter::{Schema, SchemaFormat};
    use crate::k8s_authorizer::AuthorizerError;
    use crate::partial_input::{Attr, EntityData, PartialInput};
    use serde_json::json;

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

    /// A namespace the principal and the resource share is one entity, listed once: the entity data would refuse two
    /// entries with one uid.
    #[test]
    fn a_namespace_the_principal_and_the_resource_share_is_one_entity() {
        let schema = Schema::parse(
            r#"namespace k8s {
  entity Namespace;
  entity User = { "username": String, "namespace": Namespace };
  entity Resource = { "namespace": Namespace };
  action "get" appliesTo { principal: [User], resource: [Resource], context: {} };
}"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies = PolicySet::from_str(
            "permit(principal, action, resource) when { principal.namespace == resource.namespace };",
            Arc::new(schema),
        )
        .unwrap();
        let input = |namespace: &str| PartialInput {
            principal: EntityData::new(
                "k8s::User",
                [
                    ("username", Attr::String("sa".to_string())),
                    ("namespace", Attr::String("ns".to_string())),
                ],
            ),
            action: "get".to_string(),
            resource: EntityData::new(
                "k8s::Resource",
                [("namespace", Attr::String(namespace.to_string()))],
            ),
        };
        assert!(matches!(
            policies.evaluate(&input("ns"), RequestKind::Resource),
            Ok(DetailedDecision::Allow(_))
        ));
        assert!(matches!(
            policies.evaluate(&input("other"), RequestKind::Resource),
            Ok(DetailedDecision::NoOpinion)
        ));
    }

    /// At a conditions review only the namespace entity of the request gets the looked-up Namespace: another namespace
    /// entity of the request (here the principal's) keeps no attributes.
    #[test]
    fn only_the_namespace_of_the_request_gets_the_looked_up_namespace() {
        let schema = Schema::parse(
            r#"namespace k8s {
  entity Namespace = { "name": String };
  entity User = { "username": String, "namespace": Namespace };
  entity Resource = { "namespace": Namespace };
  action "get" appliesTo { principal: [User], resource: [Resource], context: {} };
}"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies =
            PolicySet::from_str("permit(principal, action, resource);", Arc::new(schema)).unwrap();
        let namespaced = |name: &str| [("namespace", Attr::String(name.to_string()))];
        let mut principal = EntityData::new("k8s::User", namespaced("other"));
        principal.set("username", Attr::String("sa".to_string()));
        let input = PartialInput {
            principal,
            action: "get".to_string(),
            resource: EntityData::new("k8s::Resource", namespaced("ns")),
        };
        let concrete = policies
            .concrete_input(&input, Some(&json!({"name": "ns"})))
            .unwrap();
        let holds = |text: &str| {
            let policy: cedar_policy::Policy = text.parse().unwrap();
            concrete
                .evaluate(&policy.to_json().unwrap().to_string())
                .unwrap()
        };
        assert!(holds(
            r#"permit(principal, action, resource) when { resource.namespace has name };"#
        ));
        assert!(!holds(
            r#"permit(principal, action, resource) when { principal.namespace has name };"#
        ));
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
        assert_eq!(residuals.present_paths(), [vec!["path".to_string()]]);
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

    /// A residual that reads a tag of an entity literal reads an entity of which only the id is known, as one that
    /// reads an attribute of it does.
    #[test]
    fn a_residual_that_reads_a_tag_of_an_entity_literal_reads_an_unknown_entity() {
        let reads = |condition: &str| {
            let DetailedDecision::Conditional(residuals) = policies(&format!(
                r#"permit(principal, action == k8s::nonresource::Action::"get", resource)
when {{ resource.path == "/a" && {condition} }};"#
            ))
            .evaluate(
                &get(user(None), Attr::UnknownString),
                RequestKind::NonResource,
            )
            .unwrap() else {
                panic!("{condition}: a request for any path is conditional on the path");
            };
            residuals.read_an_unknown_entity()
        };
        assert!(reads(r#"meta::StringToStringMap::"x".hasTag("a")"#));
        assert!(!reads(r#"resource.path != "/b""#));
    }
}
