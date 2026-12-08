import CedarK8s.Proofs.Residuals

/-!
# Proofs, part 2: `full` on the residuals, and what the map of residuals means

The map `conditionsMapOfResiduals` evaluates, under the interpretation, to a decision `v` that is
`Faithful` to `full` (it allows only what `full` allows and keeps its Deny) and equal to `full` when
every residual that is not `false` is encodable.
-/

namespace CedarK8s

open K8sAuthz

variable (configuration : CedarConfiguration)

/-- `v` allows only what `f` allows, and keeps a Deny of `f`. -/
def Faithful (f v : Decision) : Prop := (v = .allow → f = .allow) ∧ (f = .deny → v = .deny)

/-- `full` computed on the residual policies. -/
def fullOfResiduals (d : (cedarWorld configuration).ConditionsData) (residualPolicies : List Cedar.TPE.ResidualPolicy) :
    Decision :=
  if residualPolicies.any (fun r => r.effect == .forbid && Fires (residualOutcome configuration d r)) then .deny
  else if residualPolicies.any (fun r => r.effect == .permit && (residualOutcome configuration d r).isTrue) then .allow
  else .noOpinion

theorem forall₂_any {α β : Type} {R : α → β → Prop} {l : List α} {l' : List β} (h : List.Forall₂ R l l')
    (f : α → Bool) (g : β → Bool) (hfg : ∀ a b, R a b → f a = g b) : l.any f = l'.any g := by
  induction h with
  | nil => rfl
  | cons hab _ ih => simp [List.any_cons, hfg _ _ hab, ih]

