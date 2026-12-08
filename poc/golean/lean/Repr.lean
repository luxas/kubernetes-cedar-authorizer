import GoProgram
import authorizer.evaluate

/-!
# The lowered `authorizer` core and how mirror values are represented in Go

`prog` is the slice of `k8s.io/apiserver/pkg/authorization/authorizer` cut out by
`tools/isolate` with `isolate/core.json` (upstream text, no edits), lowered by golean's frontend
and turned into a closed term by `go_program`. It has no package-level variable, so a run starts
from the empty heap.

This file holds everything a reader has to agree with by reading:

* how a function or method of the package is called (`call`, `callStore`);
* which functions have a theorem: the ones named in `CoreEq.lean`, `MapEq.lean` and
  `MapCadEq.lean`. The slice holds more than that (for example `ConditionEvaluationResult.Error`,
  the methods of `GenericCondition` and of `ConditionsAwareDecisionUnion`); those have none;
* how a value of the Lean mirror is represented as a Go value (`enc…`);
* how a Go result that lives in the heap is read back (`readSet`, `readErr`).

`CoreEq.lean` holds the theorems. Limits that apply to every theorem there:

* an error is `nil` or `StrErr(m)` (`drivers/core/core.go`), for every message `m`; other
  dynamic error types are not covered;
* a string is a Lean `String`, so it is valid UTF-8; a Go string with other bytes is not covered;
* the mirror's `Decision` has three values, Go's is an `int`; nothing is said about other integers;
* a run is given `fuel` steps and the theorems say it ends normally within them.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

set_option maxRecDepth 1000000 in
go_program prog "core-wire.json"

/-! ## Calling the lowered code -/

/-- Import path of the package, as the isolated tree spells it. -/
def pkg : String := "k8s_io/apiserver/pkg/authorization/authorizer"

/-- Key of a package-level function. -/
def fn (name : String) : String := pkg ++ "." ++ name

/-- Key of a method; the receiver is the first argument of the call. -/
def method (recv name : String) : String :=
  (methodFuncId (pkg ++ "." ++ recv) { name := name, package := "" }).key

/-- Step budget of a run. -/
def fuel : Nat := 100000

/-- Run one function of the lowered program with golean's own driver. -/
def call (name : String) (args : Array GoValue) : RunResult :=
  runProgramPoolOutM fuel prog name args

/-- The result values of a run that ended normally and printed nothing. -/
def results (r : RunResult) : Option (List GoValue) :=
  match r with
  | .ok ro =>
    match ro.output.bytes.toList with
    | [] => some ro.values.toList
    | _ => none
  | .error _ => none

/-- `runProgramPoolOutM` with the final heap kept. golean's driver returns the result values
only; a result that is a map or a pointer needs the heap it points into. The body is golean's
(`Multi.lean`, `runProgramPoolOutM`), with `sF` added to the result; `callStore_values` proves
that the values are the same. -/
def callStore (name : String) (args : Array GoValue) : Except (Stop × GoString) (Readout × Store) :=
  match runProgramSetupM fuel prog name args with
  | .error e => .error (e, GoString.empty)
  | .ok (pctx, c₀, s₀, resultLocs, choices₁) =>
      match execProgLoopOut pctx fuel ⟨#[Thread.running c₀ none], s₀, 0⟩ {} choices₁ GoString.empty with
      | (out, .error e) => .error (e, out)
      | (out, .ok (sF, _)) =>
          match loadMany pctx sF resultLocs with
          | .ok vs => .ok ({ values := vs.toArray, output := out }, sF)
          | .error e => .error (e, out)

