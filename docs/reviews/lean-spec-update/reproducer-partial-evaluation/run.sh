#!/usr/bin/env bash
# Reproducer for: partial evaluation of a ConditionsMap is not a refinement.
# Compiles refinement_reproducer_test.go into the real Go package with `go test -overlay`,
# once against the current evaluate.go and once against a copy with evaluate_fix.patch applied.
# Nothing is written into the Kubernetes checkout.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
K8S="${K8S:-/local/home/luxask/code/kubernetes}"
PKG=staging/src/k8s.io/apiserver/pkg/authorization/authorizer
BUILD="$HERE/build"
mkdir -p "$BUILD"

[ -f "$K8S/$PKG/evaluate.go" ] || { echo "no evaluate.go under $K8S (set K8S=...)"; exit 2; }
echo "Kubernetes checkout: $K8S ($(git -C "$K8S" rev-parse --abbrev-ref HEAD) @ $(git -C "$K8S" rev-parse --short HEAD))"

patch -s -o "$BUILD/evaluate_fixed.go" "$K8S/$PKG/evaluate.go" "$HERE/evaluate_fix.patch" \
  || { echo "evaluate_fix.patch does not apply to $K8S/$PKG/evaluate.go"; exit 2; }

cat > "$BUILD/overlay-current.json" <<JSON
{"Replace": {"$K8S/$PKG/refinement_reproducer_test.go": "$HERE/refinement_reproducer_test.go"}}
JSON
cat > "$BUILD/overlay-fixed.json" <<JSON
{"Replace": {
  "$K8S/$PKG/refinement_reproducer_test.go": "$HERE/refinement_reproducer_test.go",
  "$K8S/$PKG/evaluate.go": "$BUILD/evaluate_fixed.go"
}}
JSON

run() { ( cd "$K8S" && go test -overlay "$1" "./$PKG/" -run 'TestRefinement' -v -count=1 ); }

echo; echo "=== 1/2 current evaluate.go (expected: FAIL, the bug) ==="
run "$BUILD/overlay-current.json" | tee "$BUILD/current.log"; current_rc=${PIPESTATUS[0]}
echo; echo "=== 2/2 evaluate.go with evaluate_fix.patch (expected: PASS) ==="
run "$BUILD/overlay-fixed.json" | tee "$BUILD/fixed.log"; fixed_rc=${PIPESTATUS[0]}

echo
ran_current=$(grep -c '^=== RUN' "$BUILD/current.log"); ran_fixed=$(grep -c '^=== RUN' "$BUILD/fixed.log")
echo "current: exit $current_rc, $ran_current tests run, $(grep -c '^--- FAIL' "$BUILD/current.log") failed"
echo "fixed:   exit $fixed_rc, $ran_fixed tests run, $(grep -c '^--- PASS' "$BUILD/fixed.log") passed"
if [ "$current_rc" -ne 0 ] && [ "$fixed_rc" -eq 0 ] && [ "$ran_current" -eq 5 ] && [ "$ran_fixed" -eq 5 ]; then
  echo "REPRODUCED: refinement fails on the current code and holds with the fix."
else
  echo "NOT REPRODUCED as expected (see logs in $BUILD)."; exit 1
fi
