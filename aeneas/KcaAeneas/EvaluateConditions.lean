import KcaAeneas.ConditionsAwareDecision
import KcaAeneas.Authorizer
import KcaAeneas.Strings

/-!
# `KcaAeneas.EvaluateConditions`: `CedarConfiguration::evaluate_conditions` = `CedarK8s.evaluateConditions`

The first equivalence across the Cedar boundary. The Rust function calls two functions of the Cedar
adapter, `decode` and `DecodedResidualPolicy::evaluation_outcome`, which are opaque constants in the
extraction (`Extracted/KcaCore/FunsExternal.lean`), and the entity builder's `to_concrete`, a trait
method (the trusted gap of PLAN.md 3.3). The theorem assumes:

* `CedarBoundary`: there is a reading of the adapter's opaque values as Cedar spec values under which
  `decode` is the Lean authorizer's `codec.decode` and `evaluation_outcome` is
  `Adapter.evaluationOutcome` of Cedar's `evaluate` of the residual.
* `to_concrete` returns, read the same way, what the Lean builder's `toConcrete` returns for the data
  (asked only when the decision is a map: the Rust calls `to_concrete` only then).
* The texts of the map's conditions are Rust strings: at most `usize::MAX` UTF-8 bytes (a Lean
  `String` can be longer; a Rust `String` cannot).
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

/-- The Cedar-boundary hypothesis for any `decode` and `evaluation_outcome` over any types of decoded
policies and concrete inputs. `CedarBoundary` is this for the opaque functions of the extraction;
`KcaAeneas.NonVacuity` shows the clauses can be met together. -/
structure CedarBoundaryOf (configuration : CedarK8s.CedarConfiguration) {Decoded Concrete : Type}
    (decode : Str → Result (Option Decoded)) (evaluation_outcome : Decoded → Concrete → Result decision.BooleanOrError) where
  /-- What a Rust `ConcreteInput` stands for: a Cedar request and entities. -/
  concreteInput : Concrete → Cedar.Spec.Request × Cedar.Spec.Entities
  /-- What a Rust `DecodedResidualPolicy` stands for: a Cedar residual policy. -/
  decodedResidualPolicy : Decoded → Cedar.TPE.ResidualPolicy
  /-- `decode` of the bytes of a text is the codec's `decode` of the text. -/
  decode_eq : ∀ (text : String) (bytes : Str), bytes.val = utf8Bytes text →
    Option.map decodedResidualPolicy <$> decode bytes = ok (configuration.codec.decode text)
  /-- `evaluation_outcome` is Cedar's evaluation of the residual on the request and entities. -/
  evaluationOutcome_eq : ∀ residualPolicy concrete,
    toBooleanOrError <$> evaluation_outcome residualPolicy concrete =
      ok (CedarK8s.Adapter.evaluationOutcome
        ((decodedResidualPolicy residualPolicy).residual.evaluate (concreteInput concrete).1 (concreteInput concrete).2))

/-- **Named hypothesis (Cedar boundary)** about the opaque functions of `cedar_adapter.rs` used to
evaluate conditions, for a Lean configuration whose codec they must implement: there is a reading of
the opaque `DecodedResidualPolicy` and `ConcreteInput` as Cedar values under which `decode` is the
codec's `decode` and `evaluation_outcome` is `Adapter.evaluationOutcome` of Cedar's `evaluate`. -/
abbrev CedarBoundary (configuration : CedarK8s.CedarConfiguration) :=
  CedarBoundaryOf configuration cedar_adapter.decode cedar_adapter.DecodedResidualPolicy.evaluation_outcome

/-- A Rust string: at most `usize::MAX` UTF-8 bytes. -/
def IsRustString (s : String) : Prop := (utf8Bytes s).length ≤ Usize.max

theorem residualPolicyType_eq (s : String) :
    alloc.string.String.Insts.CoreCmpPartialEqShared0Str.eq s authorizer.RESIDUAL_POLICY_TYPE =
      ok (decide (s = CedarK8s.residualPolicyType)) := by
  have hlit : (authorizer.RESIDUAL_POLICY_TYPE).val = utf8Bytes CedarK8s.residualPolicyType := by
    rw [authorizer.RESIDUAL_POLICY_TYPE]
    simp [toStr, Slice.from_val, utf8Bytes, CedarK8s.residualPolicyType]
  simp only [alloc.string.String.Insts.CoreCmpPartialEqShared0Str.eq, hlit]
  congr 1
  exact decide_eq_decide.mpr ⟨utf8Bytes_inj, fun h => h ▸ rfl⟩

theorem deref_eq (s : String) (h : IsRustString s) :
    ∃ bytes, alloc.string.String.Insts.CoreOpsDerefDerefStr.deref s = ok bytes ∧ bytes.val = utf8Bytes s :=
  ⟨(Slice.from (utf8Bytes s) h : Str), by simp only [alloc.string.String.Insts.CoreOpsDerefDerefStr.deref]; exact dif_pos h,
    Slice.from_val _ _⟩

