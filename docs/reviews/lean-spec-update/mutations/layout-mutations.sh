#!/usr/bin/env bash
# Layout-rule mutation checks: run the layout step of scripts/check.sh on mutated scratch copies.
set -u
SRC="$(cd "$(dirname "$0")/../../../.." && pwd)"
WORK="$KIROCREW_SCRATCH/layout-mut"
mkdir -p "$WORK"
# extract the python layout step verbatim from check.sh
awk '/^layout_out=\$\(python3 - <<.PY.$/{f=1;next} f&&/^PY$/{exit} f' "$SRC/scripts/check.sh" > "$WORK/layout.py"
wc -l "$WORK/layout.py"

run() { # name, mutation command (run inside the copy)
  local name="$1"; shift
  local dir="$WORK/$name"
  mkdir -p "$dir/lean"
  rm -rf "$dir"; mkdir -p "$dir/lean"
  cp -r "$SRC/lean/K8sAuthz" "$SRC/lean/scripts" "$dir/lean/"
  ( cd "$dir" && "$@" && echo "--- $name" && python3 "$WORK/layout.py" )
}

run baseline true
run L1-spec-imports-examples sed -i '0,/^import /s//import K8sAuthz.Examples.NonVacuity\nimport /' lean/K8sAuthz/Spec/Union.lean
run L2-theorem-in-spec bash -c 'printf "\ntheorem K8sAuthz.sneaked : True := trivial\n" >> lean/K8sAuthz/Spec/Decision.lean'
run L3-statement-without-audit sed -i '/^example : .*UnionLawful/d' lean/K8sAuthz/Proofs/Audit.lean
run L4-spec-imports-proofs sed -i '0,/^import /s//import K8sAuthz.Proofs.Decision\nimport /' lean/K8sAuthz/Spec/Authorizer.lean

app() { printf '%b' "$2" >> "$1"; }
run L5-docstring-then-theorem app lean/K8sAuthz/Spec/Decision.lean '\n/-- doc -/ theorem K8sAuthz.t1 : True := trivial\n'
run L6-set-option-in-theorem app lean/K8sAuthz/Spec/Decision.lean '\nset_option maxRecDepth 100 in theorem K8sAuthz.t2 : True := trivial\n'
run L7-nonrec-theorem app lean/K8sAuthz/Spec/Decision.lean '\nnonrec theorem K8sAuthz.t3 : True := trivial\n'
run L8-example app lean/K8sAuthz/Spec/Decision.lean '\nexample : True := trivial\n'
run L9-axiom app lean/K8sAuthz/Spec/Decision.lean '\naxiom K8sAuthz.t5 : False\n'
run L10-multiline-statement app lean/K8sAuthz/Spec/Decision.lean '\nabbrev K8sAuthz.T6 :\n    Prop := True\n'
run L11-parameterised-statement app lean/K8sAuthz/Spec/Decision.lean '\nabbrev K8sAuthz.T7 (n : Nat) : Prop := n = n\n'
run L12-private-statement app lean/K8sAuthz/Spec/Decision.lean '\nprivate abbrev K8sAuthz.T8 : Prop := True\n'
run L13-indented-statement app lean/K8sAuthz/Spec/Decision.lean '\n  abbrev K8sAuthz.T9 : Prop := True\n'
run L14-import-all sed -i '0,/^import /s//import all K8sAuthz.Examples.NonVacuity\nimport /' lean/K8sAuthz/Spec/Union.lean
run L15-audited-proof-not-axiom-printed sed -i '/^#print axioms K8sAuthz.union_lawful$/d' lean/scripts/Axioms.lean
run L16-example-theorem-not-axiom-printed sed -i '/^#print axioms K8sAuthz.Examples.twoMembers_lawful$/d' lean/scripts/Axioms.lean
run L17-word-theorem-in-comment app lean/K8sAuthz/Spec/Decision.lean '\n-- the theorem below is an example, see "theorem" in a string\n/-- A docstring that says theorem and example. -/\ndef K8sAuthz.harmless : String := "theorem example axiom"\n'
run L18-two-imports-on-one-line sed -i '0,/^import \(.*\)$/s//import \1 import K8sAuthz.Proofs.Decision/' lean/K8sAuthz/Spec/Union.lean
run L19-statement-with-parenthesised-Prop app lean/K8sAuthz/Spec/Decision.lean '\nabbrev K8sAuthz.T10 : (Prop) := True\n'
run L20-print-line-commented-out sed -i 's|^#print axioms K8sAuthz.union_lawful$|/- #print axioms K8sAuthz.union_lawful -/|' lean/scripts/Axioms.lean