/-- `callStore` is golean's driver plus the final heap: dropping the heap gives `call`. -/
theorem callStore_values (name : String) (args : Array GoValue) :
    (callStore name args).map (·.1) = call name args := by
  unfold callStore call runProgramPoolOutM
  cases runProgramSetupM fuel prog name args with
  | error e => rfl
  | ok t =>
    obtain ⟨pctx, c₀, s₀, resultLocs, choices₁⟩ := t
    simp only []
    cases execProgLoopOut pctx fuel ⟨#[Thread.running c₀ none], s₀, 0⟩ {} choices₁ GoString.empty with
    | mk out r =>
      cases r with
      | error e => rfl
      | ok p =>
        obtain ⟨sF, x⟩ := p
        simp only []
        cases loadMany pctx sF resultLocs <;> rfl

/-- The single result value and the final heap of a run that ended normally and printed nothing. -/
def resultStore (r : Except (Stop × GoString) (Readout × Store)) : Option (GoValue × Store) :=
  match r with
  | .ok (ro, s) =>
    match ro.values.toList, ro.output.bytes.toList with
    | [v], [] => some (v, s)
    | _, _ => none
  | .error _ => none

/-! ## Representation of mirror values -/

/-- `Decision` is a Go `int` with `DecisionDeny = iota` (interfaces.go). -/
def encDecision : authorizer.Decision → GoValue
  | .Deny => .int 0
  | .Allow => .int 1
  | .NoOpinion => .int 2

/-- A Lean string is the Go string with its UTF-8 bytes. -/
def encString (s : String) : GoValue := .string (GoString.fromLeanString s)

def encBool (b : Bool) : GoValue := .bool b

/-- Index of the Go type `core.StrErr` in the program's type table (`strErr_is_StrErr`). -/
def strErrIdx : Nat := prog.typeDefs.toList.findIdx (fun t => t.1 == ⟨"core.StrErr"⟩)

/-- The mirror's `Option Err` (an error is its message): `nil`, or the Go error `StrErr(message)`,
an interface value holding a string. -/
def encErr : Option authorizer.Err → GoValue
  | none => .nil
  | some m => .interface (.defined strErrIdx) (encString m)

def nilSlice : GoValue := .slice { base := none, offset := 0, len := 0, cap := 0 }

/-- The zero `ConditionsMap` struct (conditionsmap.go): three nil slices. -/
def goZeroMap : GoValue :=
  .struct ⟨pkg ++ ".ConditionsMap"⟩
    #[("denyConditions", nilSlice), ("noOpinionConditions", nilSlice), ("allowConditions", nilSlice)]

/-- The zero `ConditionsAwareDecisionUnion` struct (conditionsunion.go). -/
def goZeroUnion : GoValue :=
  .struct ⟨pkg ++ ".ConditionsAwareDecisionUnion"⟩
    #[("inner", nilSlice), ("errs", nilSlice), ("containsUnconditionalAllowOrDeny", .bool false),
      ("subDecisionsPossibleDecisions", .map { base := none })]

/-- The Go struct `ConditionsAwareDecision` (conditions.go:60-68) of an unconditional decision:
its tag, zero `conditionsMap` and `union` fields, the reason and the error. -/
def goCAD (tag : Int) (reason : String) (err : Option authorizer.Err) : GoValue :=
  .struct ⟨pkg ++ ".ConditionsAwareDecision"⟩
    #[("decisionType", .int tag), ("conditionsMap", goZeroMap), ("union", goZeroUnion),
      ("reason", encString reason), ("err", encErr err)]

/-- Representation of a mirror decision. The three unconditional variants are represented, with
the tags of conditions.go:31-48 (`…TypeDeny = 0`, `…TypeAllow = 11`, `…TypeNoOpinion = 12`).
A conditional decision holds slices, which live in the heap; it has no representation here. -/
def encCAD : authorizer.ConditionsAwareDecision → Option GoValue
  | .deny r e => some (goCAD 0 r e)
  | .allow r e => some (goCAD 11 r e)
  | .noOpinion r e => some (goCAD 12 r e)
  | .conditionsMap _ => none
  | .union _ => none

