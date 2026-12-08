#!/usr/bin/env python3
"""One-off drafting tool for the proof-site chapters of the K8sAuthz layers.

Reads the Lean sources (declaration names, namespaces, docstrings) and Proofs/Audit.lean (statement
to proof), writes ProofSite/Chapters/{Interface,UnionEnforcement,Bridge}.lean. The output is
committed as ordinary hand-editable text; this script is not part of the build.
Running it overwrites the three files, hand edits included.
Usage: docs/proof-site/tools/draft_spec_chapters.py <repo root>
"""
import re, sys, collections
from pathlib import Path

root = Path(sys.argv[1])
src = root / "lean/K8sAuthz"
out = root / "docs/proof-site/ProofSite/Chapters"

DECL = re.compile(r"^(?:@\[[^\]]*\]\s*)?(private |protected )?(def|structure|inductive|abbrev|theorem)\s+([^\s:(\[{]+)")

def parse(path):
    """Yield dicts: kind, name (full), doc, statement (bool), private."""
    ns, doc, in_doc, buf = [], None, False, []
    res = []
    for line in path.read_text().split("\n"):
        if in_doc:
            buf.append(line)
            if "-/" in line:
                in_doc = False
                doc = "\n".join(buf)
            continue
        if line.startswith("/--"):
            buf = [line]
            if "-/" in line:
                doc = line
            else:
                in_doc = True
            continue
        m = re.match(r"^namespace\s+(\S+)", line)
        if m:
            ns.append(m.group(1)); doc = None; continue
        m = re.match(r"^end\s+(\S+)", line)
        if m and ns and ns[-1] == m.group(1):
            ns.pop(); doc = None; continue
        m = DECL.match(line)
        if m:
            name = ".".join(ns + [m.group(3)])
            res.append(dict(kind=m.group(2), name=name, doc=doc, private=bool(m.group(1)),
                            statement=bool(re.match(r"^abbrev\s+\S+\s*:\s*Prop\s*:=", line))))
            doc = None
            continue
        if line.strip() and not line.startswith("@["):
            doc = None
    return res

def clean(doc):
    if not doc:
        return None
    t = doc.strip()
    t = re.sub(r"^/--\s*", "", t); t = re.sub(r"\s*-/$", "", t)
    t = re.sub(r"\s+", " ", t)
    t = re.sub(r"\s*Proof: `[^`]*`\.?", "", t)
    parts = re.split(r"(`[^`]*`)", t)
    for i, p in enumerate(parts):
        if p.startswith("`"):
            continue
        p = p.replace("**", "")
        parts[i] = p
    return "".join(parts).strip()

def label(name):
    rel = re.sub(r"^K8sAuthz\.", "", name)
    s = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", rel).replace(".", "_").replace("'", "_prime")
    return s.lower()

# statement (relative to K8sAuthz) -> proof (relative)
audit = (src / "Proofs/Audit.lean").read_text()
proof_of = {s: p for s, p in re.findall(r"^example\s*:\s*(\S+)\s*:=\s*@?(\S+)", audit, flags=re.M)}

