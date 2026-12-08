#!/usr/bin/env python3
"""mutate.py KIND FILE: source mutations for the non-vacuity checks (applied to a COPY; the Go
oracle and everything else stay unmutated).

Go mutations (FILE is then lowered again):
  fromparts      authorizer/conditions.go: in ConditionsAwareDecisionFromParts the DecisionAllow
                 case returns a NoOpinion decision.
  iter           pociter/pociter.go: Collect and Collect2 drop the last element.
  core-parts     authorizer/conditions.go: both splitters drop the error of an Allow decision.
  core-possible  authorizer/conditions.go: PossibleDecisions of an Allow decision also has NoOpinion.
  core-reason    authorizer/conditions.go: Reason() returns the empty string.
  map-possible   authorizer/conditionsmap.go: PossibleDecisions needs two allow conditions for Allow.
  map-length     authorizer/conditionsmap.go: Length forgets the allow conditions.
Lean mutations:
  model-uncond   mirror conditions.lean: IsUnconditional forgets NoOpinion.
  spec-map       spec ConditionsMap.lean: possibleDecisions of a map never has NoOpinion.
  spec-uncond    spec ConditionsAwareDecision.lean: containsUnconditionalAllowOrDeny treats Deny as NoOpinion.
  repr-set       Repr.lean: readSet reads the key 1 (Allow) as Deny.
  repr-tag       Heap.lean: a ConditionsMap decision is given the tag of an Allow decision.
  repr-fromparts FromParts.lean: the Allow tag is 12.
  model-fromparts mirror conditions.lean: FromParts maps Allow to noOpinion.

Fails unless the expected text is found the expected number of times."""
import sys

T = "\t"
MUT = {
    "fromparts": (f"{T}case DecisionAllow:\n{T}{T}return ConditionsAwareDecisionAllow(reason, err)",
                  f"{T}case DecisionAllow:\n{T}{T}return ConditionsAwareDecisionNoOpinion(reason, err)", 1),
    "iter": (f"{T}return out\n}}", f"{T}if len(out) > 0 {{\n{T}{T}out = out[:len(out)-1]\n{T}}}\n{T}return out\n}}", 2),
    "core-parts": (f"{T}{T}return DecisionAllow, d.Reason(), d.Error()", f"{T}{T}return DecisionAllow, d.Reason(), nil", 2),
    "core-possible": (f"{T}{T}return sets.New(DecisionAllow)", f"{T}{T}return sets.New(DecisionAllow, DecisionNoOpinion)", 1),
    "core-reason": (f"{T}return d.reason\n", f'{T}return ""\n', 1),
    "map-possible": (f"{T}if len(c.allowConditions) > 0 {{", f"{T}if len(c.allowConditions) > 1 {{", 1),
    "map-length": (f"{T}return len(c.denyConditions) + len(c.noOpinionConditions) + len(c.allowConditions)",
                   f"{T}return len(c.denyConditions) + len(c.noOpinionConditions)", 1),
    "model-uncond": ("  d.IsAllow || d.IsDeny || d.IsNoOpinion", "  d.IsAllow || d.IsDeny", 1),
    "spec-map": ("  ⟨!m.allowConditions.isEmpty, !m.denyConditions.isEmpty, true⟩", "  ⟨!m.allowConditions.isEmpty, !m.denyConditions.isEmpty, false⟩", 1),
    "spec-uncond": ("  | .unconditional decision => decision != .noOpinion", "  | .unconditional decision => decision != .deny", 1),
    "repr-set": ("    | (_, .int 1 _, _) :: rest, acc => keys rest { acc with allow := true }",
                 "    | (_, .int 1 _, _) :: rest, acc => keys rest { acc with deny := true }", 1),
    "repr-tag": ('#[("decisionType", .int 13), ("conditionsMap", mapValue)', '#[("decisionType", .int 11), ("conditionsMap", mapValue)', 1),
    "repr-fromparts": ("| .allow r e => some (goCAD 11 r e)", "| .allow r e => some (goCAD 12 r e)", 1),
    "model-fromparts": ("  | .Allow => .allow reason err", "  | .Allow => .noOpinion reason err", 1),
}

kind, path = sys.argv[1], sys.argv[2]
if kind not in MUT:
    sys.exit(f"mutate.py: unknown kind {kind}")
old, new, want = MUT[kind]
src = open(path).read()
if src.count(old) != want:
    sys.exit(f"mutate.py {kind}: expected the text {want} time(s) in {path}, found {src.count(old)}")
open(path, "w").write(src.replace(old, new))
