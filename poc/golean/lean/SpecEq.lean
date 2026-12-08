import SpecRepr

/-!
# The lowered `authorizer` core against the spec `K8sAuthz.Spec` (unconditional decisions)

`CoreEq.lean` relates the lowered Go code to the vendored mirror (`lean/mirror`). This file relates
it to the spec in `lean/K8sAuthz/Spec/` (branch `2-lean-interface`), directly: the Lean side of
every theorem here is a definition of `K8sAuthz.Spec`, copied unchanged into the proof package.

The spec does not model reason and error text. So a spec decision `.unconditional d` is
represented by EVERY Go struct with the tag of `d`, whatever its reason and error, and the theorems
quantify over the reason and the error. The limits at the top of `Repr.lean` apply: an error is
`nil` or `StrErr(m)`, a `Decision` is one of the three values, strings are valid UTF-8.

Scope. Every theorem below about a decision `x` has the hypothesis `encSpecCAD x reason err = some v`,
which holds for `x = .unconditional d` only (`encSpecCAD` is `none` on the other two constructors).
So these theorems say nothing about `.conditionsMap` and `.union`, although `x` is quantified over
all decisions. The four constructor theorems use no spec function, only the constructor
`.unconditional` and the tag of `SpecRepr.lean`. `foldDown` is compared with the FIRST result of the
two Go splitters (the decision); on an unconditional decision that is the decision itself, so the
fail-closed branch is not exercised here (`SpecMapEq.lean` does that). `specEvalError_eq` compares
the tag of the result only.

Covered here (on unconditional decisions), with the spec definition each Go function is compared with:

| Go | spec |
|---|---|
| `ConditionsAwareDecisionDeny`, `…Allow`, `…NoOpinion`, `…FromParts` | the constructor `.unconditional` |
| `IsUnconditional` | `isUnconditional` |
| `PossibleDecisions` | `possibleDecisions` |
| `ContainsUnconditionalAllowOrDeny` | `containsUnconditionalAllowOrDeny` |
| `FailureDecision` | `failureDecision` |
| `UnconditionalPartsOrFailClosed`, `UnconditionalPartsOrError`: first result only | `foldDown` |
| `ConditionEvaluationResult.IsTrue`, `IsError`, `IsUnevaluatable` | `isTrue`, `isError`, `isUnevaluatable` |
| `ConditionEvaluationResultBoolean`, `ConditionEvaluationResultError` (tag only) | `BooleanOrError.toConditionEvaluationResult` |

Conditional decisions: `SpecMapEq.lean` for `ConditionsMap` (bounded); unions are not represented.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-! ## Constructors -/

