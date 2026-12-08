import CedarK8s.Spec.Authorizer
import K8sAuthz.Proofs.Authorizer

/-!
# Proofs, part 1: conditions, the interpretation, and the map of residual policies

Everything here is about a list of residual policies and the concrete request they are evaluated on.
`Fires` is what makes a `forbid` deny under Kubernetes semantics: true, or an error.
-/

namespace CedarK8s

open K8sAuthz

variable (configuration : CedarConfiguration)

/-- A `forbid` with this outcome denies: true, or an error. -/
def Fires (outcome : BooleanOrError) : Bool := outcome.isTrue || outcome.isError

/-- What a residual policy evaluates to on the concrete data. -/
def residualOutcome (d : (cedarWorld configuration).ConditionsData) (r : Cedar.TPE.ResidualPolicy) : BooleanOrError :=
  Adapter.evaluationOutcome (r.residual.evaluate (configuration.builder.toConcrete d).1
    (configuration.builder.toConcrete d).2)

theorem sameResidualPolicy_refl (r : Cedar.TPE.ResidualPolicy) : SameResidualPolicy r r :=
  ⟨rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩

theorem decodeCondition_conditionOf_some (r : Cedar.TPE.ResidualPolicy) (text : String)
    (h : configuration.codec.encode r = some text) :
    ∃ decoded, decodeCondition configuration (conditionOf configuration r) = some decoded ∧
      SameResidualPolicy r decoded := by
  obtain ⟨decoded, hdecode, hsame⟩ := configuration.codec.roundTrip r text h
  exact ⟨decoded, by simp [conditionOf, h, decodeCondition, hdecode], hsame⟩

theorem staticResult_of_same {r decoded : Cedar.TPE.ResidualPolicy} (h : SameResidualPolicy r decoded) :
    staticResult decoded = staticResult r := by
  obtain ⟨_, _, h1, h2, h3, _⟩ := h
  simp [staticResult, h1, h2, h3]

theorem decodeCondition_conditionOf_none (r : Cedar.TPE.ResidualPolicy)
    (h : configuration.codec.encode r = none) :
    decodeCondition configuration (conditionOf configuration r) = none := by
  simp [conditionOf, h, decodeCondition, residualPolicyType, unencodableResidualPolicyType]

/-- The interpretation of the condition of a residual policy: what it evaluates to if it was
encodable, an error if not. -/
theorem conditionOutcome_conditionOf (d : (cedarWorld configuration).ConditionsData) (r : Cedar.TPE.ResidualPolicy) :
    conditionOutcome configuration d (conditionOf configuration r) =
      if (configuration.codec.encode r).isSome then residualOutcome configuration d r else .error := by
  cases h : configuration.codec.encode r with
  | some text =>
    obtain ⟨decoded, hdecode, hsame⟩ := decodeCondition_conditionOf_some configuration r text h
    simp [conditionOutcome, hdecode, residualOutcome, hsame.2.2.2.2.2]
  | none => simp [conditionOutcome, decodeCondition_conditionOf_none configuration r h]

/-- What partial evaluation decided about the condition of a residual policy: what Cedar decided about
the residual if it was encodable, an error if not. -/
theorem staticConditionResult_conditionOf (r : Cedar.TPE.ResidualPolicy) :
    staticConditionResult configuration (conditionOf configuration r) =
      if (configuration.codec.encode r).isSome then staticResult r else .error := by
  cases h : configuration.codec.encode r with
  | some text =>
    obtain ⟨decoded, hdecode, hsame⟩ := decodeCondition_conditionOf_some configuration r text h
    simp [staticConditionResult, hdecode, staticResult_of_same hsame]
  | none => simp [staticConditionResult, decodeCondition_conditionOf_none configuration r h]

/-- Fires/true of the interpretation of a condition imply the same of the residual; the other
direction holds for an encodable one. -/
theorem fires_conditionOutcome_of_fires (d : (cedarWorld configuration).ConditionsData)
    (r : Cedar.TPE.ResidualPolicy) (h : Fires (residualOutcome configuration d r) = true) :
    Fires (conditionOutcome configuration d (conditionOf configuration r)) = true := by
  rw [conditionOutcome_conditionOf]
  split
  · exact h
  · simp [Fires, BooleanOrError.isError]

