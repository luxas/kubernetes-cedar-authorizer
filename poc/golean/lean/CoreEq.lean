import Repr

/-!
# The core types of the `authorizer` package: lowered Go = Lean mirror

One theorem per Go function covered: the three constructors and `FromParts`; the methods
`IsAllow`, `IsNoOpinion`, `IsDeny`, `IsConditionsMap`, `IsUnion`, `IsUnconditional`, `Reason`,
`Error`, `ConditionsMap`, `ContainsUnconditionalAllowOrDeny`, `PossibleDecisions`,
`FailureDecision`, `UnconditionalPartsOrError`, `UnconditionalPartsOrFailClosed` of
`ConditionsAwareDecision`; `Decision.String`; and of `ConditionEvaluationResult` the three
constructors and `IsTrue`, `IsFalse`, `IsError`, `IsUnevaluatable`. Each theorem says: for every
input of the mirror that has a representation (`Repr.lean`), running the lowered Kubernetes
function with golean's interpreter returns the representation of what the mirror's function
returns. Line numbers in comments refer to the upstream files.

Every theorem is checked by the Lean kernel, which evaluates the interpreter with the reason and
the error message left as variables (`kernel_rfl`). No `native_decide`.

Scope of this file (tier 1 of `PLAN-authorizer-eq.md`): unconditional decisions and evaluation
results. A conditional decision holds slices and is not represented here, so the hypothesis
`encCAD d = some v` restricts `d` to `deny`, `allow` and `noOpinion`, with every reason and every
error. The limits stated at the top of `Repr.lean` apply to every theorem.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-- Split a mirror decision into its variants. In the three unconditional ones the hypothesis
`h : encCAD d = some v` determines `v`; split on error present or absent and let the kernel
evaluate. In the two conditional ones `h` is impossible. -/
macro "uncond " d:ident h:ident : tactic => `(tactic|
  (cases $d:ident with
   | deny r e => cases $h:ident; cases e <;> kernel_rfl
   | allow r e => cases $h:ident; cases e <;> kernel_rfl
   | noOpinion r e => cases $h:ident; cases e <;> kernel_rfl
   | conditionsMap m => cases $h:ident
   | union l => cases $h:ident))

abbrev CAD := authorizer.ConditionsAwareDecision

/-! ## The type indices used by the representation -/

theorem strErr_is_StrErr :
    prog.typeDefs[strErrIdx]? = some (⟨"core.StrErr"⟩, TypeDef.defined .string) := by
  kernel_rfl

theorem errorString_is_errorString :
    (prog.typeDefs[errorStringIdx]?).map (·.1) = some ⟨"errors.errorString"⟩ := by
  kernel_rfl

/-! ## Constructors (conditions.go:71-118) -/

theorem deny_eq (reason : String) (err : Option authorizer.Err) :
    results (call (fn "ConditionsAwareDecisionDeny") #[encString reason, encErr err])
      = (encCAD (authorizer.ConditionsAwareDecisionDeny reason err)).map ([·]) := by
  cases err <;> kernel_rfl

theorem allow_eq (reason : String) (err : Option authorizer.Err) :
    results (call (fn "ConditionsAwareDecisionAllow") #[encString reason, encErr err])
      = (encCAD (authorizer.ConditionsAwareDecisionAllow reason err)).map ([·]) := by
  cases err <;> kernel_rfl

theorem noOpinion_eq (reason : String) (err : Option authorizer.Err) :
    results (call (fn "ConditionsAwareDecisionNoOpinion") #[encString reason, encErr err])
      = (encCAD (authorizer.ConditionsAwareDecisionNoOpinion reason err)).map ([·]) := by
  cases err <;> kernel_rfl

theorem fromParts_eq (d : authorizer.Decision) (reason : String) (err : Option authorizer.Err) :
    results (call (fn "ConditionsAwareDecisionFromParts") #[encDecision d, encString reason, encErr err])
      = (encCAD (authorizer.ConditionsAwareDecisionFromParts d reason err)).map ([·]) := by
  cases d <;> cases err <;> kernel_rfl

/-! ## Variant predicates (conditions.go:121-157) -/

theorem isAllow_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsAllow") #[v]) = some [encBool d.IsAllow] := by
  uncond d h

theorem isNoOpinion_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsNoOpinion") #[v]) = some [encBool d.IsNoOpinion] := by
  uncond d h

theorem isDeny_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsDeny") #[v]) = some [encBool d.IsDeny] := by
  uncond d h

theorem isConditionsMap_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsConditionsMap") #[v])
      = some [encBool d.IsConditionsMap] := by
  uncond d h

theorem isUnion_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsUnion") #[v]) = some [encBool d.IsUnion] := by
  uncond d h

theorem isUnconditional_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "IsUnconditional") #[v])
      = some [encBool d.IsUnconditional] := by
  uncond d h

/-! ## Accessors (conditions.go:143-146, 259-268) -/

theorem reason_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "Reason") #[v]) = some [encString d.Reason] := by
  uncond d h

theorem error_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "Error") #[v]) = some [encErr d.Error] := by
  uncond d h

/-- `ConditionsMap()` of an unconditional decision is the zero map. -/
theorem conditionsMap_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "ConditionsMap") #[v])
      = (encEmptyMap d.ConditionsMap).map ([·]) := by
  uncond d h

/-! ## Possible outcomes (conditions.go:204-241) -/

theorem containsUnconditionalAllowOrDeny_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "ContainsUnconditionalAllowOrDeny") #[v])
      = some [encBool d.ContainsUnconditionalAllowOrDeny] := by
  uncond d h

/-- The result is a Go set in the heap; it is read back with `readSet`. -/
theorem possibleDecisions_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    (resultStore (callStore (method "ConditionsAwareDecision" "PossibleDecisions") #[v])).bind
        (fun p => readSet p.2 p.1)
      = some d.PossibleDecisions := by
  uncond d h

theorem failureDecision_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "FailureDecision") #[v])
      = some [encDecision d.FailureDecision] := by
  uncond d h

/-! ## Splitters (conditions.go:162-198), on unconditional decisions -/

theorem unconditionalPartsOrError_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "UnconditionalPartsOrError") #[v])
      = some (encParts d.UnconditionalPartsOrError) := by
  uncond d h

theorem unconditionalPartsOrFailClosed_eq (d : CAD) (v : GoValue) (h : encCAD d = some v) :
    results (call (method "ConditionsAwareDecision" "UnconditionalPartsOrFailClosed") #[v])
      = some (encParts d.UnconditionalPartsOrFailClosed) := by
  uncond d h

/-! ## `Decision.String` (interfaces.go) -/

theorem decisionString_eq (d : authorizer.Decision) :
    results (call (method "Decision" "String") #[encDecision d]) = some [encString d.String] := by
  cases d <;> kernel_rfl

/-! ## `ConditionEvaluationResult` (evaluate.go:28-98) -/

abbrev CER := authorizer.ConditionEvaluationResult

theorem evalBoolean_eq (b : Bool) :
    results (call (fn "ConditionEvaluationResultBoolean") #[encBool b])
      = some [encCER (authorizer.ConditionEvaluationResult.Boolean b)] := by
  cases b <;> kernel_rfl

theorem evalUnevaluatable_eq :
    results (call (fn "ConditionsEvaluationResultUnevaluatable") #[]) = some [encCER authorizer.ConditionEvaluationResult.Unevaluatable] := by
  kernel_rfl

/-- For a nil argument Go allocates `errors.New("unspecified evaluation error")`, so the result is
read back from the heap (`readCER`) and compared as tag and message. -/
theorem evalError_eq (err : Option authorizer.Err) :
    (resultStore (callStore (fn "ConditionEvaluationResultError") #[encErr err])).bind
        (fun p => readCER p.2 p.1)
      = some (viewCER (authorizer.ConditionEvaluationResult.Error' err)) := by
  cases err <;> kernel_rfl

theorem evalIsTrue_eq (r : CER) :
    results (call (method "ConditionEvaluationResult" "IsTrue") #[encCER r]) = some [encBool r.IsTrue] := by
  cases r <;> kernel_rfl

theorem evalIsFalse_eq (r : CER) :
    results (call (method "ConditionEvaluationResult" "IsFalse") #[encCER r]) = some [encBool r.IsFalse] := by
  cases r <;> kernel_rfl

theorem evalIsError_eq (r : CER) :
    results (call (method "ConditionEvaluationResult" "IsError") #[encCER r]) = some [encBool r.IsError] := by
  cases r <;> kernel_rfl

theorem evalIsUnevaluatable_eq (r : CER) :
    results (call (method "ConditionEvaluationResult" "IsUnevaluatable") #[encCER r])
      = some [encBool r.IsUnevaluatable] := by
  cases r <;> kernel_rfl

end Poc.Core
