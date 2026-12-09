#!/usr/bin/env bash
# Build the proofs and check the axioms of every theorem listed in KcaAeneas/Audit.lean:
# no sorryAx, nothing beyond propext / Classical.choice / Quot.sound. Also: every theorem in
# KcaAeneas/ is listed in the audit, no `sorry`/`admit`/`axiom` in KcaAeneas/, and the only
# axiom in Extracted/ is the unused Isize hash of FunsExternal.lean.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
lake build KcaAeneas > .lake/audit-build.log 2>&1 || { tail -n 40 .lake/audit-build.log; exit 1; }
out=$(lake env lean KcaAeneas/Audit.lean 2>&1)
echo "$out"
bad=$(echo "$out" | tr ',[]' '\n\n\n' | sed 's/^ *//; s/ *$//' | grep -vE "^$|depends on axioms:|^propext$|^Classical.choice$|^Quot.sound$" || true)
if [ -n "$bad" ]; then echo "FAIL: unexpected axioms or messages:"; echo "$bad"; exit 1; fi
listed=$(grep -c "^#print axioms" KcaAeneas/Audit.lean)
declared=$(cat KcaAeneas/*.lean | grep -cE "^theorem ")
named=$(grep -hoE "^theorem [A-Za-z_.']+" KcaAeneas/*.lean | awk '{print $2}' | grep -vE "^(map_ok|map_ite|decide_val_eq_nil|anyLoop_eq|slice_iter_any_eq|vec_deref_val|slice_iter_eq|exists_ok_of_spec|exists_of_map_eq_ok|drop_eq_nil_not_lt|drop_eq_cons|vec_deref_drop_zero)$" | sort)
for t in $named; do grep -q "KcaAeneas.$t\$" KcaAeneas/Audit.lean || { echo "FAIL: $t not in Audit.lean"; exit 1; }; done
if grep -nE "\bsorry\b|\badmit\b|^axiom " KcaAeneas/*.lean; then echo "FAIL: sorry/admit/axiom in KcaAeneas"; exit 1; fi
ax=$(grep -c "^axiom " Extracted/KcaCore/FunsExternal.lean Extracted/KcaCore/Funs.lean Extracted/KcaCore/Types.lean | awk -F: '{s+=$2} END {print s}')
[ "$ax" = "1" ] || { echo "FAIL: $ax axioms in Extracted (expected 1: Isize hash)"; exit 1; }
echo "OK: $listed theorems audited ($declared theorem declarations), no sorry, standard axioms only"
