//! `Condition`, `ConditionsMap`, what a map evaluates to, and its partial evaluation.
//!
//! Lean: `K8sAuthz/Spec/ConditionsMap.lean` and the map part of `K8sAuthz/Spec/Evaluate.lean`.
//! Go: `pkg/authorization/authorizer/interfaces.go` (`Condition`), `conditionsmap.go`, `evaluate.go`.
//!
//! A `ConditionsMap` is data: three lists of conditions, one per effect. What its conditions mean is
//! not part of it: the authorizer that issued the map says so, through a function from conditions to
//! `BooleanOrError`.

use crate::conditions_aware_decision::ConditionsAwareDecision;
use crate::decision::{BooleanOrError, ConditionEvaluationResult, Decision, DecisionSet};

/// Go `Condition` as data. Lean `Condition`, without its `evaluate` field: a condition of the Cedar
/// authorizer never carries an evaluate function (`ConditionOfCarriesPolicy`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub id: String,
    pub r#type: String,
    pub condition: String,
    pub description: String,
}

/// Go `ConditionsMap` (`conditionsmap.go`). Lean `ConditionsMap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionsMap {
    pub deny_conditions: Vec<Condition>,
    pub no_opinion_conditions: Vec<Condition>,
    pub allow_conditions: Vec<Condition>,
}

impl ConditionsMap {
    /// All conditions, in evaluation order. Lean `ConditionsMap.all`.
    pub fn all(&self) -> Vec<&Condition> {
        self.deny_conditions
            .iter()
            .chain(self.no_opinion_conditions.iter())
            .chain(self.allow_conditions.iter())
            .collect()
    }

    /// Go `ConditionsMap.PossibleDecisions`: NoOpinion always, Allow if there is an Allow condition,
    /// Deny if there is a Deny condition. Lean `ConditionsMap.possibleDecisions`.
    pub fn possible_decisions(&self) -> DecisionSet {
        DecisionSet {
            allow: !self.allow_conditions.is_empty(),
            deny: !self.deny_conditions.is_empty(),
            no_opinion: true,
        }
    }

    /// Go `ConditionsMap.FailureDecision`. Lean `ConditionsMap.failureDecision`.
    pub fn failure_decision(&self) -> Decision {
        if self.possible_decisions().deny {
            Decision::Deny
        } else {
            Decision::NoOpinion
        }
    }

    /// Not NoOpinion-only. Lean `ConditionsMap.wellFormed`.
    pub fn well_formed(&self) -> bool {
        !self.deny_conditions.is_empty() || !self.allow_conditions.is_empty()
    }

    /// **The meaning of a map** under what its issuer says about each condition. Deny > NoOpinion >
    /// Allow, and within one effect true > error > false: a Deny condition that is true or fails to
    /// evaluate denies; otherwise a NoOpinion condition that is true or fails gives NoOpinion;
    /// otherwise a true Allow condition allows; otherwise NoOpinion. Lean `ConditionsMap.evaluate`.
    pub fn evaluate(&self, evaluate_condition_fn: impl Fn(&Condition) -> BooleanOrError) -> Decision {
        let fires = |c: &Condition| {
            let result = evaluate_condition_fn(c);
            result.is_true() || result.is_error()
        };
        if self.deny_conditions.iter().any(fires) {
            Decision::Deny
        } else if self.no_opinion_conditions.iter().any(fires) {
            Decision::NoOpinion
        } else if self.allow_conditions.iter().any(|c| evaluate_condition_fn(c).is_true()) {
            Decision::Allow
        } else {
            Decision::NoOpinion
        }
    }

