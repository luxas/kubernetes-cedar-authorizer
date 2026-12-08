#!/usr/bin/env bash
# The audit of the compiled environment at the end of lean/scripts/Axioms.lean, on a mutated
# scratch copy of lean/ (with its Lake cache). The mutations are spellings that the source-text
# layout step of scripts/check.sh does not see or only partly sees (blind review C).
# It also adds modules that nothing imports (blind review P, round 1 of the follow-on).
# Usage: environment-audit.sh [scratch dir]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
WORK="${1:-$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/environment-audit.XXXXXX")}"
rm -rf "$WORK/lean"; mkdir -p "$WORK"; cp -r "$ROOT/lean" "$WORK/lean"
cd "$WORK/lean"
# as scripts/check.sh runs it: with an import of every own module added
audit() {
  local files; files=$(find K8sAuthz CedarK8s K8sAuthz.lean CedarK8s.lean -name '*.lean' | sort)
  { grep -E '^import ' scripts/Axioms.lean
    echo "$files" | sed -E 's|\.lean$||; s|/|.|g; s|^|import |'
    grep -vE '^import ' scripts/Axioms.lean; } > "$WORK/AxiomsAllModules.lean"
  echo "own files: $(echo "$files" | wc -l)"
  lake env lean "$WORK/AxiomsAllModules.lean" 2>&1 | grep "environment audit" || true
}
echo "== unmutated"; audit
python3 - <<'PY'
from pathlib import Path
def app(path, text): p = Path(path); p.write_text(p.read_text() + text)
def rep(path, old, new):
    p = Path(path); s = p.read_text(); assert old in s, old; p.write_text(s.replace(old, new, 1))
# proofs under Spec written as a def and as an instance; a statement nobody proves, spelled `(Prop)`
app("K8sAuthz/Spec/Decision.lean", "\ndef K8sAuthz.sneakedProof : 1 = 1 := rfl\ninstance : Nonempty (1 = 1) := ⟨rfl⟩\nabbrev K8sAuthz.Unproved : (Prop) := ∀ n : Nat, n = n\n")
# two imports on one line
rep("K8sAuthz/Spec/Union.lean", "import K8sAuthz.Spec.Authorizer\n", "import K8sAuthz.Spec.Authorizer import K8sAuthz.Proofs.Decision\n")
# an axiom stands in for a proof, and its `#print axioms` line is commented out
rep("K8sAuthz/Proofs/Authorizer.lean", "theorem lawful_of_issued_only : LawfulOfIssuedOnly := by", "axiom cheatIssuedOnly : LawfulOfIssuedOnly\n\ntheorem lawful_of_issued_only : LawfulOfIssuedOnly := by")
rep("K8sAuthz/Proofs/Audit.lean", "example : LawfulOfIssuedOnly := @lawful_of_issued_only", "example : LawfulOfIssuedOnly := @cheatIssuedOnly")
rep("scripts/Axioms.lean", "#print axioms K8sAuthz.lawful_of_issued_only\n", "/-\n#print axioms K8sAuthz.cheatIssuedOnly\n-/\n")
# modules that nothing imports: an axiom, sorryAx and native_decide under Proofs; a Spec module
# with a proof and an import of Examples written over two lines; an axiom in CedarK8s
Path("K8sAuthz/Proofs/Orphan.lean").write_text("axiom K8sAuthz.orphanAxiom : False\ntheorem K8sAuthz.usesOrphanAxiom : (1 : Nat) = 2 := K8sAuthz.orphanAxiom.elim\ntheorem K8sAuthz.usesSorryAx : (1 : Nat) = 2 := sorryAx _ false\n")
Path("K8sAuthz/Spec/Orphan.lean").write_text("import\n  K8sAuthz.Examples.NonVacuity\ndef K8sAuthz.orphanProof : (1 : Nat) = 1 := rfl\n")
app("CedarK8s/Adapter.lean", "\naxiom cedarOrphanAxiom : False\n")
# native_decide in an example theorem behind a docstring on one line
rep("K8sAuthz/Examples/NonVacuity.lean", "end K8sAuthz.Examples", "/-- d -/ theorem nativelyDecided : (2 : Nat) + 2 = 4 := by native_decide\n\nend K8sAuthz.Examples")
PY
echo "== mutated: lake build"; lake build 2>&1 | tail -1
echo "== mutated: audit"; audit
