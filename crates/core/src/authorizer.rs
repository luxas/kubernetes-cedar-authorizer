//! Cedar as an authorizer of the Kubernetes conditional authorization interface, for writes.
//!
//! Lean: `CedarK8s/Spec/Authorizer.lean`. Each function names the Lean definition it mirrors, branch
//! by branch. The properties are proved there (`CedarK8s/Proofs/Audit.lean`): `Sound` on every
//! consistent request, `Lawful` on `Domain`, `Guarded`.
//!
//! Kubernetes semantics, not Cedar's skip-on-error: a `forbid` that is satisfied **or errors** denies,
//! in both phases; a `forbid` that cannot be encoded denies; an erroring `permit` never allows.
//!
//! `conditions_aware_authorize` partially evaluates every policy with Cedar, turns the residual
//! policies that are not `false` into a `ConditionsMap` (a `forbid` is a Deny condition, a `permit` an
//! Allow condition), and returns the partial evaluation of that map under what Cedar already decided.
//! A condition is a self-contained residual policy; `evaluate_conditions` reads no policy store.

use crate::cedar_adapter::{
    self, ConcreteInput, DecodedResidualPolicy, Effect, PartialInput, Policies, ResidualPolicy, Schema,
};
use crate::conditions_aware_decision::ConditionsAwareDecision;
use crate::conditions_map::{Condition, ConditionsMap};
use crate::decision::{BooleanOrError, ConditionEvaluationResult, Decision};
use sha2::{Digest, Sha256};

/// Condition type of an encoded residual policy. Lean `residualPolicyType`.
pub const RESIDUAL_POLICY_TYPE: &str = "kubernetes.cedarpolicy.com/residual-policy";

/// Condition type of a residual policy that could not be encoded; it carries no text. Lean
/// `unencodableResidualPolicyType`.
pub const UNENCODABLE_RESIDUAL_POLICY_TYPE: &str = "kubernetes.cedarpolicy.com/unencodable-residual-policy";

/// What the entity builder says about the attributes of a request. Lean
/// `EntityBuilder.toPartial : Attributes → Option _`: `OutOfScope` is `none`, `Built` is `some`.
/// `Failed` has no constructor in Lean: the builder met a request in scope that it could not express.
/// It is treated as a partial request that Cedar's partial evaluation rejects (Deny).
pub enum ToPartial {
    /// The request is outside what the schema describes: not a write, or a resource the schema does
    /// not have.
    OutOfScope,
    Built(PartialInput),
    Failed(String),
}

/// What the Cedar authorizer needs from the Kubernetes side. Lean `EntityBuilder`.
pub trait EntityBuilder {
    /// What an authorizer sees when it authorizes.
    type Attributes;
    /// What conditions are evaluated against later.
    type ConditionsData;

    /// What is known at authorization time.
    fn to_partial(&self, attributes: &Self::Attributes) -> ToPartial;

    /// The concrete request and entities of the data. The request has a placeholder action: the data
    /// does not say the verb. `None`: the data cannot be turned into a request and entities.
    fn to_concrete(&self, conditions_data: &Self::ConditionsData) -> Option<ConcreteInput>;

    /// The request is a read: no conditions, an unconditional decision. Lean `EntityBuilder.isRead`.
    fn is_read(&self, _attributes: &Self::Attributes) -> bool {
        false
    }

    /// For a read, the text of the selection policy: the objects the request can return. Lean
    /// `EntityBuilder.selection`.
    fn selection(&self, _attributes: &Self::Attributes) -> Option<String> {
        None
    }
}

/// The answer to one yes/no query about the objects a read can return. Lean `K8sAuthz.QueryAnswer`.
/// `Holds`: it holds for all of them. `Fails`: a counterexample exists. `NoAnswer`: not decided (solver
/// error, timeout, unsupported policy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryAnswer {
    Holds,
    Fails,
    NoAnswer,
}

/// The decision of a read that depends on the stored object, from the two answers: Deny unless the `forbid`
/// query holds, then Allow if the `permit` query holds, else NoOpinion. Lean `K8sAuthz.readDecision`.
pub fn read_decision(forbid: QueryAnswer, permit: QueryAnswer) -> Decision {
    if forbid != QueryAnswer::Holds {
        Decision::Deny
    } else if permit == QueryAnswer::Holds {
        Decision::Allow
    } else {
        Decision::NoOpinion
    }
}

/// What the solver is asked about a read that partial evaluation left open: the non-false `forbid` and `permit`
/// residual policies, the selection policy, and the types of the request.
#[derive(Debug, Clone)]
pub struct OpenRead {
    pub forbids: Vec<ResidualPolicy>,
    pub permits: Vec<ResidualPolicy>,
    pub selection: Option<String>,
    /// Some Deny condition is left in the partially evaluated map: only then is the `forbid` query asked.
    pub forbid_open: bool,
    pub principal: cedar_adapter::Uid,
    pub action: cedar_adapter::Uid,
    pub resource: cedar_adapter::Uid,
}