variable (configuration : CedarK8s.CedarConfiguration)

/-- `decode_condition` is `decodeCondition`, read through the boundary. -/
theorem decodeCondition_eq (boundary : CedarBoundary configuration) (c : conditions_map.Condition)
    (hstring : IsRustString c.condition) :
    Option.map boundary.decodedResidualPolicy <$> authorizer.decode_condition c =
      ok (CedarK8s.decodeCondition configuration (toCondition c)) := by
  simp only [authorizer.decode_condition, residualPolicyType_eq, Std.bind_ok, CedarK8s.decodeCondition,
    toCondition]
  by_cases htype : c.type = CedarK8s.residualPolicyType
  · obtain ⟨bytes, hderef, hbytes⟩ := deref_eq c.condition hstring
    simp only [htype, decide_true, ite_true, hderef, Std.bind_ok]
    exact boundary.decode_eq c.condition bytes hbytes
  · simp [htype]

/-- `condition_outcome` is `conditionOutcome`, given what `to_concrete` returned for the data. -/
theorem conditionOutcome_eq (boundary : CedarBoundary configuration)
    (concrete : Option cedar_adapter.ConcreteInput) (d : (CedarK8s.cedarWorld configuration).ConditionsData)
    (hconcrete : concrete.map boundary.concreteInput = configuration.builder.toConcrete d)
    (c : conditions_map.Condition) (hstring : IsRustString c.condition) :
    toBooleanOrError <$> authorizer.condition_outcome concrete c =
      ok (CedarK8s.conditionOutcome configuration d (toCondition c)) := by
  obtain ⟨decoded, hdecoded, hdecodedTo⟩ := exists_of_map_eq_ok (decodeCondition_eq configuration boundary c hstring)
  simp only [authorizer.condition_outcome, hdecoded, Std.bind_ok, CedarK8s.conditionOutcome, ← hconcrete,
    ← hdecodedTo]
  cases concrete with
  | none => simp [toBooleanOrError]
  | some ci =>
    cases decoded with
    | none => simp [toBooleanOrError]
    | some rp => simpa using boundary.evaluationOutcome_eq rp ci

/-- **`evaluate_conditions` is `evaluateConditions`**: a map is folded under the interpretation of its
conditions, anything else fails closed, given the Cedar boundary, what `to_concrete` returns for the
data, and that the texts of the conditions are Rust strings. -/
theorem evaluateConditions_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (boundary : CedarBoundary configuration)
    (x : conditions_aware_decision.ConditionsAwareDecision)
    (data : ConditionsData) (d : (CedarK8s.cedarWorld configuration).ConditionsData)
    (hconcrete : ∀ m, x = .ConditionsMap m → ∃ concrete, builderInst.to_concrete self.builder data = ok concrete ∧
      concrete.map boundary.concreteInput = configuration.builder.toConcrete d)
    (hstrings : ∀ m, x = .ConditionsMap m →
      ∀ c ∈ m.deny_conditions.val ++ m.no_opinion_conditions.val ++ m.allow_conditions.val, IsRustString c.condition) :
    toDecision <$> authorizer.CedarConfiguration.evaluate_conditions builderInst self x data =
      ok (CedarK8s.evaluateConditions configuration (toConditionsAwareDecision x) d) := by
  cases x with
  | Unconditional decision =>
    simpa [authorizer.CedarConfiguration.evaluate_conditions, toConditionsAwareDecision,
      CedarK8s.evaluateConditions] using failureDecision_eq (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData)
        (.Unconditional decision)
  | Union inner =>
    rcases inner with ⟨⟨n, l, hbound⟩⟩
    simpa [authorizer.CedarConfiguration.evaluate_conditions, toConditionsAwareDecision,
      CedarK8s.evaluateConditions] using failureDecision_eq (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData)
        (.Union ⟨⟨n, l, hbound⟩⟩)
  | ConditionsMap m =>
    obtain ⟨concrete, hto, hmeaning⟩ := hconcrete m rfl
    simp only [authorizer.CedarConfiguration.evaluate_conditions, hto, Std.bind_ok, toConditionsAwareDecision,
      CedarK8s.evaluateConditions]
    apply conditionsMap_evaluate_eq _ concrete (CedarK8s.conditionOutcome configuration d) m
    intro c hc
    obtain ⟨b, hb, hbTo⟩ := exists_of_map_eq_ok
      (conditionOutcome_eq configuration boundary concrete d hmeaning c (hstrings m rfl c hc))
    refine ⟨b, ?_, hbTo⟩
    simpa [authorizer.CedarConfiguration.evaluate_conditions.closure.Insts.CoreOpsFunctionFnTupleShared4ConditionBooleanOrError,
      authorizer.CedarConfiguration.evaluate_conditions.closure.Insts.CoreOpsFunctionFnTupleShared4ConditionBooleanOrError.call,
      core.option.Option.as_ref] using hb

end KcaAeneas
