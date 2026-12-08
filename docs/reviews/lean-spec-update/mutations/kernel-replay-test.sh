#!/usr/bin/env bash
# The kernel replay (lean/scripts/KernelReplay.lean) on its own: a module forges the false theorem
# 1 = 2 with debug.skipKernelTC, a second theorem uses it. Both build, `#print axioms` says "does not
# depend on any axioms", so the environment audit cannot see it; the replay must report FAILED.
# (In scripts/check.sh the text step rejects this module before, for `import Lean` and `run_cmd`.)
# Usage: kernel-replay-test.sh [scratch dir]
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
WORK="${1:-$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/kernel-replay.XXXXXX")}"
rm -rf "$WORK/lean"; mkdir -p "$WORK"; cp -r "$ROOT/lean" "$WORK/lean"; cd "$WORK/lean"
cat > K8sAuthz/Examples/Forged.lean <<'LEAN'
import Lean
open Lean Elab Command in
run_cmd liftCoreM <| withOptions (fun o => o.setBool `debug.skipKernelTC true) <| addDecl (.thmDecl { name := `K8sAuthz.Examples.forged, levelParams := [], type := mkApp3 (mkConst ``Eq [levelOne]) (mkConst ``Nat) (mkNatLit 1) (mkNatLit 2), value := mkApp2 (mkConst ``Eq.refl [levelOne]) (mkConst ``Nat) (mkNatLit 1) })
theorem K8sAuthz.Examples.usesForged : (1 : Nat) = 2 := K8sAuthz.Examples.forged
LEAN
lake build K8sAuthz.Examples.Forged 2>&1 | tail -1
printf 'import K8sAuthz.Examples.Forged\n#print axioms K8sAuthz.Examples.usesForged\n' > "$WORK/axioms.lean"
lake env lean "$WORK/axioms.lean"
lake env lean --run scripts/KernelReplay.lean K8sAuthz.Examples.Forged 2>&1 | tail -1