    /// Partial evaluation of a map: the decision of Lean `ConditionsMap.partiallyEvaluateWithErrorCount`.
    ///
    /// Deny > NoOpinion > Allow. For Deny and NoOpinion conditions: true > error > unevaluatable >
    /// false, so an error decides at once. For Allow conditions: true > unevaluatable > error > false.
    /// A map is returned when the deciding effect still has unevaluatable conditions: it keeps those
    /// (and, for Allow, the errored ones) and the lists of the later effects.
    ///
    /// This is the spec's rule, which differs from Go's in the Allow effect (finding GO-1): an
    /// unevaluatable Allow condition takes precedence over an error.
    pub fn partially_evaluate(
        &self,
        maybe_evaluate_condition_func: impl Fn(&Condition) -> ConditionEvaluationResult,
    ) -> ConditionsAwareDecision {
        if self.deny_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_true()) {
            ConditionsAwareDecision::Unconditional(Decision::Deny)
        } else if self.deny_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_error()) {
            ConditionsAwareDecision::Unconditional(Decision::Deny)
        } else if self.deny_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_unevaluatable()) {
            ConditionsAwareDecision::of_conditions_map(ConditionsMap {
                deny_conditions: keep_conditions(&self.deny_conditions, &maybe_evaluate_condition_func, |r| r.is_unevaluatable()),
                no_opinion_conditions: self.no_opinion_conditions.clone(),
                allow_conditions: self.allow_conditions.clone(),
            })
        } else if self.no_opinion_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_true()) {
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        } else if self.no_opinion_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_error()) {
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        } else if self.no_opinion_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_unevaluatable()) {
            ConditionsAwareDecision::of_conditions_map(ConditionsMap {
                deny_conditions: vec![],
                no_opinion_conditions: keep_conditions(&self.no_opinion_conditions, &maybe_evaluate_condition_func, |r| r.is_unevaluatable()),
                allow_conditions: self.allow_conditions.clone(),
            })
        } else if self.allow_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_true()) {
            ConditionsAwareDecision::Unconditional(Decision::Allow)
        } else if self.allow_conditions.iter().any(|c| maybe_evaluate_condition_func(c).is_unevaluatable()) {
            ConditionsAwareDecision::of_conditions_map(ConditionsMap {
                deny_conditions: vec![],
                no_opinion_conditions: vec![],
                allow_conditions: keep_conditions(&self.allow_conditions, &maybe_evaluate_condition_func, |r| r.is_unevaluatable() || r.is_error()),
            })
        } else {
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        }
    }
}

