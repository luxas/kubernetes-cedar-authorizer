import GoLean

/-!
# poc/golean: a golean wire as a CLOSED Lean term

golean decodes a wire with `GoLean.NativeToIR.decodeProgram`, a `partial def`: logically an
opaque constant, so nothing can be proved about "the decoded program" except by trusting the
compiler. This file closes that gap:

* `derive_toexpr_closure T` derives `Lean.ToExpr` for every inductive type reachable from `T`
  (dependency order, definitions unfolded), using Lean's own deriving handler;
* `go_program name "wire.json"` runs the decoder at elaboration time and adds
  `def name : GoLean.GoCore.Program := <the decoded value as a term>`.

The resulting definition is an ordinary transparent Lean term: it can be printed, unfolded and
checked by the kernel. What is still trusted: the frontend's lowering Go -> wire (no theorem) and
that `go_program` ran the real decoder (the term is whatever the decoder returned).
-/

open Lean Elab Command Meta

namespace Poc

/-- inductive types (transitively) occurring in constructor field types of `n`, dependency order;
definitions (e.g. `abbrev TypeEnv := Array ..`) are unfolded. -/
private partial def collect (env : Environment) (n : Name) (done : IO.Ref (Array Name))
    (visiting : IO.Ref NameSet) : IO Unit := do
  if (← done.get).contains n || (← visiting.get).contains n then return
  visiting.modify (·.insert n)
  match env.find? n with
  | some (.inductInfo iv) =>
    for c in iv.ctors do
      if let some (.ctorInfo cv) := env.find? c then
        for m in cv.type.getUsedConstants do collect env m done visiting
    done.modify (·.push n)
  | some (.defnInfo dv) =>
    -- only type-level definitions (abbreviations of types), not functions
    if dv.type.isSort then
      for m in dv.value.getUsedConstants do collect env m done visiting
  | _ => pure ()

/-- `derive_toexpr_closure T`: derive `ToExpr` for `T` and every inductive it is built from that
has no instance yet. -/
elab "derive_toexpr_closure " t:ident : command => do
  let root ← liftCoreM <| realizeGlobalConstNoOverloadWithInfo t
  let done ← IO.mkRef #[]
  let vis ← IO.mkRef {}
  collect (← getEnv) root done vis
  for n in (← done.get) do
    let some (.inductInfo iv) := (← getEnv).find? n | continue
    if iv.numParams != 0 || iv.numIndices != 0 then continue   -- List, Array, Option, Prod, Fin.. have instances
    let ty := mkConst n
    let has ← liftTermElabM do
      let inst ← mkAppM ``Lean.ToExpr #[ty]
      return (← synthInstance? inst).isSome
    if has then continue
    let id := mkIdent (`_root_ ++ n)
    elabCommand (← `(deriving instance Lean.ToExpr for $id))

derive_toexpr_closure GoLean.GoCore.Program

/-- `go_program name "wire.json"`: decode the wire at elaboration time; add it as a closed term. -/
elab "go_program " n:ident path:str : command => do
  let bytes ← IO.FS.readBinFile path.getString
  let json ← IO.ofExcept (GoLean.StrictJson.parseBytes bytes GoLean.StrictJson.wireNestingDepth)
  let prog ← IO.ofExcept (GoLean.NativeToIR.decodeProgram json)
  let name := (← getCurrNamespace) ++ n.getId
  liftCoreM <| addAndCompile <| .defnDecl {
    name, levelParams := [], type := mkConst ``GoLean.GoCore.Program, value := toExpr prog,
    hints := .regular 0, safety := .safe }
  logInfo m!"{name}: closed GoCore.Program term with {prog.funcs.size} funcs, {prog.methods.size} methods, {prog.typeDefs.size} types (from {path.getString})"

end Poc

open Lean Elab Tactic Meta in
/-- `kernel_rfl` closes a goal `a = b` with `Eq.refl a` WITHOUT asking the elaborator whether the
two sides are definitionally equal. The check is done by the Lean kernel when the theorem is
added to the environment, which is where the interpreter is evaluated. If the sides are not
equal the theorem is rejected with a kernel error. -/
elab "kernel_rfl" : tactic => do
  let g ← getMainGoal
  -- `whnfR` unfolds abbreviations only, so a goal stated through an `abbrev` is seen as the equality it is
  let t ← whnfR (← instantiateMVars (← g.getType))
  let some (α, a, _) := t.eq? | throwError "kernel_rfl: the goal is not an equality"
  let u ← getLevel α
  g.assign (mkApp2 (mkConst ``Eq.refl [u]) α a)