TAGS = {
    # definitions
    "Decision": "plan-3.1", "DecisionSet": "plan-3.1, P-37", "firstNonNoOpinion": "plan-3.1, P-30",
    "ConditionEvaluationResult": "plan-3.1, P-19", "BooleanOrError": "plan-3.1, P-19",
    "Condition": "plan-3.1", "ConditionsMap": "plan-3.1",
    "ConditionsMap.possibleDecisions": "plan-3.1, P-37", "ConditionsMap.failureDecision": "plan-3.1, P-6",
    "ConditionsMap.wellFormed": "plan-3.1, P-4", "ConditionsMap.evaluate": "plan-3.1, P-19, P-28",
    "ConditionsMap.Refines": "plan-3.1, P-25, P-27, P-28",
    "ConditionsAwareDecision": "plan-3.1", "namesAreValid": "hypothesis-of-union, P-34, P-42, P-46",
    "ConditionsAwareDecision.possibleDecisions": "plan-3.1, P-37",
    "ConditionsAwareDecision.failureDecision": "plan-3.1, P-6",
    "ConditionsAwareDecision.foldDown": "plan-3.1, P-41",
    "ConditionsAwareDecision.wellFormed": "plan-3.1, P-4, P-6",
    "ConditionsAwareDecision.good": "plan-3.1, P-44",
    "ConditionsAwareDecision.buildUnion": "plan-3.1, P-33, P-36",
    "ConditionsMap.partiallyEvaluate": "plan-3.1, A-3, P-25, P-27, GO-1",
    "ConditionsAwareDecision.partiallyEvaluate": "plan-3.1, A-3, P-25, P-27",
    "World": "plan-3.1, P-K9", "Authorizer": "plan-3.1",
    "Sound": "plan-3.1, P-4, P-6, P-10, P-20, P-44, P-49, P-52, P-84, P-K1",
    "Lawful": "plan-3.1, P-4, P-10, P-27, P-37, P-41, P-K9",
    "Guarded": "plan-3.1, P-44, P-52, P-66", "guard": "plan-3.1, A-2",
    "PartialEvaluationSafe": "plan-3.1, A-3", "union": "plan-3.1, A-1", "unionOfMembers": "plan-3.1, A-1",
    "served": "A-4, P-66, P-68",
    # statements, by proof name
    "ConditionsMap.evaluate_mem_possibleDecisions": "P-37",
    "ConditionsAwareDecision.good_buildUnion": "P-44", "ConditionsAwareDecision.foldDown_buildUnion": "P-41",
    "ConditionsMap.partiallyEvaluate_refines": "A-3, P-25, P-27",
    "ConditionsMap.partiallyEvaluate_decides_early": "A-3, P-20",
    "ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount": "negative, A-3",
    "ConditionsMap.partiallyEvaluate_booleanOrError": "A-3, P-19",
    "guard_guarded": "A-2, P-44, P-52", "guard_inert": "A-2", "guard_sound": "A-2, P-44", "guard_lawful": "A-2",
    "conditionsMap_means_fold": "P-19, P-28", "plain_partialEvaluationSafe": "A-3, P-25, P-27",
    "lawful_of_empty_consistent": "A-8, vacuity-guard", "lawful_of_issued_only": "plan-3.1",
    "partialEvaluation_exact": "A-3, P-25, P-27", "partialEvaluation_allowSound": "A-3, P-25, P-44",
    "unionOfPlain_partialEvaluationSafe": "A-3, P-25, P-27",
    "Examples.failsClosedAuthorizer_not_lawful_everywhere": "negative",
    "union_evaluateConditions_clamped": "A-2, P-44, P-52",
    "union_sound": "A-1, P-10, P-20, P-44, P-84",
    "union_lawful": "A-1, P-30, P-33, P-38, P-41, P-44, P-45, P-46",
    "union_partialEvaluationSafe": "A-3, P-25, P-27",
    "firstNonNoOpinion_notMorePermissive": "A-1, P-10, P-49, P-84",
    "firstNonNoOpinion_allowSound": "A-9, P-20, P-K1",
    "fail_closed_to_noOpinion_is_fail_open": "negative, A-9, P-K1",
    "enforcement_forward": "A-4, P-66, P-68, P-72", "enforcement_exact": "A-4, P-66, P-67, P-68, P-69, P-72",
    "union_enforcement_forward": "A-4", "union_enforcement_exact": "A-4",
    "unaware_fail_closed": "A-6, P-10, P-49, P-84", "unaware_allow_is_full": "A-6, P-49",
    # bridge
    "Bridge.possibleDecisions_toConditionsAwareDecision": "P-4, P-37",
    "Bridge.failureDecision_toConditionsAwareDecision": "P-6",
    "Bridge.isUnconditional_toConditionsAwareDecision": "P-4",
    "Bridge.wellFormed_toConditionsAwareDecision": "P-4",
    "Bridge.good_toConditionsAwareDecision": "P-6, P-44",
    "Bridge.evaluate_toConditionsMap": "P-19, P-28, P-37",
    "Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap": "A-3, P-25, P-27",
    "Bridge.partiallyEvaluate_union_toConditionsAwareDecision": "A-3",
    "Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision": "A-3, P-25, P-27, P-28, P-31",
    "Bridge.partiallyEvaluate_diverges_with_errors": "negative, GO-1",
    "Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable": "negative, GO-1",
    "Bridge.error_partiallyEvaluateConditionsMapInternal": "A-3",
    "Bridge.noAllowErrorWithUnevaluatable_of_noError": "A-3",
    "Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision_of_noError": "A-3",
}
BRIDGE_HEADLINE = {k[len("Bridge."):] for k in TAGS if k.startswith("Bridge.")}