/-- **`full` is `full` of the residuals** on a valid and consistent request: Cedar preserves the
outcome of every policy, the error outcome included. -/
theorem full_eq_fullOfResiduals
    {a : (cedarWorld configuration).Attributes} {d : (cedarWorld configuration).ConditionsData}
    (hc : (cedarWorld configuration).Consistent a d) {rps : List Cedar.TPE.ResidualPolicy}
    (h : Adapter.residualPolicies configuration.schema configuration.policies
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 = .ok rps) :
    full configuration a d = fullOfResiduals configuration d rps := by
  have hequiv := Adapter.residualPolicies_equivalent hc h
  have hout : ∀ p r, (r.id = p.id ∧ r.effect = p.effect ∧
      (r.residual.evaluate (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2).toOption =
      (Cedar.Spec.evaluate p.toExpr (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2).toOption) →
      policyOutcome p (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2 =
        residualOutcome configuration d r := by
    intro p r ⟨_, _, ht⟩
    exact (Adapter.evaluationOutcome_congr ht).symm
  unfold full fullDecision fullOfResiduals
  have h1 := forall₂_any hequiv
    (fun p => p.effect == .forbid && ((policyOutcome p (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2).isTrue ||
      (policyOutcome p (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2).isError))
    (fun r => r.effect == .forbid && Fires (residualOutcome configuration d r))
    (fun p r hr => by rw [hout p r hr, hr.2.1]; rfl)
  have h2 := forall₂_any hequiv
    (fun p => p.effect == .permit && (policyOutcome p (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2).isTrue)
    (fun r => r.effect == .permit && (residualOutcome configuration d r).isTrue)
    (fun p r hr => by rw [hout p r hr, hr.2.1])
  rw [h1, h2]

/-! ### The map of the residual policies -/

variable {configuration}

theorem isFalse_outcome {d : (cedarWorld configuration).ConditionsData} {r : Cedar.TPE.ResidualPolicy}
    (h : r.isFalse = true) : residualOutcome configuration d r = .false :=
  Adapter.outcome_of_isFalse r _ _ h

theorem deny_any_iff (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) :
    (conditionsMapOfResiduals configuration rps).denyConditions.any
        (fun c => (conditionOutcome configuration d c).isTrue || (conditionOutcome configuration d c).isError) = true ↔
      ∃ r ∈ rps, r.isFalse = false ∧ r.effect = .forbid ∧ Fires (conditionOutcome configuration d (conditionOf configuration r)) = true := by
  simp only [conditionsMapOfResiduals, List.any_eq_true, List.mem_map, List.mem_filter, Bool.not_eq_true',
    beq_iff_eq]
  constructor
  · rintro ⟨c, ⟨r, ⟨⟨hr, hf⟩, hef⟩, rfl⟩, hfires⟩
    exact ⟨r, hr, hf, hef, hfires⟩
  · rintro ⟨r, hr, hf, hef, hfires⟩
    exact ⟨_, ⟨r, ⟨⟨hr, hf⟩, hef⟩, rfl⟩, hfires⟩

theorem allow_any_iff (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) :
    (conditionsMapOfResiduals configuration rps).allowConditions.any
        (fun c => (conditionOutcome configuration d c).isTrue) = true ↔
      ∃ r ∈ rps, r.isFalse = false ∧ r.effect = .permit ∧
        (conditionOutcome configuration d (conditionOf configuration r)).isTrue = true := by
  simp only [conditionsMapOfResiduals, List.any_eq_true, List.mem_map, List.mem_filter, Bool.not_eq_true',
    beq_iff_eq]
  constructor
  · rintro ⟨c, ⟨r, ⟨⟨hr, hf⟩, hef⟩, rfl⟩, hfires⟩
    exact ⟨r, hr, hf, hef, hfires⟩
  · rintro ⟨r, hr, hf, hef, hfires⟩
    exact ⟨_, ⟨r, ⟨⟨hr, hf⟩, hef⟩, rfl⟩, hfires⟩

/-- The map has a Deny condition that is true or errors, under the interpretation. -/
def denyFires (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  (conditionsMapOfResiduals configuration rps).denyConditions.any
    (fun c => (conditionOutcome configuration d c).isTrue || (conditionOutcome configuration d c).isError)

/-- The map has an Allow condition that is true, under the interpretation. -/
def allowTrue (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  (conditionsMapOfResiduals configuration rps).allowConditions.any
    (fun c => (conditionOutcome configuration d c).isTrue)

theorem evaluate_conditionsMapOfResiduals (d : (cedarWorld configuration).ConditionsData)
    (rps : List Cedar.TPE.ResidualPolicy) :
    (conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d) =
      if denyFires d rps = true then .deny else if allowTrue d rps = true then .allow else .noOpinion := by
  unfold ConditionsMap.evaluate denyFires allowTrue
  simp only [conditionsMapOfResiduals, List.any_nil]
  simp

def forbidFiresResidual (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  rps.any (fun r => r.effect == .forbid && Fires (residualOutcome configuration d r))

def permitTrueResidual (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  rps.any (fun r => r.effect == .permit && (residualOutcome configuration d r).isTrue)

theorem fullOfResiduals_eq (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) :
    fullOfResiduals configuration d rps =
      if forbidFiresResidual d rps = true then .deny else if permitTrueResidual d rps = true then .allow else .noOpinion := rfl

theorem not_isFalse_of_fires {d : (cedarWorld configuration).ConditionsData} {r : Cedar.TPE.ResidualPolicy}
    (h : Fires (residualOutcome configuration d r) = true) : r.isFalse = false := by
  by_contra hne
  have := isFalse_outcome (d := d) (Bool.not_eq_false _ ▸ hne)
  simp [Fires, this, BooleanOrError.isTrue, BooleanOrError.isError] at h

theorem not_isFalse_of_isTrue {d : (cedarWorld configuration).ConditionsData} {r : Cedar.TPE.ResidualPolicy}
    (h : (residualOutcome configuration d r).isTrue = true) : r.isFalse = false := by
  by_contra hne
  have := isFalse_outcome (d := d) (Bool.not_eq_false _ ▸ hne)
  simp [this, BooleanOrError.isTrue] at h

/-- A forbid of `full` is a Deny condition of the map. -/
theorem forbidFiresResidual_imp_denyFires (d : (cedarWorld configuration).ConditionsData)
    (rps : List Cedar.TPE.ResidualPolicy) (h : forbidFiresResidual d rps = true) : denyFires d rps = true := by
  unfold forbidFiresResidual at h
  simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at h
  obtain ⟨r, hr, hef, hfires⟩ := h
  apply (deny_any_iff d rps).mpr
  exact ⟨r, hr, not_isFalse_of_fires hfires, hef, fires_conditionOutcome_of_fires configuration d r hfires⟩

theorem allowTrue_imp_permitTrueResidual (d : (cedarWorld configuration).ConditionsData)
    (rps : List Cedar.TPE.ResidualPolicy) (h : allowTrue d rps = true) : permitTrueResidual d rps = true := by
  obtain ⟨r, hr, _, hef, htrue⟩ := (allow_any_iff d rps).mp h
  have ⟨htrue', _⟩ := isTrue_of_isTrue_conditionOutcome configuration d r htrue
  simp only [permitTrueResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
  exact ⟨r, hr, hef, htrue'⟩

theorem denyFires_imp_forbidFiresResidual (d : (cedarWorld configuration).ConditionsData)
    (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false → r.hasError = true ∨ (configuration.codec.encode r).isSome = true)
    (h : denyFires d rps = true) : forbidFiresResidual d rps = true := by
  obtain ⟨r, hr, hfalse, hef, hfires⟩ := (deny_any_iff d rps).mp h
  simp only [forbidFiresResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
  exact ⟨r, hr, hef, conditionOutcome_conditionOf_exact configuration d r (henc r hr hfalse) ▸ hfires⟩

theorem permitTrueResidual_imp_allowTrue (d : (cedarWorld configuration).ConditionsData)
    (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false → r.hasError = true ∨ (configuration.codec.encode r).isSome = true)
    (h : permitTrueResidual d rps = true) : allowTrue d rps = true := by
  simp only [permitTrueResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at h
  obtain ⟨r, hr, hef, htrue⟩ := h
  have hfalse := not_isFalse_of_isTrue htrue
  apply (allow_any_iff d rps).mpr
  exact ⟨r, hr, hfalse, hef, (conditionOutcome_conditionOf_exact configuration d r (henc r hr hfalse)).symm ▸ htrue⟩

/-- The map evaluates to a decision faithful to `full`. -/
theorem map_faithful (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy) :
    Faithful (fullOfResiduals configuration d rps)
      ((conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d)) := by
  rw [evaluate_conditionsMapOfResiduals, fullOfResiduals_eq]
  have h1 := forbidFiresResidual_imp_denyFires d rps
  have h2 := allowTrue_imp_permitTrueResidual d rps
  unfold Faithful
  cases hF : forbidFiresResidual d rps <;> cases hP : permitTrueResidual d rps <;>
    cases hDm : denyFires d rps <;> cases hAm : allowTrue d rps <;> simp_all

/-- When every residual that is still open is encodable, the map evaluates to `full`. -/
theorem map_exact (d : (cedarWorld configuration).ConditionsData) (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false → r.hasError = true ∨ (configuration.codec.encode r).isSome = true) :
    (conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d) =
      fullOfResiduals configuration d rps := by
  rw [evaluate_conditionsMapOfResiduals, fullOfResiduals_eq]
  have h1 := forbidFiresResidual_imp_denyFires d rps
  have h2 := allowTrue_imp_permitTrueResidual d rps
  have h3 := denyFires_imp_forbidFiresResidual d rps henc
  have h4 := permitTrueResidual_imp_allowTrue d rps henc
  cases hF : forbidFiresResidual d rps <;> cases hP : permitTrueResidual d rps <;>
    cases hDm : denyFires d rps <;> cases hAm : allowTrue d rps <;> simp_all

end CedarK8s
