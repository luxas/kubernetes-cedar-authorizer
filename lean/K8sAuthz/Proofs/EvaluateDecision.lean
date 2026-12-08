import K8sAuthz.Spec.Evaluate
import K8sAuthz.Proofs.Union

/-! # Proofs for `K8sAuthz.Spec.Evaluate`: partial evaluation of a decision

The statements about maps are proved in `K8sAuthz.Proofs.Evaluate`; here are those about decisions,
which use the facts about unions in `K8sAuthz.Proofs.Union`. -/

namespace K8sAuthz

theorem DecisionSet.eq_singleton_of_theOnly {s : DecisionSet} {y : Decision} (h : s.theOnly = some y) :
    s = DecisionSet.singleton y := by
  rcases s with ⟨a, d, n⟩
  cases a <;> cases d <;> cases n <;> cases y <;> simp_all [DecisionSet.theOnly, DecisionSet.singleton]

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

/-! ### the children that are added unevaluated -/

theorem addUntilUnconditionalAllowOrDeny_idempotent :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      addUntilUnconditionalAllowOrDeny (addUntilUnconditionalAllowOrDeny inner) =
        addUntilUnconditionalAllowOrDeny inner
  | [] => rfl
  | (name, child) :: rest => by
    by_cases h : child.containsUnconditionalAllowOrDeny = true
    · simp [addUntilUnconditionalAllowOrDeny, h]
    · simp [addUntilUnconditionalAllowOrDeny, h, addUntilUnconditionalAllowOrDeny_idempotent rest]

theorem childrenWellFormed_addUntilUnconditionalAllowOrDeny :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData), childrenWellFormed inner = true →
      childrenWellFormed (addUntilUnconditionalAllowOrDeny inner) = true
  | [], _ => rfl
  | (name, child) :: rest, h => by
    simp only [childrenWellFormed, Bool.and_eq_true] at h
    simp only [addUntilUnconditionalAllowOrDeny]
    by_cases hc : child.containsUnconditionalAllowOrDeny = true
    · simp [hc, childrenWellFormed, h.1]
    · simp [hc, childrenWellFormed, h.1, childrenWellFormed_addUntilUnconditionalAllowOrDeny rest h.2]

theorem childrenPossibleDecisions_addUntilUnconditionalAllowOrDeny :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      ((childrenPossibleDecisions (addUntilUnconditionalAllowOrDeny inner)).allow = true →
        (childrenPossibleDecisions inner).allow = true) ∧
      ((childrenPossibleDecisions (addUntilUnconditionalAllowOrDeny inner)).deny = true →
        (childrenPossibleDecisions inner).deny = true)
  | [] => ⟨id, id⟩
  | (name, child) :: rest => by
    have ih := childrenPossibleDecisions_addUntilUnconditionalAllowOrDeny rest
    simp only [addUntilUnconditionalAllowOrDeny]
    by_cases hc : child.containsUnconditionalAllowOrDeny = true
    · simp only [hc, ite_true, childrenPossibleDecisions, DecisionSet.union, DecisionSet.empty, Bool.or_false, Bool.or_eq_true]
      exact ⟨fun h => Or.inl h, fun h => Or.inl h⟩
    · simp only [hc, Bool.false_eq_true, ite_false, childrenPossibleDecisions, DecisionSet.union,
        Bool.or_eq_true]
      exact ⟨fun h => h.elim Or.inl (fun h => Or.inr (ih.1 h)), fun h => h.elim Or.inl (fun h => Or.inr (ih.2 h))⟩

/-! ### a decision stays good -/

mutual
theorem partiallyEvaluate_good' (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ x : ConditionsAwareDecision ConditionsData, x.wellFormed = true → (x.partiallyEvaluate fn).good = true
  | .unconditional decision, _ => by simp [partiallyEvaluate, good, wellFormed, isUnconditional]
  | .conditionsMap m, _ => ConditionsMap.partiallyEvaluate_good fn m
  | .union inner, hw => by
    simp only [wellFormed, Bool.and_eq_true] at hw
    have hc := partiallyEvaluateChildren_wellFormed fn inner hw.2
    have hn := namesAreValid_of_prefix (partiallyEvaluateChildren_names fn inner) hw.1
    exact good_buildUnion _ hn hc
