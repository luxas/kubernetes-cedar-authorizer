//! The ONLY module in `kca-core` that names `cedar_policy` items.
//!
//! The policy codec is Cedar's JSON policy format: a residual policy is encoded as the text of a condition
//! and decoded from it.
//!
//! Everything the other modules need of Cedar is a function or an opaque type of this file. Inputs
//! are built from neutral data (`Uid`, `serde_json::Value`), so that an entity builder names no Cedar
//! type.

use crate::decision::{BooleanOrError, ConditionEvaluationResult};
use cedar_policy::{
    Authorizer, Context, Entities, EntityId, EntityTypeName, EntityUid, PartialContext,
    PartialEntities, PartialEntityUid, PartialRequest, Policy, PolicyId, PolicySet, Request,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::str::FromStr;

/// A failure of Cedar, or of turning data into Cedar's types. The text is for logs only: no
/// decision depends on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterError(pub String);

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn adapter_error(error: impl std::fmt::Display) -> AdapterError {
    AdapterError(error.to_string())
}

/// The greatest length of the text of one condition, in bytes (Kubernetes limit of a condition).
pub const MAXIMUM_CONDITION_BYTES: usize = 10240;

/// The action of the request conditions are evaluated with: the data does not say the verb
/// (it is a placeholder). It is no action of any schema.
const PLACEHOLDER_ACTION_TYPE: &str = "Action";
const PLACEHOLDER_ACTION_ID: &str = "@evaluate-conditions";

/// An entity uid as neutral data: entity type name and id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uid {
    pub entity_type: String,
    pub id: String,
}

impl Uid {
    pub fn new(entity_type: &str, id: &str) -> Uid {
        Uid {
            entity_type: entity_type.to_string(),
            id: id.to_string(),
        }
    }

    fn to_entity_uid(&self) -> Result<EntityUid, AdapterError> {
        let name = EntityTypeName::from_str(&self.entity_type).map_err(adapter_error)?;
        let id = EntityId::from_str(&self.id).map_err(adapter_error)?;
        Ok(EntityUid::from_type_name_and_id(name, id))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Permit,
    Forbid,
}

fn effect_of(policy: &Policy) -> Effect {
    match policy.effect() {
        cedar_policy::Effect::Permit => Effect::Permit,
        cedar_policy::Effect::Forbid => Effect::Forbid,
    }
}

/// A Cedar schema.
pub struct Schema(cedar_policy::Schema);

impl Schema {
    /// Whether the schema declares the action. A read whose action the schema does not declare is out of scope.
    pub fn declares_action(&self, action: &Uid) -> bool {
        match action.to_entity_uid() {
            Ok(uid) => self.0.actions().any(|declared| *declared == uid),
            Err(_) => false,
        }
    }

    /// The Cedar schema, for the SymCC crate (the only other crate that names Cedar types).
    pub fn cedar_schema(&self) -> &cedar_policy::Schema {
        &self.0
    }

    /// Parse a schema in Cedar schema syntax.
    pub fn parse(cedarschema_text: &str) -> Result<Schema, AdapterError> {
        let (schema, _warnings) =
            cedar_policy::Schema::from_cedarschema_str(cedarschema_text).map_err(adapter_error)?;
        Ok(Schema(schema))
    }