FALLBACK = {
    "DecisionSet.has": "Membership of a decision in a set.",
    "DecisionSet.singleton": "The set with one decision.",
    "DecisionSet.union": "Union of two sets of decisions.",
    "DecisionSet.empty": "The empty set of decisions.",
    "ConditionEvaluationResult.isTrue": "The result is `true`.",
    "ConditionEvaluationResult.isError": "The result is `error`.",
    "ConditionEvaluationResult.isUnevaluatable": "The result is `unevaluatable`.",
    "BooleanOrError.isTrue": "The result is `true`.",
    "BooleanOrError.isError": "The result is `error`.",
    "ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny": "Some child of a union contains an unconditional Allow or Deny (the list half of the mutual definition).",
    "ConditionsAwareDecision.childrenWellFormed": "Every child of a union is well-formed (the list half of the mutual definition).",
    "ConditionsAwareDecision.partiallyEvaluateChildren": "Partial evaluation of the children of a union, in order: stop at the first child that contains an unconditional Allow or Deny, drop nothing before it, and keep the unevaluated rest once a child stays conditional.",
    "Examples.toyAuthorizer_lawful": "The toy authorizer, which issues one self-evaluating Allow condition, is `Lawful`.",
    "Examples.toyAuthorizer_enforcement": "For the toy authorizer the request is served exactly when its full decision is Allow.",
    "Examples.strictAuthorizer_lawful": "The strict authorizer, whose map has Deny, NoOpinion and Allow conditions and a NoOpinion condition that errors, is `Lawful`.",
    "Examples.noOpinionAuthorizer_lawful": "The authorizer that always answers NoOpinion is `Lawful`.",
    "Examples.twoMembers_lawful": "A union of two lawful members is `Lawful`, by `union_lawful`.",
    "Examples.twoMembers_enforcement": "For the union of two members the request is served exactly when the union's full decision is Allow.",
    "Examples.threeMembers_lawful": "A union of three members, the middle one conditional, is `Lawful`.",
    "Examples.nestedMembers_lawful": "A union with a union as a member is `Lawful`.",
    "Examples.forwarding_lawful": "An authorizer that forwards every call to a `Lawful` remote authorizer is `Lawful` with the same domain, full decision and refinements. This is the shape of a webhook in front of a remote authorizer.",
    "Examples.forwardingMembers_lawful": "A union with a forwarding member in front of a remote union is `Lawful`.",
    "Examples.setAuthorizer_lawful": "The authorizer that reads its condition as true when the data is set is `Lawful`.",
    "Examples.unsetAuthorizer_lawful": "The authorizer that reads the same condition as true when the data is unset is `Lawful`.",
    "Examples.differingMembers_lawful": "A union of two members that interpret the same condition differently is `Lawful`: the interpretation is per authorizer.",
    "Bridge.toDecision": "Mirror `Decision` to spec `Decision`.",
    "Bridge.toDecisionSet": "Mirror `DecisionSet` to spec `DecisionSet`.",
    "Bridge.toConditionsMap": "Mirror `ConditionsMap` to the spec's `ConditionsMap` over the mirror's conditions data.",
    "Bridge.toConditionsAwareDecision": "Mirror `ConditionsAwareDecision` to the spec's: reason and error text dropped, union names kept.",
    "Bridge.toConditionsAwareDecisionChildren": "The translation applied to the named children of a union.",
    "Bridge.toConditionEvaluationResult": "Mirror `ConditionEvaluationResult` to the spec's.",
    "Bridge.wellFormed_toConditionsAwareDecision": "Mirror `WF` gives the spec's `wellFormed`.",
}

HEADER = """import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
{extra}
open Verso.Genre
open Verso.Genre.Manual
open Informal

-- Dependencies between nodes are inferred from the real Lean terms (statement type and proof
-- body), not hand-written.
set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

"""

missing_doc, odd = [], []

def body(text, name):
    if not text:
        text = FALLBACK.get(name)
    if not text:
        missing_doc.append(name)
        return f"`{name.split('.')[-1]}`."
    outside = "".join(p for p in re.split(r"(`[^`]*`)", text) if not p.startswith("`"))
    bad = sorted(set(re.findall(r"[*_\[\]{}$<>!\\]", outside)))
    if bad:
        odd.append((name, "".join(bad)))
    return text

