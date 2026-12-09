import CedarK8s.Spec.Authorizer
import Cedar.Thm.Authorization

/-!
# Proofs, part 5: `full` and Cedar's `isAuthorized`
-/

namespace CedarK8s

open K8sAuthz

theorem satisfied_iff_isTrue (p : Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) :
    Cedar.Spec.satisfied p req es = true ↔ (policyOutcome p req es).isTrue = true := by
  unfold Cedar.Spec.satisfied policyOutcome Adapter.evaluationOutcome
  cases hr : Cedar.Spec.evaluate p.toExpr req es with
  | error e => simp [BooleanOrError.isTrue]
  | ok v =>
    rcases v with ⟨b | i | s | e⟩ | s | r | x
    · cases b <;> simp [BooleanOrError.isTrue]
    all_goals simp [BooleanOrError.isTrue]

theorem hasError_iff_isError (p : Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) :
    Cedar.Spec.hasError p req es = true ↔ (policyOutcome p req es).isError = true := by
  unfold Cedar.Spec.hasError policyOutcome Adapter.evaluationOutcome
  cases hr : Cedar.Spec.evaluate p.toExpr req es with
  | error e => simp [BooleanOrError.isError]
  | ok v =>
    rcases v with ⟨b | i | s | e⟩ | s | r | x
    · cases b <;> simp [BooleanOrError.isError]
    all_goals simp [BooleanOrError.isError]

theorem not_isError_of_isTrue {o : BooleanOrError} (h : o.isTrue = true) : o.isError = false := by
  cases o <;> simp_all [BooleanOrError.isTrue, BooleanOrError.isError]

theorem fullDecision_le_isAuthorized : FullNotMorePermissiveThanIsAuthorized := by
  intro policies req es
  constructor
  · intro h
    unfold fullDecision at h
    split at h
    · cases h
    · rename_i hf
      split at h
      · rename_i hp
        rw [← Cedar.Thm.allowed_iff_explicitly_permitted_and_not_denied]
        simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true, not_exists, not_and] at hf hp
        obtain ⟨p, hmem, hef, htrue⟩ := hp
        refine ⟨⟨p, hmem, hef, (satisfied_iff_isTrue p req es).mpr htrue⟩, ?_⟩
        rintro ⟨q, hq, heq, hsat⟩
        exact hf q hq heq (Or.inl ((satisfied_iff_isTrue q req es).mp hsat))
      · cases h
  · intro h
    have hne : ¬ ((Cedar.Spec.satisfiedPolicies .forbid policies req es).isEmpty = true) := h
    have hfb : Cedar.Thm.IsExplicitlyForbidden req es policies := by
      rw [Cedar.Thm.explicitly_forbidden_iff_satisfying_forbid]; simpa using hne
    obtain ⟨p, hmem, hef, hsat⟩ := hfb
    unfold fullDecision
    have : policies.any (fun p => p.effect == .forbid &&
        ((policyOutcome p req es).isTrue || (policyOutcome p req es).isError)) = true := by
      simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true]
      exact ⟨p, hmem, hef, Or.inl ((satisfied_iff_isTrue p req es).mp hsat)⟩
    simp [this]

theorem fullDecision_eq_isAuthorized_of_no_erroring_forbid : FullEqIsAuthorizedWithoutErroringForbid := by
  intro policies req es hno
  have hle := fullDecision_le_isAuthorized policies req es
  refine ⟨⟨hle.1, fun h => ?_⟩, ⟨fun h => ?_, hle.2⟩⟩
  · -- Cedar allows: a permit is satisfied, no forbid is satisfied, none errors
    rw [← Cedar.Thm.allowed_iff_explicitly_permitted_and_not_denied] at h
    obtain ⟨⟨p, hmem, hef, hsat⟩, hnf⟩ := h
    unfold fullDecision
    have hnofire : ¬ policies.any (fun p => p.effect == .forbid &&
        ((policyOutcome p req es).isTrue || (policyOutcome p req es).isError)) = true := by
      simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true, not_exists, not_and]
      intro q hq hqe hfire
      rcases hfire with ht | he
      · exact hnf ⟨q, hq, hqe, (satisfied_iff_isTrue q req es).mpr ht⟩
      · have := hno q hq hqe
        rw [Bool.eq_false_iff] at this
        exact this ((hasError_iff_isError q req es).mpr he)
    have hperm : policies.any (fun p => p.effect == .permit && (policyOutcome p req es).isTrue) = true := by
      simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
      exact ⟨p, hmem, hef, (satisfied_iff_isTrue p req es).mp hsat⟩
    simp [hnofire, hperm]
  · -- full denies: a forbid fires; none errors, so it is satisfied
    unfold fullDecision at h
    split at h
    · rename_i hf
      simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true] at hf
      obtain ⟨p, hmem, hef, hfire⟩ := hf
      have hsat : Cedar.Thm.IsExplicitlyForbidden req es policies := by
        refine ⟨p, hmem, hef, ?_⟩
        rcases hfire with ht | he
        · exact (satisfied_iff_isTrue p req es).mpr ht
        · have := hno p hmem hef
          rw [Bool.eq_false_iff] at this
          exact absurd ((hasError_iff_isError p req es).mpr he) this
      rw [Cedar.Thm.explicitly_forbidden_iff_satisfying_forbid] at hsat
      simpa using hsat
    · split at h <;> cases h

end CedarK8s
