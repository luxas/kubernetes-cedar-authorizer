import CedarK8s.Proofs.Authorizer
import CedarK8s.Proofs.Relation
import K8sAuthz.Proofs.Enforcement

/-!
# Proofs, part 6: the statements of `CedarK8s/Spec/Authorizer.lean`
-/

namespace CedarK8s

open K8sAuthz

theorem staticResult_fires (r : Cedar.TPE.ResidualPolicy) (h : r.hasError = true ∨ r.satisfied = true) :
    (staticResult r).isTrue = true ∨ (staticResult r).isError = true := by
  unfold staticResult
  by_cases hs : r.satisfied = true
  · simp [hs, ConditionEvaluationResult.isTrue]
  · have he : r.hasError = true := h.resolve_right hs
    have hf := Adapter.not_isFalse_of_hasError r he
    simp [hs, hf, he, ConditionEvaluationResult.isError]

theorem erroring_forbid_is_deny_at_authorization : ErroringForbidIsDenyAtAuthorization := by
  intro configuration a partialInput rps hpartial hrps ⟨r, hr, hef, hfire⟩
  unfold conditionsAwareAuthorize
  rw [hpartial]
  simp only
  rw [hrps]
  simp only
  have hfalse : r.isFalse = false := by
    rcases hfire with he | hs
    · exact Adapter.not_isFalse_of_hasError r he
    · exact Adapter.not_isFalse_of_satisfied r hs
  have hstatic : (staticConditionResult configuration (conditionOf configuration r)).isTrue = true ∨
      (staticConditionResult configuration (conditionOf configuration r)).isError = true := by
    rw [staticConditionResult_conditionOf]
    split
    · exact staticResult_fires r hfire
    · simp [ConditionEvaluationResult.isError]
  have hearly := (ConditionsMap.partiallyEvaluate_decides_early (staticConditionResult configuration)
    (conditionsMapOfResiduals configuration rps)).1 (by
      simp only [conditionsMapOfResiduals, List.any_eq_true, List.mem_map, List.mem_filter, Bool.or_eq_true,
        Bool.not_eq_true', beq_iff_eq]
      exact ⟨_, ⟨r, ⟨⟨hr, hfalse⟩, hef⟩, rfl⟩, hstatic⟩)
  unfold issueFromResiduals
  rw [hearly]
  split <;> rfl

theorem erroring_deny_condition_is_deny_at_evaluation : ErroringDenyConditionIsDenyAtEvaluation := by
  intro configuration m d c hc he
  show m.evaluate (conditionOutcome configuration d) = .deny
  unfold ConditionsMap.evaluate
  have : m.denyConditions.any (fun c => (conditionOutcome configuration d c).isTrue ||
      (conditionOutcome configuration d c).isError) = true := by
    simp only [List.any_eq_true, Bool.or_eq_true]
    exact ⟨c, hc, Or.inr he⟩
  simp [this]

theorem partial_evaluation_failure_is_deny : PartialEvaluationFailureIsDeny := by
  intro configuration a partialInput error hpartial h
  unfold conditionsAwareAuthorize
  rw [hpartial]
  simp only
  rw [h]

theorem out_of_scope_is_noOpinion : OutOfScopeIsNoOpinion := by
  intro configuration a hpartial
  unfold conditionsAwareAuthorize
  rw [hpartial]

theorem unbuildable_data_fails_closed : UnbuildableDataFailsClosed := by
  intro configuration x d hconcrete
  cases x with
  | unconditional decision => rfl
  | union inner => rfl
  | conditionsMap m =>
    have herror : ∀ c, conditionOutcome configuration d c = .error := by
      intro c; simp [conditionOutcome, hconcrete]
    show m.evaluate (conditionOutcome configuration d) = _
    obtain ⟨denyConditions, noOpinionConditions, allowConditions⟩ := m
    simp only [ConditionsMap.evaluate, herror, ConditionsAwareDecision.failureDecision,
      ConditionsAwareDecision.possibleDecisions, ConditionsMap.possibleDecisions]
    cases denyConditions <;> cases noOpinionConditions <;>
      simp [BooleanOrError.isTrue, BooleanOrError.isError]

theorem cedar_partialEvaluation_exact : CedarPartialEvaluationExact := by
  intro configuration a d hO hc hD
  exact partialEvaluation_exact (cedarAuthorizer configuration) _ (cedarAuthorizer_lawful configuration hO)
    (cedarPartialEvaluationSafe configuration) a d hc hD

theorem cedar_partialEvaluation_allowSound : CedarPartialEvaluationAllowSound := by
  intro configuration a d hO hc
  exact partialEvaluation_allowSound (cedarAuthorizer configuration) _ (cedarAuthorizer_sound configuration hO)
    (cedarPartialEvaluationSafe configuration) a d hc

theorem cedar_enforcement_forward : CedarEnforcementForward := by
  intro configuration Request attributesOf conditionsDataOf hO hconsistent request hserved
  exact enforcement_forward (cedarAuthorizer configuration) (cedarAuthorizer_sound configuration hO) _ _
    (hconsistent request) hserved

theorem cedar_enforcement_exact : CedarEnforcementExact := by
  intro configuration Request attributesOf conditionsDataOf hO hconsistent request hdomain
  exact enforcement_exact (cedarAuthorizer configuration) (cedarAuthorizer_lawful configuration hO) _ _
    (hconsistent request) hdomain

theorem cedarUnionMember_is : CedarUnionMemberIs :=
  fun _ _ => ⟨rfl, rfl, rfl, rfl, rfl⟩

theorem cedar_union_sound : CedarUnionSound := by
  intro configuration name others hO hnames hothers
  refine union_sound _ hnames ?_
  intro member hmem
  rcases List.mem_cons.mp hmem with rfl | hmem
  · exact cedarAuthorizer_sound configuration hO
  · exact hothers member hmem

theorem cedar_union_lawful : CedarUnionLawful := by
  intro configuration name others hO hnames hothers
  refine union_lawful _ hnames ?_
  intro member hmem
  rcases List.mem_cons.mp hmem with rfl | hmem
  · exact cedarAuthorizer_lawful configuration hO
  · exact hothers member hmem

end CedarK8s