theorem fires_of_fires_conditionOutcome (d : (cedarWorld configuration).ConditionsData)
    (r : Cedar.TPE.ResidualPolicy) (hencodes : (configuration.codec.encode r).isSome = true)
    (h : Fires (conditionOutcome configuration d (conditionOf configuration r)) = true) :
    Fires (residualOutcome configuration d r) = true := by
  rw [conditionOutcome_conditionOf, if_pos hencodes] at h
  exact h

theorem isTrue_of_isTrue_conditionOutcome (d : (cedarWorld configuration).ConditionsData)
    (r : Cedar.TPE.ResidualPolicy)
    (h : (conditionOutcome configuration d (conditionOf configuration r)).isTrue = true) :
    (residualOutcome configuration d r).isTrue = true ∧ (configuration.codec.encode r).isSome = true := by
  rw [conditionOutcome_conditionOf] at h
  split at h
  · rename_i hs; exact ⟨h, hs⟩
  · simp [BooleanOrError.isTrue] at h

theorem isTrue_conditionOutcome_of_isTrue (d : (cedarWorld configuration).ConditionsData)
    (r : Cedar.TPE.ResidualPolicy) (hencodes : (configuration.codec.encode r).isSome = true)
    (h : (residualOutcome configuration d r).isTrue = true) :
    (conditionOutcome configuration d (conditionOf configuration r)).isTrue = true := by
  rw [conditionOutcome_conditionOf, if_pos hencodes]; exact h

/-- The interpretation of the condition of a residual policy is what the residual evaluates to, if it
is encodable or exactly `error`. -/
theorem conditionOutcome_conditionOf_exact (d : (cedarWorld configuration).ConditionsData)
    (r : Cedar.TPE.ResidualPolicy) (h : r.hasError = true ∨ (configuration.codec.encode r).isSome = true) :
    conditionOutcome configuration d (conditionOf configuration r) = residualOutcome configuration d r := by
  rw [conditionOutcome_conditionOf]
  split
  · rfl
  · rename_i hne
    have he : r.hasError = true := h.resolve_right hne
    exact (Adapter.outcome_of_hasError r _ _ he).symm

theorem conditionOf_carries_policy : ConditionOfCarriesPolicy := by
  intro configuration r
  unfold conditionOf
  cases h : configuration.codec.encode r <;>
    simp [residualPolicyType, unencodableResidualPolicyType]

/-! ### The static result agrees with the interpretation -/

theorem staticResult_agrees (d : (cedarWorld configuration).ConditionsData) (r : Cedar.TPE.ResidualPolicy) :
    staticResult r = .unevaluatable ∨
      staticResult r = (Adapter.evaluationOutcome (r.residual.evaluate (configuration.builder.toConcrete d).1
        (configuration.builder.toConcrete d).2)).toConditionEvaluationResult := by
  unfold staticResult
  by_cases h1 : r.satisfied = true
  · right; simp [h1, Adapter.outcome_of_satisfied r _ _ h1, BooleanOrError.toConditionEvaluationResult]
  · by_cases h2 : r.isFalse = true
    · right; simp [h1, h2, Adapter.outcome_of_isFalse r _ _ h2, BooleanOrError.toConditionEvaluationResult]
    · by_cases h3 : r.hasError = true
      · right; simp [h1, h2, h3, Adapter.outcome_of_hasError r _ _ h3, BooleanOrError.toConditionEvaluationResult]
      · left; simp [h1, h2, h3]

theorem staticConditionResult_agreesOn (d : (cedarWorld configuration).ConditionsData)
    (c : Condition (cedarWorld configuration).ConditionsData) :
    AgreesOn (staticConditionResult configuration) (conditionOutcome configuration d) c := by
  unfold AgreesOn staticConditionResult conditionOutcome
  cases h : decodeCondition configuration c with
  | none => right; simp [BooleanOrError.toConditionEvaluationResult]
  | some r => exact staticResult_agrees configuration d r

end CedarK8s
