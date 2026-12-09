import KcaAeneas.ConditionsAwareDecision
import K8sAuthz.Spec.Evaluate

/-!
# `KcaAeneas.PartiallyEvaluate`: `ConditionsMap::partially_evaluate` = `ConditionsMap.partiallyEvaluate`

The spec's partial evaluation of a map (`K8sAuthz/Spec/Evaluate.lean`, the fixed Allow-phase rule of
GO-1): Deny > NoOpinion > Allow; for Deny and NoOpinion conditions true > error > unevaluatable; for
Allow conditions true > unevaluatable > error; a map is returned with the conditions still open.
As for `evaluate`, the closure `maybe_evaluate_condition_func` is any closure that returns, on each
condition of the map, a result standing for `maybeEvaluateConditionFunc` of that condition.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

variable {ConditionsData : Type}

theorem condition_clone_eq (c : conditions_map.Condition) :
    conditions_map.Condition.Insts.CoreCloneClone.clone c = ok c := by
  simp [conditions_map.Condition.Insts.CoreCloneClone.clone, alloc.string.String.Insts.CoreCloneClone.clone]

theorem conditions_clone_eq (v : alloc.vec.Vec conditions_map.Condition) :
    alloc.vec.CloneVec.clone conditions_map.Condition.Insts.CoreCloneClone v = ok v := by
  obtain ⟨s, hs, hseq⟩ := exists_ok_of_spec
    (Slice.clone_spec (clone := conditions_map.Condition.Insts.CoreCloneClone.clone) (s := v.slice)
      (fun x _ => condition_clone_eq x))
  simp [alloc.vec.CloneVec.clone, hs, ← hseq]

/-- One step of the loop of `keep_conditions`, the recursive call kept folded. -/
theorem keepConditionsLoop_unfold {F T1 : Type _}
    (instF : core.ops.function.Fn F conditions_map.Condition decision.ConditionEvaluationResult)
    (instK : core.ops.function.Fn T1 decision.ConditionEvaluationResult Bool)
    (it : core.slice.iter.Iter conditions_map.Condition) (result : F) (keep : T1)
    (kept : alloc.vec.Vec conditions_map.Condition) :
    conditions_map.keep_conditions_loop instF instK it result keep kept =
      Std.bind (conditions_map.keep_conditions_loop.body instF instK result keep it kept) (fun r =>
        match r with
        | ControlFlow.cont (it', kept') => conditions_map.keep_conditions_loop instF instK it' result keep kept'
        | ControlFlow.done y => ok y) := by
  rw [conditions_map.keep_conditions_loop, Std.loop]
  simp only [Std.uncurry_apply_pair]
  congr 1
  funext r
  rcases r with ⟨it', kept'⟩ | y
  · simp only [conditions_map.keep_conditions_loop, Std.uncurry_apply_pair]
  · rfl

/-- The loop of `keep_conditions`: from index `i` on, it appends the kept conditions to `kept`. -/
theorem keepConditionsLoop_eq {F T1 : Type _}
    (instF : core.ops.function.Fn F conditions_map.Condition decision.ConditionEvaluationResult)
    (instK : core.ops.function.Fn T1 decision.ConditionEvaluationResult Bool)
    (s : Slice conditions_map.Condition) (result : F) (keep : T1)
    (r : conditions_map.Condition → decision.ConditionEvaluationResult) (k : decision.ConditionEvaluationResult → Bool)
    (hr : ∀ c ∈ s.val, instF.call result c = ok (r c)) (hk : ∀ v, instK.call keep v = ok (k v)) :
    ∀ (l : List conditions_map.Condition) (i : Nat) (kept : alloc.vec.Vec conditions_map.Condition),
      s.val.drop i = l → kept.val.length ≤ i →
      ∃ v, conditions_map.keep_conditions_loop instF instK ⟨s, i⟩ result keep kept = ok v ∧
        v.val = kept.val ++ l.filter (fun c => k (r c)) := by
  intro l
  induction l with
  | nil =>
    intro i kept hdrop _
    have hge : s.val.length ≤ i := List.drop_eq_nil_iff.mp hdrop
    refine ⟨kept, ?_, by simp⟩
    rw [keepConditionsLoop_unfold]
    have : ¬ i < s.length := by simp [Slice.length]; omega
    simp [conditions_map.keep_conditions_loop.body, core.slice.iter.IteratorSliceIter.next, this]
  | cons c rest ih =>
    intro i kept hdrop hkept
    have hlt : i < s.val.length := by
      by_contra hge
      rw [List.drop_eq_nil_of_le (by omega)] at hdrop
      cases hdrop
    have hget : s.val[i] = c := by
      have := congrArg List.head? hdrop
      simp [List.head?_drop, List.getElem?_eq_getElem hlt] at this
      exact this
    have hrest : s.val.drop (i + 1) = rest := by
      have := congrArg List.tail hdrop
      simpa [List.tail_drop] using this
    have hmem : c ∈ s.val := hget ▸ List.getElem_mem hlt
    rw [keepConditionsLoop_unfold]
    have hnext : core.slice.iter.IteratorSliceIter.next (⟨s, i⟩ : core.slice.iter.Iter conditions_map.Condition) =
        ok (some c, ⟨s, i + 1⟩) := by
      simp [core.slice.iter.IteratorSliceIter.next, hlt, ← hget]
      rfl
    simp only [conditions_map.keep_conditions_loop.body, hnext, Std.bind_ok, Std.uncurry_apply_pair,
      hr c hmem, hk]
    cases hkc : k (r c)
    · simp only [Bool.false_eq_true, ite_false, Std.bind_ok]
      obtain ⟨v, hv, hvval⟩ := ih (i + 1) kept hrest (by omega)
      exact ⟨v, hv, by simp [hvval, hkc]⟩
    · have hpush : kept.val.length + 1 ≤ Usize.max := by
        have := s.property; omega
      have hp : alloc.vec.Vec.push kept c = ok (alloc.vec.Vec.from (kept.val ++ [c]) (by simp; omega)) := by
        simp [alloc.vec.Vec.push, hpush]
      simp only [ite_true, condition_clone_eq, Std.bind_ok, hp]
      obtain ⟨v, hv, hvval⟩ := ih (i + 1) (alloc.vec.Vec.from (kept.val ++ [c]) (by simp; omega)) hrest
        (by simp; omega)
      exact ⟨v, hv, by simp [hvval, hkc]⟩

