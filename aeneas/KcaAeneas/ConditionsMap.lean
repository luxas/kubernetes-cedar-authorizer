import KcaAeneas.Iter
import KcaAeneas.Decision

/-!
# `KcaAeneas.ConditionsMap`: `crates/core/src/conditions_map.rs` = `K8sAuthz/Spec/ConditionsMap.lean`

`ConditionsMap::evaluate` takes `impl Fn(&Condition) -> BooleanOrError`. Aeneas turns it into a type
`T0`, an `Fn` instance and a value of `T0`; the closure is called through `inst.call`. The hypothesis
`hcall` says what the closure is: on every condition it returns (`ok`, it does not panic) a result that
stands for `evaluateConditionFn` of that condition. The theorem holds for every such closure.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

variable {ConditionsData : Type}

theorem decide_val_eq_nil {α : Type _} (v : alloc.vec.Vec α) : decide (v.val = []) = v.val.isEmpty := by
  generalize v.val = l; cases l <;> rfl

theorem conditionsMap_possibleDecisions_eq (m : conditions_map.ConditionsMap) :
    toDecisionSet <$> conditions_map.ConditionsMap.possible_decisions m =
      ok (toConditionsMap (ConditionsData := ConditionsData) m).possibleDecisions := by
  simp [conditions_map.ConditionsMap.possible_decisions, alloc.vec.Vec.is_empty, toDecisionSet,
    toConditionsMap, K8sAuthz.ConditionsMap.possibleDecisions]
  exact ⟨decide_val_eq_nil _, decide_val_eq_nil _⟩

theorem conditionsMap_failureDecision_eq (m : conditions_map.ConditionsMap) :
    toDecision <$> conditions_map.ConditionsMap.failure_decision m =
      ok (toConditionsMap (ConditionsData := ConditionsData) m).failureDecision := by
  simp only [conditions_map.ConditionsMap.failure_decision, conditions_map.ConditionsMap.possible_decisions,
    alloc.vec.Vec.is_empty, K8sAuthz.ConditionsMap.failureDecision,
    K8sAuthz.ConditionsMap.possibleDecisions, toConditionsMap]
  by_cases h : m.deny_conditions.val = [] <;> simp [h, toDecision]

theorem conditionsMap_wellFormed_eq (m : conditions_map.ConditionsMap) :
    conditions_map.ConditionsMap.well_formed m =
      ok (toConditionsMap (ConditionsData := ConditionsData) m).wellFormed := by
  simp only [conditions_map.ConditionsMap.well_formed, alloc.vec.Vec.is_empty,
    K8sAuthz.ConditionsMap.wellFormed, toConditionsMap]
  by_cases h : m.deny_conditions.val = [] <;>
    by_cases h' : m.allow_conditions.val = [] <;> simp [h, h']

/-- **`ConditionsMap::evaluate` is `ConditionsMap.evaluate`**, for every closure that stands for the
spec's `evaluateConditionFn`. -/
theorem conditionsMap_evaluate_eq {T0 : Type _}
    (inst : core.ops.function.Fn T0 conditions_map.Condition decision.BooleanOrError) (closure : T0)
    (evaluateConditionFn : K8sAuthz.Condition ConditionsData → K8sAuthz.BooleanOrError)
    (m : conditions_map.ConditionsMap)
    (hcall : ∀ c ∈ m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val,
      ∃ b, inst.call closure c = ok b ∧ toBooleanOrError b = evaluateConditionFn (toCondition c)) :
    toDecision <$> conditions_map.ConditionsMap.evaluate inst m closure =
      ok ((toConditionsMap m).evaluate evaluateConditionFn) := by
  -- the two closures of `evaluate` are the predicates of the spec, on the conditions of the map
  have fires : ∀ c ∈ m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val,
      conditions_map.ConditionsMap.evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared2ConditionBool.call_mut
      inst closure c = ok ((evaluateConditionFn (toCondition c)).isTrue ||
        (evaluateConditionFn (toCondition c)).isError, closure) := by
    intro c hc
    obtain ⟨b, hrust, hagree⟩ := hcall c hc
    simp only [conditions_map.ConditionsMap.evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared2ConditionBool.call_mut,
      conditions_map.ConditionsMap.evaluate.closure.Insts.CoreOpsFunctionFnTupleShared2ConditionBool.call,
      hrust, booleanOrError_isTrue_eq, booleanOrError_isError_eq, ← hagree]
    cases b <;> simp [toBooleanOrError, K8sAuthz.BooleanOrError.isTrue, K8sAuthz.BooleanOrError.isError]
  have allows : ∀ c ∈ m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val,
      conditions_map.ConditionsMap.evaluate.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut
      inst closure c = ok ((evaluateConditionFn (toCondition c)).isTrue, closure) := by
    intro c hc
    obtain ⟨b, hrust, hagree⟩ := hcall c hc
    simp only [conditions_map.ConditionsMap.evaluate.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut,
      hrust, booleanOrError_isTrue_eq, ← hagree]
    simp
  obtain ⟨_, hdeny⟩ := slice_iter_any_eq
    (conditions_map.ConditionsMap.evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared2ConditionBool inst)
    (alloc.vec.Vec.deref m.deny_conditions) _ closure (fun c hc => fires c (by simp_all))
  obtain ⟨_, hnoOpinion⟩ := slice_iter_any_eq
    (conditions_map.ConditionsMap.evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared2ConditionBool inst)
    (alloc.vec.Vec.deref m.no_opinion_conditions) _ closure (fun c hc => fires c (by simp_all))
  obtain ⟨_, hallow⟩ := slice_iter_any_eq
    (conditions_map.ConditionsMap.evaluate.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst)
    (alloc.vec.Vec.deref m.allow_conditions) _ closure (fun c hc => allows c (by simp_all))
  simp only [conditions_map.ConditionsMap.evaluate, slice_iter_eq]
  simp only [K8sAuthz.ConditionsMap.evaluate, toConditionsMap, List.any_map, Function.comp_def]
  simp only [Std.bind_ok, hdeny, hnoOpinion, hallow, vec_deref_val]
  generalize (m.deny_conditions.val.any fun x =>
    (evaluateConditionFn (toCondition x)).isTrue || (evaluateConditionFn (toCondition x)).isError) = A
  generalize (m.no_opinion_conditions.val.any fun x =>
    (evaluateConditionFn (toCondition x)).isTrue || (evaluateConditionFn (toCondition x)).isError) = B
  generalize (m.allow_conditions.val.any fun x => (evaluateConditionFn (toCondition x)).isTrue) = C
  cases A <;> cases B <;> cases C <;> simp [toDecision]

end KcaAeneas
