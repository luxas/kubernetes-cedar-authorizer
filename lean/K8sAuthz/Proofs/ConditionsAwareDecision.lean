import K8sAuthz.Spec.ConditionsAwareDecision
import K8sAuthz.Proofs.ConditionsMap

/-! # Proofs for `K8sAuthz.Spec.ConditionsAwareDecision` -/

namespace K8sAuthz

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

theorem failureDecision_ne_allow : FailureDecisionNeAllow := by
  intro ConditionsData x
  unfold failureDecision
  split <;> simp

mutual
theorem possibleDecisions_of_containsUnconditionalAllowOrDeny' :
    ∀ x : ConditionsAwareDecision ConditionsData, x.containsUnconditionalAllowOrDeny = true →
      x.possibleDecisions.noOpinion = false ∧ (x.possibleDecisions.allow || x.possibleDecisions.deny) = true
  | .unconditional d => by
    intro h
    cases d <;> simp_all [containsUnconditionalAllowOrDeny, possibleDecisions, DecisionSet.singleton]
  | .conditionsMap m => by intro h; simp [containsUnconditionalAllowOrDeny] at h
  | .union inner => by
    intro h
    simp only [containsUnconditionalAllowOrDeny] at h
    simp only [possibleDecisions, h, Bool.not_true, true_and]
    exact children_of_containUnconditionalAllowOrDeny inner h
theorem children_of_containUnconditionalAllowOrDeny :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      childrenContainUnconditionalAllowOrDeny inner = true →
      ((childrenPossibleDecisions inner).allow || (childrenPossibleDecisions inner).deny) = true
  | [] => by intro h; simp [childrenContainUnconditionalAllowOrDeny] at h
  | (_, child) :: rest => by
    intro h
    simp only [childrenContainUnconditionalAllowOrDeny, Bool.or_eq_true] at h
    simp only [childrenPossibleDecisions, DecisionSet.union]
    rcases h with h | h
    · have := (possibleDecisions_of_containsUnconditionalAllowOrDeny' child h).2
      revert this
      cases child.possibleDecisions.allow <;> cases child.possibleDecisions.deny <;> simp
    · have := children_of_containUnconditionalAllowOrDeny rest h
      revert this
      cases (childrenPossibleDecisions rest).allow <;> cases (childrenPossibleDecisions rest).deny <;> simp
end

theorem possibleDecisions_of_containsUnconditionalAllowOrDeny :
    PossibleDecisionsOfContainsUnconditionalAllowOrDeny :=
  fun x h => possibleDecisions_of_containsUnconditionalAllowOrDeny' x h

/-- A union whose possible decisions exclude Deny and NoOpinion can give Allow. -/
theorem union_allow_of_not_deny_not_noOpinion (inner : List (String × ConditionsAwareDecision ConditionsData))
    (hd : (union inner).possibleDecisions.deny = false) (hn : (union inner).possibleDecisions.noOpinion = false) :
    (union inner).possibleDecisions.allow = true := by
  simp only [possibleDecisions, Bool.not_eq_false'] at hd hn ⊢
  have := children_of_containUnconditionalAllowOrDeny inner hn
  simpa [hd] using this

theorem good_buildUnion : GoodBuildUnion := by
  intro ConditionsData inner hnames hwf
  have hne := union_allow_of_not_deny_not_noOpinion inner
  unfold buildUnion
  simp only [hnames, Bool.not_true, Bool.false_eq_true, ite_false]
  split
  · simp [good, wellFormed, isUnconditional]
  · rename_i hnone
    simp only [good, wellFormed, hnames, hwf, Bool.and_self, isUnconditional, Bool.false_or, Bool.true_and,
      failureDecision]
    generalize (union inner).possibleDecisions = P at hne hnone ⊢
    rcases P with ⟨a, d, n⟩
    cases a <;> cases d <;> cases n <;> simp_all [DecisionSet.theOnly, DecisionSet.has]

theorem foldDown_buildUnion : FoldDownBuildUnion := by
  intro ConditionsData inner hnames
  have hne := union_allow_of_not_deny_not_noOpinion inner
  unfold buildUnion
  simp only [hnames, Bool.not_true, Bool.false_eq_true, ite_false]
  split
  · rename_i d hsome
    simp only [foldDown]
    generalize (union inner).possibleDecisions = P at hne hsome ⊢
    rcases P with ⟨a, b, n⟩
    cases a <;> cases b <;> cases n <;> simp_all [DecisionSet.theOnly]
  · rename_i hnone
    simp only [foldDown, failureDecision]
    generalize (union inner).possibleDecisions = P at hne hnone ⊢
    rcases P with ⟨a, b, n⟩
    cases a <;> cases b <;> cases n <;> simp_all [DecisionSet.theOnly]

theorem buildUnion_of_invalidNames : BuildUnionOfInvalidNames := by
  intro ConditionsData inner h
  simp [buildUnion, h]

end ConditionsAwareDecision

end K8sAuthz
