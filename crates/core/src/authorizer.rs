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
            r#type: String::from(RESIDUAL_POLICY_TYPE),
            condition: text,
            description: residual_policy.id.clone(),
        },
        None => Condition {
            id: condition_id(&residual_policy.id),
            r#type: String::from(UNENCODABLE_RESIDUAL_POLICY_TYPE),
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
    // one loop, in order, not filter/map/collect: Aeneas translates no iterator adapters
    let mut deny_conditions = Vec::new();
    let mut allow_conditions = Vec::new();
    for r in residual_policies {
        if !r.is_false {
            match r.effect {
                Effect::Forbid => deny_conditions.push(condition_of(r)),
                Effect::Permit => allow_conditions.push(condition_of(r)),
            }
        }
    }
    ConditionsMap { deny_conditions, no_opinion_conditions: vec![], allow_conditions }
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
    pub fn limit_conditions(&self, x: ConditionsAwareDecision) -> ConditionsAwareDecision {
        match &x {
            ConditionsAwareDecision::ConditionsMap(m) => {
                // the length of `m.all()`, without collecting it (Aeneas: no iterator adapters)
                if m.deny_conditions.len() + m.no_opinion_conditions.len() + m.allow_conditions.len()
                    <= self.condition_limit
                {
                    x
                } else {
                    ConditionsAwareDecision::Unconditional(x.failure_decision())
                }
            }
            _ => x,
        }
    }

    /// The decision issued for the residual policies Cedar's partial evaluation produced: the partial
    /// evaluation of their conditions, limited to the condition limit. Lean `issueFromResiduals`.
    pub fn issue_from_residuals(&self, residual_policies: &[ResidualPolicy]) -> ConditionsAwareDecision {
        self.limit_conditions(conditions_map_of_residuals(residual_policies).partially_evaluate(|c| static_condition_result(c)))
    }

    /// Partially evaluate the policies, then the conditions: the decision the authorizer issues. A
    /// request out of scope gets no opinion. A failure of Cedar's partial evaluation is a Deny: it is
    /// not known which `forbid` it hides. Lean `conditionsAwareAuthorize`.
    pub fn conditions_aware_authorize(&self, attributes: &Builder::Attributes) -> ConditionsAwareDecision {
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

    /// What a caller that does not ask for conditions gets. Lean `cedarAuthorizer.authorize`.
    pub fn authorize(&self, attributes: &Builder::Attributes) -> Decision {
        self.conditions_aware_authorize(attributes).fold_down()
    }

    /// Evaluate the conditions of a decision on concrete data: a map is folded under the
    /// interpretation (a Deny condition that is true or errors denies); anything else is no decision
    /// of this authorizer and fails closed. Lean `evaluateConditions`.
    pub fn evaluate_conditions(
        &self,
        x: &ConditionsAwareDecision,
        conditions_data: &Builder::ConditionsData,
    ) -> Decision {
        match x {
            ConditionsAwareDecision::ConditionsMap(m) => {
                let concrete_input = self.builder.to_concrete(conditions_data);
                m.evaluate(|condition| condition_outcome(concrete_input.as_ref(), condition))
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
