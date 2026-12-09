import KcaAeneas.Correspondence

/-!
# `KcaAeneas.Decision`: `crates/core/src/decision.rs` = `K8sAuthz/Spec/Decision.lean`

Each theorem: the extracted Rust function returns `ok` (no panic) and its result stands for the
spec function's result on the arguments the Rust arguments stand for.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

/-- Unfold the extracted function and the correspondence, then compute. -/
macro "rust_spec" : tactic => `(tactic| first
  | rfl
  | simp [decision.DecisionSet.has, decision.DecisionSet.singleton, decision.DecisionSet.union,
      decision.DecisionSet.empty, decision.BooleanOrError.to_condition_evaluation_result,
      toDecisionSet, toDecision, toBooleanOrError, toConditionEvaluationResult,
      K8sAuthz.DecisionSet.singleton, K8sAuthz.DecisionSet.union, K8sAuthz.DecisionSet.empty,
      K8sAuthz.BooleanOrError.toConditionEvaluationResult]
    <;> rfl)

theorem decisionSet_has_eq (s : decision.DecisionSet) (d : decision.Decision) :
    decision.DecisionSet.has s d = ok ((toDecisionSet s).has (toDecision d)) := by
  cases d <;> rust_spec

theorem decisionSet_singleton_eq (d : decision.Decision) :
    toDecisionSet <$> decision.DecisionSet.singleton d = ok (K8sAuthz.DecisionSet.singleton (toDecision d)) := by
  cases d <;> rust_spec

theorem decisionSet_union_eq (s t : decision.DecisionSet) :
    toDecisionSet <$> decision.DecisionSet.union s t = ok ((toDecisionSet s).union (toDecisionSet t)) := by
  rcases s with ⟨a, d, n⟩
  rcases t with ⟨a', d', n'⟩
  cases a <;> cases d <;> cases n <;> cases a' <;> cases d' <;> cases n' <;>
    simp [decision.DecisionSet.union, toDecisionSet, K8sAuthz.DecisionSet.union]

theorem decisionSet_empty_eq :
    toDecisionSet <$> decision.DecisionSet.empty = ok K8sAuthz.DecisionSet.empty := by
  rust_spec

theorem booleanOrError_isTrue_eq (b : decision.BooleanOrError) :
    decision.BooleanOrError.is_true b = ok (toBooleanOrError b).isTrue := by
  cases b <;> rust_spec

theorem booleanOrError_isError_eq (b : decision.BooleanOrError) :
    decision.BooleanOrError.is_error b = ok (toBooleanOrError b).isError := by
  cases b <;> rust_spec

theorem booleanOrError_toConditionEvaluationResult_eq (b : decision.BooleanOrError) :
    toConditionEvaluationResult <$> decision.BooleanOrError.to_condition_evaluation_result b =
      ok (toBooleanOrError b).toConditionEvaluationResult := by
  cases b <;> rust_spec

theorem conditionEvaluationResult_isTrue_eq (r : decision.ConditionEvaluationResult) :
    decision.ConditionEvaluationResult.is_true r = ok (toConditionEvaluationResult r).isTrue := by
  cases r <;> rust_spec

theorem conditionEvaluationResult_isError_eq (r : decision.ConditionEvaluationResult) :
    decision.ConditionEvaluationResult.is_error r = ok (toConditionEvaluationResult r).isError := by
  cases r <;> rust_spec

theorem conditionEvaluationResult_isUnevaluatable_eq (r : decision.ConditionEvaluationResult) :
    decision.ConditionEvaluationResult.is_unevaluatable r = ok (toConditionEvaluationResult r).isUnevaluatable := by
  cases r <;> rust_spec

end KcaAeneas