    /// The schema in Cedar's JSON schema format (for the schema-directed object converter).
    pub fn to_json(cedarschema_text: &str) -> Result<Value, AdapterError> {
        let (fragment, _warnings) =
            cedar_policy::SchemaFragment::from_cedarschema_str(cedarschema_text)
                .map_err(adapter_error)?;
        fragment.to_json_value().map_err(adapter_error)
    }
}

/// Split the text of a policy file into the texts of its policies, in file order. Comments are not
/// kept. An error if the text does not parse.
pub fn split_policies(text: &str) -> Result<Vec<String>, AdapterError> {
    let policy_set = PolicySet::from_str(text).map_err(adapter_error)?;
    // Cedar names the policies of a text policy0, policy1, ... in file order
    let mut numbered: Vec<(usize, String)> = Vec::new();
    for policy in policy_set.policies() {
        let number = policy
            .id()
            .to_string()
            .strip_prefix("policy")
            .and_then(|digits| digits.parse::<usize>().ok())
            .ok_or_else(|| AdapterError("a policy without a numbered id".into()))?;
        numbered.push((number, policy.to_string()));
    }
    numbered.sort();
    Ok(numbered.into_iter().map(|(_, text)| text).collect())
}

/// The policies, in the order they were given.
pub struct Policies {
    policy_set: PolicySet,
    /// policy ids in the order given: Cedar's partial evaluation response has no order of its own
    ids: Vec<PolicyId>,
}

impl Policies {
    /// Parse `(policy id, policy text)` pairs. The ids are the given ones (an `@id` annotation in the
    /// text is not read).
    pub fn parse(policies: &[(&str, &str)]) -> Result<Policies, AdapterError> {
        let mut policy_set = PolicySet::new();
        let mut ids = Vec::new();
        for (id, text) in policies {
            let policy_id = PolicyId::new(id);
            let policy = Policy::parse(Some(policy_id.clone()), text).map_err(adapter_error)?;
            policy_set.add(policy).map_err(adapter_error)?;
            ids.push(policy_id);
        }
        Ok(Policies { policy_set, ids })
    }

    /// Check every policy against the schema (Cedar's validator, strict mode). An error names the ids
    /// of the policies that do not validate: one such policy would otherwise make the partial
    /// evaluation fail, and so deny every request in scope.
    pub fn validate(&self, schema: &Schema) -> Result<(), AdapterError> {
        let validator = cedar_policy::Validator::new(schema.0.clone());
        let result = validator.validate(&self.policy_set, cedar_policy::ValidationMode::default());
        if result.validation_passed() {
            return Ok(());
        }
        let mut failed: BTreeSet<String> = BTreeSet::new();
        for error in result.validation_errors() {
            failed.insert(error.policy_id().to_string());
        }
        Err(AdapterError(format!(
            "policies that do not validate against the schema: {}",
            failed.into_iter().collect::<Vec<_>>().join(", ")
        )))
    }

    /// The policy ids, in order.
    pub fn ids(&self) -> Vec<String> {
        self.ids.iter().map(|id| id.to_string()).collect()
    }

    /// What each policy comes to on the concrete request with the given action: true, false or an
    /// error. For the reference
    /// `full_decision` only.
    pub fn outcomes(
        &self,
        concrete_input: &ConcreteInput,
        action: &Uid,
    ) -> Vec<(Effect, BooleanOrError)> {
        let request = concrete_input.request(Some(action));
        self.ids
            .iter()
            .map(|id| {
                let policy = self.policy_set.policy(id).expect("a policy of the set");
                let outcome = match &request {
                    Some(request) => evaluate_one_policy(policy, request, &concrete_input.entities),
                    None => BooleanOrError::Error,
                };
                (effect_of(policy), outcome)
            })
            .collect()
    }
}

/// What is known when a request is authorized.
pub struct PartialInput {
    request: PartialRequest,
    entities: PartialEntities,
    action: Uid,
    principal: Uid,
    resource: Uid,
}

impl PartialInput {
    /// `entities` is Cedar's entity JSON; an attribute may be the marker
    /// `{"__extn": {"fn": "partial", "arg": "unknown" | "present" | "absent"}}`.
    pub fn new(
        schema: &Schema,
        principal: &Uid,
        action: &Uid,
        resource: &Uid,
        entities: Value,
    ) -> Result<PartialInput, AdapterError> {
        let action_uid = action.to_entity_uid()?;
        let entities =
            PartialEntities::from_json_value(entities, &schema.0).map_err(adapter_error)?;
        let context = PartialContext::from_json_value(
            Value::Object(Default::default()),
            &action_uid,
            &schema.0,
        )
        .map_err(adapter_error)?;
        let request = PartialRequest::new(
            PartialEntityUid::from_concrete(principal.to_entity_uid()?),
            action_uid,
            PartialEntityUid::from_concrete(resource.to_entity_uid()?),
            context,
            &schema.0,
        )
        .map_err(adapter_error)?;
        Ok(PartialInput {
            request,
            entities,
            action: action.clone(),
            principal: principal.clone(),
            resource: resource.clone(),
        })
    }

