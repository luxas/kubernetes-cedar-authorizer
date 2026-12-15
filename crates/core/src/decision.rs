//! Decisions, sets of decisions, results of evaluating a condition.
//!
//! Go: `pkg/authorization/authorizer/interfaces.go`
//! (`Decision`, `EvaluateConditionFunc`), `evaluate.go` (`ConditionEvaluationResult`).

/// Go `authorizer.Decision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decision {
    Allow,
    Deny,
    NoOpinion,
}

/// A set of decisions, the type of Go `PossibleDecisions()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionSet {
    pub allow: bool,
    pub deny: bool,
    pub no_opinion: bool,
}

impl DecisionSet {
    /// Whether the set holds the decision.
    pub fn has(&self, decision: Decision) -> bool {
        match decision {
            Decision::Allow => self.allow,
            Decision::Deny => self.deny,
            Decision::NoOpinion => self.no_opinion,
        }
    }

    /// The set that holds only the decision.
    pub fn singleton(decision: Decision) -> DecisionSet {
        match decision {
            Decision::Allow => DecisionSet {
                allow: true,
                deny: false,
                no_opinion: false,
            },
            Decision::Deny => DecisionSet {
                allow: false,
                deny: true,
                no_opinion: false,
            },
            Decision::NoOpinion => DecisionSet {
                allow: false,
                deny: false,
                no_opinion: true,
            },
        }
    }

    /// The decisions of either set.
    pub fn union(&self, other: &DecisionSet) -> DecisionSet {
        DecisionSet {
            allow: self.allow || other.allow,
            deny: self.deny || other.deny,
            no_opinion: self.no_opinion || other.no_opinion,
        }
    }

    /// The set that holds no decision.
    pub fn empty() -> DecisionSet {
        DecisionSet {
            allow: false,
            deny: false,
            no_opinion: false,
        }
    }
}

/// Go `ConditionEvaluationResult` (`evaluate.go`), four variants: the condition evaluated to true or
/// to false, evaluating it failed, or it cannot be evaluated here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionEvaluationResult {
    True,
    False,
    Error,
    Unevaluatable,
}

impl ConditionEvaluationResult {
    pub fn is_true(&self) -> bool {
        matches!(self, ConditionEvaluationResult::True)
    }
    pub fn is_error(&self) -> bool {
        matches!(self, ConditionEvaluationResult::Error)
    }
    pub fn is_unevaluatable(&self) -> bool {
        matches!(self, ConditionEvaluationResult::Unevaluatable)
    }
}

/// What Go `EvaluateConditionFunc` returns, `(bool, error)`: three variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOrError {
    True,
    False,
    Error,
}

impl BooleanOrError {
    pub fn is_true(&self) -> bool {
        matches!(self, BooleanOrError::True)
    }
    pub fn is_error(&self) -> bool {
        matches!(self, BooleanOrError::Error)
    }
    /// The same answer as a condition evaluation result: true, false or error.
    pub fn to_condition_evaluation_result(&self) -> ConditionEvaluationResult {
        match self {
            BooleanOrError::True => ConditionEvaluationResult::True,
            BooleanOrError::False => ConditionEvaluationResult::False,
            BooleanOrError::Error => ConditionEvaluationResult::Error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_set_has_singleton_union() {
        for decision in [Decision::Allow, Decision::Deny, Decision::NoOpinion] {
            let set = DecisionSet::singleton(decision);
            for other in [Decision::Allow, Decision::Deny, Decision::NoOpinion] {
                assert_eq!(set.has(other), decision == other);
                assert!(!DecisionSet::empty().has(other));
            }
        }
        let both =
            DecisionSet::singleton(Decision::Allow).union(&DecisionSet::singleton(Decision::Deny));
        assert!(
            both.has(Decision::Allow) && both.has(Decision::Deny) && !both.has(Decision::NoOpinion)
        );
    }

    #[test]
    fn decision_set_union_keeps_no_opinion_of_either_side() {
        let union = DecisionSet::singleton(Decision::NoOpinion)
            .union(&DecisionSet::singleton(Decision::Allow));
        assert!(union.has(Decision::NoOpinion) && union.has(Decision::Allow));
        assert!(DecisionSet::singleton(Decision::Allow)
            .union(&DecisionSet::singleton(Decision::NoOpinion))
            .has(Decision::NoOpinion));
    }

    #[test]
    fn outcome_to_condition_evaluation_result() {
        assert_eq!(
            BooleanOrError::True.to_condition_evaluation_result(),
            ConditionEvaluationResult::True
        );
        assert_eq!(
            BooleanOrError::False.to_condition_evaluation_result(),
            ConditionEvaluationResult::False
        );
        assert_eq!(
            BooleanOrError::Error.to_condition_evaluation_result(),
            ConditionEvaluationResult::Error
        );
        assert!(ConditionEvaluationResult::Unevaluatable.is_unevaluatable());
        assert!(
            !ConditionEvaluationResult::Error.is_true()
                && ConditionEvaluationResult::Error.is_error()
        );
    }
}
