import Lean

/-! Kernel replay of the repository's own declarations, run by `scripts/check.sh`:
`lake env lean --run scripts/KernelReplay.lean <module> ...` with every module under
`lean/K8sAuthz`, `lean/CedarK8s` and `lean/mirror`.

The build sends each declaration to the kernel unless an option such as `debug.skipKernelTC` or
metaprogramming bypasses it. This script imports the modules, takes every constant they declare,
and sends all of them to the kernel again, in a fresh environment that holds only the modules they
are built on (Lean core, Batteries, Cedar). A declaration the kernel rejects fails the check. The
method is the one of `lean4checker` (`Lean.Kernel.Environment.replay`).

It also rejects own declarations whose type is a metaprogram (an elaborator, a macro, a tactic, a
command, `IO`): nothing in these directories needs one, and one can build a proof term that no
other check sees. -/

open Lean

/-- The roots of `lean/K8sAuthz`, `lean/CedarK8s` and the mirror (`lean/lakefile.toml`). A module
passed on the command line outside these roots fails the replay, so that a new mirror package is
not trusted as a foreign module by accident. -/
def ownRoots : List Name :=
  [`K8sAuthz, `CedarK8s, `authorizer, `union, `webhook, `encoding, `filters, `conditionsenforcer, `cel]

def isOwn (module : Name) : Bool := ownRoots.contains module.getRoot

/-- The type mentions a metaprogramming or `IO` type. -/
def isMetaprogramType (type : Expr) : Bool :=
  (type.getUsedConstants.any fun c =>
    (`Lean.Elab).isPrefixOf c || (`Lean.Meta).isPrefixOf c || c == ``Lean.Macro || c == ``Lean.MacroM ||
    c == ``IO || c == ``EIO || c == ``BaseIO || c == ``Lean.Syntax || c == ``Lean.Environment ||
    (`Lean.Core).isPrefixOf c)

/-- A rewrite rule that `notation` or `infix` generated: a constant of type exactly `Lean.Macro`
named `_aux_..._macroRules_...`. -/
def generatedByNotation (name : Name) (type : Expr) : Bool :=
  let text := toString name
  type == .const ``Lean.Macro [] &&
    (text.splitOn "_aux_").length > 1 && (text.splitOn "macroRules").length > 1

unsafe def main (modules : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let notOwn := modules.filter fun m => !isOwn m.toName
  unless notOwn.isEmpty do
    IO.eprintln s!"kernel replay violation: {notOwn} are not under the roots {ownRoots}; add the new root to `ownRoots`"
    IO.println s!"kernel replay: FAILED"
    return 1
  let env ← importModules (loadExts := false) (modules.map fun m => {module := m.toName}).toArray {} 0
  -- modules that are not the repository's own, in import order, and what they declare
  let foreignModules := env.header.moduleNames.filter (fun m => !isOwn m && !m.isAnonymous)
  let mut newConstants : Std.HashMap Name ConstantInfo := {}
  let mut metaprograms : Array Name := #[]
  let mut replayedModules : Std.HashSet Name := {}
  for (name, info) in env.constants.map₁.toList do
    let some index := env.getModuleIdxFor? name | continue
    let module := env.header.moduleNames[index.toNat]!
    if isOwn module then
      newConstants := newConstants.insert name info
      replayedModules := replayedModules.insert module
      -- `notation` and `infix` generate `_aux_..._macroRules_...` rewrite rules; they only rewrite
      -- syntax, and a hand-written `macro` is rejected by the text step of `scripts/check.sh`
      if isMetaprogramType info.type && !generatedByNotation name info.type then metaprograms := metaprograms.push name
  let base ← importModules (loadExts := false) (foreignModules.map fun m => {module := m}) {} 0
  let mut failed : UInt32 := 0
  try
    discard <| base.toKernelEnv.replay newConstants
  catch e =>
    IO.eprintln s!"kernel replay violation: {e}"
    failed := 1
  for name in metaprograms do
    IO.eprintln s!"kernel replay violation: {name} is a metaprogram"
    failed := 1
  IO.println s!"kernel replay: {newConstants.size} declarations of {replayedModules.size} modules sent to the kernel, {metaprograms.size} metaprograms, {if failed == 0 then "ok" else "FAILED"}"
  return failed
