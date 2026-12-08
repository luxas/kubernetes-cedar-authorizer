import K8sAuthz.Legacy
import authorizer.evaluate_properties

/-!
# `K8sAuthz.Bridge`: the spec core instantiated with the mirror's real types

`K8sAuthz.Legacy` is proved over a generic condition-map type `M`. Here `M` is the mirror's
`authorizer.ConditionsMap` and `toConditionsAwareDecision` translates a mirror `ConditionsAwareDecision` into the
spec's decision shape (`K8sAuthz.ConditionsAwareDecision ConditionsMap`). Reason/error strings are dropped; names are kept.

Bridge facts (no new axioms, no `sorry`): `info_toConditionsAwareDecision`: the spec's `possibleDecisions` and `containsUnconditionalAllowOrDeny` are the
mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny` for every decision.
-/

namespace K8sAuthz.Bridge

open authorizer K8sAuthz

def toDecision : authorizer.Decision → K8sAuthz.Decision
  | .Deny => .deny
  | .Allow => .allow
  | .NoOpinion => .noOpinion

def toDecisionSet (s : authorizer.DecisionSet) : K8sAuthz.DecisionSet := ⟨s.allow, s.deny, s.noOpinion⟩

mutual
def toConditionsAwareDecision : authorizer.ConditionsAwareDecision → K8sAuthz.ConditionsAwareDecision ConditionsMap
  | .deny _ _ => .unconditional .deny
  | .allow _ _ => .unconditional .allow
  | .noOpinion _ _ => .unconditional .noOpinion
  | .conditionsMap m => .conditionsMap (!m.denyConditions.isEmpty) (!m.allowConditions.isEmpty) m
  | .union l => toConditionsAwareDecisionList l
def toConditionsAwareDecisionList : List (String × authorizer.ConditionsAwareDecision) → K8sAuthz.ConditionsAwareDecision ConditionsMap
  | [] => .emptyUnion
  | (n, c) :: r => .unionCons n (toConditionsAwareDecision c) (toConditionsAwareDecisionList r)
end

theorem toDecisionSet_has (s : authorizer.DecisionSet) (y : authorizer.Decision) :
    (toDecisionSet s).has (toDecision y) = s.Has y := by
  cases y <;> rfl

theorem isList_toConditionsAwareDecisionList (l : List (String × authorizer.ConditionsAwareDecision)) :
    isList (toConditionsAwareDecisionList l) = true := by
  induction l with
  | nil => rfl
  | cons p r ih => obtain ⟨n, c⟩ := p; simp [toConditionsAwareDecisionList, isList, ih]

theorem info_toConditionsAwareDecisionList (l : List (String × authorizer.ConditionsAwareDecision))
    (h : ∀ x ∈ l, possibleDecisions (toConditionsAwareDecision x.2) = toDecisionSet x.2.PossibleDecisions ∧
          containsUnconditionalAllowOrDeny (toConditionsAwareDecision x.2) = x.2.ContainsUnconditionalAllowOrDeny) :
    (info (toConditionsAwareDecisionList l)).childrenPossibleDecisions = toDecisionSet (authorizer.ConditionsAwareDecision.PossibleDecisions.subPD l) ∧
    (info (toConditionsAwareDecisionList l)).containsUnconditionalAllowOrDeny = authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go l := by
  induction l with
  | nil =>
    simp [toConditionsAwareDecisionList, info, toDecisionSet, K8sAuthz.DecisionSet.empty, authorizer.ConditionsAwareDecision.PossibleDecisions.subPD,
      authorizer.DecisionSet.empty, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go]
  | cons p r ihr =>
    obtain ⟨n, c⟩ := p
    have hc := h (n, c) (by simp)
    have hr := ihr (fun x hx => h x (by simp [hx]))
    have e1 : (info (toConditionsAwareDecision c)).possibleDecisions = toDecisionSet c.PossibleDecisions := hc.1
    have e2 : (info (toConditionsAwareDecision c)).containsUnconditionalAllowOrDeny = c.ContainsUnconditionalAllowOrDeny := hc.2
    simp only [toConditionsAwareDecisionList, info, hr.1, hr.2, authorizer.ConditionsAwareDecision.PossibleDecisions.subPD,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go, e1, e2]
    simp [K8sAuthz.DecisionSet.union, toDecisionSet, authorizer.DecisionSet.union]

/-- The spec's `possibleDecisions` and `containsUnconditionalAllowOrDeny` are the mirror's `PossibleDecisions` and
`ContainsUnconditionalAllowOrDeny`, for every decision. -/
theorem info_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) :
    possibleDecisions (toConditionsAwareDecision d) = toDecisionSet d.PossibleDecisions ∧ containsUnconditionalAllowOrDeny (toConditionsAwareDecision d) = d.ContainsUnconditionalAllowOrDeny := by
  induction d using authorizer.CAD_induct with
  | hdeny r e => simp [toConditionsAwareDecision, possibleDecisions, containsUnconditionalAllowOrDeny, info, toDecisionSet, DecisionSet.singleton, authorizer.ConditionsAwareDecision.PossibleDecisions,
      authorizer.DecisionSet.singleton, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hallow r e => simp [toConditionsAwareDecision, possibleDecisions, containsUnconditionalAllowOrDeny, info, toDecisionSet, DecisionSet.singleton, authorizer.ConditionsAwareDecision.PossibleDecisions,
      authorizer.DecisionSet.singleton, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hnoOp r e => simp [toConditionsAwareDecision, possibleDecisions, containsUnconditionalAllowOrDeny, info, toDecisionSet, DecisionSet.singleton, authorizer.ConditionsAwareDecision.PossibleDecisions,
      authorizer.DecisionSet.singleton, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hmap m =>
    refine ⟨?_, by simp [toConditionsAwareDecision, containsUnconditionalAllowOrDeny, info, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]⟩
    simp only [toConditionsAwareDecision, possibleDecisions, info, toDecisionSet, authorizer.ConditionsAwareDecision.PossibleDecisions,
      authorizer.ConditionsMap.PossibleDecisions, authorizer.DecisionSet.singleton, authorizer.DecisionSet.Insert]
    cases h1 : m.allowConditions <;> cases h2 : m.denyConditions <;> simp
  | hunion l ih =>
    have hk := info_toConditionsAwareDecisionList l ih
    refine ⟨?_, ?_⟩
    · show possibleDecisions (toConditionsAwareDecisionList l) = _
      cases l with
      | nil => rfl
      | cons p r =>
        obtain ⟨n, c⟩ := p
        have hk' := hk
        simp only [toConditionsAwareDecisionList, info] at hk' ⊢
        simp only [possibleDecisions, info, hk'.1, hk'.2, authorizer.ConditionsAwareDecision.PossibleDecisions]
        cases hg : authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go ((n, c) :: r) <;>
          simp [toDecisionSet, K8sAuthz.DecisionSet.union, authorizer.DecisionSet.union, authorizer.DecisionSet.singleton, authorizer.DecisionSet.Delete, hg]
    · simp only [toConditionsAwareDecision, containsUnconditionalAllowOrDeny, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
      exact hk.2

theorem failureDecision_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) : failureDecision (toConditionsAwareDecision d) = toDecision d.FailureDecision := by
  unfold failureDecision authorizer.ConditionsAwareDecision.FailureDecision
  rw [(info_toConditionsAwareDecision d).1]
  by_cases hd : d.PossibleDecisions.deny = true <;> simp [toDecisionSet, authorizer.DecisionSet.Has, hd, toDecision]

theorem isUnconditional_toConditionsAwareDecisionList (l : List (String × authorizer.ConditionsAwareDecision)) : isUnconditional (toConditionsAwareDecisionList l) = false := by
  cases l with
  | nil => rfl
  | cons p r => rfl

theorem isUnconditional_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) : isUnconditional (toConditionsAwareDecision d) = d.IsUnconditional := by
  cases d with
  | union l => simpa [toConditionsAwareDecision, authorizer.ConditionsAwareDecision.IsUnconditional, authorizer.ConditionsAwareDecision.IsAllow,
      authorizer.ConditionsAwareDecision.IsDeny, authorizer.ConditionsAwareDecision.IsNoOpinion] using isUnconditional_toConditionsAwareDecisionList l
  | _ => rfl

theorem wellFormed_toConditionsAwareDecisionList (l : List (String × authorizer.ConditionsAwareDecision))
    (h : ∀ x ∈ l, wellFormed (toConditionsAwareDecision x.2) = true) : wellFormed (toConditionsAwareDecisionList l) = true := by
  induction l with
  | nil => rfl
  | cons p r ih =>
    obtain ⟨n, c⟩ := p
    simp [toConditionsAwareDecisionList, wellFormed, isList_toConditionsAwareDecisionList, h (n, c) (by simp), ih (fun x hx => h x (by simp [hx]))]

/-- Mirror `wellFormed` gives the spec's `wellFormed`. -/
theorem wellFormed_toConditionsAwareDecision {d : authorizer.ConditionsAwareDecision} (hw : authorizer.ConditionsAwareDecision.WF d) :
    wellFormed (toConditionsAwareDecision d) = true := by
  induction hw with
  | deny => rfl
  | allow => rfl
  | noOpinion => rfl
  | conditionsMap m hm =>
    obtain ⟨_, _, h3, _⟩ := hm
    simp only [toConditionsAwareDecision, wellFormed]
    rcases h3 with h | h <;> simp [h, List.isEmpty_iff]
  | union l _ _ _ hc _ _ ih =>
    exact wellFormed_toConditionsAwareDecisionList l (fun x hx => ih x hx)

/-- Mirror `wellFormed` gives the spec's `good` (uses P-6). -/
theorem good_toConditionsAwareDecision {d : authorizer.ConditionsAwareDecision} (hw : authorizer.ConditionsAwareDecision.WF d) :
    good (toConditionsAwareDecision d) = true := by
  have hwf := wellFormed_toConditionsAwareDecision hw
  unfold good
  rw [hwf, Bool.true_and, isUnconditional_toConditionsAwareDecision]
  cases hu : d.IsUnconditional with
  | true => rfl
  | false =>
    have hna : d.IsAllow = false := by
      cases d <;> simp_all [authorizer.ConditionsAwareDecision.IsUnconditional, authorizer.ConditionsAwareDecision.IsAllow,
        authorizer.ConditionsAwareDecision.IsDeny, authorizer.ConditionsAwareDecision.IsNoOpinion]
    have h := authorizer.ConditionsAwareDecision.P_6_failureDecision_mem_WF hw hna
    rw [failureDecision_toConditionsAwareDecision, (info_toConditionsAwareDecision d).1]
    simpa [toDecisionSet_has] using h

/-- The oracle on condition maps induced by an oracle on conditions. -/
def mapOracle (o : MaybeEvaluateConditionFunc) : ConditionsMap → K8sAuthz.Decision :=
  fun m => toDecision (refSem o (.conditionsMap m))

theorem referenceSemantics_toConditionsAwareDecisionList (o : MaybeEvaluateConditionFunc) (l : List (String × authorizer.ConditionsAwareDecision))
    (h : ∀ x ∈ l, referenceSemantics (mapOracle o) (toConditionsAwareDecision x.2) = toDecision (refSem o x.2)) :
    referenceSemantics (mapOracle o) (toConditionsAwareDecisionList l) = toDecision (refSem.seq o l) := by
  induction l with
  | nil => rfl
  | cons p r ih =>
    obtain ⟨n, c⟩ := p
    have hc := h (n, c) (by simp)
    have hr := ih (fun x hx => h x (by simp [hx]))
    rw [authorizer.refSem_seq_cons]
    simp only [toConditionsAwareDecisionList, referenceSemantics, hc, hr]
    cases hx : refSem o c <;> simp [toDecision]

/-- The spec's reference fold is the mirror's `refSem` for a total oracle. -/
theorem referenceSemantics_toConditionsAwareDecision {o : MaybeEvaluateConditionFunc} (ho : o.Total) (d : authorizer.ConditionsAwareDecision) :
    referenceSemantics (mapOracle o) (toConditionsAwareDecision d) = toDecision (refSem o d) := by
  induction d using authorizer.CAD_induct with
  | hdeny r e => rfl
  | hallow r e => rfl
  | hnoOp r e => rfl
  | hmap m =>
    have hmem := authorizer.P_37_refSem_mem_PD ho (.conditionsMap m)
    have hp := (info_toConditionsAwareDecision (.conditionsMap m)).1
    have hp2 := toDecisionSet_has (authorizer.ConditionsAwareDecision.conditionsMap m).PossibleDecisions (refSem o (.conditionsMap m))
    rw [← hp, hmem] at hp2
    simp only [toConditionsAwareDecision, referenceSemantics, mapOracle]
    revert hp2
    generalize refSem o (.conditionsMap m) = r
    intro hp2
    simp only [toConditionsAwareDecision, possibleDecisions, info] at hp2
    cases r <;> simp_all [toDecision, clamp, K8sAuthz.DecisionSet.has]
  | hunion l ih =>
    rw [authorizer.refSem_union]
    exact referenceSemantics_toConditionsAwareDecisionList o l ih

end K8sAuthz.Bridge
