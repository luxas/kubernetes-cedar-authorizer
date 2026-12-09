#!/usr/bin/env bash
# Build the proofs and check the axioms of EVERY theorem declared in KcaAeneas/*.lean: no sorryAx,
# nothing beyond propext / Classical.choice / Quot.sound. Also: no `sorry`/`admit`/`axiom` text in
# KcaAeneas/, and the only axiom in Extracted/ is the unused Isize hash of FunsExternal.lean.
# The list of theorems is generated (.lake/AuditAll.lean), so a new theorem cannot be missed.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
lake build KcaAeneas > .lake/audit-build.log 2>&1 || { tail -n 40 .lake/audit-build.log; exit 1; }
if grep -n "declaration uses 'sorry'\|declaration uses \`sorry\`" .lake/audit-build.log; then echo "FAIL: sorry"; exit 1; fi
{
  echo "import KcaAeneas"
  for f in KcaAeneas/*.lean; do
    grep -hoE "^theorem [A-Za-z_.'0-9]+" "$f" | awk '{print "#print axioms KcaAeneas." $2}'
  done
} > .lake/AuditAll.lean
listed=$(grep -c "^#print axioms" .lake/AuditAll.lean)
out=$(lake env lean .lake/AuditAll.lean 2>&1 || true)
echo "$out"
bad=$(echo "$out" | tr ',[]' '\n\n\n' | sed 's/^ *//; s/ *$//' | grep -vE "^$|depends on axioms:|^propext$|^Classical.choice$|^Quot.sound$|does not depend on any axioms" || true)
if [ -n "$bad" ]; then echo "FAIL: unexpected axioms or messages:"; echo "$bad"; exit 1; fi
if grep -nE "\bsorry\b|\badmit\b|^axiom " KcaAeneas/*.lean; then echo "FAIL: sorry/admit/axiom in KcaAeneas"; exit 1; fi
ax=$(cat Extracted/KcaCore/FunsExternal.lean Extracted/KcaCore/TypesExternal.lean Extracted/KcaCore/Funs.lean Extracted/KcaCore/Types.lean | grep -c "^axiom ")
[ "$ax" = "1" ] || { echo "FAIL: $ax axioms in Extracted (expected 1: Isize hash)"; exit 1; }
echo "OK: $listed theorems audited, no sorry, standard axioms only"