    /// The action of the partial request.
    pub fn action(&self) -> &Uid {
        &self.action
    }

    /// The principal, action and resource entity uids of the request: the types of the request environment a
    /// SymCC query is asked in.
    pub fn request_uids(&self) -> (&Uid, &Uid, &Uid) {
        (&self.principal, &self.action, &self.resource)
    }
}

/// The concrete request and entities of the data. The request with the
/// placeholder action.
pub struct ConcreteInput {
    principal: EntityUid,
    resource: EntityUid,
    entities: Entities,
}

impl ConcreteInput {
    /// `entities` is Cedar's entity JSON, checked against the schema.
    pub fn new(
        schema: &Schema,
        principal: &Uid,
        resource: &Uid,
        entities: Value,
    ) -> Result<ConcreteInput, AdapterError> {
        let entities =
            Entities::from_json_value(entities, Some(&schema.0)).map_err(adapter_error)?;
        Ok(ConcreteInput {
            principal: principal.to_entity_uid()?,
            resource: resource.to_entity_uid()?,
            entities,
        })
    }

    /// The request with the placeholder action (`None`), or with the given action. Built without the schema: the placeholder is no action of the schema.
    fn request(&self, action: Option<&Uid>) -> Option<Request> {
        let action = match action {
            Some(action) => action.to_entity_uid().ok()?,
            None => Uid::new(PLACEHOLDER_ACTION_TYPE, PLACEHOLDER_ACTION_ID)
                .to_entity_uid()
                .ok()?,
        };
        Request::new(
            self.principal.clone(),
            action,
            self.resource.clone(),
            Context::empty(),
            None,
        )
        .ok()
    }
}

/// One policy on one concrete request: an error if evaluating it fails, else true if it is satisfied,
/// else false. The policy is alone in its set, so that its own error
/// is seen: Cedar's authorizer skips an erroring policy, and its decision does not show it.
fn evaluate_one_policy(policy: &Policy, request: &Request, entities: &Entities) -> BooleanOrError {
    let mut policy_set = PolicySet::new();
    if policy_set.add(policy.clone()).is_err() {
        return BooleanOrError::Error;
    }
    let response = Authorizer::new().is_authorized(request, &policy_set, entities);
    if response.diagnostics().errors().next().is_some() {
        BooleanOrError::Error
    } else if response.diagnostics().reason().next().is_some() {
        BooleanOrError::True
    } else {
        BooleanOrError::False
    }
}

/// Consistency, once the builder answered: the concrete request, with the
/// action of the partial one, and the entities are valid for the schema and agree with the partial
/// ones. Cedar checks this in `reauthorize`. Used by tests; the authorizer cannot check it (it sees
/// the attributes and the data at different times).
pub fn consistent(
    schema: &Schema,
    partial_input: &PartialInput,
    concrete_input: &ConcreteInput,
) -> bool {
    let Ok(response) =
        PolicySet::new().tpe(&partial_input.request, &partial_input.entities, &schema.0)
    else {
        return false;
    };
    let Ok(action) = partial_input.action.to_entity_uid() else {
        return false;
    };
    let Ok(request) = Request::new(
        concrete_input.principal.clone(),
        action,
        concrete_input.resource.clone(),
        Context::empty(),
        Some(&schema.0),
    ) else {
        return false;
    };
    response
        .reauthorize(&request, &concrete_input.entities)
        .is_ok()
}

/// What Cedar's partial evaluation made of one policy. It answers satisfied, false or
/// error, or none of them (still open).
#[derive(Debug, Clone)]
pub struct ResidualPolicy {
    pub id: String,
    pub effect: Effect,
    pub satisfied: bool,
    pub is_false: bool,
    pub has_error: bool,
    residual: Policy,
}

impl ResidualPolicy {
    /// The residual as a Cedar policy, for the SymCC crate.
    pub fn cedar_policy(&self) -> &Policy {
        &self.residual
    }
}

/// Cedar's partial evaluation of every policy, in the order of the policies. The decision Cedar derives
/// from the residuals is not read: it skips an
/// erroring policy.
pub fn residual_policies(
    schema: &Schema,
    policies: &Policies,
    partial_input: &PartialInput,
) -> Result<Vec<ResidualPolicy>, AdapterError> {
    let response = policies
        .policy_set
        .tpe(&partial_input.request, &partial_input.entities, &schema.0)
        .map_err(adapter_error)?;
    let satisfied: BTreeSet<String> = response
        .true_permits()
        .chain(response.true_forbids())
        .map(|id| id.to_string())
        .collect();
    let is_false: BTreeSet<String> = response
        .false_permits()
        .chain(response.false_forbids())
        .map(|id| id.to_string())
        .collect();
    let has_error: BTreeSet<String> = response
        .error_permits()
        .chain(response.error_forbids())
        .map(|id| id.to_string())
        .collect();
    let mut residual_policies = Vec::new();
    for policy_id in &policies.ids {
        let id = policy_id.to_string();
        let original = policies
            .policy_set
            .policy(policy_id)
            .expect("a policy of the set");
        let residual = response
            .get_policy(policy_id)
            .ok_or_else(|| AdapterError(format!("no residual for policy {id}")))?;
        residual_policies.push(ResidualPolicy {
            effect: effect_of(original),
            satisfied: satisfied.contains(&id),
            is_false: is_false.contains(&id),
            has_error: has_error.contains(&id),
            id,
            residual,
        });
    }
    Ok(residual_policies)
}

/// The JSON of a residual policy has an `error` node.
fn has_error_node(json: &Value) -> bool {
    match json {
        Value::Object(object) => {
            object.contains_key("error") || object.values().any(has_error_node)
        }
        Value::Array(array) => array.iter().any(has_error_node),
        _ => false,
    }
}

/// The JSON of a residual reads the action of the request.
fn mentions_action(json: &Value) -> bool {
    match json {
        Value::Object(object) => {
            object.get("Var").and_then(Value::as_str) == Some("action")
                || object.values().any(mentions_action)
        }
        Value::Array(array) => array.iter().any(mentions_action),
        _ => false,
    }
}

/// The body of a residual policy in Cedar's JSON policy format, if the JSON has the shape of a
/// residual policy: any principal, action and resource, and one `when` condition.
fn residual_body(json: &Value) -> Option<&Value> {
    let object = json.as_object()?;
    if !matches!(object.get("effect")?.as_str()?, "permit" | "forbid") {
        return None;
    }
    for scope in ["principal", "action", "resource"] {
        if object.get(scope)?.get("op")?.as_str()? != "All" {
            return None;
        }
    }
    let conditions = object.get("conditions")?.as_array()?;
    let [condition] = conditions.as_slice() else {
        return None;
    };
    if condition.get("kind")?.as_str()? != "when" {
        return None;
    }
    condition.get("body")
}

/// A residual policy read from the text of a condition.
#[derive(Debug, Clone)]
pub struct DecodedResidualPolicy {
    json: Value,
    policy: Policy,
}

/// The text of a residual policy, if it can be a condition. `None` if
/// the residual reads the action, else its encoding, which is `None` for a residual with an
/// error node (it does not parse back), for one that does not decode to itself, and for a text over
/// the limit of one condition.
pub fn encode(residual_policy: &ResidualPolicy) -> Option<String> {
    let json = residual_policy.residual.to_json().ok()?;
    if mentions_action(&json) {
        return None;
    }
    if has_error_node(&json) {
        return None;
    }
    let text = serde_json::to_string(&json).ok()?;
    if text.len() > MAXIMUM_CONDITION_BYTES {
        return None;
    }
    // the encoded text must decode, and to the same JSON
    let decoded = decode(&text)?;
    if decoded.json != json {
        return None;
    }
    Some(text)
}

/// Read a residual policy from the text of a condition. `None` for a
/// text that is no residual policy: not JSON, not the shape `encode` produces, one that reads the
/// action or has an error node, or one Cedar does not accept.
pub fn decode(text: &str) -> Option<DecodedResidualPolicy> {
    let json: Value = serde_json::from_str(text).ok()?;
    residual_body(&json)?;
    if mentions_action(&json) || has_error_node(&json) {
        return None;
    }
    let policy = Policy::from_json(Some(PolicyId::new("condition")), json.clone()).ok()?;
    Some(DecodedResidualPolicy { json, policy })
}

impl DecodedResidualPolicy {
    /// What Cedar's partial evaluation has already decided about the residual policy: `true`, `false`,
    /// or still open. An `error` answer cannot occur: a residual that is exactly
    /// `error` has no text.
    pub fn static_result(&self) -> ConditionEvaluationResult {
        match residual_body(&self.json).and_then(|body| body.get("Value")) {
            Some(Value::Bool(true)) => ConditionEvaluationResult::True,
            Some(Value::Bool(false)) => ConditionEvaluationResult::False,
            _ => ConditionEvaluationResult::Unevaluatable,
        }
    }