def node(d, group, default_status):
    rel = re.sub(r"^K8sAuthz\.", "", d["name"])
    if d["statement"]:
        proof = proof_of.get(rel) or proof_of.get(rel.split(".")[-1])
        if proof is None:
            raise SystemExit(f"statement {rel} has no proof in Audit.lean")
        # Audit.lean names are relative to K8sAuthz
        tags = TAGS.get(proof, "")
        status = "negative" if "negative" in tags else "proved"
        tags = ", ".join([status, "statement"] + [t for t in tags.split(", ") if t and t != "negative"])
        return (f':::theorem "{label(proof)}" (lean := "K8sAuthz.{rel}, K8sAuthz.{proof}") '
                f'(parent := "{group}") (tags := "{tags}")\n{body(clean(d["doc"]), rel)}\n:::\n')
    tags = TAGS.get(rel, "")
    if d["kind"] == "theorem":
        status = "negative" if "negative" in tags else default_status
        tags = ", ".join([status] + [t for t in tags.split(", ") if t and t != "negative"])
        return (f':::theorem "{label(d["name"])}" (lean := "{d["name"]}") (parent := "{group}") '
                f'(tags := "{tags}")\n{body(clean(d["doc"]), rel)}\n:::\n')
    tags = ", ".join(["definition"] + [t for t in tags.split(", ") if t])
    return (f':::definition "{label(d["name"])}" (lean := "{d["name"]}") (parent := "{group}") '
            f'(tags := "{tags}")\n{body(clean(d["doc"]), rel)}\n:::\n')

def group(gid, text):
    return f':::group "{gid}"\n{text}\n:::\n'

def emit(path, title, intro, sections, extra_imports=""):
    """sections: list of (group id, group text, [nodes text])."""
    parts = [HEADER.format(extra=extra_imports), f'#doc (Manual) "{title}" =>\n', intro.strip() + "\n"]
    for gid, gtext, _ in sections:
        parts.append(group(gid, gtext))
    for _, _, nodes in sections:
        parts.extend(nodes)
    path.write_text("\n".join(parts))
    return sum(len(n) for _, _, n in sections)

def nodes_of(file, gid, default_status="proved", keep=lambda d: True):
    return [node(d, gid, default_status) for d in parse(src / file) if not d["private"] and keep(d)]

# ---- Layer 1 ----------------------------------------------------------------------------
n1 = emit(out / "Interface.lean",
    "Layer 1: decisions, conditions, evaluation and the authorizer contract (Spec/Decision, ConditionsMap, ConditionsAwareDecision, Evaluate, Authorizer)",
    """
Sources: `lean/K8sAuthz/Spec/Decision.lean`, `ConditionsMap.lean`, `ConditionsAwareDecision.lean`, `Evaluate.lean` and `Authorizer.lean`; proofs in `lean/K8sAuthz/Proofs/`. PLAN section 3.1.

The spec owns concrete data: a `Condition` is a record (id, type, condition text, description and an optional own evaluate function), a `ConditionsMap` is three lists of conditions, and a `ConditionsAwareDecision` is an unconditional decision, a conditions map, or a union as a list of named children. What a condition means is given per authorizer, by its `interpretation`.

Every statement is a `Prop` next to the definitions it is about, under `Spec/`; its proof is a theorem under `Proofs/`, and `Proofs/Audit.lean` ties the two together. A node tagged `statement` names both: the statement first, then its proof.

Status tags: `proved` (Lean theorem, no `sorry`), `definition`, `hypothesis` (a `Prop` the reader must discharge), `negative` (a theorem showing that an obvious-looking statement is false), `not-mechanised` (stated in PLAN or the KEP, no Lean declaration).
""",
    [
        ("group_decision", "Decisions, sets of decisions and the result of evaluating one condition.",
         nodes_of("Spec/Decision.lean", "group_decision")),
        ("group_conditions_map", "Conditions, the conditions map and what a map means under an interpretation.",
         nodes_of("Spec/ConditionsMap.lean", "group_conditions_map")),
        ("group_conditions_aware_decision", "`ConditionsAwareDecision`, its derived facts and the union builder.",
         nodes_of("Spec/ConditionsAwareDecision.lean", "group_conditions_aware_decision")),
        ("group_evaluate", "Partial evaluation of a map and of a decision. The Allow rule is the fixed one (finding GO-1); today's Go differs.",
         nodes_of("Spec/Evaluate.lean", "group_evaluate")),
        ("group_authorizer", "The authorizer record and the predicates `Sound`, `Lawful`, `Guarded` and `PartialEvaluationSafe`.",
         nodes_of("Spec/Authorizer.lean", "group_authorizer")),
    ])

