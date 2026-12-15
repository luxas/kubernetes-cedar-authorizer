//! The decision an authorizer returns.
//!
//! Go: `pkg/authorization/authorizer/conditions.go`
//! (`ConditionsAwareDecision`), `conditionsunion.go`.
//!
//! The Cedar authorizer never issues a `Union`. The variant is here because `evaluate_conditions` and
//! `fold_down` have a branch for every decision. The union builder and the partial evaluation of a
//! union are not ported.

use crate::conditions_map::ConditionsMap;
use crate::decision::{Decision, DecisionSet};

/// Go `ConditionsAwareDecision` (`conditions.go`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionsAwareDecision {
    /// Allow, Deny or NoOpinion.
    Unconditional(Decision),
    /// A map of conditions.
    ConditionsMap(ConditionsMap),
    /// Named sub-decisions, in order.
    Union(Vec<(String, ConditionsAwareDecision)>),
}

impl ConditionsAwareDecision {
    /// Go `IsUnconditional`.
    pub fn is_unconditional(&self) -> bool {
        matches!(self, ConditionsAwareDecision::Unconditional(_))
    }

    /// A map without Deny and without Allow conditions is an unconditional NoOpinion; any other map is
    /// the decision as it is.
    pub fn of_conditions_map(conditions_map: ConditionsMap) -> ConditionsAwareDecision {
        if conditions_map.well_formed() {
            ConditionsAwareDecision::ConditionsMap(conditions_map)
        } else {
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        }
    }

    /// Go `PossibleDecisions`. A union can give what its children can give, and NoOpinion only if no
    /// child contains an unconditional Allow or Deny.
    pub fn possible_decisions(&self) -> DecisionSet {
        match self {
            ConditionsAwareDecision::Unconditional(decision) => DecisionSet::singleton(*decision),
            ConditionsAwareDecision::ConditionsMap(conditions_map) => {
                conditions_map.possible_decisions()
            }
            ConditionsAwareDecision::Union(inner) => {
                let children = inner.iter().fold(DecisionSet::empty(), |set, (_, child)| {
                    set.union(&child.possible_decisions())
                });
                DecisionSet {
                    allow: children.allow,
                    deny: children.deny,
                    no_opinion: !inner
                        .iter()
                        .any(|(_, child)| child.contains_unconditional_allow_or_deny()),
                }
            }
        }
    }

    /// Go `ContainsUnconditionalAllowOrDeny`.
    pub fn contains_unconditional_allow_or_deny(&self) -> bool {
        match self {
            ConditionsAwareDecision::Unconditional(decision) => *decision != Decision::NoOpinion,
            ConditionsAwareDecision::ConditionsMap(_) => false,
            ConditionsAwareDecision::Union(inner) => inner
                .iter()
                .any(|(_, child)| child.contains_unconditional_allow_or_deny()),
        }
    }

    /// Go `FailureDecision`: what a conditional decision becomes when it cannot be evaluated. Deny if
    /// Deny is possible, otherwise NoOpinion.
    pub fn failure_decision(&self) -> Decision {
        if self.possible_decisions().deny {
            Decision::Deny
        } else {
            Decision::NoOpinion
        }
    }

    /// What a caller that does not understand conditions gets: the decision itself if it is
    /// unconditional, otherwise the failure decision.
    pub fn fold_down(&self) -> Decision {
        match self {
            ConditionsAwareDecision::Unconditional(decision) => *decision,
            other => other.failure_decision(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conditions_map::Condition;

    fn condition(id: &str) -> Condition {
        Condition {
            id: id.into(),
            r#type: "t".into(),
            condition: String::new(),
            description: String::new(),
        }
    }

    fn map(deny: usize, allow: usize) -> ConditionsMap {
        ConditionsMap {
            deny_conditions: (0..deny).map(|i| condition(&format!("d{i}"))).collect(),
            no_opinion_conditions: vec![],
            allow_conditions: (0..allow).map(|i| condition(&format!("a{i}"))).collect(),
        }
    }

    #[test]
    fn unconditional_failure_decision_is_never_allow() {
        let allow = ConditionsAwareDecision::Unconditional(Decision::Allow);
        assert_eq!(allow.failure_decision(), Decision::NoOpinion);
        assert_eq!(allow.fold_down(), Decision::Allow);
        let deny = ConditionsAwareDecision::Unconditional(Decision::Deny);
        assert_eq!(deny.failure_decision(), Decision::Deny);
        assert!(allow.is_unconditional() && allow.contains_unconditional_allow_or_deny());
        assert!(!ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
            .contains_unconditional_allow_or_deny());
    }

    #[test]
    fn conditions_map_folds_down_to_its_failure_decision() {
        let with_deny = ConditionsAwareDecision::ConditionsMap(map(1, 1));
        assert_eq!(with_deny.fold_down(), Decision::Deny);
        assert!(!with_deny.is_unconditional());
        let allow_only = ConditionsAwareDecision::ConditionsMap(map(0, 1));
        assert_eq!(allow_only.fold_down(), Decision::NoOpinion);
    }

    #[test]
    fn of_conditions_map_without_deny_and_allow_is_no_opinion() {
        assert_eq!(
            ConditionsAwareDecision::of_conditions_map(map(0, 0)),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        );
        assert_eq!(
            ConditionsAwareDecision::of_conditions_map(map(0, 1)),
            ConditionsAwareDecision::ConditionsMap(map(0, 1))
        );
    }
    #[test]
    fn a_union_of_one_unconditional_child_has_that_childs_possible_decisions() {
        let allow = ConditionsAwareDecision::Union(vec![(
            "a".into(),
            ConditionsAwareDecision::Unconditional(Decision::Allow),
        )]);
        assert!(allow.possible_decisions().allow && !allow.possible_decisions().deny);
        assert_eq!(allow.failure_decision(), Decision::NoOpinion);
        let deny = ConditionsAwareDecision::Union(vec![(
            "a".into(),
            ConditionsAwareDecision::Unconditional(Decision::Deny),
        )]);
        assert!(deny.possible_decisions().deny && !deny.possible_decisions().allow);
        assert_eq!(deny.failure_decision(), Decision::Deny);
    }

    #[test]
    fn union_possible_decisions() {
        let union = ConditionsAwareDecision::Union(vec![
            (
                "a".into(),
                ConditionsAwareDecision::ConditionsMap(map(1, 0)),
            ),
            (
                "b".into(),
                ConditionsAwareDecision::Unconditional(Decision::Allow),
            ),
        ]);
        let possible = union.possible_decisions();
        // the unconditional Allow of the second child takes NoOpinion away
        assert!(possible.allow && possible.deny && !possible.no_opinion);
        assert_eq!(union.failure_decision(), Decision::Deny);
        assert_eq!(union.fold_down(), Decision::Deny);
        let empty = ConditionsAwareDecision::Union(vec![]);
        assert_eq!(
            empty.possible_decisions(),
            DecisionSet {
                allow: false,
                deny: false,
                no_opinion: true
            }
        );
        assert_eq!(empty.failure_decision(), Decision::NoOpinion);
    }
}
