import Lean

/-! Extract per-declaration facts from the compiled environment: module, kind, whether it
depends on `sorryAx`, and the axioms it uses. Output: one JSON array on stdout.
Run with `lake env lean --run tools/Facts.lean <Module>...` (module list from build.sh). -/
open Lean

/-- Cedar upstream theorems that PLAN relies on; extracted so their axioms are shown too. -/
def cedarNames : List String := ["Cedar.Thm.reauthorize_is_sound", "Cedar.Thm.partial_evaluate_is_sound",
  "Cedar.Thm.partial_authorize_satisfied_forbids_is_sound",
  "Cedar.Thm.partial_authorize_satisfied_permits_is_sound",
  "Cedar.Thm.partial_authorize_error_policies_is_sound"]

def ownModule (n : Name) : Bool :=
  let r := n.getRoot.toString
  r ∈ ["K8sAuthz", "CedarK8s", "authorizer", "union", "webhook", "encoding", "filters",
       "conditionsenforcer", "cel"]

def kindOf : ConstantInfo → String
  | .thmInfo _ => "theorem" | .defnInfo _ => "def" | .axiomInfo _ => "axiom"
  | .inductInfo _ => "inductive" | .opaqueInfo _ => "opaque" | .ctorInfo _ => "ctor"
  | .recInfo _ => "rec" | .quotInfo _ => "quot"

def interesting (env : Environment) (n : Name) (ci : ConstantInfo) : Bool :=
  !n.isInternal && !isAuxRecursor env n && !Meta.isMatcherCore env n &&
  (match ci with | .ctorInfo _ | .recInfo _ | .quotInfo _ => false | _ => true) &&
  !(n.toString.endsWith ".eq_1") && !(n.toString.contains "._") &&
  !(n.toString.contains "match_")

def entry (env : Environment) (n : Name) (ci : ConstantInfo) : CoreM Json := do
  let mod := match env.getModuleIdxFor? n with
    | some i => env.header.moduleNames[i.toNat]!.toString | none => "?"
  let kind := kindOf ci
  let axs ← if kind == "theorem" || kind == "axiom" || kind == "def" then
      (Lean.collectAxioms n) else pure #[]
  let axs := axs.map (·.toString)
  let line := match (← findDeclarationRanges? n) with
    | some r => r.range.pos.line | none => 0
  return Json.mkObj [("line", line),("name", n.toString), ("module", mod), ("kind", kind),
    ("private", isPrivateName n), ("axioms", toJson axs),
    ("sorry", axs.contains "sorryAx")]

def main (mods : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let env ← importModules (loadExts := false) (mods.map fun m => {module := m.toName}).toArray {} 0
  let mut names : Array (Name × ConstantInfo) := #[]
  for (n, ci) in env.constants.map₁.toList do
    if (cedarNames.contains n.toString ||
        ownModule (match env.getModuleIdxFor? n with
        | some i => env.header.moduleNames[i.toNat]! | none => `_)) && interesting env n ci then
      names := names.push (n, ci)
  names := names.qsort (fun a b => a.1.toString < b.1.toString)
  let ctx : Core.Context := { fileName := "<facts>", fileMap := default }
  let mut out : Array Json := #[]
  for (n, ci) in names do
    let (j, _) ← (entry env n ci).toIO ctx { env }
    out := out.push j
  IO.println (Json.arr out).compress
  return 0