# ---- Layer 2 ----------------------------------------------------------------------------
n2 = emit(out / "UnionEnforcement.lean",
    "Layer 2: union, enforcement, examples and counterexamples (Spec/Union, Enforcement, Examples)",
    """
Sources: `lean/K8sAuthz/Spec/Union.lean`, `Spec/Enforcement.lean`, `lean/K8sAuthz/Examples/NonVacuity.lean` and `Examples/Counterexamples.lean`; proofs in `lean/K8sAuthz/Proofs/Union.lean` and `Proofs/Enforcement.lean`. PLAN section 3.1 theorems A-1, A-4, A-6, A-8, A-9.

The union authorizer is a list of named members. It proves `Sound` and `Lawful` itself, from the same predicates of its members and valid names; its refinements are composed from the members' refinements. Nothing under `Spec/` imports the examples.
""",
    [
        ("group_union", "The union authorizer over any number of named members, and what it inherits from them.",
         nodes_of("Spec/Union.lean", "group_union")),
        ("group_enforcement", "Admission enforcement: the request is served exactly when the full decision is Allow.",
         nodes_of("Spec/Enforcement.lean", "group_enforcement")),
        ("group_examples", "Non-vacuity: lawful authorizers and unions of two, three, nested, forwarding and differing members over a toy world.",
         nodes_of("Examples/NonVacuity.lean", "group_examples", keep=lambda d: d["kind"] == "theorem" or d["doc"])),
        ("group_counterexamples", "Counterexamples: what breaks when a premise is dropped.",
         nodes_of("Examples/Counterexamples.lean", "group_counterexamples", default_status="negative",
                  keep=lambda d: d["kind"] == "theorem" or d["doc"])),
    ], extra_imports="-- earlier chapters are imported so that dependencies on their nodes are inferred too\nimport ProofSite.Chapters.Interface\n")

# ---- Layer 3 ----------------------------------------------------------------------------
def bridge_keep(d):
    short = d["name"].split(".")[-1]
    return d["kind"] != "theorem" or short in BRIDGE_HEADLINE

mirror_type = (':::definition "bridge_conditions_map" (lean := "authorizer.ConditionsMap") (parent := "group_bridge") '
               '(tags := "definition, bridge, mirror")\nThe conditions map of the mirror (the Lean model of the Go code), which `toConditionsMap` translates to the spec\'s `ConditionsMap`.\n:::\n')
n3 = emit(out / "Bridge.lean",
    "Layer 3: bridge from the spec to the mirror (Bridge, BridgePartialEvaluation)",
    """
Sources: `lean/K8sAuthz/Bridge.lean` and `BridgePartialEvaluation.lean`. The bridge translates the mirror's types (the Lean model of the Go code) to the spec's and proves that the mirror's functions translate to the spec's reference functions. Reason and error text are dropped, names are kept (see the hypotheses chapter, node `gap_error_text`). The theorems are equalities of results. Partial evaluation of a well-formed map is equal exactly when the map is not in one case (node `bridge_allow_error_with_unevaluatable`): the Allow conditions are reached, none is true, one errors and another is unevaluatable. There the mirror follows today's Go and differs (finding GO-1, node `bridge_partially_evaluate_diverges_of_allow_error_with_unevaluatable`). For a decision the equality is proved under a sufficient condition. Outside that case the mirror reports an error exactly when the spec counts one. The bridge does not show that the mirror's union handler, webhook or enforcer equal the spec's (node `gap_mirror_equiv`).
""",
    [
        ("group_bridge", "Translations and the facts that carry mirror properties to the spec.",
         [mirror_type] + nodes_of("Bridge.lean", "group_bridge", default_status="bridged", keep=bridge_keep)),
        ("group_bridge_partial_evaluation", "A-3 over the mirror: its partial evaluation translates to the spec's, except in the case of finding GO-1.",
         nodes_of("BridgePartialEvaluation.lean", "group_bridge_partial_evaluation", default_status="bridged", keep=bridge_keep)),
    ], extra_imports="import authorizer.evaluate_properties\n-- earlier chapters are imported so that dependencies on their nodes are inferred too\nimport ProofSite.Chapters.Interface\n")

print(f"nodes: Interface {n1}, UnionEnforcement {n2}, Bridge {n3}")
print("no docstring:", ", ".join(missing_doc) or "none")
print("characters outside code spans that Verso may read as markup:")
for name, chars in odd:
    print(f"  {name}: {chars}")
