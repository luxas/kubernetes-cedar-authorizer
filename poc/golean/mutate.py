#!/usr/bin/env python3
"""mutate.py CONDITIONS_GO: the Go-side mutation of the theorem's non-vacuity check.
In ConditionsAwareDecisionFromParts, make the DecisionAllow case return a NoOpinion decision.
Fails unless the upstream text occurs exactly once."""
import sys

path = sys.argv[1]
src = open(path).read()
old = "\tcase DecisionAllow:\n\t\treturn ConditionsAwareDecisionAllow(reason, err)"
new = "\tcase DecisionAllow:\n\t\treturn ConditionsAwareDecisionNoOpinion(reason, err)"
if src.count(old) != 1:
    sys.exit(f"mutate.py: expected the Allow case exactly once in {path}, found {src.count(old)}")
open(path, "w").write(src.replace(old, new))