    /// The residual policy evaluated on the concrete request, with the placeholder action, and the
    /// entities. Used by
    /// `condition_outcome`.
    pub fn evaluation_outcome(&self, concrete_input: &ConcreteInput) -> BooleanOrError {
        match concrete_input.request(None) {
            Some(request) => evaluate_one_policy(&self.policy, &request, &concrete_input.entities),
            None => BooleanOrError::Error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SCHEMA: &str = r#"
        entity User;
        entity Secret = { "namespace": String, "size": Long, "public": Bool };
        action create appliesTo { principal: [User], resource: [Secret] };
    "#;

    fn partial_input(schema: &Schema, size: Value) -> PartialInput {
        PartialInput::new(
            schema,
            &Uid::new("User", "alice"),
            &Uid::new("Action", "create"),
            &Uid::new("Secret", "s"),
            json!([{"uid": {"type": "Secret", "id": "s"},
                    "attrs": {"namespace": "default", "size": size, "public": true}, "parents": []}]),
        )
        .unwrap()
    }

    fn unknown() -> Value {
        json!({"__extn": {"fn": "partial", "arg": "unknown"}})
    }

    fn concrete_input(schema: &Schema, size: i64) -> ConcreteInput {
        ConcreteInput::new(
            schema,
            &Uid::new("User", "alice"),
            &Uid::new("Secret", "s"),
            json!([{"uid": {"type": "User", "id": "alice"}, "attrs": {}, "parents": []},
                   {"uid": {"type": "Secret", "id": "s"},
                    "attrs": {"namespace": "default", "size": size, "public": true}, "parents": []}]),
        )
        .unwrap()
    }

    fn one(schema: &Schema, text: &str, size: Value) -> ResidualPolicy {
        let policies = Policies::parse(&[("p", text)]).unwrap();
        residual_policies(schema, &policies, &partial_input(schema, size))
            .unwrap()
            .remove(0)
    }

    #[test]
    fn residual_policies_classifies_true_false_error_and_open() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let overflow = "forbid (principal, action, resource) when { 0 < resource.size * 4611686018427387904 };";
        let open = one(&schema, overflow, unknown());
        assert!(!open.satisfied && !open.is_false && !open.has_error);
        assert_eq!(open.effect, Effect::Forbid);
        let satisfied = one(&schema, overflow, json!(1));
        assert!(satisfied.satisfied && !satisfied.is_false && !satisfied.has_error);
        let is_false = one(&schema, overflow, json!(0));
        assert!(!is_false.satisfied && is_false.is_false && !is_false.has_error);
        let has_error = one(&schema, overflow, json!(2));
        assert!(!has_error.satisfied && !has_error.is_false && has_error.has_error);
    }

    #[test]
    fn residual_policies_keeps_the_order_of_the_policies() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let ids = ["z", "a", "m", "b"];
        let texts: Vec<(&str, &str)> = ids
            .iter()
            .map(|id| {
                (
                    *id,
                    "permit (principal, action, resource) when { resource.public };",
                )
            })
            .collect();
        let policies = Policies::parse(&texts).unwrap();
        let residuals =
            residual_policies(&schema, &policies, &partial_input(&schema, unknown())).unwrap();
        assert_eq!(
            residuals.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ids
        );
        assert_eq!(policies.ids(), ids);
    }

