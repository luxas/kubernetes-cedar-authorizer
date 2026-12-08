import Demo.Proofs.ConditionsMap
/-! Completeness audit: one line per statement in `Demo/Spec`. Fails to compile if a statement has
no proof of exactly that type. -/
namespace Demo
example : ConditionsMap.EvaluateNeAllow := @ConditionsMap.evaluate_ne_allow
example : ConditionsMap.EvaluatePossible := @ConditionsMap.evaluate_possible
example : ConditionsMap.EvaluateEmpty := @ConditionsMap.evaluate_empty
end Demo