/-- Representation of a mirror `ConditionsMap` without conditions: the zero struct. A map with
conditions holds slices and has no representation here. -/
def encEmptyMap : authorizer.ConditionsMap → Option GoValue
  | ⟨[], [], []⟩ => some goZeroMap
  | _ => none

/-- A `(Decision, reason, error)` triple as the three results of a Go function. -/
def encParts (p : authorizer.Decision × String × Option authorizer.Err) : List GoValue :=
  [encDecision p.1, encString p.2.1, encErr p.2.2]

/-- Representation of a mirror `ConditionEvaluationResult` (evaluate.go:28-46): the tag
(`…Unevaluatable = iota`, `True`, `False`, `Error`) and the error. -/
def encCER : authorizer.ConditionEvaluationResult → GoValue
  | .unevaluatable => cer 0 none
  | .true_ => cer 1 none
  | .false_ => cer 2 none
  | .error m => cer 3 (some m)
where
  cer (tag : Int) (err : Option authorizer.Err) : GoValue :=
    .struct ⟨pkg ++ ".ConditionEvaluationResult"⟩ #[("resultType", .int tag), ("err", encErr err)]

/-! ## Reading heap results back -/

/-- Read a Go `sets.Set[Decision]` (a `map[Decision]struct{}`) from the heap as the mirror's
`DecisionSet`. `none` if the value is not a map, the heap has no map there, or a key is not one
of the three decisions; so a wrong set cannot be read as a right one. -/
def readSet (s : Store) (v : GoValue) : Option authorizer.DecisionSet :=
  match v with
  | .map ⟨none⟩ => some {}
  | .map ⟨some loc⟩ =>
    match mapPayload? s loc with
    | .ok (entries, _) => keys entries.toList {}
    | .error _ => none
  | _ => none
where
  keys : List (Nat × GoValue × GoValue) → authorizer.DecisionSet → Option authorizer.DecisionSet
    | [], acc => some acc
    | (_, .int 0 _, _) :: rest, acc => keys rest { acc with deny := true }
    | (_, .int 1 _, _) :: rest, acc => keys rest { acc with allow := true }
    | (_, .int 2 _, _) :: rest, acc => keys rest { acc with noOpinion := true }
    | _ :: _, _ => none

/-- Index of the Go type `errors.errorString` in the type table (`errorString_is_errorString`). -/
def errorStringIdx : Nat := prog.typeDefs.toList.findIdx (fun t => t.1 == ⟨"errors.errorString"⟩)

/-- Read a Go error as its message bytes: `nil`, a `StrErr`, or what `errors.New` returns (a
pointer to an `errors.errorString` in the heap). `none` for any other dynamic type. Only the
message is kept: a `StrErr` and an `errors.New` error with the same text read the same, which is
what the mirror's `Err` (a message) can express. -/
def readErr (s : Store) (v : GoValue) : Option (Option GoString) :=
  match v with
  | .nil => some none
  | .interface (.defined i) (.string m) => if i == strErrIdx then some (some m) else none
  | .interface (.pointer (.defined i)) (.addr loc) =>
    if i == errorStringIdx then
      match Heap.lookup s.heap loc with
      | some (.value _ (.struct _ #[("s", .string m)])) => some (some m)
      | _ => none
    else none
  | _ => none

/-- A Go `ConditionEvaluationResult` read as its tag and error message. -/
def readCER (s : Store) (v : GoValue) : Option (Int × Option GoString) :=
  match v with
  | .struct _ #[("resultType", .int tag _), ("err", e)] => (readErr s e).map (fun m => (tag, m))
  | _ => none

/-- The mirror's `ConditionEvaluationResult` as tag and error message, for comparison with `readCER`. -/
def viewCER : authorizer.ConditionEvaluationResult → Int × Option GoString
  | .unevaluatable => (0, none)
  | .true_ => (1, none)
  | .false_ => (2, none)
  | .error m => (3, some (GoString.fromLeanString m))

end Poc.Core