    #[test]
    fn encode_then_decode_gives_the_same_static_result_and_outcome() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let text = "permit (principal, action, resource) when { resource.size == 1 };";
        for (size, expected_static, expected_outcomes) in [
            (
                unknown(),
                ConditionEvaluationResult::Unevaluatable,
                [BooleanOrError::False, BooleanOrError::True],
            ),
            (
                json!(1),
                ConditionEvaluationResult::True,
                [BooleanOrError::True, BooleanOrError::True],
            ),
            (
                json!(0),
                ConditionEvaluationResult::False,
                [BooleanOrError::False, BooleanOrError::False],
            ),
        ] {
            let residual = one(&schema, text, size);
            let decoded = decode(&encode(&residual).expect("encodable")).expect("decodable");
            assert_eq!(decoded.static_result(), expected_static);
            assert_eq!(
                decoded.evaluation_outcome(&concrete_input(&schema, 0)),
                expected_outcomes[0]
            );
            assert_eq!(
                decoded.evaluation_outcome(&concrete_input(&schema, 1)),
                expected_outcomes[1]
            );
        }
    }

    #[test]
    fn a_residual_that_is_an_error_or_has_an_error_node_is_not_encodable() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let overflow = "forbid (principal, action, resource) when { 0 < resource.size * 4611686018427387904 };";
        assert!(encode(&one(&schema, overflow, json!(2))).is_none());
        let nested = "forbid (principal, action, resource) when { resource.public && 0 < 4611686018427387904 * 4 };";
        let residual = PartialInput::new(
            &schema,
            &Uid::new("User", "alice"),
            &Uid::new("Action", "create"),
            &Uid::new("Secret", "s"),
            json!([{"uid": {"type": "Secret", "id": "s"},
                    "attrs": {"namespace": "default", "size": 0, "public": unknown()}, "parents": []}]),
        )
        .unwrap();
        let policies = Policies::parse(&[("p", nested)]).unwrap();
        let nested_residual = residual_policies(&schema, &policies, &residual)
            .unwrap()
            .remove(0);
        assert!(
            !nested_residual.has_error && !nested_residual.satisfied && !nested_residual.is_false
        );
        assert!(has_error_node(&nested_residual.residual.to_json().unwrap()));
        assert!(encode(&nested_residual).is_none());
    }

    #[test]
    fn a_text_that_reads_the_action_is_not_a_residual_policy() {
        let reads_action = Policy::parse(
            Some(PolicyId::new("p")),
            r#"permit (principal, action, resource) when { action == Action::"create" };"#,
        )
        .unwrap();
        let json = reads_action.to_json().unwrap();
        assert!(mentions_action(&json));
        assert!(decode(&serde_json::to_string(&json).unwrap()).is_none());
        let residual = ResidualPolicy {
            id: "p".into(),
            effect: Effect::Permit,
            satisfied: false,
            is_false: false,
            has_error: false,
            residual: reads_action,
        };
        assert!(encode(&residual).is_none());
    }

    #[test]
    fn decode_rejects_what_encode_does_not_produce() {
        assert!(decode("not json").is_none());
        assert!(decode("{}").is_none());
        let scoped = Policy::parse(
            Some(PolicyId::new("p")),
            r#"permit (principal == User::"alice", action, resource) when { true };"#,
        )
        .unwrap();
        assert!(decode(&serde_json::to_string(&scoped.to_json().unwrap()).unwrap()).is_none());
        let unless = Policy::parse(
            Some(PolicyId::new("p")),
            "permit (principal, action, resource) unless { false };",
        )
        .unwrap();
        assert!(decode(&serde_json::to_string(&unless.to_json().unwrap()).unwrap()).is_none());
        let no_condition = Policy::parse(
            Some(PolicyId::new("p")),
            "permit (principal, action, resource);",
        )
        .unwrap();
        assert!(
            decode(&serde_json::to_string(&no_condition.to_json().unwrap()).unwrap()).is_none()
        );
        let plain = Policy::parse(
            Some(PolicyId::new("p")),
            "permit (principal, action, resource) when { true };",
        )
        .unwrap();
        assert!(decode(&serde_json::to_string(&plain.to_json().unwrap()).unwrap()).is_some());
    }

    #[test]
    fn evaluation_outcome_tells_an_error_from_false_for_both_effects() {
        let schema = Schema::parse(SCHEMA).unwrap();
        for effect in ["permit", "forbid"] {
            let text = format!("{effect} (principal, action, resource) when {{ 0 < resource.size * 4611686018427387904 }};");
            let decoded = decode(&encode(&one(&schema, &text, unknown())).unwrap()).unwrap();
            assert_eq!(
                decoded.evaluation_outcome(&concrete_input(&schema, 0)),
                BooleanOrError::False
            );
            assert_eq!(
                decoded.evaluation_outcome(&concrete_input(&schema, 1)),
                BooleanOrError::True
            );
            assert_eq!(
                decoded.evaluation_outcome(&concrete_input(&schema, 2)),
                BooleanOrError::Error
            );
        }
    }

    #[test]
    fn outcomes_of_the_original_policies_use_the_given_action() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let policies = Policies::parse(&[
            ("create-only", r#"permit (principal, action == Action::"create", resource) when { resource.public };"#),
            ("overflow", "forbid (principal, action, resource) when { 0 < resource.size * 4611686018427387904 };"),
        ])
        .unwrap();
        let create = Uid::new("Action", "create");
        let other = Uid::new("Action", "other");
        assert_eq!(
            policies.outcomes(&concrete_input(&schema, 2), &create),
            [
                (Effect::Permit, BooleanOrError::True),
                (Effect::Forbid, BooleanOrError::Error)
            ]
        );
        assert_eq!(
            policies.outcomes(&concrete_input(&schema, 0), &other),
            [
                (Effect::Permit, BooleanOrError::False),
                (Effect::Forbid, BooleanOrError::False)
            ]
        );
    }

    #[test]
    fn consistent_holds_for_matching_data_only() {
        let schema = Schema::parse(SCHEMA).unwrap();
        assert!(consistent(
            &schema,
            &partial_input(&schema, unknown()),
            &concrete_input(&schema, 5)
        ));
        assert!(consistent(
            &schema,
            &partial_input(&schema, json!(5)),
            &concrete_input(&schema, 5)
        ));
        assert!(!consistent(
            &schema,
            &partial_input(&schema, json!(4)),
            &concrete_input(&schema, 5)
        ));
    }

    #[test]
    fn inputs_that_do_not_fit_the_schema_are_errors() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let bad_action = PartialInput::new(
            &schema,
            &Uid::new("User", "alice"),
            &Uid::new("Action", "get"),
            &Uid::new("Secret", "s"),
            json!([]),
        );
        assert!(bad_action.is_err());
        let bad_attribute = ConcreteInput::new(
            &schema,
            &Uid::new("User", "alice"),
            &Uid::new("Secret", "s"),
            json!([{"uid": {"type": "Secret", "id": "s"}, "attrs": {"namespace": 1}, "parents": []}]),
        );
        assert!(bad_attribute.is_err());
        assert!(Schema::parse("entity").is_err());
        assert!(Policies::parse(&[("p", "permit")]).is_err());
    }
}

