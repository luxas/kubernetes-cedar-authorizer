#!/usr/bin/env bash
# Non-vacuity checks. Each mutation is applied to a copy of e2e/ and must make its run FAIL:
#   flip          one expected outcome of a self-test case is flipped
#   standin-cond  the stand-in ignores true and erroring Deny conditions at admission
#   standin-sar   the stand-in never returns a conditional decision to a conditions-aware client
#   standin-error the stand-in treats a condition it cannot evaluate as true (an erroring Allow allows)
#   standin-name  the stand-in reports a name for every request (as if the name of a create were known)
#   validator     a policy reads a misspelt attribute (validate.sh must fail)
#   cedar-table   the Cedar table runs against the stand-in, which answers NoOpinion to everything
# Usage: e2e/mutate.sh [outdir]. Runs the cluster ones in parallel (own cluster names, own work
# directories; each run deletes its cluster). Prints one line per mutation: KILLED or SURVIVED.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
base="${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}"
out="${1:-$(mktemp -d "$base/kca-e2e-mutate-XXXXXX")}"
copies="$(mktemp -d "$base/kca-e2e-mutants-XXXXXX")"
mkdir -p "$out"
"$here/build-node-image.sh" >/dev/null

for m in flip standin-cond standin-sar standin-error standin-name validator; do cp -r "$here" "$copies/$m"; done
python3 - "$copies" <<'EOF'
import json, sys
copies = sys.argv[1]
p = f"{copies}/flip/cases/selftest/conditional.json"
d = json.load(open(p))
hit = 0
for c in d["cases"]:
    if c["id"] == "st-conditional-allow-by-name-prefix":
        for s in c["steps"]:
            if s.get("body", {}).get("metadata", {}).get("name") == "safe-st-name-1":
                assert s["expect"]["outcome"] == "allowed"
                s["expect"]["outcome"] = "forbidden"
                hit += 1
assert hit == 1
json.dump(d, open(p, "w"), indent=1)
for m, old, new in (("standin-cond", '\tif a, e := eval("deny"); a || e {', '\tif a, e := eval("deny"); false && (a || e) {'),
                    ("standin-sar", '\tcase typ == "ConditionsMap" && handled["ConditionsMap"]:', '\tcase typ == "ConditionsMap" && handled["ConditionsMap"] && false:'),
                    ("standin-error", '\treturn false, fmt.Errorf("unsupported condition %q", cond)', '\treturn true, nil'),
                    ("standin-name", 'str(path(in, "spec", "resourceAttributes", "name")))', '"x")')):
    p = f"{copies}/{m}/standin/main.go"
    s = open(p).read()
    assert s.count(old) == 1, m
    open(p, "w").write(s.replace(old, new))
p = f"{copies}/validator/cases/cedar/policies/cedar-request-data-condition.cedar"
s = open(p).read()
old = 'resource.request.v1.data.approved == "yes"'
assert old in s
open(p, "w").write(s.replace(old, 'resource.request.v1.data.aproved == "yes"'))
EOF
for m in flip standin-cond standin-sar standin-error standin-name; do
  diff -ru "$here" "$copies/$m" > "$out/$m.diff"
done
diff -ru "$here/cases/cedar/policies" "$copies/validator/cases/cedar/policies" > "$out/validator.diff"

# At most three clusters at once (fs.inotify.max_user_instances = 128 on the reference host).
run_one() {
  if [ "$1" = cedar-table ]; then
    CLUSTER_NAME=kca-mutate-cedar-table python3 "$here/harness/run.py" cedar --webhook-image "kca-e2e-standin:$digest" --webhook-counters \
      --workdir "$copies/work-cedar-table" --report "$out/cedar-table.json" > "$out/cedar-table.log" 2>&1
  else
    CLUSTER_NAME="kca-mutate-$1" python3 "$copies/$1/harness/run.py" selftest --workdir "$copies/work-$1" --report "$out/$1.json" > "$out/$1.log" 2>&1
  fi
}
# run.py builds the (unmutated) stand-in image itself and uses it as the "webhook" for cedar-table.
digest="$(sha256sum "$here/standin/main.go" | cut -c1-12)"
"$copies/validator/validate.sh" > "$out/validator.log" 2>&1; echo "exit $?" >> "$out/validator.log"
for wave in "flip standin-cond standin-sar" "standin-error standin-name cedar-table"; do
  pids=()
  for m in $wave; do run_one "$m" & pids+=("$!"); done
  for p in "${pids[@]}"; do wait "$p"; done
done

verdict() {  # name, log: KILLED when cases failed, ERROR when the run did not get to the cases
  if grep -q '^ERROR bring-up failed' "$2" || ! grep -qE '^SUMMARY|^validated' "$2"; then
    echo "ERROR    $1  (the run did not complete: $2)"
  elif grep -qE '"cases_failed": [1-9]|"run_checks_failed": [1-9]|: [0-9]+ ok, [1-9][0-9]* failed' "$2"; then
    echo "KILLED   $1  ($(grep -c '^FAIL' "$2") FAIL lines; $(grep -m1 -oE '"cases_run": [0-9]+, "cases_passed": [0-9]+, "cases_failed": [0-9]+|validated .*' "$2"))"
  else
    echo "SURVIVED $1  ($2)"
  fi
}
for m in flip standin-cond standin-sar standin-error standin-name cedar-table validator; do verdict "$m" "$out/$m.log"; done | tee "$out/verdicts.txt"
echo "logs in $out"
