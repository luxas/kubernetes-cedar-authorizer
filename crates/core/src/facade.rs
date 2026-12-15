//! The interface of the Kubernetes authorizer.
//!
//! **This is a stub.** It has the final signatures and fails closed: it never allows and never denies
//! (NoOpinion), it issues no conditions, and it denies when asked to evaluate conditions. A later change
//! replaces its body with the Cedar authorizer.

use crate::conditions_aware_decision::ConditionsAwareDecision;
use crate::decision::Decision;
use crate::kubernetes::{Attributes, ConditionsData, ResourceType};

pub struct KubernetesAuthorizer {
    condition_limit: usize,
}

impl KubernetesAuthorizer {
    /// `schema_text` is a Cedar schema in the Cedar syntax, `policies` are `(id, text)` pairs,
    /// `resource_types` say which entity type describes which resource, and `condition_limit` is the
    /// greatest number of conditions of one `ConditionsMap` (128 in Kubernetes).
    pub fn new(
        _schema_text: &str,
        _policies: &[(&str, &str)],
        _resource_types: Vec<ResourceType>,
        condition_limit: usize,
    ) -> Result<Self, String> {
        Ok(Self { condition_limit })
    }

    /// The greatest number of conditions of one `ConditionsMap`.
    pub fn condition_limit(&self) -> usize {
        self.condition_limit
    }

    /// What a caller that does not ask for conditions gets.
    pub fn authorize(&self, _attributes: &Attributes) -> Decision {
        Decision::NoOpinion
    }

    /// The decision of an authorizer that can issue conditions.
    pub fn conditions_aware_authorize(&self, _attributes: &Attributes) -> ConditionsAwareDecision {
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    }

    /// Evaluates the conditions of a decision on the data of the request. Fails closed.
    pub fn evaluate_conditions(
        &self,
        _decision: &ConditionsAwareDecision,
        _conditions_data: &ConditionsData,
    ) -> Decision {
        Decision::Deny
    }
}