/// What to do with a read: it is decided, or the solver has to answer two queries. Lean `readOfIssued`.
#[derive(Debug, Clone)]
pub enum ReadPlan {
    Decided(Decision),
    Open(OpenRead),
}

/// Everything that configures the authorizer. Lean `CedarConfiguration` (its `codec` is the Cedar JSON
/// policy format of `cedar_adapter`).
pub struct CedarConfiguration<Builder: EntityBuilder> {
    pub schema: Schema,
    pub policies: Policies,
    pub builder: Builder,
    /// The greatest number of conditions of one `ConditionsMap` (128 in Kubernetes).
    pub condition_limit: usize,
}

/// The condition id of a policy: `kubernetes.cedarpolicy.com/p-<first 24 hex digits of the SHA-256 of
/// the policy id>` (PLAN.md 3.2). Lean `ResidualCodec.conditionId`.
pub fn condition_id(policy_id: &str) -> String {
    let digest = Sha256::digest(policy_id.as_bytes());
    let hex: String = digest.iter().take(12).map(|byte| format!("{byte:02x}")).collect();
    format!("kubernetes.cedarpolicy.com/p-{hex}")
}

/// The condition of a residual policy: self-contained. Lean `conditionOf`.
pub fn condition_of(residual_policy: &ResidualPolicy) -> Condition {
    match cedar_adapter::encode(residual_policy) {
        Some(text) => Condition {
            id: condition_id(&residual_policy.id),
            r#type: RESIDUAL_POLICY_TYPE.to_string(),
            condition: text,
            description: residual_policy.id.clone(),
        },
        None => Condition {
            id: condition_id(&residual_policy.id),
            r#type: UNENCODABLE_RESIDUAL_POLICY_TYPE.to_string(),
            condition: String::new(),
            description: residual_policy.id.clone(),
        },
    }
}

/// The residual policy a condition carries, if it carries one. Lean `decodeCondition`.
pub fn decode_condition(condition: &Condition) -> Option<DecodedResidualPolicy> {
    if condition.r#type == RESIDUAL_POLICY_TYPE {
        cedar_adapter::decode(&condition.condition)
    } else {
        None
    }
}

/// **The interpretation of a condition** for concrete data: the residual policy evaluated on the
/// concrete request (with its placeholder action) and entities. It is an error if the condition
/// carries no residual policy, or if the data cannot be built. Lean `conditionOutcome`, with
/// `concrete_input` standing for `builder.toConcrete d`.
pub fn condition_outcome(concrete_input: Option<&ConcreteInput>, condition: &Condition) -> BooleanOrError {
    match (concrete_input, decode_condition(condition)) {
        (Some(concrete_input), Some(residual_policy)) => residual_policy.evaluation_outcome(concrete_input),
        _ => BooleanOrError::Error,
    }
}

/// What Cedar's partial evaluation has already decided about the residual policy of a condition;
/// an error for a condition that carries none. Lean `staticConditionResult`.
pub fn static_condition_result(condition: &Condition) -> ConditionEvaluationResult {
    match decode_condition(condition) {
        Some(residual_policy) => residual_policy.static_result(),
        None => ConditionEvaluationResult::Error,
    }
}

/// The conditions of the residual policies that are not `false`: `forbid` into Deny, `permit` into
/// Allow. Lean `conditionsMapOfResiduals`.
pub fn conditions_map_of_residuals(residual_policies: &[ResidualPolicy]) -> ConditionsMap {
    let kept: Vec<&ResidualPolicy> = residual_policies.iter().filter(|r| !r.is_false).collect();
    ConditionsMap {
        deny_conditions: kept.iter().filter(|r| r.effect == Effect::Forbid).map(|r| condition_of(r)).collect(),
        no_opinion_conditions: vec![],
        allow_conditions: kept.iter().filter(|r| r.effect == Effect::Permit).map(|r| condition_of(r)).collect(),
    }
}

/// **`full`**: Deny if some `forbid` is satisfied or errors; else Allow if some `permit` is satisfied;
/// else NoOpinion. Lean `fullDecision`, on the outcomes of the policies. The reference the authorizer
/// is judged against; it is not what the authorizer runs.
pub fn full_decision(policy_outcomes: &[(Effect, BooleanOrError)]) -> Decision {
    if policy_outcomes
        .iter()
        .any(|(effect, outcome)| *effect == Effect::Forbid && (outcome.is_true() || outcome.is_error()))
    {
        Decision::Deny
    } else if policy_outcomes.iter().any(|(effect, outcome)| *effect == Effect::Permit && outcome.is_true()) {
        Decision::Allow
    } else {
        Decision::NoOpinion
    }
}

