import KcaAeneas.EvaluateConditions
import KcaAeneas.Authorize

/-!
# `KcaAeneas.NonVacuity`: the hypotheses of the equivalence theorems can be met

`conditionsMap_evaluate_eq` assumes a closure that returns, on every condition, a result standing for
`evaluateConditionFn`. Every pure function of conditions gives one (`pureClosure`), so the theorem says
something about every interpretation. `fullDecision_eq` assumes `OutcomesOfPolicies`; the outcomes
built from the policies by the inverse of the correspondence meet it (`outcomesOfPolicies_spec`).

The clauses that speak of the opaque adapter functions (`CedarBoundaryOf`, `ResidualPolicyBoundaryOf`,
`StaticResultBoundaryOf`) are met here by constructed functions of the same type. The hypotheses that
name an opaque constant applied to an opaque value (`PartialBoundary` in its `Built` case through
`residual_policies`, `FullBoundary` through `PartialInput::action` and `Policies::outcomes`) cannot be
instantiated in Lean at all: no value of the opaque types `PartialInput`, `ConcreteInput`, `Uid` exists
in Lean. They are what the Rust adapter is trusted to do; the differential tests in `crates/core/tests`
check them on concrete inputs. `PartialBoundary` is met for an out-of-scope builder, and in its `Failed`
case for any Lean builder and request Cedar rejects (`partialBoundary_failed`).
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

/-- A Rust closure `|c| f(c)` for a pure `f`, as Aeneas represents it: a state and an `Fn` instance. -/
def pureClosureInst {A B : Type} : core.ops.function.Fn (A → B) A B where
  FnMutInst := { FnOnceInst := { call_once := fun f a => ok (f a) }, call_mut := fun f a => ok (f a, f) }
  call := fun f a => ok (f a)

def ofBooleanOrError : K8sAuthz.BooleanOrError → decision.BooleanOrError
  | .true => .True
  | .false => .False
  | .error => .Error

/-- For every interpretation of Rust conditions, `ConditionsMap::evaluate` with the closure of that
interpretation is the spec's `ConditionsMap.evaluate`. -/
theorem conditionsMap_evaluate_eq_of_pure {ConditionsData : Type}
    (evaluateConditionFn : K8sAuthz.Condition ConditionsData → K8sAuthz.BooleanOrError)
    (m : conditions_map.ConditionsMap) :
    toDecision <$> conditions_map.ConditionsMap.evaluate pureClosureInst m
        (fun c => ofBooleanOrError (evaluateConditionFn (toCondition c))) =
      ok ((toConditionsMap m).evaluate evaluateConditionFn) :=
  conditionsMap_evaluate_eq pureClosureInst _ evaluateConditionFn m
    (fun c _ => ⟨_, rfl, by simp only []; cases evaluateConditionFn (toCondition c) <;> rfl⟩)

/-- The clauses of `CedarBoundaryOf` can be met together, for every configuration: by a `decode` that
reads back the text whose bytes it is given and applies the codec, and an `evaluation_outcome` that is
Cedar's evaluation. So `CedarBoundary` asks of the opaque adapter functions something consistent. -/
noncomputable def cedarBoundaryOfSpec (configuration : CedarK8s.CedarConfiguration) :
    CedarBoundaryOf configuration (Decoded := Cedar.TPE.ResidualPolicy)
      (Concrete := Cedar.Spec.Request × Cedar.Spec.Entities)
      (fun bytes => open Classical in
        if h : ∃ text, utf8Bytes text = bytes.val then ok (configuration.codec.decode h.choose) else ok none)
      (fun residualPolicy concrete =>
        ok (ofBooleanOrError (CedarK8s.Adapter.evaluationOutcome
          (residualPolicy.residual.evaluate concrete.1 concrete.2)))) where
  concreteInput := id
  decodedResidualPolicy := id
  decode_eq text bytes h := by
    have hex : ∃ t, utf8Bytes t = bytes.val := ⟨text, h.symm⟩
    rw [dif_pos hex, map_ok, Option.map_id, utf8Bytes_inj (hex.choose_spec.trans h)]; rfl
  evaluationOutcome_eq residualPolicy concrete := by
    simp only [map_ok, id]
    cases CedarK8s.Adapter.evaluationOutcome (residualPolicy.residual.evaluate concrete.1 concrete.2) <;> rfl

theorem cedarBoundaryOf_nonempty (configuration : CedarK8s.CedarConfiguration) :
    Nonempty (CedarBoundaryOf configuration (Decoded := Cedar.TPE.ResidualPolicy)
      (Concrete := Cedar.Spec.Request × Cedar.Spec.Entities)
      (fun bytes => open Classical in
        if h : ∃ text, utf8Bytes text = bytes.val then ok (configuration.codec.decode h.choose) else ok none)
      (fun residualPolicy concrete =>
        ok (ofBooleanOrError (CedarK8s.Adapter.evaluationOutcome
          (residualPolicy.residual.evaluate concrete.1 concrete.2))))) :=
  ⟨cedarBoundaryOfSpec configuration⟩

/-! ## The hypotheses of `Authorize.lean` can be met -/

def ofConditionEvaluationResult : K8sAuthz.ConditionEvaluationResult → decision.ConditionEvaluationResult
  | .true => .True
  | .false => .False
  | .error => .Error
  | .unevaluatable => .Unevaluatable

