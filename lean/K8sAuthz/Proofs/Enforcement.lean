import K8sAuthz.Spec.Hypotheses
import K8sAuthz.Proofs.Union

/-! # Proofs for `K8sAuthz.Spec.Enforcement` and `K8sAuthz.Spec.Hypotheses` -/

namespace K8sAuthz

open ConditionsAwareDecision

variable {W : World}

/-- Only an unconditional Allow folds down to Allow. -/
theorem ConditionsAwareDecision.unconditional_allow_of_foldDown {ConditionsData : Type}
    {x : ConditionsAwareDecision ConditionsData} (h : x.foldDown = .allow) : x = .unconditional .allow := by
  cases x with
  | unconditional y => simp only [foldDown] at h; rw [h]
  | conditionsMap m => exact absurd h (failureDecision_ne_allow _)
  | union l => exact absurd h (failureDecision_ne_allow _)

theorem enforcement_forward : EnforcementForward := by
  intro W full refinements A hS a d hc h
  have hi := hS.issued a d hc
  unfold served at h
  by_cases hp : (A.conditionsAwareAuthorize a).possibleDecisions.has .allow = false
  · simp [hp] at h
  · have hp' : (A.conditionsAwareAuthorize a).possibleDecisions.has .allow = true := by simpa using hp
    simp only [hp', Bool.true_eq_false, ite_false] at h
    cases hu : (A.conditionsAwareAuthorize a).isUnconditional with
    | true =>
      simp only [hu, ite_true, beq_iff_eq] at h
      have hx := unconditional_allow_of_foldDown h
      rw [hx] at hi
      exact hS.allowSoundUnconditional a d hc hi
    | false =>
      simp only [hu, Bool.false_eq_true, ite_false, beq_iff_eq] at h
      exact (guard_sound A hS).allowSoundEvaluate a d hc _ hi hu h

theorem enforcement_exact : EnforcementExact := by
  intro W Domain full refinements A hL a d hc hD
  have hi := hL.sound.issued a d hc
  have hmem := hL.fullPossible a d hc hD _ hi
  unfold served
  by_cases hp : (A.conditionsAwareAuthorize a).possibleDecisions.has .allow = false
  · have : full a d ≠ .allow := fun e => by rw [e, hp] at hmem; cases hmem
    simp [hp, this]
  · have hp' : (A.conditionsAwareAuthorize a).possibleDecisions.has .allow = true := by simpa using hp
    simp only [hp', Bool.true_eq_false, ite_false]
    cases hu : (A.conditionsAwareAuthorize a).isUnconditional with
    | true =>
      cases hx : A.conditionsAwareAuthorize a with
      | unconditional y =>
        rw [hx] at hi
        have := hL.exactUnconditional a d hc hD y hi
        simp only [ite_true, foldDown]
        rw [this]
        cases full a d <;> rfl
      | conditionsMap m => rw [hx] at hu; simp [isUnconditional] at hu
      | union l => rw [hx] at hu; simp [isUnconditional] at hu
    | false =>
      simp only [Bool.false_eq_true, ite_false]
      rw [guard_inert A hL a d hc hD _ hi hu, hL.exactEvaluate a d hc hD _ hi hu]
      cases full a d <;> rfl

theorem union_enforcement_forward : UnionEnforcementForward := by
  intro W members hnames hS a d hc h
  exact enforcement_forward _ (union_sound members hnames hS) a d hc h

theorem union_enforcement_exact : UnionEnforcementExact := by
  intro W members hnames hL a d hc hD
  exact enforcement_exact _ (union_lawful members hnames hL) a d hc hD

theorem unaware_fail_closed : UnawareFailClosed := by
  intro W full refinements A hS a h
  have h2 := (hS.authorizeNotMorePermissive a).1
  rw [h] at h2
  have : (A.conditionsAwareAuthorize a).foldDown = .allow := by
    revert h2
    cases (A.conditionsAwareAuthorize a).foldDown <;> decide
  exact unconditional_allow_of_foldDown this

theorem unaware_allow_is_full : UnawareAllowIsFull := by
  intro W full refinements A hS a d hc h
  have hi := hS.issued a d hc
  rw [unaware_fail_closed A hS a h] at hi
  exact hS.allowSoundUnconditional a d hc hi

theorem failClosedIsDeny_of_sound : FailClosedIsDenyOfSound := by
  intro W full refinements A hS a d hc hf
  obtain ⟨_, h2, h3⟩ := hS.denyFaithful a d hc hf _ (hS.issued a d hc)
  exact ⟨h2, h3⟩

theorem servedWith_self : ServedWithSelf := by
  intro W A
  rfl

theorem servedWith_needs_allow_possible : ServedWithNeedsAllowPossible := by
  intro W issuer evaluator a d h
  unfold servedWith at h
  by_cases hp : (issuer.conditionsAwareAuthorize a).possibleDecisions.has .allow = false
  · simp [hp] at h
  · simpa using hp

/-- With the same `evaluateConditions`, the evaluator can stand in for the issuer. -/
theorem servedWith_of_evaluatorIsIssuer {issuer evaluator : Authorizer W}
    (h : EvaluatorIsIssuer issuer evaluator) : servedWith issuer evaluator = served issuer := by
  funext a d
  have hg : (guard evaluator).evaluateConditions = (guard issuer).evaluateConditions := by
    funext x e
    simp only [guard, h.2]
  unfold servedWith served
  rw [hg]

theorem servedWith_of_unconditional : ServedWithUnconditional := by
  intro W issuer evaluator a d h
  unfold servedWith served
  simp [h]

theorem servedWith_of_evaluateConditions : ServedWithDependsOnEvaluateConditionsOnly := by
  intro W issuer evaluator evaluator' h
  funext a d
  have hg : (guard evaluator).evaluateConditions = (guard evaluator').evaluateConditions := by
    funext x e
    simp only [guard, h]
  unfold servedWith
  rw [hg]

theorem request_enforcement_forward : RequestEnforcementForward := by
  intro W full refinements issuer evaluator Request attributesOf conditionsDataOf hS hC hE request h
  rw [servedWith_of_evaluatorIsIssuer hE] at h
  exact enforcement_forward issuer hS _ _ (hC request) h

theorem request_enforcement_exact : RequestEnforcementExact := by
  intro W Domain full refinements issuer evaluator Request attributesOf conditionsDataOf hL hC hE request hD
  rw [servedWith_of_evaluatorIsIssuer hE]
  exact enforcement_exact issuer hL _ _ (hC request) hD

theorem committed_enforcement_forward : CommittedEnforcementForward := by
  intro W full refinements issuer evaluator Object conditionsDataOf attributes validated committed hS hc hE hV h
  rw [servedWith_of_evaluatorIsIssuer hE] at h
  rw [← hV]
  exact enforcement_forward issuer hS _ _ hc h

end K8sAuthz
