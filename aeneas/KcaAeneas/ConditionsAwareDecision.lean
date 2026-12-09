import KcaAeneas.ConditionsMap
import K8sAuthz.Spec.ConditionsAwareDecision

/-!
# `KcaAeneas.ConditionsAwareDecision`: `conditions_aware_decision.rs` = `K8sAuthz/Spec/ConditionsAwareDecision.lean`

The extracted decision is a nested inductive (a union holds a `Vec` of named decisions, a `Vec` is a
`Slice`, a `Slice` is a length-indexed `ListN`). `toConditionsAwareDecision` and the theorems recurse
structurally through it. The Rust helpers `children_possible_decisions` and
`children_contain_unconditional_allow_or_deny` recurse on an index `i` into the slice; their
theorems take the list `l` of the remaining children (`s.val.drop i`).
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

variable {ConditionsData : Type}

mutual
def toConditionsAwareDecision :
    conditions_aware_decision.ConditionsAwareDecision → K8sAuthz.ConditionsAwareDecision ConditionsData
  | .Unconditional d => .unconditional (toDecision d)
  | .ConditionsMap m => .conditionsMap (toConditionsMap m)
  | .Union ⟨⟨_, l, _⟩⟩ => .union (toChildren l)

def toChildren {n : Nat} :
    Data.ListN.ListN (String × conditions_aware_decision.ConditionsAwareDecision) n →
      List (String × K8sAuthz.ConditionsAwareDecision ConditionsData)
  | .nil => []
  | .cons ⟨authorizerName, child⟩ rest => (authorizerName, toConditionsAwareDecision child) :: toChildren rest
end

/-! ## Stepping an index through a slice -/

theorem drop_eq_nil_not_lt {α : Type _} (s : Slice α) (i : Usize) (h : s.val.drop i.val = []) :
    ¬ i < Slice.len s := by
  have := List.drop_eq_nil_iff.mp h
  intro hlt
  have : i.val < (Slice.len s).val := hlt
  simp at this
  omega

