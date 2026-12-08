#!/usr/bin/env bash
# Mutation checks of the spec (UPDATE_PLAN.md section 6). Works on a scratch copy of
# lean/K8sAuthz/{Spec,Proofs,Examples}; nothing in the repository is changed.
# Usage: docs/reviews/lean-spec-update/mutations/run.sh [scratch dir]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
WORK="${1:-$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/mutations.XXXXXX")}"
mkdir -p "$WORK/K8sAuthz.orig"
for d in Spec Proofs Examples; do rm -rf "$WORK/K8sAuthz.orig/$d"; cp -r "$ROOT/lean/K8sAuthz/$d" "$WORK/K8sAuthz.orig/$d"; done
cp "$HERE"/{mutate.py,mutate2.py,witnesses.py,Witness4.lean,Witness5.lean,Witness6.lean,lakefile.toml,lean-toolchain} "$WORK/"
rm -rf "$WORK/K8sAuthz"; cp -r "$WORK/K8sAuthz.orig" "$WORK/K8sAuthz"
cd "$WORK"
echo "== baseline"; lake build K8sAuthz 2>&1 | tail -1
echo "== mutations 1-8 (first proofs that stop compiling)"; python3 mutate.py
echo "== mutations 1 and 5 with the first broken proofs repaired"; python3 mutate2.py
echo "== witnesses: a statement is false under the mutation"; python3 witnesses.py
echo "== layout rules"; KIROCREW_SCRATCH="$WORK" bash "$HERE/layout-mutations.sh"
echo "== environment audit"; bash "$HERE/environment-audit.sh" "$WORK/environment-audit"
echo "== mirror union handler"; bash "$HERE/mirror-union-mutations.sh" "$WORK/mirror-union"