impl<Builder: EntityBuilder> CedarConfiguration<Builder> {
    /// A map over the limit of conditions fails closed to its failure decision; anything else stays.
    /// Lean `limitConditions`.
    pub fn limit_conditions(&self, decision: ConditionsAwareDecision) -> ConditionsAwareDecision {
        match &decision {
            ConditionsAwareDecision::ConditionsMap(conditions_map) => {
                if conditions_map.all().len() <= self.condition_limit {
                    decision
                } else {
                    ConditionsAwareDecision::Unconditional(decision.failure_decision())
                }
            }
            _ => decision,
        }
    }

    /// The decision issued for the residual policies Cedar's partial evaluation produced: the partial
    /// evaluation of their conditions, limited to the condition limit. Lean `issueFromResiduals`.
    pub fn issue_from_residuals(&self, residual_policies: &[ResidualPolicy]) -> ConditionsAwareDecision {
        self.limit_conditions(conditions_map_of_residuals(residual_policies).partially_evaluate(static_condition_result))
    }

    /// Partially evaluate the policies, then the conditions: the decision the authorizer issues. A
    /// request out of scope gets no opinion. A failure of Cedar's partial evaluation is a Deny: it is
    /// not known which `forbid` it hides. Lean `conditionsAwareAuthorize`.
    pub fn conditions_aware_authorize(&self, attributes: &Builder::Attributes) -> ConditionsAwareDecision {
        // a read gets no conditions: what partial evaluation left open is answered by the solver, and with no
        // solver nothing answers (Lean: the default `readOracle`), which never allows
        if self.builder.is_read(attributes) {
            let decision = self.authorize_read(attributes, |_| (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer));
            return ConditionsAwareDecision::Unconditional(decision);
        }
        match self.builder.to_partial(attributes) {
            ToPartial::OutOfScope => ConditionsAwareDecision::Unconditional(Decision::NoOpinion),
            ToPartial::Failed(_) => ConditionsAwareDecision::Unconditional(Decision::Deny),
            ToPartial::Built(partial_input) => {
                match cedar_adapter::residual_policies(&self.schema, &self.policies, &partial_input) {
                    Err(_) => ConditionsAwareDecision::Unconditional(Decision::Deny),
                    Ok(residual_policies) => self.issue_from_residuals(&residual_policies),
                }
            }
        }
    }

    /// Whether the request is a read (no conditions, an unconditional decision).
    pub fn builder_is_read(&self, attributes: &Builder::Attributes) -> bool {
        self.builder.is_read(attributes)
    }

    /// The plan for a read: what partial evaluation decided, or the open read to hand to the solver. Lean
    /// `conditionsAwareAuthorize` for `isRead a`, up to `readOfIssued`.
    pub fn plan_read(&self, attributes: &Builder::Attributes) -> ReadPlan {
        match self.builder.to_partial(attributes) {
            ToPartial::OutOfScope => ReadPlan::Decided(Decision::NoOpinion),
            ToPartial::Failed(_) => ReadPlan::Decided(Decision::Deny),
            ToPartial::Built(partial_input) => {
                match cedar_adapter::residual_policies(&self.schema, &self.policies, &partial_input) {
                    Err(_) => ReadPlan::Decided(Decision::Deny),
                    Ok(residual_policies) => match self.issue_from_residuals(&residual_policies) {
                        ConditionsAwareDecision::ConditionsMap(map) => {
                            let (principal, action, resource) = partial_input.request_uids();
                            // a permit that is exactly `error` never allows (Lean `fullDecision`): it is left out of the permit set,
                            // so that it cannot make the whole query fail. A forbid that errors was decided Deny before this point.
                            let open = |effect: Effect| -> Vec<ResidualPolicy> {
                                residual_policies
                                    .iter()
                                    .filter(|r| r.effect == effect && !r.is_false && !(effect == Effect::Permit && r.has_error))
                                    .cloned()
                                    .collect()
                            };
                            ReadPlan::Open(OpenRead {
                                forbids: open(Effect::Forbid),
                                permits: open(Effect::Permit),
                                selection: self.builder.selection(attributes),
                                forbid_open: !map.deny_conditions.is_empty(),
                                principal: principal.clone(),
                                action: action.clone(),
                                resource: resource.clone(),
                            })
                        }
                        other => ReadPlan::Decided(other.fold_down()),
                    },
                }
            }
        }
    }

    /// The decision of an open read, from the answers of the two queries. With no Deny condition left there is
    /// no `forbid` that could apply and the first answer is `Holds` without a query. Lean `readOfIssued`.
    pub fn finish_read(open: &OpenRead, forbid: QueryAnswer, permit: QueryAnswer) -> Decision {
        read_decision(if open.forbid_open { forbid } else { QueryAnswer::Holds }, permit)
    }

