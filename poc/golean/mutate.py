#!/usr/bin/env python3
"""mutate.py KIND FILE: source mutations for the non-vacuity checks (applied to a COPY that is
then lowered; the Go oracle and the Lean model stay unmutated).

  fromparts  FILE = authorizer/conditions.go: in ConditionsAwareDecisionFromParts the
             DecisionAllow case returns a NoOpinion decision.
  iter       FILE = pociter/pociter.go: Collect and Collect2 drop the last element.

Fails unless the expected upstream text is found the expected number of times."""
import sys

kind, path = sys.argv[1], sys.argv[2]
src = open(path).read()
if kind == "fromparts":
    old = "\tcase DecisionAllow:\n\t\treturn ConditionsAwareDecisionAllow(reason, err)"
    new = "\tcase DecisionAllow:\n\t\treturn ConditionsAwareDecisionNoOpinion(reason, err)"
    want = 1
elif kind == "iter":
    old = "\treturn out\n}"
    new = "\tif len(out) > 0 {\n\t\tout = out[:len(out)-1]\n\t}\n\treturn out\n}"
    want = 2
else:
    sys.exit(f"mutate.py: unknown kind {kind}")
if src.count(old) != want:
    sys.exit(f"mutate.py {kind}: expected the text {want} time(s) in {path}, found {src.count(old)}")
open(path, "w").write(src.replace(old, new))