#[cfg(test)]
mod loading_tests {
    use super::*;

    const SCHEMA: &str = r#"entity User = { name: String }; entity Doc; action "read" appliesTo { principal: User, resource: Doc, context: {} };"#;

    #[test]
    fn a_policy_file_is_split_in_file_order() {
        let texts = split_policies("permit(principal, action, resource);\nforbid(principal, action == Action::\"read\", resource);").unwrap();
        assert_eq!(texts.len(), 2);
        assert!(texts[0].starts_with("permit"), "{texts:?}");
        assert!(texts[1].starts_with("forbid"), "{texts:?}");
        assert!(split_policies("permit(").is_err());
    }

    #[test]
    fn validation_names_the_policies_that_do_not_fit_the_schema() {
        let schema = Schema::parse(SCHEMA).unwrap();
        let good = "permit(principal is User, action == Action::\"read\", resource is Doc) when { principal.name == \"a\" };";
        let bad = "permit(principal is User, action == Action::\"read\", resource is Doc) when { principal.nme == \"a\" };";
        let policies = Policies::parse(&[("f.policy0", good), ("f.policy1", bad)]).unwrap();
        let error = policies.validate(&schema).unwrap_err();
        assert!(
            error.0.contains("f.policy1") && !error.0.contains("f.policy0"),
            "{error}"
        );
        assert!(Policies::parse(&[("f.policy0", good)])
            .unwrap()
            .validate(&schema)
            .is_ok());
    }
}