theorem keepConditions_eq {F T1 : Type _}
    (instF : core.ops.function.Fn F conditions_map.Condition decision.ConditionEvaluationResult)
    (instK : core.ops.function.Fn T1 decision.ConditionEvaluationResult Bool)
    (s : Slice conditions_map.Condition) (result : F) (keep : T1)
    (r : conditions_map.Condition → decision.ConditionEvaluationResult) (k : decision.ConditionEvaluationResult → Bool)
    (hr : ∀ c ∈ s.val, instF.call result c = ok (r c)) (hk : ∀ v, instK.call keep v = ok (k v)) :
    ∃ v, conditions_map.keep_conditions instF instK s result keep = ok v ∧
      v.val = s.val.filter (fun c => k (r c)) := by
  obtain ⟨v, hv, hvval⟩ := keepConditionsLoop_eq instF instK s result keep r k hr hk s.val 0
    (alloc.vec.Vec.new _) (by simp) (by simp)
  exact ⟨v, by simpa [conditions_map.keep_conditions,
    SharedSlice.Insts.CoreIterTraitsCollectIntoIteratorSharedIter.into_iter] using hv, by simpa using hvval⟩

theorem ofConditionsMap_eq (m : conditions_map.ConditionsMap) :
    toConditionsAwareDecision <$> conditions_aware_decision.ConditionsAwareDecision.of_conditions_map m =
      ok (K8sAuthz.ConditionsAwareDecision.ofConditionsMap (toConditionsMap (ConditionsData := ConditionsData) m)) := by
  simp only [conditions_aware_decision.ConditionsAwareDecision.of_conditions_map,
    conditionsMap_wellFormed_eq (ConditionsData := ConditionsData), Std.bind_ok,
    K8sAuthz.ConditionsAwareDecision.ofConditionsMap]
  cases (toConditionsMap (ConditionsData := ConditionsData) m).wellFormed <;> simp [toConditionsAwareDecision, toDecision]

/-- The conditions kept by a `keep_conditions` call of `partially_evaluate`, read as spec conditions:
the spec's filter of the spec conditions. -/
theorem keptConditions_eq (s : Slice conditions_map.Condition) (all : List conditions_map.Condition)
    (hs : ∀ c ∈ s.val, c ∈ all)
    (rust : conditions_map.Condition → decision.ConditionEvaluationResult)
    (maybeEvaluateConditionFunc : K8sAuthz.Condition ConditionsData → K8sAuthz.ConditionEvaluationResult)
    (hagree : ∀ c ∈ all, toConditionEvaluationResult (rust c) = maybeEvaluateConditionFunc (toCondition c))
    (k : K8sAuthz.ConditionEvaluationResult → Bool) (v : alloc.vec.Vec conditions_map.Condition)
    (hv : v.val = s.val.filter (fun c => k (toConditionEvaluationResult (rust c)))) :
    v.val.map toCondition = (s.val.map toCondition).filter (fun c => k (maybeEvaluateConditionFunc c)) := by
  rw [hv, List.filter_map]
  congr 1
  apply List.filter_congr
  intro c hc
  simp [Function.comp_def, hagree c (hs c hc)]