theorem specDeny_eq (reason : String) (err : Option String) :
    results (call (fn "ConditionsAwareDecisionDeny") #[encString reason, encErr err])
      = (encSpecCAD (K8sAuthz.ConditionsAwareDecision.unconditional (ConditionsData := Unit) .deny) reason err).map ([·]) := by
  cases err <;> kernel_rfl

theorem specAllow_eq (reason : String) (err : Option String) :
    results (call (fn "ConditionsAwareDecisionAllow") #[encString reason, encErr err])
      = (encSpecCAD (K8sAuthz.ConditionsAwareDecision.unconditional (ConditionsData := Unit) .allow) reason err).map ([·]) := by
  cases err <;> kernel_rfl

theorem specNoOpinion_eq (reason : String) (err : Option String) :
    results (call (fn "ConditionsAwareDecisionNoOpinion") #[encString reason, encErr err])
      = (encSpecCAD (K8sAuthz.ConditionsAwareDecision.unconditional (ConditionsData := Unit) .noOpinion) reason err).map ([·]) := by
  cases err <;> kernel_rfl

theorem specFromParts_eq (d : K8sAuthz.Decision) (reason : String) (err : Option String) :
    results (call (fn "ConditionsAwareDecisionFromParts") #[encSpecDecision d, encString reason, encErr err])
      = (encSpecCAD (K8sAuthz.ConditionsAwareDecision.unconditional (ConditionsData := Unit) d) reason err).map ([·]) := by
  cases d <;> cases err <;> kernel_rfl

/-! ## Methods of `ConditionsAwareDecision` -/

theorem specIsUnconditional_eq {D : Type} (x : SpecCAD D) (reason : String) (err : Option String)
    (v : GoValue) (h : encSpecCAD x reason err = some v) :
    results (call (method "ConditionsAwareDecision" "IsUnconditional") #[v]) = some [encBool x.isUnconditional] := by
  spec_uncond x err h

theorem specPossibleDecisions_eq {D : Type} (x : SpecCAD D) (reason : String) (err : Option String)
    (v : GoValue) (h : encSpecCAD x reason err = some v) :
    (resultStore (callStore (method "ConditionsAwareDecision" "PossibleDecisions") #[v])).bind
        (fun p => readSpecSet p.2 p.1)
      = some x.possibleDecisions := by
  spec_uncond x err h

theorem specContainsUnconditionalAllowOrDeny_eq {D : Type} (x : SpecCAD D) (reason : String)
    (err : Option String) (v : GoValue) (h : encSpecCAD x reason err = some v) :
    results (call (method "ConditionsAwareDecision" "ContainsUnconditionalAllowOrDeny") #[v])
      = some [encBool x.containsUnconditionalAllowOrDeny] := by
  spec_uncond x err h

theorem specFailureDecision_eq {D : Type} (x : SpecCAD D) (reason : String) (err : Option String)
    (v : GoValue) (h : encSpecCAD x reason err = some v) :
    results (call (method "ConditionsAwareDecision" "FailureDecision") #[v])
      = some [encSpecDecision x.failureDecision] := by
  spec_uncond x err h

/-- `foldDown` is what a caller that does not understand conditions gets. In Go that caller uses
`UnconditionalPartsOrFailClosed`; its first result is the decision. -/
theorem specFoldDown_failClosed_eq {D : Type} (x : SpecCAD D) (reason : String) (err : Option String)
    (v : GoValue) (h : encSpecCAD x reason err = some v) :
    (results (call (method "ConditionsAwareDecision" "UnconditionalPartsOrFailClosed") #[v])).map (·.take 1)
      = some [encSpecDecision x.foldDown] := by
  spec_uncond x err h

/-- The same for `UnconditionalPartsOrError`. -/
theorem specFoldDown_orError_eq {D : Type} (x : SpecCAD D) (reason : String) (err : Option String)
    (v : GoValue) (h : encSpecCAD x reason err = some v) :
    (results (call (method "ConditionsAwareDecision" "UnconditionalPartsOrError") #[v])).map (·.take 1)
      = some [encSpecDecision x.foldDown] := by
  spec_uncond x err h

/-! ## `ConditionEvaluationResult` -/

theorem specIsTrue_eq (r : K8sAuthz.ConditionEvaluationResult) (message : String) :
    results (call (method "ConditionEvaluationResult" "IsTrue") #[encSpecResult r message])
      = some [encBool r.isTrue] := by
  cases r <;> kernel_rfl

theorem specIsError_eq (r : K8sAuthz.ConditionEvaluationResult) (message : String) :
    results (call (method "ConditionEvaluationResult" "IsError") #[encSpecResult r message])
      = some [encBool r.isError] := by
  cases r <;> kernel_rfl

theorem specIsUnevaluatable_eq (r : K8sAuthz.ConditionEvaluationResult) (message : String) :
    results (call (method "ConditionEvaluationResult" "IsUnevaluatable") #[encSpecResult r message])
      = some [encBool r.isUnevaluatable] := by
  cases r <;> kernel_rfl

/-- `BooleanOrError.toConditionEvaluationResult` on `true` and `false` is Go
`ConditionEvaluationResultBoolean`. -/
theorem specEvalBoolean_eq (b : Bool) :
    results (call (fn "ConditionEvaluationResultBoolean") #[encBool b])
      = some [encSpecResult (K8sAuthz.BooleanOrError.toConditionEvaluationResult
          (if b then K8sAuthz.BooleanOrError.true else K8sAuthz.BooleanOrError.false)) ""] := by
  cases b <;> kernel_rfl

/-- `BooleanOrError.toConditionEvaluationResult` on `error` is Go `ConditionEvaluationResultError`,
for every error including nil: the result has the tag of `error`. -/
theorem specEvalError_eq (err : Option String) :
    ((resultStore (callStore (fn "ConditionEvaluationResultError") #[encErr err])).bind
        (fun p => readCER p.2 p.1)).map (·.1)
      = some (specResultTag (K8sAuthz.BooleanOrError.toConditionEvaluationResult K8sAuthz.BooleanOrError.error)) := by
  cases err <;> kernel_rfl

end Poc.Core
