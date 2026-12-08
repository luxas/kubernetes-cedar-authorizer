import K8sAuthz.Examples.Counterexamples

/-!
# `K8sAuthz.Examples.Instances`: every theorem of the spec applied once

`NonVacuity.lean` builds the instances (toy authorizers and unions). This file applies to them the
theorems that `NonVacuity.lean` does not use directly, so that each one is seen to have premises
that hold together on non-trivial data. Adapted from instances a blind reviewer built in scratch.
-/

namespace K8sAuthz.Examples

open K8sAuthz ConditionsAwareDecision

/-! ## The vacuity guard has an instance: a world where no pair is consistent -/

/-- A world with no consistent pair. Every `Lawful` clause about consistent requests holds. -/
def emptyWorld : World where
  Attributes := Unit
  ConditionsData := Unit
  Consistent _ _ := False

def emptyWorldAuthorizer : Authorizer emptyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .unconditional .noOpinion
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none

/-- `lawful_of_empty_consistent`: with no consistent pair, even the refinements `fun _ _ _ => False`
give `Lawful`. This is why `Consistent` has to be shown non-empty (`toyWorld_consistent_nontrivial`). -/
theorem emptyWorldAuthorizer_lawful :
    Lawful (fun _ _ => True) (fun _ _ => Decision.noOpinion) (fun _ _ _ => False) emptyWorldAuthorizer :=
  lawful_of_empty_consistent _ _ _ emptyWorldAuthorizer (fun _ _ h => h) (fun _ => rfl) (fun _ _ => rfl)
    (fun _ => ⟨Nat.le_refl _, fun h => h⟩)

/-! ## A union with a member that is exact only on a domain -/

/-- `failsClosedAuthorizer` as a union member, exact where it knows the data bit. -/
def failsClosedMember : UnionMember toyWorld :=
  ⟨"fails-closed", failsClosedAuthorizer, fun a _ => a ≠ none, toyFull, plainRefinements failsClosedAuthorizer⟩

theorem failsClosedUnion_lawful :
    Lawful (unionDomain [failsClosedMember, strictMember]) (unionFull [failsClosedMember, strictMember])
      (unionRefinements [failsClosedMember, strictMember]) (unionOfMembers [failsClosedMember, strictMember]) := by
  refine union_lawful _ (by decide) ?_
  intro m hm
  simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl
  · exact failsClosedAuthorizer_lawful
  · exact strictAuthorizer_lawful

/-- The union's domain is not everything: without the data bit the first member is outside its own. -/
example : ¬ unionDomain [failsClosedMember, strictMember] none true := by
  simp [unionDomain, failsClosedMember]

/-- `union_enforcement_exact` with a domain that is not everything. -/
theorem failsClosedUnion_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) (hD : a ≠ none) :
    served (unionOfMembers [failsClosedMember, strictMember]) a d =
      decide (unionFull [failsClosedMember, strictMember] a d = .allow) :=
  union_enforcement_exact [failsClosedMember, strictMember] (by decide) (by
    intro m hm
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl
    · exact failsClosedAuthorizer_lawful
    · exact strictAuthorizer_lawful) a d hc ⟨hD, trivial, trivial⟩

/-- `union_enforcement_forward` holds on every consistent request, also outside the domain. -/
theorem failsClosedUnion_forward (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d)
    (h : served (unionOfMembers [failsClosedMember, strictMember]) a d = true) :
    unionFull [failsClosedMember, strictMember] a d = .allow :=
  union_enforcement_forward [failsClosedMember, strictMember] (by decide) (by
    intro m hm
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl
    · exact failsClosedAuthorizer_lawful.sound
    · exact strictAuthorizer_lawful.sound) a d hc h

/-- `enforcement_forward` for an authorizer that is `Sound` but not `Lawful` everywhere. -/
example := enforcement_forward failsClosedAuthorizer failsClosedAuthorizer_lawful.sound

/-! ## Partial evaluation safe for a union of two members -/