/-- **`ConditionsMap::partially_evaluate` is `ConditionsMap.partiallyEvaluate`**, for every closure that
stands for the spec's `maybeEvaluateConditionFunc` on the conditions of the map. -/
theorem conditionsMap_partiallyEvaluate_eq {T0 : Type _}
    (inst : core.ops.function.Fn T0 conditions_map.Condition decision.ConditionEvaluationResult) (st : T0)
    (maybeEvaluateConditionFunc : K8sAuthz.Condition ConditionsData → K8sAuthz.ConditionEvaluationResult)
    (m : conditions_map.ConditionsMap)
    (hcall : ∀ c ∈ m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val,
      ∃ v, inst.call st c = ok v ∧ toConditionEvaluationResult v = maybeEvaluateConditionFunc (toCondition c)) :
    toConditionsAwareDecision <$> conditions_map.ConditionsMap.partially_evaluate inst m st =
      ok ((toConditionsMap m).partiallyEvaluate maybeEvaluateConditionFunc) := by
  classical
  set all := m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val with hall
  let rust : conditions_map.Condition → decision.ConditionEvaluationResult := fun c =>
    if h : c ∈ all then (hcall c h).choose else .Unevaluatable
  have hr : ∀ c ∈ all, inst.call st c = ok (rust c) := fun c h => by
    simp only [rust, dif_pos h]; exact (hcall c h).choose_spec.1
  have hagree : ∀ c ∈ all, toConditionEvaluationResult (rust c) = maybeEvaluateConditionFunc (toCondition c) :=
    fun c h => by simp only [rust, dif_pos h]; exact (hcall c h).choose_spec.2
  obtain ⟨_, h0⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.deny_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isTrue_eq, hagree c hc'])
  obtain ⟨_, h1⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.deny_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isError) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isError_eq, hagree c hc'])
  obtain ⟨_, h2⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_2.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.deny_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_2.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isUnevaluatable_eq, hagree c hc'])
  obtain ⟨_, h3⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_4.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.no_opinion_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_4.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isTrue_eq, hagree c hc'])
  obtain ⟨_, h4⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_5.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.no_opinion_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isError) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_5.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isError_eq, hagree c hc'])
  obtain ⟨_, h5⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_6.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.no_opinion_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_6.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isUnevaluatable_eq, hagree c hc'])
  obtain ⟨_, h6⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_8.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.allow_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_8.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isTrue_eq, hagree c hc'])
  obtain ⟨_, h7⟩ := slice_iter_any_eq (conditions_map.ConditionsMap.partially_evaluate.closure_9.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool inst) (alloc.vec.Vec.deref m.allow_conditions)
    (fun c => (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) st (fun c hc => by
      have hc' : c ∈ all := by simp [all, vec_deref_val] at hc ⊢; simp [hc]
      simp only [conditions_map.ConditionsMap.partially_evaluate.closure_9.Insts.CoreOpsFunctionFnMutTupleShared1ConditionBool.call_mut, hr c hc', Std.bind_ok, conditionEvaluationResult_isUnevaluatable_eq, hagree c hc'])
  obtain ⟨vD, hvD, hvDval⟩ := keepConditions_eq inst (conditions_map.ConditionsMap.partially_evaluate.closure_3.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool inst)
    (alloc.vec.Vec.deref m.deny_conditions) st () rust (fun v => (toConditionEvaluationResult v).isUnevaluatable)
    (fun c hc => hr c (by simp [all, vec_deref_val] at hc ⊢; simp [hc]))
    (fun v => by cases v <;> simp [conditions_map.ConditionsMap.partially_evaluate.closure_3.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool.call, decision.ConditionEvaluationResult.is_unevaluatable,
      decision.ConditionEvaluationResult.is_error, toConditionEvaluationResult,
      K8sAuthz.ConditionEvaluationResult.isUnevaluatable, K8sAuthz.ConditionEvaluationResult.isError])
  have hvDmap := keptConditions_eq (alloc.vec.Vec.deref m.deny_conditions) all
    (fun c hc => by simp [all, vec_deref_val] at hc ⊢; simp [hc]) rust maybeEvaluateConditionFunc hagree (fun r => r.isUnevaluatable) vD hvDval
  rw [vec_deref_val] at hvDmap
  obtain ⟨vN, hvN, hvNval⟩ := keepConditions_eq inst (conditions_map.ConditionsMap.partially_evaluate.closure_7.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool inst)
    (alloc.vec.Vec.deref m.no_opinion_conditions) st () rust (fun v => (toConditionEvaluationResult v).isUnevaluatable)
    (fun c hc => hr c (by simp [all, vec_deref_val] at hc ⊢; simp [hc]))
    (fun v => by cases v <;> simp [conditions_map.ConditionsMap.partially_evaluate.closure_7.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool.call, decision.ConditionEvaluationResult.is_unevaluatable,
      decision.ConditionEvaluationResult.is_error, toConditionEvaluationResult,
      K8sAuthz.ConditionEvaluationResult.isUnevaluatable, K8sAuthz.ConditionEvaluationResult.isError])
  have hvNmap := keptConditions_eq (alloc.vec.Vec.deref m.no_opinion_conditions) all
    (fun c hc => by simp [all, vec_deref_val] at hc ⊢; simp [hc]) rust maybeEvaluateConditionFunc hagree (fun r => r.isUnevaluatable) vN hvNval
  rw [vec_deref_val] at hvNmap
  obtain ⟨vA, hvA, hvAval⟩ := keepConditions_eq inst (conditions_map.ConditionsMap.partially_evaluate.closure_10.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool inst)
    (alloc.vec.Vec.deref m.allow_conditions) st () rust (fun v => (toConditionEvaluationResult v).isUnevaluatable || (toConditionEvaluationResult v).isError)
    (fun c hc => hr c (by simp [all, vec_deref_val] at hc ⊢; simp [hc]))
    (fun v => by cases v <;> simp [conditions_map.ConditionsMap.partially_evaluate.closure_10.Insts.CoreOpsFunctionFnTupleConditionEvaluationResultBool.call, decision.ConditionEvaluationResult.is_unevaluatable,
      decision.ConditionEvaluationResult.is_error, toConditionEvaluationResult,
      K8sAuthz.ConditionEvaluationResult.isUnevaluatable, K8sAuthz.ConditionEvaluationResult.isError])
  have hvAmap := keptConditions_eq (alloc.vec.Vec.deref m.allow_conditions) all
    (fun c hc => by simp [all, vec_deref_val] at hc ⊢; simp [hc]) rust maybeEvaluateConditionFunc hagree (fun r => r.isUnevaluatable || r.isError) vA hvAval
  rw [vec_deref_val] at hvAmap
  simp only [conditions_map.ConditionsMap.partially_evaluate, slice_iter_eq, Std.bind_ok, Std.uncurry_apply_pair,
    h0, h1, h2, h3, h4, h5, h6, h7, hvD, hvN, hvA, conditions_clone_eq]
  simp only [vec_deref_val, map_ite, map_ok, ofConditionsMap_eq]
  simp only [K8sAuthz.ConditionsMap.partiallyEvaluate, K8sAuthz.ConditionsMap.partiallyEvaluateWithErrorCount]
  have hmapD : toConditionsMap (ConditionsData := ConditionsData)
      ⟨vD, m.no_opinion_conditions, m.allow_conditions⟩ =
      ⟨(toConditionsMap (ConditionsData := ConditionsData) m).denyConditions.filter
          (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable),
        (toConditionsMap m).noOpinionConditions, (toConditionsMap m).allowConditions⟩ := by
    simp only [toConditionsMap, hvDmap]
  have hmapN : toConditionsMap (ConditionsData := ConditionsData)
      ⟨alloc.vec.Vec.new _, vN, m.allow_conditions⟩ =
      ⟨[], (toConditionsMap (ConditionsData := ConditionsData) m).noOpinionConditions.filter
          (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable),
        (toConditionsMap m).allowConditions⟩ := by
    simp [toConditionsMap, hvNmap]
  have hmapA : toConditionsMap (ConditionsData := ConditionsData)
      ⟨alloc.vec.Vec.new _, alloc.vec.Vec.new _, vA⟩ =
      ⟨[], [], (toConditionsMap (ConditionsData := ConditionsData) m).allowConditions.filter
          (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable || (maybeEvaluateConditionFunc c).isError)⟩ := by
    simp [toConditionsMap, hvAmap]
  rw [hmapD, hmapN, hmapA]
  simp only [toConditionsMap, List.any_map, Function.comp_def]
  generalize (m.deny_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) = a0
  generalize (m.deny_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isError) = a1
  generalize (m.deny_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) = a2
  generalize (m.no_opinion_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) = a3
  generalize (m.no_opinion_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isError) = a4
  generalize (m.no_opinion_conditions.val.any fun c =>
    (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) = a5
  generalize (m.allow_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isTrue) = a6
  generalize (m.allow_conditions.val.any fun c => (maybeEvaluateConditionFunc (toCondition c)).isUnevaluatable) = a7
  cases a0 <;> cases a1 <;> cases a2 <;> cases a3 <;> cases a4 <;> cases a5 <;> cases a6 <;> cases a7 <;>
    simp [toConditionsAwareDecision, toDecision]

end KcaAeneas
