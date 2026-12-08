#!/usr/bin/env bash
# Mutations of the mirror's union handler (lean/mirror/union/union.lean) on a scratch copy of
# lean/. For each: which modules stop building, and a witness that the bridge theorem for that
# method is false on the mutated mirror (MirrorUnionWitness.lean). lean/mirror in the repository
# is never changed.
# Usage: mirror-union-mutations.sh [scratch dir]
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
WORK="${1:-$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/mirror-union.XXXXXX")}"
rm -rf "$WORK/lean"; mkdir -p "$WORK"; cp -r "$ROOT/lean" "$WORK/lean"
cp "$ROOT/lean/mirror/union/union.lean" "$WORK/union.orig"
cd "$WORK/lean"
python3 - "$HERE/MirrorUnionWitness.lean" "$WORK" <<'PY'
import sys, re, pathlib
text = pathlib.Path(sys.argv[1]).read_text(); work = pathlib.Path(sys.argv[2])
head, rest = text.split("--# 1", 1)
parts = re.split(r"--# (\d|end)[^\n]*\n", "--# 1" + rest)
# parts: ['', '1', body1, '2', body2, ...]
for i in range(1, len(parts) - 1, 2):
    if parts[i] == "end": break
    (work / f"Witness{parts[i]}.lean").write_text(head + parts[i + 1])
PY
mutate() { # number, python expression editing the text `s`
  cp "$WORK/union.orig" mirror/union/union.lean
  python3 - "$2" <<'PY'
import sys, pathlib
p = pathlib.Path("mirror/union/union.lean"); s = p.read_text()
old, new = eval(sys.argv[1])
assert s.count(old) == 1, (s.count(old), old)
p.write_text(s.replace(old, new))
PY
}
check() { # number, description
  echo "== mutation $1: $2"
  lake build union.union K8sAuthz.Bridge K8sAuthz.Spec.Union >/dev/null 2>&1 || echo "   (mutated definitions do not build)"
  if lake env lean "$WORK/Witness$1.lean" >"$WORK/witness$1.log" 2>&1; then echo "   witness $1 compiles: mirror and specification differ"; else echo "   witness $1 does NOT compile"; head -3 "$WORK/witness$1.log"; fi
  echo "   modules that stop building: $(lake build K8sAuthz 2>&1 | grep -E '^✖' | sed -E 's/.*Building ([^ ]+).*/\1/' | tr '\n' ' ')"
}
echo "== unmutated: every witness must fail to compile"
lake build union.union K8sAuthz.Bridge K8sAuthz.Spec.Union >/dev/null 2>&1
for n in 1 2 3 4; do lake env lean "$WORK/Witness$n.lean" >/dev/null 2>&1 && echo "   witness $n compiles (unexpected)" || echo "   witness $n fails, as it should"; done
mutate 1 '("    match decision with\n    | .Allow | .Deny => (decision, reason, err)\n    | .NoOpinion => authorizeLoop a rest errlist reasonlist", "    match decision with\n    | .Allow => (decision, reason, err)\n    | .Deny | .NoOpinion => authorizeLoop a rest errlist reasonlist")'
check 1 "Authorize treats a Deny like NoOpinion"
mutate 2 '("    if decision.ContainsUnconditionalAllowOrDeny then decisions.ToDecision\n", "    if decision.ContainsUnconditionalAllowOrDeny then decision\n")'
check 2 "ConditionsAwareAuthorize returns the deciding member's decision instead of the union"
mutate 3 '("  if sub.PossibleDecisions.Has r.1 then r\n  else (sub.FailureDecision, \"failed closed\",\n        some s!\"evaluated to decision {r.1.String}, but only the possible decisions were possible\")", "  r")'
check 3 "EvaluateConditions without the clamp"
mutate 4 '("    else if (lookup m handler.AuthorizerName).isSome then\n      .error s!\"duplicate AuthorizerName {handler.AuthorizerName} in union.New\"\n", "")'
check 4 "New without the duplicate-name check"
cp "$WORK/union.orig" mirror/union/union.lean