/-- `union_partialEvaluationSafe` on two members that define their own conditions. -/
theorem toyStrictUnion_selfEvaluationSafe :
    PartialEvaluationSafe (fun d c => c.selfEvaluate d) (unionRefinements [toyMember, strictMember])
      (unionOfMembers [toyMember, strictMember]) := by
  refine union_partialEvaluationSafe [toyMember, strictMember] _ (by decide) ?_ ?_
  · intro m hm
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl
    · exact toyAuthorizer_lawful.sound
    · exact strictAuthorizer_lawful.sound
  · intro m hm
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl
    · exact toyAuthorizer_selfEvaluationSafe
    · refine plain_partialEvaluationSafe strictAuthorizer _ (fun a inner h => (by cases h))
        (fun a d m _ _ => ⟨_, rfl⟩) ?_
      intro a d m f _ hissued _ c hmem
      injection hissued with hissued
      subst hissued
      left
      simp only [ConditionsMap.all, List.cons_append, List.nil_append, List.mem_cons, List.mem_nil_iff,
        or_false] at hmem
      rcases hmem with rfl | rfl | rfl <;> rfl

/-! ## The guard, the fold, and the hypotheses on instances -/

example := guard_inert toyAuthorizer toyAuthorizer_lawful none true (Or.inl rfl) trivial _
  (toyAuthorizer_lawful.sound.issued none true (Or.inl rfl)) (by decide)
example := guard_sound toyAuthorizer toyAuthorizer_lawful.sound
example := guard_lawful toyAuthorizer toyAuthorizer_lawful
example := guard_guarded toyAuthorizer
example : (guard toyAuthorizer).evaluateConditions (toyAuthorizer.conditionsAwareAuthorize none) true = .allow := by
  decide
example := conditionsMap_means_fold strictAuthorizer strictAuthorizer_lawful none false _ _ (Or.inl rfl) trivial rfl rfl
example := unaware_fail_closed toyAuthorizer toyAuthorizer_lawful.sound (some true) rfl
example := unaware_allow_is_full toyAuthorizer toyAuthorizer_lawful.sound (some true) true (Or.inr rfl) rfl
example := failClosedIsDeny_of_sound strictAuthorizer strictAuthorizer_lawful.sound
example := effectiveResult_eq_interpretation (fun _ => BooleanOrError.true) true dataIsTrue (by
  right; simp [Condition.selfEvaluate, dataIsTrue, BooleanOrError.toConditionEvaluationResult])

/-! ## A map that partial evaluation shrinks, as an instance of `PartiallyEvaluateRefines` -/

/-- A Deny condition that evaluates itself to false. -/
def falseDenyCondition : Condition Unit := { id := "example.com/false-deny", evaluate := some (fun _ => .false) }
/-- A Deny condition without an evaluate function of its own. -/
def opaqueDenyCondition : Condition Unit := { id := "example.com/opaque-deny" }

example : ((ConditionsMap.mk [falseDenyCondition, opaqueDenyCondition] [] []).partiallyEvaluate
    (fun c => c.selfEvaluate ())) = .conditionsMap ⟨[opaqueDenyCondition], [], []⟩ := by
  simp [ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount,
    ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, Condition.selfEvaluate, falseDenyCondition,
    opaqueDenyCondition, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError,
    ConditionEvaluationResult.isUnevaluatable]

/-- `ConditionsMap.partiallyEvaluate_refines` on it, with what the issuer says: both conditions
false. The result is the second branch of the statement: a smaller map that `Refines` the original. -/
example := ConditionsMap.partiallyEvaluate_refines (fun c => c.selfEvaluate ()) (fun _ => BooleanOrError.false)
  (ConditionsMap.mk [falseDenyCondition, opaqueDenyCondition] [] []) (by
    intro c hc
    simp only [ConditionsMap.all, List.cons_append, List.nil_append, List.mem_cons, List.mem_nil_iff,
      or_false] at hc
    rcases hc with rfl | rfl
    · right; rfl
    · left; rfl)

end K8sAuthz.Examples
