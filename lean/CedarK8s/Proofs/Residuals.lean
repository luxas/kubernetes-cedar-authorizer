import CedarK8s.Spec.Authorizer
import K8sAuthz.Proofs.Authorizer

/-!
# Proofs, part 1: conditions, the interpretation, and the map of residual policies

Everything here is about a list of residual policies and the concrete request they are evaluated on.
`Fires` is what makes a `forbid` deny under Kubernetes semantics: true, or an error.

The concrete request is the one the data gives, `concreteInput`, with the action of the attributes
put in place of its placeholder (`residualOutcome`). The interpretation evaluates with the
placeholder; `conditionOutcome_conditionOf` is where the two meet.
-/

namespace CedarK8s

open K8sAuthz

variable (configuration : CedarConfiguration)

/-- A `forbid` with this outcome denies: true, or an error. -/
def Fires (outcome : BooleanOrError) : Bool := outcome.isTrue || outcome.isError

/-- What a residual policy evaluates to on the concrete data, with the action of the attributes. -/
def residualOutcome (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (r : Cedar.TPE.ResidualPolicy) : BooleanOrError :=
  Adapter.evaluationOutcome (r.residual.evaluate (Adapter.withAction concreteInput.1 action) concreteInput.2)

theorem sameResidualPolicy_refl (r : Cedar.TPE.ResidualPolicy) : SameResidualPolicy r r :=
  ⟨rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩

/-- An encodable residual policy does not read the action, and the codec carries it. -/
theorem encodeResidualPolicy_some {r : Cedar.TPE.ResidualPolicy} {text : String}
    (h : encodeResidualPolicy configuration r = some text) :
    Adapter.mentionsAction r.residual = false ∧ configuration.codec.encode r = some text := by
  unfold encodeResidualPolicy at h
  split at h
  · cases h
  · rename_i hno
    exact ⟨by simpa using hno, h⟩

theorem decodeCondition_conditionOf_some (r : Cedar.TPE.ResidualPolicy) (text : String)
    (h : encodeResidualPolicy configuration r = some text) :
    ∃ decoded, decodeCondition configuration (conditionOf configuration r) = some decoded ∧
      SameResidualPolicy r decoded := by
  obtain ⟨decoded, hdecode, hsame⟩ :=
    configuration.codec.roundTrip r text (encodeResidualPolicy_some configuration h).2
  exact ⟨decoded, by simp [conditionOf, h, decodeCondition, hdecode], hsame⟩

theorem staticResult_of_same {r decoded : Cedar.TPE.ResidualPolicy} (h : SameResidualPolicy r decoded) :
    staticResult decoded = staticResult r := by
  obtain ⟨_, _, h1, h2, h3, _⟩ := h
  simp [staticResult, h1, h2, h3]

theorem decodeCondition_conditionOf_none (r : Cedar.TPE.ResidualPolicy)
    (h : encodeResidualPolicy configuration r = none) :
    decodeCondition configuration (conditionOf configuration r) = none := by
  simp [conditionOf, h, decodeCondition, residualPolicyType, unencodableResidualPolicyType]

/-- The interpretation of the condition of a residual policy: what it evaluates to, with any action in
place of the placeholder, if it was encodable; an error if not. -/
theorem conditionOutcome_conditionOf {d : (cedarWorld configuration).ConditionsData}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hconcrete : configuration.builder.toConcrete d = some concreteInput) (action : Cedar.Spec.EntityUID)
    (r : Cedar.TPE.ResidualPolicy) :
    conditionOutcome configuration d (conditionOf configuration r) =
      if (encodeResidualPolicy configuration r).isSome then residualOutcome concreteInput action r else .error := by
  cases h : encodeResidualPolicy configuration r with
  | some text =>
    obtain ⟨decoded, hdecode, hsame⟩ := decodeCondition_conditionOf_some configuration r text h
    have hno := (encodeResidualPolicy_some configuration h).1
    simp [conditionOutcome, hconcrete, hdecode, residualOutcome, hsame.2.2.2.2.2,
      Adapter.evaluate_withAction r.residual concreteInput.1 concreteInput.2 action hno]
  | none => simp [conditionOutcome, hconcrete, decodeCondition_conditionOf_none configuration r h]

theorem conditionOutcome_independent_of_action : ConditionOutcomeIndependentOfAction := by
  intro configuration d concreteInput action r hconcrete henc
  rw [conditionOutcome_conditionOf configuration hconcrete action r, if_pos henc]
  rfl

/-- What partial evaluation decided about the condition of a residual policy: what Cedar decided about
the residual if it was encodable, an error if not. -/
theorem staticConditionResult_conditionOf (r : Cedar.TPE.ResidualPolicy) :
    staticConditionResult configuration (conditionOf configuration r) =
      if (encodeResidualPolicy configuration r).isSome then staticResult r else .error := by
  cases h : encodeResidualPolicy configuration r with
  | some text =>
    obtain ⟨decoded, hdecode, hsame⟩ := decodeCondition_conditionOf_some configuration r text h
    simp [staticConditionResult, hdecode, staticResult_of_same hsame]
  | none => simp [staticConditionResult, decodeCondition_conditionOf_none configuration r h]

