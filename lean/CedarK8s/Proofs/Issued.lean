import CedarK8s.Proofs.Residuals

/-!
# Proofs, part 2: `full` on the residuals, and what the map of residuals means

The map `conditionsMapOfResiduals` evaluates, under the interpretation, to a decision `v` that is
`Faithful` to `full` (it allows only what `full` allows and keeps its Deny) and equal to `full` when
every residual that is neither `false` nor `error` is encodable.
-/

namespace CedarK8s

open K8sAuthz

variable (configuration : CedarConfiguration)

/-- `v` allows only what `f` allows, and keeps a Deny of `f`. -/
def Faithful (f v : Decision) : Prop := (v = .allow → f = .allow) ∧ (f = .deny → v = .deny)

/-- `full` computed on the residual policies, for the concrete data with the action of the attributes. -/
def fullOfResiduals (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (residualPolicies : List Cedar.TPE.ResidualPolicy) : Decision :=
  if residualPolicies.any (fun r => r.effect == .forbid && Fires (residualOutcome concreteInput action r)) then .deny
  else if residualPolicies.any (fun r => r.effect == .permit && (residualOutcome concreteInput action r).isTrue) then .allow
  else .noOpinion

theorem forall₂_any {α β : Type} {R : α → β → Prop} {l : List α} {l' : List β} (h : List.Forall₂ R l l')
    (f : α → Bool) (g : β → Bool) (hfg : ∀ a b, R a b → f a = g b) : l.any f = l'.any g := by
  induction h with
  | nil => rfl
  | cons hab _ ih => simp [List.any_cons, hfg _ _ hab, ih]

/-- What `Consistent` gives once the builder's answers are known: Cedar's checked relation, for the
concrete request with the action of the attributes (and, for a read, that the object is selected). -/
theorem valid_of_consistent {a : (cedarWorld configuration).Attributes}
    {d : (cedarWorld configuration).ConditionsData}
    {partialInput : Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hpartial : configuration.builder.toPartial a = some partialInput)
    (hconcrete : configuration.builder.toConcrete d = some concreteInput) :
    (cedarWorld configuration).Consistent a d →
      Adapter.isValidAndConsistent configuration.schema
        (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
        partialInput.1 partialInput.2 = .ok () := by
  intro h
  simp only [cedarWorld, hpartial, hconcrete] at h
  exact h.1

/-- A consistent pair is one the builder answers for. -/
theorem builder_of_consistent {a : (cedarWorld configuration).Attributes}
    {d : (cedarWorld configuration).ConditionsData} (hc : (cedarWorld configuration).Consistent a d) :
    ∃ partialInput concreteInput,
      configuration.builder.toPartial a = some partialInput ∧
      configuration.builder.toConcrete d = some concreteInput ∧
      Adapter.isValidAndConsistent configuration.schema
        (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
        partialInput.1 partialInput.2 = .ok () := by
  cases hp : configuration.builder.toPartial a with
  | none => simp [cedarWorld, hp] at hc
  | some partialInput =>
    cases hd : configuration.builder.toConcrete d with
    | none => simp [cedarWorld, hp, hd] at hc
    | some concreteInput =>
      exact ⟨partialInput, concreteInput, rfl, rfl, valid_of_consistent configuration hp hd hc⟩

/-- **`full` is `full` of the residuals** on a valid and consistent request: Cedar preserves the
outcome of every policy, the error outcome included. -/
theorem full_eq_fullOfResiduals
    {a : (cedarWorld configuration).Attributes} {d : (cedarWorld configuration).ConditionsData}
    {partialInput : Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hpartial : configuration.builder.toPartial a = some partialInput)
    (hconcrete : configuration.builder.toConcrete d = some concreteInput)
    (hvalid : Adapter.isValidAndConsistent configuration.schema
      (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
      partialInput.1 partialInput.2 = .ok ())
    {rps : List Cedar.TPE.ResidualPolicy}
    (h : Adapter.residualPolicies configuration.schema configuration.policies
      partialInput.1 partialInput.2 = .ok rps) :
    full configuration a d = fullOfResiduals concreteInput partialInput.1.action rps := by
  have hequiv := Adapter.residualPolicies_equivalent hvalid h
  have hout : ∀ p r, (r.id = p.id ∧ r.effect = p.effect ∧
      (r.residual.evaluate (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2).toOption =
      (Cedar.Spec.evaluate p.toExpr (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2).toOption) →
      policyOutcome p (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2 =
        residualOutcome concreteInput partialInput.1.action r := by
    intro p r ⟨_, _, ht⟩
    exact (Adapter.evaluationOutcome_congr ht).symm
  simp only [full, hpartial, hconcrete]
  unfold fullDecision fullOfResiduals
  have h1 := forall₂_any hequiv
    (fun p => p.effect == .forbid &&
      ((policyOutcome p (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2).isTrue ||
      (policyOutcome p (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2).isError))
    (fun r => r.effect == .forbid && Fires (residualOutcome concreteInput partialInput.1.action r))
    (fun p r hr => by rw [hout p r hr, hr.2.1]; rfl)
  have h2 := forall₂_any hequiv
    (fun p => p.effect == .permit &&
      (policyOutcome p (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2).isTrue)
    (fun r => r.effect == .permit && (residualOutcome concreteInput partialInput.1.action r).isTrue)
    (fun p r hr => by rw [hout p r hr, hr.2.1])
  rw [h1, h2]

/-! ### The map of the residual policies -/

variable {configuration}

theorem isFalse_outcome {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities} {action : Cedar.Spec.EntityUID}
    {r : Cedar.TPE.ResidualPolicy} (h : r.isFalse = true) : residualOutcome concreteInput action r = .false :=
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

def forbidFiresResidual (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  rps.any (fun r => r.effect == .forbid && Fires (residualOutcome concreteInput action r))

def permitTrueResidual (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (rps : List Cedar.TPE.ResidualPolicy) : Bool :=
  rps.any (fun r => r.effect == .permit && (residualOutcome concreteInput action r).isTrue)

theorem fullOfResiduals_eq (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (rps : List Cedar.TPE.ResidualPolicy) :
    fullOfResiduals concreteInput action rps =
      if forbidFiresResidual concreteInput action rps = true then .deny
      else if permitTrueResidual concreteInput action rps = true then .allow else .noOpinion := rfl

theorem not_isFalse_of_fires {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    {action : Cedar.Spec.EntityUID} {r : Cedar.TPE.ResidualPolicy}
    (h : Fires (residualOutcome concreteInput action r) = true) : r.isFalse = false := by
  by_contra hne
  have := isFalse_outcome (concreteInput := concreteInput) (action := action) (Bool.not_eq_false _ ▸ hne)
  simp [Fires, this, BooleanOrError.isTrue, BooleanOrError.isError] at h

theorem not_isFalse_of_isTrue {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    {action : Cedar.Spec.EntityUID} {r : Cedar.TPE.ResidualPolicy}
    (h : (residualOutcome concreteInput action r).isTrue = true) : r.isFalse = false := by
  by_contra hne
  have := isFalse_outcome (concreteInput := concreteInput) (action := action) (Bool.not_eq_false _ ▸ hne)
  simp [this, BooleanOrError.isTrue] at h

section Map

variable {d : (cedarWorld configuration).ConditionsData}
  {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
  (hconcrete : configuration.builder.toConcrete d = some concreteInput) (action : Cedar.Spec.EntityUID)

include hconcrete

/-- A forbid of `full` is a Deny condition of the map. -/
theorem forbidFiresResidual_imp_denyFires (rps : List Cedar.TPE.ResidualPolicy)
    (h : forbidFiresResidual concreteInput action rps = true) : denyFires d rps = true := by
  unfold forbidFiresResidual at h
  simp only [List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at h
  obtain ⟨r, hr, hef, hfires⟩ := h
  apply (deny_any_iff d rps).mpr
  exact ⟨r, hr, not_isFalse_of_fires hfires, hef, fires_conditionOutcome_of_fires hconcrete action r hfires⟩

theorem allowTrue_imp_permitTrueResidual (rps : List Cedar.TPE.ResidualPolicy) (h : allowTrue d rps = true) :
    permitTrueResidual concreteInput action rps = true := by
  obtain ⟨r, hr, _, hef, htrue⟩ := (allow_any_iff d rps).mp h
  have ⟨htrue', _⟩ := isTrue_of_isTrue_conditionOutcome hconcrete action r htrue
  simp only [permitTrueResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
  exact ⟨r, hr, hef, htrue'⟩

theorem denyFires_imp_forbidFiresResidual (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false →
      r.hasError = true ∨ (encodeResidualPolicy configuration r).isSome = true)
    (h : denyFires d rps = true) : forbidFiresResidual concreteInput action rps = true := by
  obtain ⟨r, hr, hfalse, hef, hfires⟩ := (deny_any_iff d rps).mp h
  simp only [forbidFiresResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq]
  exact ⟨r, hr, hef, conditionOutcome_conditionOf_exact hconcrete action r (henc r hr hfalse) ▸ hfires⟩

theorem permitTrueResidual_imp_allowTrue (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false →
      r.hasError = true ∨ (encodeResidualPolicy configuration r).isSome = true)
    (h : permitTrueResidual concreteInput action rps = true) : allowTrue d rps = true := by
  simp only [permitTrueResidual, List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at h
  obtain ⟨r, hr, hef, htrue⟩ := h
  have hfalse := not_isFalse_of_isTrue htrue
  apply (allow_any_iff d rps).mpr
  exact ⟨r, hr, hfalse, hef, (conditionOutcome_conditionOf_exact hconcrete action r (henc r hr hfalse)).symm ▸ htrue⟩

/-- The map evaluates to a decision faithful to `full`. -/
theorem map_faithful (rps : List Cedar.TPE.ResidualPolicy) :
    Faithful (fullOfResiduals concreteInput action rps)
      ((conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d)) := by
  rw [evaluate_conditionsMapOfResiduals, fullOfResiduals_eq]
  have h1 := forbidFiresResidual_imp_denyFires hconcrete action rps
  have h2 := allowTrue_imp_permitTrueResidual hconcrete action rps
  unfold Faithful
  cases hF : forbidFiresResidual concreteInput action rps <;> cases hP : permitTrueResidual concreteInput action rps <;>
    cases hDm : denyFires d rps <;> cases hAm : allowTrue d rps <;> simp_all

/-- When every residual that is neither `false` nor `error` is encodable, the map evaluates to `full`. -/
theorem map_exact (rps : List Cedar.TPE.ResidualPolicy)
    (henc : ∀ r ∈ rps, r.isFalse = false →
      r.hasError = true ∨ (encodeResidualPolicy configuration r).isSome = true) :
    (conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d) =
      fullOfResiduals concreteInput action rps := by
  rw [evaluate_conditionsMapOfResiduals, fullOfResiduals_eq]
  have h1 := forbidFiresResidual_imp_denyFires hconcrete action rps
  have h2 := allowTrue_imp_permitTrueResidual hconcrete action rps
  have h3 := denyFires_imp_forbidFiresResidual hconcrete action rps henc
  have h4 := permitTrueResidual_imp_allowTrue hconcrete action rps henc
  cases hF : forbidFiresResidual concreteInput action rps <;> cases hP : permitTrueResidual concreteInput action rps <;>
    cases hDm : denyFires d rps <;> cases hAm : allowTrue d rps <;> simp_all

end Map

end CedarK8s
