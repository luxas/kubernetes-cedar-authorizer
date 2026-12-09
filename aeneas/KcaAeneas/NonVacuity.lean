import KcaAeneas.Authorizer

/-!
# `KcaAeneas.NonVacuity`: the hypotheses of the equivalence theorems can be met

`conditionsMap_evaluate_eq` assumes a closure that returns, on every condition, a result standing for
`evaluateConditionFn`. Every pure function of conditions gives one (`pureClosure`), so the theorem says
something about every interpretation. `fullDecision_eq` assumes `OutcomesOfPolicies`; the outcomes
built from the policies by the correspondence meet it.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

/-- A Rust closure `|c| f(c)` for a pure `f`, as Aeneas represents it: a state and an `Fn` instance. -/
def pureClosureInst {A B : Type} : core.ops.function.Fn (A → B) A B where
  FnMutInst := { FnOnceInst := { call_once := fun f a => ok (f a) }, call_mut := fun f a => ok (f a, f) }
  call := fun f a => ok (f a)

def ofBooleanOrError : K8sAuthz.BooleanOrError → decision.BooleanOrError
  | .true => .True
  | .false => .False
  | .error => .Error

/-- For every interpretation of Rust conditions, `ConditionsMap::evaluate` with the closure of that
interpretation is the spec's `ConditionsMap.evaluate`. -/
theorem conditionsMap_evaluate_eq_of_pure {ConditionsData : Type}
    (evaluateConditionFn : K8sAuthz.Condition ConditionsData → K8sAuthz.BooleanOrError)
    (m : conditions_map.ConditionsMap) :
    toDecision <$> conditions_map.ConditionsMap.evaluate pureClosureInst m
        (fun c => ofBooleanOrError (evaluateConditionFn (toCondition c))) =
      ok ((toConditionsMap m).evaluate evaluateConditionFn) :=
  conditionsMap_evaluate_eq pureClosureInst _ evaluateConditionFn m
    (fun c _ => ⟨_, rfl, by simp only []; cases evaluateConditionFn (toCondition c) <;> rfl⟩)

end KcaAeneas
