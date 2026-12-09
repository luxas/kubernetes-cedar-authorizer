import KcaAeneas

/-!
Audit every constant declared in a `KcaAeneas.*` module (theorems, defs, instances, auxiliary
definitions alike): print the axioms of each one that uses anything beyond `propext`,
`Classical.choice`, `Quot.sound` (so `sorryAx`, `Lean.ofReduceBool` from `native_decide`, or any
`axiom` is caught), and the number of constants checked. `scripts/audit.sh` runs this file.
-/

open Lean Elab Command in
#eval show CommandElabM Unit from do
  let env ← getEnv
  let standard : List Name := [``propext, ``Classical.choice, ``Quot.sound]
  let mut checked : Nat := 0
  let mut bad : Array String := #[]
  for (constName, _) in env.constants.toList do
    let some idx := env.getModuleIdxFor? constName | continue
    let some modName := env.header.moduleNames[idx.toNat]? | continue
    unless (`KcaAeneas).isPrefixOf modName do continue
    let axioms ← liftCoreM (collectAxioms constName)
    checked := checked + 1
    let extra := axioms.filter (fun a => !standard.contains a)
    unless extra.isEmpty do
      bad := bad.push s!"{constName}: {extra}"
  for line in bad do logInfo m!"NONSTANDARD {line}"
  logInfo m!"CHECKED {toString checked}"
