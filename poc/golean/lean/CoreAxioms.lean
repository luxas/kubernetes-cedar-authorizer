import CoreEq
import MapEq
import MapCadEq
import MapCadAccEq
import MapCadSplitEq
import MapCadFailClosedEq
import SpecEq
import SpecMapEq

/-!
Axiom audit: prints every theorem of the namespace `Poc.Core` with the axioms it depends on, and
fails if one of them depends on anything besides `propext`, `Classical.choice` and `Quot.sound`
(so no `sorryAx`, and no `native_decide`, which shows up as an axiom of its own).
-/

open Lean Elab Command

run_cmd do
  let env ← getEnv
  let names := env.constants.fold (init := #[]) fun acc name info =>
    match info with
    | .thmInfo _ => if (`Poc.Core).isPrefixOf name && !name.isInternal then acc.push name else acc
    | _ => acc
  let allowed := [``propext, ``Classical.choice, ``Quot.sound]
  let mut bad := 0
  for name in names.qsort (fun a b => a.toString < b.toString) do
    let axs ← liftCoreM (collectAxioms name)
    let extra := axs.filter (fun a => !allowed.contains a)
    if !extra.isEmpty then bad := bad + 1
    IO.println s!"{name}: {axs.qsort (fun a b => a.toString < b.toString)}"
  IO.println s!"theorems: {names.size}; with an axiom outside propext, Classical.choice, Quot.sound: {bad}"
  if bad != 0 then throwError "axiom audit failed"