/// The conditions whose result `keep` accepts, in order. A function with a loop, not a closure taking
/// `&dyn Fn` over `filter().cloned().collect()`: Aeneas translates neither a closure whose argument is a
/// trait object nor those iterator adapters.
fn keep_conditions<F: Fn(&Condition) -> ConditionEvaluationResult>(
    conditions: &[Condition],
    result: &F,
    keep: impl Fn(ConditionEvaluationResult) -> bool,
) -> Vec<Condition> {
    let mut kept = Vec::new();
    for c in conditions {
        if keep((*result)(c)) {
            kept.push(c.clone());
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use ConditionEvaluationResult as R;

    fn condition(id: &str) -> Condition {
        Condition { id: id.into(), r#type: "t".into(), condition: String::new(), description: String::new() }
    }

    fn map(deny: &[&str], no_opinion: &[&str], allow: &[&str]) -> ConditionsMap {
        let list = |ids: &[&str]| ids.iter().map(|id| condition(id)).collect();
        ConditionsMap { deny_conditions: list(deny), no_opinion_conditions: list(no_opinion), allow_conditions: list(allow) }
    }

    /// The result is the first letter of the id: t, f, e, u.
    fn by_letter(c: &Condition) -> R {
        match c.id.chars().next() {
            Some('t') => R::True,
            Some('f') => R::False,
            Some('e') => R::Error,
            _ => R::Unevaluatable,
        }
    }

    fn boolean_by_letter(c: &Condition) -> BooleanOrError {
        match c.id.chars().next() {
            Some('t') => BooleanOrError::True,
            Some('e') => BooleanOrError::Error,
            _ => BooleanOrError::False,
        }
    }

    fn ids(conditions: &[Condition]) -> Vec<&str> {
        conditions.iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn evaluate_deny_condition_that_errors_denies() {
        assert_eq!(map(&["e1"], &[], &["t1"]).evaluate(boolean_by_letter), Decision::Deny);
        assert_eq!(map(&["t1"], &[], &["t2"]).evaluate(boolean_by_letter), Decision::Deny);
        assert_eq!(map(&["f1"], &[], &["t2"]).evaluate(boolean_by_letter), Decision::Allow);
    }

    #[test]
    fn evaluate_allow_condition_that_errors_never_allows() {
        assert_eq!(map(&[], &[], &["e1"]).evaluate(boolean_by_letter), Decision::NoOpinion);
        assert_eq!(map(&[], &[], &["e1", "t2"]).evaluate(boolean_by_letter), Decision::Allow);
        assert_eq!(map(&[], &["e1"], &["t2"]).evaluate(boolean_by_letter), Decision::NoOpinion);
        assert_eq!(map(&[], &[], &[]).evaluate(boolean_by_letter), Decision::NoOpinion);
    }

    #[test]
    fn possible_decisions_and_failure_decision() {
        let m = map(&["u1"], &[], &[]);
        assert_eq!(m.failure_decision(), Decision::Deny);
        assert!(m.possible_decisions().has(Decision::Deny) && !m.possible_decisions().has(Decision::Allow));
        let m = map(&[], &[], &["u1"]);
        assert_eq!(m.failure_decision(), Decision::NoOpinion);
        assert!(m.well_formed() && !map(&[], &["u1"], &[]).well_formed());
        assert_eq!(map(&["a"], &["b"], &["c"]).all().len(), 3);
    }

    #[test]
    fn partially_evaluate_decides_early_on_deny() {
        // a true or errored Deny condition gives Deny at once, whatever is still unevaluatable
        for first in ["t1", "e1"] {
            assert_eq!(
                map(&["u0", first], &["u2"], &["u3"]).partially_evaluate(by_letter),
                ConditionsAwareDecision::Unconditional(Decision::Deny)
            );
        }
    }

    #[test]
    fn partially_evaluate_keeps_unevaluatable_deny_conditions_and_later_lists() {
        match map(&["f0", "u1"], &["t2"], &["e3", "t4"]).partially_evaluate(by_letter) {
            ConditionsAwareDecision::ConditionsMap(m) => {
                assert_eq!(ids(&m.deny_conditions), ["u1"]);
                assert_eq!(ids(&m.no_opinion_conditions), ["t2"]);
                assert_eq!(ids(&m.allow_conditions), ["e3", "t4"]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn partially_evaluate_allow_effect_unevaluatable_beats_error() {
        // true > unevaluatable > error > false: the errored Allow condition stays in the map
        match map(&["f0"], &[], &["e1", "u2", "f3"]).partially_evaluate(by_letter) {
            ConditionsAwareDecision::ConditionsMap(m) => {
                assert!(m.deny_conditions.is_empty() && m.no_opinion_conditions.is_empty());
                assert_eq!(ids(&m.allow_conditions), ["e1", "u2"]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            map(&[], &[], &["e1", "t2", "u3"]).partially_evaluate(by_letter),
            ConditionsAwareDecision::Unconditional(Decision::Allow)
        );
        assert_eq!(
            map(&[], &[], &["e1", "f2"]).partially_evaluate(by_letter),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        );
    }

    #[test]
    fn partially_evaluate_no_opinion_effect() {
        assert_eq!(
            map(&["f0"], &["e1"], &["t2"]).partially_evaluate(by_letter),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        );
        // an unevaluatable NoOpinion condition and no Allow condition: the map is NoOpinion-only
        assert_eq!(
            map(&[], &["u1"], &[]).partially_evaluate(by_letter),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        );
        match map(&[], &["u1", "f2"], &["u3"]).partially_evaluate(by_letter) {
            ConditionsAwareDecision::ConditionsMap(m) => {
                assert_eq!(ids(&m.no_opinion_conditions), ["u1"]);
                assert_eq!(ids(&m.allow_conditions), ["u3"]);
            }
            other => panic!("{other:?}"),
        }
    }
}