/-- The step of the index recursion: the element at `i` is the head of `s.val.drop i`, and the
index `i + 1` (which does not overflow) gives its tail. -/
theorem drop_eq_cons {α : Type _} (s : Slice α) (i : Usize) (a : α) (t : List α)
    (h : s.val.drop i.val = a :: t) :
    i < Slice.len s ∧ Slice.index_usize s i = ok a ∧
      ∃ j, i + 1#usize = ok j ∧ s.val.drop j.val = t := by
  have hlen : i.val < s.val.length := by
    by_contra hge
    rw [List.drop_eq_nil_of_le (by omega)] at h
    cases h
  refine ⟨?_, ?_, ?_⟩
  · show i.val < (Slice.len s).val
    simp; omega
  · obtain ⟨z, hz, hzv⟩ := exists_ok_of_spec (Slice.index_usize_spec s i hlen)
    rw [hz, hzv]
    have := congrArg List.head? h
    simp [List.head?_drop] at this
    simp [List.getElem?_eq_getElem hlen] at this
    rw [this]
  · have hmax : i.val + (1#usize).val ≤ UScalar.max .Usize := by
      have hp : s.val.length ≤ Usize.max := s.property
      have hm : UScalar.max .Usize = Usize.max := UScalar.max_USize_eq
      have h1 : (1#usize).val = 1 := rfl
      rw [hm, h1]
      omega
    obtain ⟨j, hj, hjv⟩ := exists_ok_of_spec (UScalar.add_spec (ty := .Usize) (x := i) (y := 1#usize) hmax)
    refine ⟨j, hj, ?_⟩
    have := congrArg List.tail h
    simp [List.tail_drop] at this
    simp at hjv
    rw [hjv]
    exact this

/-! ## `contains_unconditional_allow_or_deny` -/

mutual
theorem containsUnconditionalAllowOrDeny_eq :
    ∀ x : conditions_aware_decision.ConditionsAwareDecision,
      conditions_aware_decision.ConditionsAwareDecision.contains_unconditional_allow_or_deny x =
        ok (toConditionsAwareDecision (ConditionsData := ConditionsData) x).containsUnconditionalAllowOrDeny
  | .Unconditional d => by
    rw [conditions_aware_decision.ConditionsAwareDecision.contains_unconditional_allow_or_deny]
    cases d <;> simp [core.cmp.PartialEq.ne.trait_default, core.cmp.PartialEq.ne.default, decision.Decision.Insts.CoreCmpPartialEqDecision,
      decision.Decision.Insts.CoreCmpPartialEqDecision.eq, Std.Discriminant.read_discriminant,
      decision.Decision.read_discriminant, toConditionsAwareDecision, toDecision,
      K8sAuthz.ConditionsAwareDecision.containsUnconditionalAllowOrDeny]
  | .ConditionsMap m => by
    rw [conditions_aware_decision.ConditionsAwareDecision.contains_unconditional_allow_or_deny]
    simp [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.containsUnconditionalAllowOrDeny]
  | .Union ⟨⟨n, l, hbound⟩⟩ => by
    rw [conditions_aware_decision.ConditionsAwareDecision.contains_unconditional_allow_or_deny]
    simp only [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.containsUnconditionalAllowOrDeny]
    exact childrenContainUnconditionalAllowOrDeny_eq _ l 0#usize (by simp only [alloc.vec.Vec.deref, Slice.val, Slice.from]; rw [Data.ListN.ListN.from_to_inverse]; rfl)

theorem childrenContainUnconditionalAllowOrDeny_eq
    (s : Slice (String × conditions_aware_decision.ConditionsAwareDecision)) :
    ∀ {n : Nat} (l : Data.ListN.ListN (String × conditions_aware_decision.ConditionsAwareDecision) n) (i : Usize),
      s.val.drop i.val = l.toList →
      conditions_aware_decision.children_contain_unconditional_allow_or_deny s i =
        ok (K8sAuthz.ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny
          (toChildren (ConditionsData := ConditionsData) l))
  | _, .nil, i, h => by
    rw [conditions_aware_decision.children_contain_unconditional_allow_or_deny]
    simp [drop_eq_nil_not_lt s i (by simpa [Data.ListN.ListN.toList] using h), toChildren,
      K8sAuthz.ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny]
  | _, .cons ⟨authorizerName, child⟩ rest, i, h => by
    obtain ⟨hlt, hindex, j, hj, hrest⟩ := drop_eq_cons s i _ _ (by simpa [Data.ListN.ListN.toList] using h)
    rw [conditions_aware_decision.children_contain_unconditional_allow_or_deny]
    simp only [hlt, ite_true, hindex, Std.bind_ok, Std.uncurry_apply_pair]
    rw [containsUnconditionalAllowOrDeny_eq child]
    simp only [Std.bind_ok, hj, childrenContainUnconditionalAllowOrDeny_eq s rest j hrest, toChildren,
      K8sAuthz.ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny]
    cases (toConditionsAwareDecision (ConditionsData := ConditionsData) child).containsUnconditionalAllowOrDeny <;> simp
end

/-! ## `possible_decisions`, `failure_decision`, `fold_down`, `is_unconditional` -/

theorem vec_deref_drop_zero (n : Nat) (l : Data.ListN.ListN (String × conditions_aware_decision.ConditionsAwareDecision) n)
    (hbound : n ≤ Usize.max) :
    (alloc.vec.Vec.deref (⟨⟨n, l, hbound⟩⟩ : alloc.vec.Vec _)).val.drop (0#usize).val = l.toList := by
  simp only [alloc.vec.Vec.deref, Slice.val, Slice.from]
  rw [Data.ListN.ListN.from_to_inverse]
  rfl

mutual
theorem possibleDecisions_eq :
    ∀ x : conditions_aware_decision.ConditionsAwareDecision,
      toDecisionSet <$> conditions_aware_decision.ConditionsAwareDecision.possible_decisions x =
        ok (toConditionsAwareDecision (ConditionsData := ConditionsData) x).possibleDecisions
  | .Unconditional d => by
    rw [conditions_aware_decision.ConditionsAwareDecision.possible_decisions]
    simpa [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.possibleDecisions] using
      decisionSet_singleton_eq d
  | .ConditionsMap m => by
    rw [conditions_aware_decision.ConditionsAwareDecision.possible_decisions]
    simpa [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.possibleDecisions] using
      conditionsMap_possibleDecisions_eq (ConditionsData := ConditionsData) m
  | .Union ⟨⟨n, l, hbound⟩⟩ => by
    rw [conditions_aware_decision.ConditionsAwareDecision.possible_decisions]
    obtain ⟨children, hchildren, hto⟩ := exists_of_map_eq_ok
      (childrenPossibleDecisions_eq _ l 0#usize (vec_deref_drop_zero n l hbound))
    simp only [hchildren, Std.bind_ok]
    rw [childrenContainUnconditionalAllowOrDeny_eq (ConditionsData := ConditionsData) _ l 0#usize
      (vec_deref_drop_zero n l hbound)]
    simp [toDecisionSet, toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.possibleDecisions, ← hto]

theorem childrenPossibleDecisions_eq
    (s : Slice (String × conditions_aware_decision.ConditionsAwareDecision)) :
    ∀ {n : Nat} (l : Data.ListN.ListN (String × conditions_aware_decision.ConditionsAwareDecision) n) (i : Usize),
      s.val.drop i.val = l.toList →
      toDecisionSet <$> conditions_aware_decision.children_possible_decisions s i =
        ok (K8sAuthz.ConditionsAwareDecision.childrenPossibleDecisions
          (toChildren (ConditionsData := ConditionsData) l))
  | _, .nil, i, h => by
    rw [conditions_aware_decision.children_possible_decisions]
    simp only [drop_eq_nil_not_lt s i (by simpa [Data.ListN.ListN.toList] using h), ite_false, toChildren,
      K8sAuthz.ConditionsAwareDecision.childrenPossibleDecisions]
    exact decisionSet_empty_eq
  | _, .cons ⟨authorizerName, child⟩ rest, i, h => by
    obtain ⟨hlt, hindex, j, hj, hrest⟩ := drop_eq_cons s i _ _ (by simpa [Data.ListN.ListN.toList] using h)
    rw [conditions_aware_decision.children_possible_decisions]
    simp only [hlt, ite_true, hindex, Std.bind_ok, Std.uncurry_apply_pair]
    obtain ⟨ds, hds, hdsTo⟩ := exists_of_map_eq_ok (possibleDecisions_eq child)
    obtain ⟨ds1, hds1, hds1To⟩ := exists_of_map_eq_ok (childrenPossibleDecisions_eq s rest j hrest)
    rw [hds]
    simp only [Std.bind_ok, hj, hds1]
    rw [decisionSet_union_eq, hdsTo, hds1To]
    rfl
end

theorem failureDecision_eq (x : conditions_aware_decision.ConditionsAwareDecision) :
    toDecision <$> conditions_aware_decision.ConditionsAwareDecision.failure_decision x =
      ok (toConditionsAwareDecision (ConditionsData := ConditionsData) x).failureDecision := by
  obtain ⟨ds, hds, hto⟩ := exists_of_map_eq_ok (possibleDecisions_eq (ConditionsData := ConditionsData) x)
  simp only [conditions_aware_decision.ConditionsAwareDecision.failure_decision, hds, Std.bind_ok,
    K8sAuthz.ConditionsAwareDecision.failureDecision, ← hto]
  cases h : ds.deny <;> simp [toDecisionSet, toDecision, h]

theorem foldDown_eq (x : conditions_aware_decision.ConditionsAwareDecision) :
    toDecision <$> conditions_aware_decision.ConditionsAwareDecision.fold_down x =
      ok (toConditionsAwareDecision (ConditionsData := ConditionsData) x).foldDown := by
  have hf := failureDecision_eq (ConditionsData := ConditionsData) x
  cases x with
  | Unconditional d => simp [conditions_aware_decision.ConditionsAwareDecision.fold_down,
      toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.foldDown]
  | ConditionsMap m =>
    simp only [conditions_aware_decision.ConditionsAwareDecision.fold_down, hf]
    simp [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.foldDown]
  | Union inner =>
    rcases inner with ⟨⟨n, l, hbound⟩⟩
    simp only [conditions_aware_decision.ConditionsAwareDecision.fold_down, hf]
    simp [toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.foldDown]

theorem isUnconditional_eq (x : conditions_aware_decision.ConditionsAwareDecision) :
    conditions_aware_decision.ConditionsAwareDecision.is_unconditional x =
      ok (toConditionsAwareDecision (ConditionsData := ConditionsData) x).isUnconditional := by
  rcases x with d | m | ⟨⟨n, l, hbound⟩⟩ <;>
    simp [conditions_aware_decision.ConditionsAwareDecision.is_unconditional, toConditionsAwareDecision,
      K8sAuthz.ConditionsAwareDecision.isUnconditional]

end KcaAeneas
