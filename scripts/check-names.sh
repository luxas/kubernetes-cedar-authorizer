#!/usr/bin/env bash
# Naming lint (rule in CLAUDE.md): declaration names must use the exact KEP / Kubernetes Go name
# or a full English name. Fails on a denylist of the abbreviations that were removed.
# Not checked: lean/mirror (verbatim upstream copy), docs/reviews and docs/legacy (frozen records),
# Cedar's own upstream identifiers.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
python3 - <<'PY'
import re, subprocess, sys, pathlib

# abbreviation -> what to write instead
DENY = {
 "CAD": "ConditionsAwareDecision", "DS": "DecisionSet", "Dec": "Decision", "FD": "failureDecision",
 "PD": "PossibleDecisions", "WF": "wellFormed", "pd": "possibleDecisions",
 "cua": "containsUnconditionalAllowOrDeny", "sem": "referenceSemantics", "wf": "wellFormed",
 "isUn": "isUnconditional", "caa": "conditionsAwareAuthorize", "toCAD": "toConditionsAwareDecision",
 "toCADList": "toConditionsAwareDecisionList", "toDec": "toDecision", "toDS": "toDecisionSet",
 "firstNo": "firstNonNoOpinion", "namesOk": "namesAreValid", "NamesOk": "NamesAreValid",
 "NamesOkN": "MemberNamesAreValid", "chain2": "chainOfTwo", "chainN": "chainOfMembers",
 "ChainN": "ChainOfMembers", "domN": "chainOfMembersDomain", "fullN": "chainOfMembersFull",
 "nilAuth": "emptyAuthorizer", "evalL": "evaluateUnion", "CM": "ConditionsMap",
 "peval": "partiallyEvaluateConditionsAwareDecision", "BridgePeval": "BridgePartialEvaluation",
 "pmap": "partiallyEvaluateConditionsMapInternal", "unil": "emptyUnion", "ucons": "unionCons",
 "ACR": "AuthorizationConditionsReview", "SAR": "SubjectAccessReview",
 "W0": "alwaysNoOpinionWorld", "W1": "twoConditionsWorld", "W2": "toyWorld", "Wu": "unconditionalWorld",
 "A0": "alwaysNoOpinionAuthorizer", "A1": "twoConditionsAuthorizer", "A2": "toyAuthorizer",
 "A2b": "toySecondAuthorizer", "full0": "alwaysNoOpinionFull", "full1": "twoConditionsFull",
 "full2": "toyFull", "dec2": "twoConditionsDecision", "ms2": "toyMembers",
 "ActionT": "ActionEntityType", "UserT": "UserEntityType", "ResT": "ResourceEntityType",
 "metaTy": "objectMetaType", "objTy": "objectType",
}
# files whose declarations and prose are checked
LEAN = re.compile(r"^(lean/(K8sAuthz|CedarK8s|scripts)/|docs/proof-site/ProofSite/|spike/lean/).*\.lean$|^lean/(K8sAuthz|CedarK8s)\.lean$")
DOCS = re.compile(r"^(PLAN\.md|README\.md|docs/[^/]+\.md|docs/proof-site/REPORT\.md)$")
files = subprocess.run(["git", "ls-files"], capture_output=True, text=True).stdout.split("\n")
DECL = re.compile(r"^\s*(?:@\[[^\]]*\]\s*)*(?:private |protected |noncomputable |partial |unsafe )*"
                  r"(?:def|abbrev|structure|inductive|class|instance|theorem|lemma|axiom|opaque|namespace|section)\s+([^\s:({\[]+)")
CTOR_OR_FIELD = re.compile(r"^\s*(?:\|\s+)?([A-Za-z][A-Za-z0-9_']*)\s*(?:[:({⟨]|$)")
bad = []
def parts(name):
    return [p for seg in name.split(".") for p in seg.split("_")]
for f in files:
    if not f: continue
    p = pathlib.Path(f)
    if LEAN.match(f) and p.exists():
        depth = 0
        for n, line in enumerate(p.read_text().split("\n"), 1):
            m = DECL.match(line)
            names = [m.group(1)] if m else []
            m2 = re.match(r"^\s*\|\s+([A-Za-z][A-Za-z0-9_']*)\b", line)   # constructors
            if m2: names.append(m2.group(1))
            m3 = re.match(r"^  ([A-Za-z][A-Za-z0-9_']*)\s*:", line)        # structure fields
            if m3: names.append(m3.group(1))
            for nm in names:
                for part in parts(nm):
                    if part.rstrip("'") in DENY or part in DENY:
                        bad.append(f"{f}:{n}: declaration name '{nm}' uses abbreviation '{part}' -> use '{DENY.get(part.rstrip(chr(39)), '?')}'")
    elif DOCS.match(f) and p.exists():
        for n, line in enumerate(p.read_text().split("\n"), 1):
            if "check-names: ok" in line: continue
            for tok in re.findall(r"[A-Za-z][A-Za-z0-9_']*", line):
                if tok in DENY and tok in ("CAD", "DS", "Dec", "FD", "PD", "WF", "ACR", "SAR", "CM", "toCAD"):
                    if tok == "WF" and re.search(r"[_.]WF\b", line): continue   # mirror identifier
                    bad.append(f"{f}:{n}: abbreviation '{tok}' -> use '{DENY[tok]}'")
if bad:
    print("check-names: FAILED (see CLAUDE.md: use the exact KEP / Kubernetes Go name)")
    print("\n".join(bad[:60]))
    if len(bad) > 60: print(f"... and {len(bad)-60} more")
    sys.exit(1)
print("check-names: ok")
PY