    /// The decision for a read with the answers of an oracle (`None`: no oracle, nothing answers).
    pub fn authorize_read(
        &self,
        attributes: &Builder::Attributes,
        oracle: impl FnOnce(&OpenRead) -> (QueryAnswer, QueryAnswer),
    ) -> Decision {
        match self.plan_read(attributes) {
            ReadPlan::Decided(decision) => decision,
            ReadPlan::Open(open) => {
                let (forbid, permit) = oracle(&open);
                Self::finish_read(&open, forbid, permit)
            }
        }
    }

    /// What a caller that does not ask for conditions gets. Lean `cedarAuthorizer.authorize`.
    pub fn authorize(&self, attributes: &Builder::Attributes) -> Decision {
        self.conditions_aware_authorize(attributes).fold_down()
    }

    /// Evaluate the conditions of a decision on concrete data: a map is folded under the
    /// interpretation (a Deny condition that is true or errors denies); anything else is no decision
    /// of this authorizer and fails closed. Lean `evaluateConditions`.
    pub fn evaluate_conditions(
        &self,
        decision: &ConditionsAwareDecision,
        conditions_data: &Builder::ConditionsData,
    ) -> Decision {
        match decision {
            ConditionsAwareDecision::ConditionsMap(conditions_map) => {
                let concrete_input = self.builder.to_concrete(conditions_data);
                conditions_map.evaluate(|condition| condition_outcome(concrete_input.as_ref(), condition))
            }
            other => other.failure_decision(),
        }
    }

    /// `full` of the authorizer: `full_decision` of its policies on the concrete request of the data,
    /// with the action of the attributes, and the entities of the data. Where the builder says no it
    /// is NoOpinion. Lean `full`. For tests and differential checks.
    pub fn full(&self, attributes: &Builder::Attributes, conditions_data: &Builder::ConditionsData) -> Decision {
        match (self.builder.to_partial(attributes), self.builder.to_concrete(conditions_data)) {
            (ToPartial::Built(partial_input), Some(concrete_input)) => {
                full_decision(&self.policies.outcomes(&concrete_input, partial_input.action()))
            }
            _ => Decision::NoOpinion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condition_id_is_a_fixed_digest_of_the_policy_id() {
        // SHA-256("forbid-large") starts with these 24 hex digits (computed with `sha256sum`)
        let id = condition_id("forbid-large");
        assert_eq!(id, "kubernetes.cedarpolicy.com/p-bc5cdaad1539bbc5e9bbd6b4");
        assert!(id.starts_with("kubernetes.cedarpolicy.com/p-"));
        assert_eq!(id.len(), "kubernetes.cedarpolicy.com/p-".len() + 24);
        assert_eq!(id, condition_id("forbid-large"));
        assert_ne!(id, condition_id("forbid-larger"));
        // any policy id gives a label-safe suffix
        let odd = condition_id("a policy/with: odd \u{1F512} characters");
        assert!(odd["kubernetes.cedarpolicy.com/p-".len()..].chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn full_decision_is_kubernetes_semantics() {
        use BooleanOrError::{Error, False, True};
        use Effect::{Forbid, Permit};
        assert_eq!(full_decision(&[]), Decision::NoOpinion);
        assert_eq!(full_decision(&[(Permit, True)]), Decision::Allow);
        assert_eq!(full_decision(&[(Permit, True), (Forbid, True)]), Decision::Deny);
        // a forbid that errors denies; Cedar's own authorizer would skip it and allow
        assert_eq!(full_decision(&[(Permit, True), (Forbid, Error)]), Decision::Deny);
        assert_eq!(full_decision(&[(Permit, True), (Forbid, False)]), Decision::Allow);
        // a permit that errors never allows, and takes nothing from a true permit
        assert_eq!(full_decision(&[(Permit, Error)]), Decision::NoOpinion);
        assert_eq!(full_decision(&[(Permit, Error), (Permit, True)]), Decision::Allow);
        assert_eq!(full_decision(&[(Permit, False), (Forbid, False)]), Decision::NoOpinion);
    }

    #[test]
    fn a_condition_of_another_type_or_with_bad_text_is_an_error() {
        let other = Condition { id: "i".into(), r#type: "example.com/other".into(), condition: "{}".into(), description: String::new() };
        assert!(decode_condition(&other).is_none());
        assert_eq!(static_condition_result(&other), ConditionEvaluationResult::Error);
        assert_eq!(condition_outcome(None, &other), BooleanOrError::Error);
        let bad = Condition { id: "i".into(), r#type: RESIDUAL_POLICY_TYPE.into(), condition: "not json".into(), description: String::new() };
        assert_eq!(static_condition_result(&bad), ConditionEvaluationResult::Error);
        assert_eq!(condition_outcome(None, &bad), BooleanOrError::Error);
    }
}