theorem partiallyEvaluateChildren_wellFormed (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData), childrenWellFormed inner = true →
      childrenWellFormed (partiallyEvaluateChildren fn inner) = true
  | [], _ => rfl
  | (name, child) :: rest, hw => by
    simp only [childrenWellFormed, Bool.and_eq_true] at hw
    have hg := wellFormed_of_good (partiallyEvaluate_good' fn child hw.1)
    simp only [partiallyEvaluateChildren]
    by_cases h1 : (child.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
    · simp [h1, childrenWellFormed, hg]
    · by_cases h2 : (child.partiallyEvaluate fn).isUnconditional = true
      · simp [h1, h2, childrenWellFormed, hg, partiallyEvaluateChildren_wellFormed fn rest hw.2]
      · simp [h1, h2, childrenWellFormed, hg, childrenWellFormed_addUntilUnconditionalAllowOrDeny rest hw.2]
end

theorem partiallyEvaluate_good : PartiallyEvaluateGood :=
  fun fn x hw => partiallyEvaluate_good' fn x hw

/-! ### the possible decisions never grow -/

/-- With valid names, the builder keeps the possible decisions of the union it is given. -/
theorem possibleDecisions_buildUnion (inner : List (String × ConditionsAwareDecision ConditionsData))
    (hn : namesAreValid (inner.map (·.1)) = true) :
    (buildUnion inner).possibleDecisions = (union inner).possibleDecisions := by
  rcases buildUnion_cases inner hn with ⟨y, hy, hb⟩ | ⟨_, hb⟩
  · rw [hb, DecisionSet.eq_singleton_of_theOnly hy]; rfl
  · rw [hb]

mutual
theorem partiallyEvaluate_possibleDecisions' (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ x : ConditionsAwareDecision ConditionsData, x.wellFormed = true → ∀ decision : Decision,
      (x.partiallyEvaluate fn).possibleDecisions.has decision = true → x.possibleDecisions.has decision = true
  | .unconditional d, _ => fun _ h => h
  | .conditionsMap m, _ => fun decision h =>
    ConditionsMap.partiallyEvaluate_possibleDecisions fn m decision h
  | .union inner, hw => by
    simp only [wellFormed, Bool.and_eq_true] at hw
    have hc := partiallyEvaluateChildren_possibleDecisions fn inner hw.2
    have hn := namesAreValid_of_prefix (partiallyEvaluateChildren_names fn inner) hw.1
    have hcontain := childrenContain_partiallyEvaluateChildren fn inner hw.2
    intro decision h
    simp only [partiallyEvaluate] at h
    rw [possibleDecisions_buildUnion _ hn] at h
    cases decision with
    | allow => exact hc.1 h
    | deny => exact hc.2 h
    | noOpinion =>
      simp only [possibleDecisions, DecisionSet.has, Bool.not_eq_true'] at h ⊢
      cases hx : childrenContainUnconditionalAllowOrDeny inner
      · rfl
      · simp [hcontain hx] at h
theorem partiallyEvaluateChildren_possibleDecisions (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData), childrenWellFormed inner = true →
      ((childrenPossibleDecisions (partiallyEvaluateChildren fn inner)).allow = true →
        (childrenPossibleDecisions inner).allow = true) ∧
      ((childrenPossibleDecisions (partiallyEvaluateChildren fn inner)).deny = true →
        (childrenPossibleDecisions inner).deny = true)
  | [], _ => ⟨id, id⟩
  | (name, child) :: rest, hw => by
    simp only [childrenWellFormed, Bool.and_eq_true] at hw
    have hp := partiallyEvaluate_possibleDecisions' fn child hw.1
    have ha := hp .allow
    have hd := hp .deny
    simp only [DecisionSet.has] at ha hd
    simp only [partiallyEvaluateChildren, childrenPossibleDecisions, DecisionSet.union, Bool.or_eq_true]
    by_cases h1 : (child.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
    · simp only [h1, ite_true, childrenPossibleDecisions, DecisionSet.union, DecisionSet.empty,
        Bool.or_false]
      exact ⟨fun h => Or.inl (ha h), fun h => Or.inl (hd h)⟩
    · have ih := partiallyEvaluateChildren_possibleDecisions fn rest hw.2
      have hu := childrenPossibleDecisions_addUntilUnconditionalAllowOrDeny rest
      by_cases h2 : (child.partiallyEvaluate fn).isUnconditional = true
      · simp only [h1, h2, Bool.false_eq_true, ite_false, ite_true, childrenPossibleDecisions,
          DecisionSet.union, Bool.or_eq_true]
        exact ⟨fun h => h.elim (fun h => Or.inl (ha h)) (fun h => Or.inr (ih.1 h)),
          fun h => h.elim (fun h => Or.inl (hd h)) (fun h => Or.inr (ih.2 h))⟩
      · simp only [h1, h2, Bool.false_eq_true, ite_false, childrenPossibleDecisions, DecisionSet.union,
          Bool.or_eq_true]
        exact ⟨fun h => h.elim (fun h => Or.inl (ha h)) (fun h => Or.inr (hu.1 h)),
          fun h => h.elim (fun h => Or.inl (hd h)) (fun h => Or.inr (hu.2 h))⟩
end

theorem partiallyEvaluate_possibleDecisions : PartiallyEvaluatePossibleDecisions :=
  fun fn x hw => partiallyEvaluate_possibleDecisions' fn x hw

/-! ### idempotence -/

mutual
theorem partiallyEvaluate_idempotent' (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ x : ConditionsAwareDecision ConditionsData,
      (x.partiallyEvaluate fn).partiallyEvaluate fn = x.partiallyEvaluate fn
  | .unconditional decision => rfl
  | .conditionsMap m => ConditionsMap.partiallyEvaluate_idempotent fn m
  | .union inner => by
    have ih := partiallyEvaluateChildren_idempotent fn inner
    simp only [partiallyEvaluate]
    by_cases hn : namesAreValid ((partiallyEvaluateChildren fn inner).map (·.1)) = true
    · rcases buildUnion_cases _ hn with ⟨y, _, hb⟩ | ⟨_, hb⟩
      · rw [hb]; rfl
      · rw [hb]
        simp only [partiallyEvaluate]
        rw [ih]
        exact hb
    · have hb : buildUnion (partiallyEvaluateChildren fn inner) =
          .unconditional (union (partiallyEvaluateChildren fn inner)).failureDecision := by
        simp [buildUnion, hn]
      rw [hb]; rfl
theorem partiallyEvaluateChildren_idempotent (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      partiallyEvaluateChildren fn (partiallyEvaluateChildren fn inner) = partiallyEvaluateChildren fn inner
  | [] => rfl
  | (name, child) :: rest => by
    have ihc := partiallyEvaluate_idempotent' fn child
    have ihr := partiallyEvaluateChildren_idempotent fn rest
    by_cases h1 : (child.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
    · simp [partiallyEvaluateChildren, h1, ihc]
    · by_cases h2 : (child.partiallyEvaluate fn).isUnconditional = true
      · simp [partiallyEvaluateChildren, h1, h2, ihc, ihr]
      · simp [partiallyEvaluateChildren, h1, h2, ihc, addUntilUnconditionalAllowOrDeny_idempotent]
end

theorem partiallyEvaluate_idempotent : PartiallyEvaluateIdempotent :=
  fun fn x => partiallyEvaluate_idempotent' fn x

/-! ### a total function leaves nothing conditional -/

mutual
theorem partiallyEvaluate_booleanOrError' (evaluateConditionFn : Condition ConditionsData → BooleanOrError) :
    ∀ x : ConditionsAwareDecision ConditionsData,
      (x.partiallyEvaluate (fun c => (evaluateConditionFn c).toConditionEvaluationResult)).isUnconditional = true
  | .unconditional decision => rfl
  | .conditionsMap m => by
    simp only [partiallyEvaluate, ConditionsMap.partiallyEvaluate_booleanOrError evaluateConditionFn m,
      isUnconditional]
  | .union inner => by
    have ⟨_, hq2, hq3⟩ := total_partiallyEvaluateChildren evaluateConditionFn inner
    simp only [partiallyEvaluate]
    generalize partiallyEvaluateChildren _ inner = X at hq2 hq3
    unfold buildUnion
    split
    · rfl
    · split
      · rfl
      · rename_i hn hnone
        exfalso
        have hcd := children_of_containUnconditionalAllowOrDeny X
        simp only [possibleDecisions] at hnone
        revert hq2 hq3 hcd hnone
        cases hc : childrenContainUnconditionalAllowOrDeny X <;>
          cases ha : (childrenPossibleDecisions X).allow <;> cases hd : (childrenPossibleDecisions X).deny <;>
          simp [DecisionSet.theOnly]
theorem total_partiallyEvaluateChildren (evaluateConditionFn : Condition ConditionsData → BooleanOrError) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      (∀ p ∈ partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner,
        p.2.isUnconditional = true) ∧
      ((childrenPossibleDecisions
          (partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner)).allow &&
        (childrenPossibleDecisions
          (partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner)).deny)
        = false ∧
      (childrenContainUnconditionalAllowOrDeny
          (partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner) = false →
        (childrenPossibleDecisions
          (partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner)).allow =
          false ∧
        (childrenPossibleDecisions
          (partiallyEvaluateChildren (fun c => (evaluateConditionFn c).toConditionEvaluationResult) inner)).deny =
          false)
  | [] => by simp [partiallyEvaluateChildren, childrenPossibleDecisions, DecisionSet.empty]
  | (name, child) :: rest => by
    have hu := partiallyEvaluate_booleanOrError' evaluateConditionFn child
    have ih := total_partiallyEvaluateChildren evaluateConditionFn rest
    simp only [partiallyEvaluateChildren]
    generalize partiallyEvaluate _ child = c at hu ⊢
    cases c with
    | unconditional decision =>
      cases decision <;>
        simp_all [containsUnconditionalAllowOrDeny, childrenPossibleDecisions, DecisionSet.union,
          DecisionSet.singleton, DecisionSet.empty, possibleDecisions, isUnconditional,
          childrenContainUnconditionalAllowOrDeny]
      all_goals exact ih.1
    | conditionsMap _ => simp [isUnconditional] at hu
    | union _ => simp [isUnconditional] at hu
end

theorem partiallyEvaluate_booleanOrError : PartiallyEvaluateBooleanOrError :=
  fun e x => partiallyEvaluate_booleanOrError' e x

end ConditionsAwareDecision

end K8sAuthz