section Outcome

variable {configuration}
variable {d : (cedarWorld configuration).ConditionsData}
  {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
  (hconcrete : configuration.builder.toConcrete d = some concreteInput) (action : Cedar.Spec.EntityUID)

include hconcrete

/-- Fires/true of the interpretation of a condition imply the same of the residual; the other
direction holds for an encodable one. -/
theorem fires_conditionOutcome_of_fires (r : Cedar.TPE.ResidualPolicy)
    (h : Fires (residualOutcome concreteInput action r) = true) :
    Fires (conditionOutcome configuration d (conditionOf configuration r)) = true := by
  rw [conditionOutcome_conditionOf configuration hconcrete action]
  split
  · exact h
  · simp [Fires, BooleanOrError.isError]

theorem isTrue_of_isTrue_conditionOutcome (r : Cedar.TPE.ResidualPolicy)
    (h : (conditionOutcome configuration d (conditionOf configuration r)).isTrue = true) :
    (residualOutcome concreteInput action r).isTrue = true ∧
      (encodeResidualPolicy configuration r).isSome = true := by
  rw [conditionOutcome_conditionOf configuration hconcrete action] at h
  split at h
  · rename_i hs; exact ⟨h, hs⟩
  · simp [BooleanOrError.isTrue] at h

/-- The interpretation of the condition of a residual policy is what the residual evaluates to, if it
is encodable or exactly `error`. -/
theorem conditionOutcome_conditionOf_exact (r : Cedar.TPE.ResidualPolicy)
    (h : r.hasError = true ∨ (encodeResidualPolicy configuration r).isSome = true) :
    conditionOutcome configuration d (conditionOf configuration r) = residualOutcome concreteInput action r := by
  rw [conditionOutcome_conditionOf configuration hconcrete action]
  split
  · rfl
  · rename_i hne
    have he : r.hasError = true := h.resolve_right hne
    exact (Adapter.outcome_of_hasError r _ _ he).symm

end Outcome

theorem conditionOf_carries_policy : ConditionOfCarriesPolicy := by
  intro configuration r
  unfold conditionOf
  cases h : encodeResidualPolicy configuration r <;>
    simp [residualPolicyType, unencodableResidualPolicyType]

/-! ### The static result agrees with the interpretation -/

theorem staticResult_agrees (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) (r : Cedar.TPE.ResidualPolicy) :
    staticResult r = .unevaluatable ∨
      staticResult r = (Adapter.evaluationOutcome (r.residual.evaluate req es)).toConditionEvaluationResult := by
  unfold staticResult
  by_cases h1 : r.satisfied = true
  · right; simp [h1, Adapter.outcome_of_satisfied r _ _ h1, BooleanOrError.toConditionEvaluationResult]
  · by_cases h2 : r.isFalse = true
    · right; simp [h1, h2, Adapter.outcome_of_isFalse r _ _ h2, BooleanOrError.toConditionEvaluationResult]
    · by_cases h3 : r.hasError = true
      · right; simp [h1, h2, h3, Adapter.outcome_of_hasError r _ _ h3, BooleanOrError.toConditionEvaluationResult]
      · left; simp [h1, h2, h3]

/-- What partial evaluation decided agrees with the interpretation, for data that can be built. -/
theorem staticConditionResult_agreesOn {d : (cedarWorld configuration).ConditionsData}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hconcrete : configuration.builder.toConcrete d = some concreteInput)
    (c : Condition (cedarWorld configuration).ConditionsData) :
    AgreesOn (staticConditionResult configuration) (conditionOutcome configuration d) c := by
  unfold AgreesOn staticConditionResult conditionOutcome
  rw [hconcrete]
  cases h : decodeCondition configuration c with
  | none => right; simp [BooleanOrError.toConditionEvaluationResult]
  | some r => exact staticResult_agrees concreteInput.1 concreteInput.2 r

/-- What partial evaluation decided, read as an interpretation: used where only the shape of a
partially evaluated map matters, not its meaning on some data. -/
def staticAsInterpretation (c : Condition (cedarWorld configuration).ConditionsData) : BooleanOrError :=
  match staticConditionResult configuration c with
  | .true => .true
  | .error => .error
  | _ => .false

theorem staticConditionResult_agreesOn_static (c : Condition (cedarWorld configuration).ConditionsData) :
    AgreesOn (staticConditionResult configuration) (staticAsInterpretation configuration) c := by
  unfold AgreesOn staticAsInterpretation
  cases staticConditionResult configuration c <;> simp [BooleanOrError.toConditionEvaluationResult]

end CedarK8s
