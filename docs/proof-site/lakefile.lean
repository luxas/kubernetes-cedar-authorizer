import Lake
open Lake DSL

-- Separate Lake package: building it never touches `lean/`'s own lake graph, only reads it.
-- Verso Blueprint branch `v4.36.0` is the release line matching this repo's Lean toolchain.
require VersoBlueprint from git "https://github.com/leanprover/verso-blueprint"@"v4.36.0"
-- The proofs being visualised (K8sAuthz, K8sMirror, CedarK8s) and, transitively, Cedar.
require «k8s-cedar-authz» from "../../lean"

package ProofSite where
  precompileModules := false
  leanOptions := #[⟨`experimental.module, true⟩, ⟨`weak.verso.blueprint.project, "ProofSite"⟩,
    -- an unresolved `(lean := "...")` name (e.g. after a rename) is an error, not a warning
    ⟨`weak.verso.blueprint.externalCode.strictResolve, true⟩]

@[default_target]
lean_lib ProofSite where