/-- A reading of a Rust residual policy that agrees on id, effect and `false`. -/
def residualPolicyOfFields (r : cedar_adapter.ResidualPolicy) : Cedar.TPE.ResidualPolicy :=
  { id := r.id, effect := toEffect r.effect,
    residual := .val (.prim (.bool (!r.is_false))) (.bool .anyBool) }

/-- The clauses of `ResidualPolicyBoundaryOf` can be met together, for every configuration. -/
noncomputable def residualPolicyBoundaryOfSpec (configuration : CedarK8s.CedarConfiguration) :
    ResidualPolicyBoundaryOf configuration
      (fun r => ok (CedarK8s.encodeResidualPolicy configuration (residualPolicyOfFields r)))
      (fun bytes => open Classical in
        ok (configuration.codec.conditionId (if h : ∃ s, utf8Bytes s = bytes.val then h.choose else ""))) where
  residualPolicy := residualPolicyOfFields
  id_eq _ := rfl
  effect_eq _ := rfl
  isFalse_eq r := by cases h : r.is_false <;> simp [residualPolicyOfFields, Cedar.TPE.ResidualPolicy.isFalse,
    Cedar.Spec.Residual.isFalse, h]
  encode_eq _ := rfl
  conditionId_eq id bytes h := by
    have hex : ∃ s, utf8Bytes s = bytes.val := ⟨id, h.symm⟩
    rw [dif_pos hex, utf8Bytes_inj (hex.choose_spec.trans h)]

theorem residualPolicyBoundaryOf_nonempty (configuration : CedarK8s.CedarConfiguration) :
    Nonempty (ResidualPolicyBoundaryOf configuration
      (fun r => ok (CedarK8s.encodeResidualPolicy configuration (residualPolicyOfFields r)))
      (fun bytes => open Classical in
        ok (configuration.codec.conditionId (if h : ∃ s, utf8Bytes s = bytes.val then h.choose else "")))) :=
  ⟨residualPolicyBoundaryOfSpec configuration⟩

/-- `StaticResultBoundaryOf` can be met: by `static_result` computing `staticResult`. -/
theorem staticResultBoundaryOf_spec :
    StaticResultBoundaryOf (Decoded := Cedar.TPE.ResidualPolicy)
      (fun d => ok (ofConditionEvaluationResult (CedarK8s.staticResult d))) id := by
  intro d
  simp only [map_ok, id]
  cases CedarK8s.staticResult d <;> rfl

/-- `PartialBoundary` can be met: for a builder that puts every request out of scope, on both sides,
whatever the Rust configuration. -/
theorem partialBoundary_outOfScope (configuration : CedarK8s.CedarConfiguration)
    (hnone : ∀ a, configuration.builder.toPartial a = none)
    (self : authorizer.CedarConfiguration Unit Unit Unit) (residuals : ResidualPolicyBoundary configuration)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (a : (CedarK8s.cedarWorld configuration).Attributes) :
    PartialBoundary configuration
      ({ to_partial := fun _ _ => ok .OutOfScope, to_concrete := fun _ _ => ok none } :
        authorizer.EntityBuilder Unit Unit Unit)
      self residuals partialInput () a :=
  ⟨.OutOfScope, rfl, hnone a⟩

/-- `ResidualStrings` can be met: by residuals with short ids whose encodings are short. -/
theorem residualStrings_nil (configuration : CedarK8s.CedarConfiguration) (residuals : ResidualPolicyBoundary configuration) :
    ResidualStrings configuration residuals [] := by
  intro r hr; cases hr

def ofEffect : Cedar.Spec.Effect → cedar_adapter.Effect
  | .permit => .Permit
  | .forbid => .Forbid

/-- `OutcomesOfPolicies` can be met: by the outcomes read back from the policies themselves. -/
theorem outcomesOfPolicies_spec (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request)
    (es : Cedar.Spec.Entities) :
    OutcomesOfPolicies (policies.map (fun p => (ofEffect p.effect, ofBooleanOrError (CedarK8s.policyOutcome p req es))))
      policies req es := by
  simp only [OutcomesOfPolicies, List.map_map]
  apply List.map_congr_left
  intro p _
  simp only [Function.comp_def]
  congr 1
  · cases p.effect <;> rfl
  · cases CedarK8s.policyOutcome p req es <;> rfl

/-- `PartialBoundary` can be met in its `Failed` case: for a builder that fails, whenever the Lean
builder gives a partial request that Cedar's partial evaluation rejects. -/
theorem partialBoundary_failed (configuration : CedarK8s.CedarConfiguration)
    (self : authorizer.CedarConfiguration Unit Unit Unit) (residuals : ResidualPolicyBoundary configuration)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (a : (CedarK8s.cedarWorld configuration).Attributes) (p e)
    (hp : configuration.builder.toPartial a = some p)
    (he : CedarK8s.Adapter.residualPolicies configuration.schema configuration.policies p.1 p.2 = .error e) :
    PartialBoundary configuration
      ({ to_partial := fun _ _ => ok (.Failed ""), to_concrete := fun _ _ => ok none } :
        authorizer.EntityBuilder Unit Unit Unit)
      self residuals partialInput () a :=
  ⟨.Failed "", rfl, p, e, hp, he⟩

end KcaAeneas
