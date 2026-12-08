import Repr

/-!
# Calling the lowered code on a heap built in Lean

A `ConditionsMap` holds three slices of `Condition`, and a slice points into the heap. golean's
own seeded entry (`runProgramPoolSeededOutM`) accepts only int, bool, struct, array and pointer
cells, not strings or interface values, so it cannot hold a `Condition`. This file adds a driver
that puts value cells into the heap after package initialization and before the arguments are
bound, and then runs exactly as golean's driver does.

What a reader has to agree with here:

* `setupHeap` is golean's `runProgramSetupM` (`StepFn.lean`), copied line by line, with one line
  added (`seedHeap`). `callHeap_nil` proves that with no cells it IS golean's driver.
* `seedHeap` allocates the given cells with golean's allocator (`Store.alloc`, which normalizes
  the value at its type), requires the first cell to land at the stated address, and requires the
  resulting heap to be well-formed (golean's `StateWf`: no location dangles).
* `encConditions` and `encMap`: how a list of mirror conditions and a mirror `ConditionsMap` are
  laid out. The layout was read off a heap that Go code built in the interpreter: a slice of n
  conditions is one cell holding an array of n interface values, each a `GenericCondition`
  struct, and the slice header points at that cell with length and capacity n. The empty list is
  the nil slice.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-- Allocate value cells in order. -/
def allocAll (pctx : ProgramCtx) : Store → List (Ty × GoValue) → Except Stop Store
  | s, [] => pure s
  | s, (ty, v) :: rest => do
      let (_, s') ← Store.alloc pctx s v ty
      allocAll pctx s' rest

/-- Put `cells` into the heap. No cells: the heap is unchanged. Otherwise the first cell must get
address `base`, and the heap must be well-formed afterwards. -/
def seedHeap (pctx : ProgramCtx) (s : Store) (base : Nat) : List (Ty × GoValue) → Except Stop Store
  | [] => pure s
  | cells => do
      if s.nextAddr == base then pure () else
        throw (.internal "poc: the heap does not start at the stated base address")
      let s' ← allocAll pctx s cells
      if StateWf pctx s' then pure s' else
        throw (.internal "poc: seeded heap ill-formed: a location dangles")

/-- golean's `runProgramSetupM`, with `seedHeap` inserted between package initialization and
parameter binding. Every other line is golean's. -/
def setupHeap (fuel : Nat) (program : Program) (base : Nat) (cells : List (Ty × GoValue))
    (name : String) (args : Array GoValue) (choices : Choices := []) :
    Except Stop (ProgramCtx × Config × Store × List Loc × Choices) := do
  let func ←
    match findFunctionIn? program.funcs ⟨name⟩ with
    | some func => pure func
    | none => throw (.stuck s!"GoCore function not found: {name}")
  if func.args.size != args.size then
    throw (.stuck s!"expected {func.args.size} argument(s), got {args.size}")
  if program.typeDefs.hasReservedPrefix then pure () else
    throw (.internal s!"program type table does not lead with the two machine-reserved entries ({emptyStructTypeId.key} at index 0, {runtimeErrorTypeId.key} at index 1): TypeEnv.hasReservedPrefix fails on a {program.typeDefs.size}-entry table — prepend TypeEnv.reserved (C2 acceptance clause)")
  let pctx : ProgramCtx := ⟨program⟩
  let state : Store := {}
  let s₀ ← seedGlobals pctx state program.globals
  if StateWf pctx s₀ then pure () else
    throw (.internal "seeded state ill-formed: a location in a global cell dangles beyond the allocator bound")
  let (s₁, choices₁) ← runPkgInitM pctx fuel s₀ choices
  let s₁ ← seedHeap pctx s₁ base cells
  let (env, s₂) ← bindParams pctx [] s₁ func.args.toList args.toList
  let (frameEnv, s₃) ← allocDecls pctx env s₂ func.results.toList
  let resultLocs ← pinResultLocs frameEnv func.results.toList
  let c₀ : Config := .exec func.body frameEnv (.frame [] [] [] [] .stop func.id)
  return (pctx, c₀, s₃, resultLocs, choices₁)

/-- With no cells, `setupHeap` is golean's setup. -/
theorem setupHeap_nil (fuel : Nat) (program : Program) (base : Nat) (name : String) (args : Array GoValue) :
    setupHeap fuel program base [] name args = runProgramSetupM fuel program name args := by
  rfl

/-- Run one function of the lowered program on a heap holding `cells` from address `base` on.
The rest is `callStore`. -/
def callHeap (base : Nat) (cells : List (Ty × GoValue)) (name : String) (args : Array GoValue) :
    Except (Stop × GoString) (Readout × Store) :=
  match setupHeap fuel prog base cells name args with
  | .error e => .error (e, GoString.empty)
  | .ok (pctx, c₀, s₀, resultLocs, choices₁) =>
      match execProgLoopOut pctx fuel ⟨#[Thread.running c₀ none], s₀, 0⟩ {} choices₁ GoString.empty with
      | (out, .error e) => .error (e, out)
      | (out, .ok (sF, _)) =>
          match loadMany pctx sF resultLocs with
          | .ok vs => .ok ({ values := vs.toArray, output := out }, sF)
          | .error e => .error (e, out)

/-- With no cells, `callHeap` is `callStore`, which is golean's driver plus the final heap. -/
theorem callHeap_nil (base : Nat) (name : String) (args : Array GoValue) :
    callHeap base [] name args = callStore name args := by
  unfold callHeap callStore
  rw [setupHeap_nil]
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

/-- The first free heap address after package initialization of `prog` (which allocates one
cell). `seedHeap` refuses any other value, so a wrong number here makes every theorem fail. -/
def heapBase : Nat := 1

/-- The result values of a run that ended normally and printed nothing. -/
def values (r : Except (Stop × GoString) (Readout × Store)) : Option (List GoValue) :=
  match r with
  | .ok (ro, _) =>
    match ro.output.bytes.toList with
    | [] => some ro.values.toList
    | _ => none
  | .error _ => none

/-! ## Representation of conditions and of a `ConditionsMap` -/

/-- Index of the Go type `GenericCondition` in the type table (`genericCondition_is_GenericCondition`). -/
def genericConditionIdx : Nat :=
  prog.typeDefs.toList.findIdx (fun t => t.1 == ⟨"k8s_io/apiserver/pkg/authorization/authorizer.GenericCondition"⟩)

/-- A mirror `Condition` as the Go interface value holding a `GenericCondition` (conditionsmap.go)
with no `EvaluateFunc`. -/
def encCondition (c : authorizer.Condition) : GoValue :=
  .interface (.defined genericConditionIdx)
    (.struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.GenericCondition"⟩
      #[("ID", encString c.ID), ("Condition", encString c.Condition), ("Type", encString c.CondType),
        ("Description", encString c.Description), ("EvaluateFunc", .nil)])

/-- The Go type `Condition` (an interface). -/
def conditionTy : Ty := .interface ⟨"k8s_io/apiserver/pkg/authorization/authorizer.Condition"⟩

/-- A list of conditions as a slice whose backing array is the cell at address `a`: the cells to
allocate, the slice header, and the next free address. The empty list is the nil slice and needs
no cell. -/
def encConditions (a : Nat) : List authorizer.Condition → List (Ty × GoValue) × GoValue × Nat
  | [] => ([], nilSlice, a)
  | c :: cs =>
    let n := (c :: cs).length
    ([(.array n conditionTy, .array ((c :: cs).map encCondition).toArray)],
     .slice { base := some (.base ⟨a⟩), offset := 0, len := n, cap := n }, a + 1)

/-- A mirror `ConditionsMap` laid out from address `a`: the cells, and the Go struct. -/
def encMap (a : Nat) (m : authorizer.ConditionsMap) : List (Ty × GoValue) × GoValue :=
  let d := encConditions a m.denyConditions
  let n := encConditions d.2.2 m.noOpinionConditions
  let w := encConditions n.2.2 m.allowConditions
  (d.1 ++ n.1 ++ w.1,
   .struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.ConditionsMap"⟩
     #[("denyConditions", d.2.1), ("noOpinionConditions", n.2.1), ("allowConditions", w.2.1)])

/-- The Go struct of a `ConditionsMap` decision (tag `conditionsAwareDecisionTypeConditionsMap = 13`,
conditions.go:31-48) around a map struct. -/
def goMapCAD (mapValue : GoValue) : GoValue :=
  .struct ⟨"k8s_io/apiserver/pkg/authorization/authorizer.ConditionsAwareDecision"⟩
    #[("decisionType", .int 13), ("conditionsMap", mapValue), ("union", goZeroUnion),
      ("reason", encString ""), ("err", .nil)]

/-- At most `k` conditions per effect. -/
def Small (k : Nat) (m : authorizer.ConditionsMap) : Prop :=
  m.denyConditions.length ≤ k ∧ m.noOpinionConditions.length ≤ k ∧ m.allowConditions.length ≤ k

/-! ## Tactics for bounded maps -/

/-- Split a list that a hypothesis bounds by 2 into its three possible shapes. -/
macro "upto2 " l:ident " using " h:ident : tactic => `(tactic|
  (rcases $l:ident with _ | ⟨_, _ | ⟨_, _ | ⟨_, _⟩⟩⟩ <;>
    first
    | (exfalso; simp at $h:ident; done)
    | (exfalso; simp at $h:ident; omega)
    | skip))

/-- Split a list that a hypothesis bounds by 1 into its two possible shapes. -/
macro "upto1 " l:ident " using " h:ident : tactic => `(tactic|
  (rcases $l:ident with _ | ⟨_, _ | ⟨_, _⟩⟩ <;>
    first
    | (exfalso; simp at $h:ident; done)
    | (exfalso; simp at $h:ident; omega)
    | skip))

/-- Split a `ConditionsMap` with at most 2 conditions per effect into its 27 shapes, the
conditions staying variables, and let the kernel evaluate each. -/
macro "small_map " m:ident h:ident : tactic => `(tactic|
  (obtain ⟨ds, ns, ws⟩ := $m:ident
   obtain ⟨hd, hn, hw⟩ := $h:ident
   simp only at hd hn hw
   upto2 ds using hd <;> upto2 ns using hn <;> upto2 ws using hw <;> kernel_rfl))

/-! ## A `ConditionsMap` decision -/

/-- The mirror decision `.conditionsMap m`. -/
abbrev mapDec (m : authorizer.ConditionsMap) : authorizer.ConditionsAwareDecision := .conditionsMap m

/-- Call a method of `ConditionsAwareDecision` on the representation of `.conditionsMap m`. -/
def onMap (m : authorizer.ConditionsMap) (name : String) : Except (Stop × GoString) (Readout × Store) :=
  callHeap heapBase (encMap heapBase m).1 (method "ConditionsAwareDecision" name)
    #[goMapCAD (encMap heapBase m).2]

def isNil : GoValue → Bool
  | .nil => true
  | _ => false

/-- `UnconditionalPartsOrFailClosed` on `.conditionsMap m` agrees with the mirror in the decision
and in the error (nil); the reason text is not compared (it differs, see `MapCadSplitEq.lean`). -/
abbrev FailClosedAgrees (m : authorizer.ConditionsMap) : Prop :=
  (values (onMap m "UnconditionalPartsOrFailClosed")).map (fun vs => (vs.take 1, vs.drop 2))
    = some ([encDecision (mapDec m).UnconditionalPartsOrFailClosed.1],
            [encErr (mapDec m).UnconditionalPartsOrFailClosed.2.2])

end Poc.Core
