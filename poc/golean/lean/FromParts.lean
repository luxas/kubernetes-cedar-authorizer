import GoProgram
import authorizer.conditions

/-!
# `ConditionsAwareDecisionFromParts`: the lowered Go code equals the Lean model

Two things are related here.

* **The Go code.** `prog` is the Kubernetes function
  `authorizer.ConditionsAwareDecisionFromParts` (conditions.go) and what it needs, cut out of
  the pinned Kubernetes tree by `tools/isolate` (`isolate/fromparts.json`), lowered by golean's
  frontend to a wire, and turned into a closed `GoCore.Program` term by `go_program`.
  `goFromParts` runs that function with golean's interpreter.
* **The Lean model.** `authorizer.ConditionsAwareDecisionFromParts` from the hand-written mirror
  (`lean/mirror/authorizer/conditions.lean`, unchanged).

The model works on Lean values (`Decision`, `String`, `Option Err`), Go on Go values. The
functions `encDecision`, `encString`, `encErr` and `encCAD` below state how a model value is
represented in Go; they are the only glue, and they are definitions a reader has to agree with.

`go_eq_lean` then says: for EVERY decision, reason and error, running the Go code on the
represented inputs returns exactly the representation of the model's output. It is checked by
the Lean kernel by evaluating the interpreter (`kernel_rfl`); there is no `native_decide` and no
axiom beyond Lean's three standard ones.
-/

open GoLean GoLean.GoCore

namespace Poc.FromParts

set_option maxRecDepth 1000000 in
go_program prog "fromparts-wire.json"

/-- The lowered Kubernetes function, by its key in the wire. -/
def goName : String := "k8s_io/apiserver/pkg/authorization/authorizer.ConditionsAwareDecisionFromParts"

/-- Step budget of the interpreter (the run needs far less; running out would be an `.error`). -/
def fuel : Nat := 100000

/-- Run the lowered Go function on three Go values with golean's interpreter. -/
def goFromParts (decision reason err : GoValue) : Machine.RunResult :=
  Machine.runProgramPoolOutM fuel prog goName #[decision, reason, err]

/-! ## How model values are represented in Go -/

/-- `Decision` is a Go `int` with `DecisionDeny = iota` (interfaces.go:231-242). -/
def encDecision : authorizer.Decision → GoValue
  | .Deny => .int 0
  | .Allow => .int 1
  | .NoOpinion => .int 2

/-- A Lean string is the Go string with its UTF-8 bytes. -/
def encString (s : String) : GoValue := .string (GoString.fromLeanString s)

/-- Index of the Go type `fromparts.StrErr` (drivers/fromparts/fromparts.go) in the program's
type table. `strErr_is_StrErr` below checks the index. -/
def strErrIdx : Nat := prog.typeDefs.toList.findIdx (fun t => t.1 == ⟨"fromparts.StrErr"⟩)

/-- The model's `Option Err` (an error is its message): `nil`, or the Go error value
`StrErr(message)`, an interface value holding a string. -/
def encErr : Option authorizer.Err → GoValue
  | none => .nil
  | some m => .interface (.defined strErrIdx) (encString m)

private def nilSlice : GoValue := .slice { base := none, offset := 0, len := 0, cap := 0 }

/-- The Go struct `ConditionsAwareDecision` (conditions.go:60-68) of an unconditional decision:
the tag (`conditionsAwareDecisionType`, conditions.go:31-48), zero `conditionsMap` and `union`
fields, the reason and the error. -/
def goCAD (tag : Int) (reason : String) (err : Option authorizer.Err) : GoValue :=
  .struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.ConditionsAwareDecision"⟩
    #[("decisionType", .int tag),
      ("conditionsMap", .struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.ConditionsMap"⟩
        #[("denyConditions", nilSlice), ("noOpinionConditions", nilSlice), ("allowConditions", nilSlice)]),
      ("union", .struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.ConditionsAwareDecisionUnion"⟩
        #[("inner", nilSlice), ("errs", nilSlice), ("containsUnconditionalAllowOrDeny", .bool false),
          ("subDecisionsPossibleDecisions", .map { base := none })]),
      ("reason", encString reason), ("err", encErr err)]

/-- Representation of a model decision. Only the three unconditional variants are represented
(`conditionsAwareDecisionTypeDeny = 0`, `…Allow = 11`, `…NoOpinion = 12`); the conditional
variants are never returned by `ConditionsAwareDecisionFromParts` and map to `none`. -/
def encCAD : authorizer.ConditionsAwareDecision → Option GoValue
  | .deny r e => some (goCAD 0 r e)
  | .allow r e => some (goCAD 11 r e)
  | .noOpinion r e => some (goCAD 12 r e)
  | .conditionsMap _ => none
  | .union _ => none

/-- What a successful run returns: the single result value, nothing printed. -/
def goResult (r : Machine.RunResult) : Option GoValue :=
  match r with
  | .ok ro =>
    match ro.values.toList, ro.output.bytes.toList with
    | [v], [] => some v
    | _, _ => none
  | .error _ => none

/-! ## The theorems -/

/-- The type index used by `encErr` is the Go type `fromparts.StrErr`, a string type. -/
theorem strErr_is_StrErr :
    prog.typeDefs[strErrIdx]? = some (⟨"fromparts.StrErr"⟩, TypeDef.defined .string) := by
  kernel_rfl

/-- **Go = Lean, for all inputs.** For every decision, every reason and every error (none, or an
error with any message), the lowered Kubernetes function run by golean's interpreter returns the
representation of what the Lean model returns. -/
theorem go_eq_lean (d : authorizer.Decision) (reason : String) (err : Option authorizer.Err) :
    goResult (goFromParts (encDecision d) (encString reason) (encErr err))
      = encCAD (authorizer.ConditionsAwareDecisionFromParts d reason err) := by
  cases d <;> cases err <;> kernel_rfl

/-- The Go `default` branch, which the model does not have (its `Decision` has three values):
an integer outside 0..2 does not produce an Allow. Checked at one value, by kernel evaluation. -/
theorem go_unknown_decision_is_deny (reason : String) :
    (goResult (goFromParts (.int 7) (encString reason) .nil)).bind
        (fun v => match v with
          | .struct _ fields => fields[0]?
          | _ => none)
      = some ("decisionType", .int 0) := by
  kernel_rfl

end Poc.FromParts
