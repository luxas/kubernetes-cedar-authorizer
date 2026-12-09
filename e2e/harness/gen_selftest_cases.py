#!/usr/bin/env python3
"""Generates cases/selftest/*.json (the cases are data; this script only avoids repeating boilerplate).

Run it from anywhere; it rewrites the JSON files next to e2e/cases/selftest. The JSON files are the
source of truth that the harness reads, and they are committed.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "cases", "selftest")
K8S = "k8s v1.38.0-rc.0 test/integration/apiserver/conditionalauthorization/"
CT = K8S + "conditionalauthorization_test.go:"

from casekit import CM, admin_create, case, cm, cmap, create, rbac, sar, user  # noqa: E402

MEMBER = {"cedar": "ConditionsMap"}
basic, conditional, verbs, fold, failure, fixtures = [], [], [], [], [], []

# ------------------------------------------------------------------ basic: unconditional decisions
basic.append(case(
    "st-unconditional-allow-create", "unconditional Allow: SubjectAccessReview says Allow, create succeeds, no conditions review",
    [CT + "229 'unconditional allow from webhook'"],
    [{"decision": {"type": "Allow", "reason": "allowed"}}],
    [sar("create", "Allow"), create("st-allow-1", "allowed", acr=0)]))
basic.append(case(
    "st-unconditional-deny-create", "unconditional Deny: create is forbidden even if RBAC would allow",
    [CT + "245 'unconditional deny from webhook'"],
    [{"decision": {"type": "Deny", "reason": "denied"}}],
    [sar("create", "Deny"), create("st-deny-1", "forbidden")],
    setup=rbac("st-unconditional-deny-create", user("st-unconditional-deny-create"), ["create"], ["configmaps"])))
basic.append(case(
    "st-noopinion-falls-through-to-rbac-allow", "NoOpinion from the webhook falls through to RBAC, which allows",
    [CT + "261 'webhook no-opinion falls through to RBAC allow'"],
    [{"decision": {"type": "NoOpinion"}}],
    [sar("create", "Allow"), create("st-noop-rbac-1", "allowed", acr=0)],
    setup=rbac("st-noopinion-falls-through-to-rbac-allow", user("st-noopinion-falls-through-to-rbac-allow"), ["create"], ["configmaps"])))
basic.append(case(
    "st-noopinion-without-rbac-is-forbidden", "NoOpinion from the webhook and no RBAC rule: forbidden",
    [CT + "261 'webhook no-opinion falls through to RBAC allow' (negative control)"],
    [{"decision": {"type": "NoOpinion"}}],
    [sar("create", "NoOpinion"), create("st-noop-1", "forbidden")]))
basic.append(case(
    "st-conditional-noopinion-only-folds-to-noopinion", "a ConditionsMap with only NoOpinion conditions is NoOpinion at authorization, RBAC allows, nothing is sent for evaluation",
    [CT + "349 'conditional no-opinion falls through to RBAC allow'"],
    [{"decision": cmap(noop=["true"])}],
    [sar("create", "Allow"), create("st-cnoop-1", "allowed", acr=0)],
    setup=rbac("st-conditional-noopinion-only-folds-to-noopinion", user("st-conditional-noopinion-only-folds-to-noopinion"), ["create"], ["configmaps"])))

# ------------------------------------------------------------------ conditional: decided at admission
conditional.append(case(
    "st-conditional-allow-always-true", "conditional Allow whose condition is true: Conditional at authorization, allowed at admission",
    [CT + "288 'conditional allow - condition evaluates to allow'"],
    [{"decision": cmap(allow=["true"])}],
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER),
     create("st-ca-1", "allowed", inactive="forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-allow-by-name-prefix", "the name of a create is decided at admission: safe- is allowed, anything else forbidden",
    [CT + "388 'cel allow by name pattern'", CT + "414 'cel deny by name pattern mismatch'"],
    [{"decision": cmap(allow=["name-prefix:safe-"])}],
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER),
     create("safe-st-name-1", "allowed", inactive="forbidden", acr=1),
     create("unsafe-st-name-1", "forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-allow-by-data", "a condition on the request object's data",
    [CT + "477 'cel allow by data content'", CT + "506 'cel deny by data content missing'"],
    [{"decision": cmap(allow=["data:approved=yes"])}],
    [create("st-data-yes", "allowed", data={"approved": "yes"}, inactive="forbidden", acr=1),
     create("st-data-no", "forbidden", data={"approved": "no"}, acr=1),
     create("st-data-none", "forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-deny-overrides-allow", "a true Deny condition beats a true Allow condition",
    [CT + "316 'conditional deny - condition evaluates to deny'", CT + "439 'cel deny by label overrides allow'"],
    [{"decision": cmap(allow=["true"], deny=["label:restricted=true"])}],
    [sar("create", "Conditional", inactive="Deny", members=MEMBER),
     create("st-deny-label", "forbidden", labels={"restricted": "true"}, acr=1),
     create("st-deny-label-ok", "allowed", labels={"restricted": "no"}, inactive="forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-deny-overrides-allow-and-noopinion", "Deny beats NoOpinion beats Allow when all three are true",
    [CT + "576 'cel deny overrides allow and noopinion'"],
    [{"decision": cmap(allow=["true"], deny=["true"], noop=["true"])}],
    [create("st-all-true", "forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-noopinion-overrides-allow", "a true NoOpinion condition beats a true Allow condition: forbidden without RBAC",
    [CT + "616 'cel noopinion overrides allow'"],
    [{"decision": cmap(allow=["true"], noop=["label:review=pending"])}],
    [create("st-noop-pending", "forbidden", labels={"review": "pending"}, acr=1),
     create("st-noop-done", "allowed", labels={"review": "done"}, inactive="forbidden", acr=1)]))
conditional.append(case(
    "st-conditional-noopinion-falls-through-to-rbac", "a map without Deny conditions followed by an RBAC Allow: allowed, and the union does not even send the conditions for evaluation",
    [CT + "616 'cel noopinion overrides allow' (with RBAC)", CT + "349 'conditional no-opinion falls through to RBAC allow'"],
    [{"decision": cmap(allow=["true"], noop=["label:review=pending"])}],
    [create("st-noop-rbac-pending", "allowed", labels={"review": "pending"}, acr=0, inactive="allowed")],
    setup=rbac("st-conditional-noopinion-falls-through-to-rbac", user("st-conditional-noopinion-falls-through-to-rbac"), ["create"], ["configmaps"])))
conditional.append(case(
    "st-conditional-allow-no-match-falls-through-to-rbac", "an Allow-only map followed by an RBAC Allow is allowed without evaluation (every outcome of the map lets RBAC allow)",
    [CT + "414 'cel deny by name pattern mismatch' (with RBAC)"],
    [{"decision": cmap(allow=["name-prefix:safe-"])}],
    [sar("create", "Allow", inactive="Allow"), create("unsafe-rbac-1", "allowed", acr=0, inactive="allowed")],
    setup=rbac("st-conditional-allow-no-match-falls-through-to-rbac", user("st-conditional-allow-no-match-falls-through-to-rbac"), ["create"], ["configmaps"])))
conditional.append(case(
    "st-deny-condition-error-fails-closed-to-deny", "a Deny condition that errors is a Deny at admission, even when RBAC would allow",
    ["task brief: a forbid or Deny condition that errors fails closed to Deny in both phases", "k8s staging/src/k8s.io/apiserver/pkg/authorization/authorizer/evaluate.go:145 (errored Deny condition gives Deny)"],
    [{"decision": cmap(allow=["true"], deny=["error"])}],
    [sar("create", "Conditional", inactive="Deny", members=MEMBER),
     create("st-deny-err", "forbidden", acr=1)],
    setup=rbac("st-deny-condition-error-fails-closed-to-deny", user("st-deny-condition-error-fails-closed-to-deny"), ["create"], ["configmaps"])))
conditional.append(case(
    "st-allow-condition-error-never-allows", "an Allow condition that errors never allows (NoOpinion, RBAC absent: forbidden)",
    ["task brief: an erroring permit never allows", "k8s evaluate.go:183 (errored Allow condition gives NoOpinion)"],
    [{"decision": cmap(allow=["error"])}],
    [create("st-allow-err", "forbidden", acr=1)]))
conditional.append(case(
    "st-allow-condition-error-falls-through-to-rbac", "an erroring Allow condition can at worst be NoOpinion, so RBAC allows (without evaluation)",
    ["k8s evaluate.go:183 (errored Allow condition gives NoOpinion)"],
    [{"decision": cmap(allow=["error"])}],
    [create("st-allow-err-rbac", "allowed", acr=0, inactive="allowed")],
    setup=rbac("st-allow-condition-error-falls-through-to-rbac", user("st-allow-condition-error-falls-through-to-rbac"), ["create"], ["configmaps"])))
conditional.append(case(
    "st-true-allow-condition-beats-error-condition", "a true Allow condition decides even when another Allow condition errors",
    ["k8s evaluate.go:210 (the first true condition short-circuits)"],
    [{"decision": cmap(allow=["error", "true"])}],
    [create("st-true-beats-err", "allowed", inactive="forbidden", acr=1)]))
conditional.append(case(
    "st-noopinion-condition-error-is-noopinion", "a NoOpinion condition that errors gives NoOpinion (not Allow, although an Allow condition is true)",
    ["k8s evaluate.go:163 (errored NoOpinion condition gives NoOpinion)"],
    [{"decision": cmap(allow=["true"], noop=["error"])}],
    [create("st-noop-err", "forbidden", acr=1, msg=["noOpinion condition applied or errored"], inactive="forbidden")]))
conditional.append(case(
    "st-vap-runs-before-conditions-enforcer", "a ValidatingAdmissionPolicy rejects before the conditions are sent for evaluation",
    [K8S + "vap_ordering_test.go:123 'policy rejects before conditions are evaluated'", K8S + "vap_ordering_test.go:137 'conditions are evaluated after the policy admits'"],
    [{"decision": cmap(allow=["true"])}],
    [create("vap-denied-st-1", "status-422", acr=0, msg=["rejected by the st-vap policy"], inactive="forbidden"),
     create("vap-allowed-st-1", "allowed", acr=1, inactive="forbidden")],
    setup=[
        {"verb": "create", "resource": "validatingadmissionpolicies", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True,
         "body": {"apiVersion": "admissionregistration.k8s.io/v1", "kind": "ValidatingAdmissionPolicy", "metadata": {"name": "st-vap"},
                  "spec": {"failurePolicy": "Fail",
                           "matchConstraints": {"resourceRules": [{"apiGroups": [""], "apiVersions": ["v1"], "operations": ["CREATE"], "resources": ["configmaps"]}]},
                           "validations": [{"expression": "!object.metadata.name.startsWith('vap-denied-')", "message": "rejected by the st-vap policy"}]}}},
        {"verb": "create", "resource": "validatingadmissionpolicybindings", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True,
         "body": {"apiVersion": "admissionregistration.k8s.io/v1", "kind": "ValidatingAdmissionPolicyBinding", "metadata": {"name": "st-vap"},
                  "spec": {"policyName": "st-vap", "validationActions": ["Deny"]}}},
        {"type": "wait", "verb": "create", "resource": "configmaps", "body": cm("vap-denied-probe"), "options": None,
         "dry_run": True, "until": {"outcome": "status-422", "message_contains": ["rejected by the st-vap policy"]}, "timeout": 60}],
    cleanup=[{"verb": "delete", "resource": "validatingadmissionpolicybindings", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True, "name": "st-vap"},
             {"verb": "delete", "resource": "validatingadmissionpolicies", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True, "name": "st-vap"}]))

# ------------------------------------------------------------------ verbs: update, patch, delete, deletecollection
verbs.append(case(
    "st-update-operation-aware", "a condition on the admission operation: CREATE allowed, UPDATE denied",
    [CT + "534 'cel operation-aware deny update'"],
    [{"decision": cmap(allow=["operation:CREATE"], deny=["operation:UPDATE"])}],
    [create("st-op-1", "allowed", inactive="forbidden", acr=1),
     {"verb": "update", **CM, "name": "st-op-2", "merge": {"data": {"k": "v"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("st-op-2")]))
verbs.append(case(
    "st-update-checks-stored-object", "update: a condition on the stored object (oldObject), decided at admission",
    ["task brief: a condition on the stored object is decided at admission", K8S + "hpa_conversion_test.go:151 'hpa v1 cpu utilization - update allowed' (old object)"],
    [{"verbs": ["update"], "decision": cmap(allow=["old-label:tier=gold"])}],
    [sar("update", "Conditional", inactive="NoOpinion", members=MEMBER, name="st-upd-gold"),
     {"verb": "update", **CM, "name": "st-upd-gold", "merge": {"data": {"k": "1"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "update", **CM, "name": "st-upd-silver", "merge": {"data": {"k": "1"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("st-upd-gold", {"tier": "gold"}), admin_create("st-upd-silver", {"tier": "silver"})]))
verbs.append(case(
    "st-update-checks-request-object", "update: a condition on the request object (the new object), decided at admission",
    ["task brief: a condition on the request object is decided at admission"],
    [{"verbs": ["update"], "decision": cmap(allow=["data:mode=ok"])}],
    [{"verb": "update", **CM, "name": "st-updreq-1", "merge": {"data": {"mode": "ok"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "update", **CM, "name": "st-updreq-1", "merge": {"data": {"mode": "bad"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("st-updreq-1", data={"mode": "start"})]))
verbs.append(case(
    "st-patch-condition-on-patched-object", "patch: the condition sees the object after the patch is applied",
    ["task brief: update, patch covered", "PLAN.md 1.3 action mapping (patch is in the update group)"],
    [{"verbs": ["patch"], "decision": cmap(allow=["data:mode=ok"])}],
    [sar("patch", "Conditional", inactive="NoOpinion", members=MEMBER, name="st-patch-1"),
     {"verb": "patch", **CM, "name": "st-patch-1", "patch": {"data": {"mode": "ok"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "patch", **CM, "name": "st-patch-1", "patch": {"data": {"mode": "bad"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("st-patch-1", data={"mode": "start"})]))
verbs.append(case(
    "st-delete-checks-stored-object", "delete: no request object, a condition on the stored object is decided at admission",
    ["task brief: delete covered; PLAN.md 1.3 (delete has stored, no request)"],
    [{"verbs": ["delete"], "decision": cmap(allow=["old-label:disposable=yes"])}],
    [sar("delete", "Conditional", inactive="NoOpinion", members=MEMBER, name="st-del-yes"),
     {"verb": "delete", **CM, "name": "st-del-no", "expect": {"outcome": "forbidden"}, "acr_reviews": 1,
      "after": [{"resource": "configmaps", "name": "st-del-no", "exists": True}]},
     {"verb": "delete", **CM, "name": "st-del-yes", "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1,
      "after": [{"resource": "configmaps", "name": "st-del-yes", "exists": False, "exists_inactive": True}]}],
    setup=[admin_create("st-del-yes", {"disposable": "yes"}), admin_create("st-del-no", {"disposable": "no"})]))
verbs.append(case(
    "st-deletecollection-name-unknown-and-per-object-conditions", "deletecollection: authorized without a name, conditions evaluated per stored object",
    ["task brief: deletecollection covered", "kep.md:3451-3460 delete conditions apply to deletecollection"],
    [{"verbs": ["deletecollection"], "decision": cmap(allow=["old-label:disposable=yes"])}],
    [sar("deletecollection", "Conditional", inactive="NoOpinion", members=MEMBER),
     {"title": "all objects match the condition", "verb": "deletecollection", **CM, "label_selector": "batch=st-dc-yes",
      "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "st-dc-yes-1", "exists": False, "exists_inactive": True},
                {"resource": "configmaps", "name": "st-dc-yes-2", "exists": False, "exists_inactive": True}]},
     {"title": "one object does not match the condition", "verb": "deletecollection", **CM, "label_selector": "batch=st-dc-mixed",
      "expect": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "st-dc-mixed-no", "exists": True}]}],
    setup=[admin_create("st-dc-yes-1", {"batch": "st-dc-yes", "disposable": "yes"}), admin_create("st-dc-yes-2", {"batch": "st-dc-yes", "disposable": "yes"}),
           admin_create("st-dc-mixed-yes", {"batch": "st-dc-mixed", "disposable": "yes"}), admin_create("st-dc-mixed-no", {"batch": "st-dc-mixed", "disposable": "no"})]))
verbs.append(case(
    "st-create-name-unknown-at-authorization", "create without a subresource: the webhook sees no name at authorization time",
    ["task brief: on create without subresource the name is unknown at authorization time", "PLAN.md 1.3 table (resource.name unknown for create)"],
    [{"decision": {"type": "Deny", "reason": "denied"}}],
    [create("st-name-known-1", "forbidden", msg=['[seen verb="create" name=""]'])]))
verbs.append(case(
    "st-create-subresource-name-known-at-authorization", "create on a subresource (serviceaccounts/token): the webhook sees the name at authorization time",
    ["PLAN.md 1.3 table (name is a value for create with a subresource)"],
    [{"verbs": ["create"], "decision": {"type": "Deny", "reason": "denied"}}],
    [{"verb": "create", "resource": "serviceaccounts", "subresource": "token", "name": "st-token-sa",
      "body": {"apiVersion": "authentication.k8s.io/v1", "kind": "TokenRequest", "spec": {"audiences": ["api"]}},
      "expect": {"outcome": "forbidden", "message_contains": ['[seen verb="create" name="st-token-sa"]']}}],
    setup=[{"verb": "create", "resource": "serviceaccounts", "body": {"apiVersion": "v1", "kind": "ServiceAccount", "metadata": {"name": "st-token-sa"}}}]))
verbs.append(case(
    "st-deletecollection-name-unknown-at-authorization", "deletecollection: the webhook sees no name at authorization time",
    ["PLAN.md 1.3 table (name unknown for deletecollection)", "PLAN.md D-9"],
    [{"verbs": ["deletecollection"], "decision": {"type": "Deny", "reason": "denied"}}],
    [{"verb": "deletecollection", **CM, "label_selector": "batch=st-dcn", "expect": {"outcome": "forbidden", "message_contains": ['[seen verb="deletecollection" name=""]']}}]))
verbs.append(case(
    "st-update-name-known-at-authorization", "update: the webhook sees the name at authorization time",
    ["PLAN.md 1.3 table (resource.name is a value for update)"],
    [{"verbs": ["update"], "decision": {"type": "Deny", "reason": "denied"}}],
    [{"verb": "update", **CM, "name": "st-nameupd-1", "merge": {"data": {"k": "1"}}, "expect": {"outcome": "forbidden", "message_contains": ['[seen verb="update" name="st-nameupd-1"]']}}],
    setup=[admin_create("st-nameupd-1")]))
verbs.append(case(
    "st-create-generatename-decided-at-admission", "create with generateName: the generated name is judged at admission",
    ["task brief: on create without subresource the name is unknown at authorization time"],
    [{"decision": cmap(allow=["name-prefix:gen-"])}],
    [{"verb": "create", **CM, "body": {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"generateName": "gen-"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "create", **CM, "body": {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"generateName": "other-"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}]))

# update-to-create (Lease supports it): the secondary check is unconditional Authorize in v1.38
LEASE = dict(resource="leases", group="coordination.k8s.io", version="v1")


def lease(name):
    return {"apiVersion": "coordination.k8s.io/v1", "kind": "Lease", "metadata": {"name": name}, "spec": {"holderIdentity": "x"}}


verbs.append(case(
    "st-update-to-create-conditional-create-is-denied", "PUT of a missing Lease: update is allowed but the create it becomes is only conditionally allowed, which v1.38 denies",
    [CT + "650 TODO 'update-to-create conditional allow by label' (commented out in the tag)", "PLAN.md 1.3 (secondary check is unconditional Authorize in v1.38)"],
    [{"verbs": ["update", "patch"], "decision": {"type": "Allow", "reason": "updates allowed"}},
     {"verbs": ["create"], "decision": cmap(allow=["true"])}],
    [{"verb": "update", **LEASE, "name": "st-u2c-1", "create_if_missing": lease("st-u2c-1"), "expect": {"outcome": "forbidden"}}]))
verbs.append(case(
    "st-update-to-create-unconditional-create-is-allowed", "PUT of a missing Lease with an unconditional create Allow succeeds",
    ["PLAN.md 1.3 (update-to-create)"],
    [{"verbs": ["update", "patch"], "decision": {"type": "Allow", "reason": "updates allowed"}},
     {"verbs": ["create"], "decision": {"type": "Allow", "reason": "creates allowed"}}],
    [{"verb": "update", **LEASE, "name": "st-u2c-2", "create_if_missing": lease("st-u2c-2"), "expect": {"outcome": "allowed"}}]))

# ------------------------------------------------------------------ fold-down for conditions-unaware clients and non-admission requests
for typ, label, deny, noop_exp in (("allow", "an Allow condition", False, "NoOpinion"), ("deny", "a Deny condition", True, "Deny")):
    cid = f"st-fold-down-{typ}-condition-for-unaware-client"
    d = cmap(allow=["true"], deny=["true"]) if deny else cmap(allow=["true"])
    fold.append(case(
        cid, f"a client that does not handle conditions gets the fail-closed fold of {label}: {noop_exp}",
        [CT + "1280 'conditional-client' vs 'unconditional-client' (SubjectAccessReview)"],
        [{"decision": d}],
        [sar("create", "Conditional", inactive=noop_exp, members=MEMBER),
         sar("create", noop_exp, handled="classic")]))
fold.append(case(
    "st-fold-down-unconditional-decisions-unchanged", "Allow and Deny are the same for conditions-aware and unaware clients",
    [CT + "1221 'unconditional allow'", CT + "1236 'unconditional deny'"],
    [{"verbs": ["create"], "decision": {"type": "Allow", "reason": "ok"}}, {"verbs": ["delete"], "decision": {"type": "Deny", "reason": "no"}}],
    [sar("create", "Allow"), sar("create", "Allow", handled="classic"), sar("delete", "Deny"), sar("delete", "Deny", handled="classic")]))
# The three review endpoints, for a conditions-aware client and a classic client.
for tag, d, aware, classic, src in (
        ("conditional-allow", cmap(allow=["name-prefix:safe-"]), "Conditional", "NoOpinion", 1210),
        ("unconditional-allow", {"type": "Allow", "reason": "ok"}, "Allow", "Allow", 1221),
        ("unconditional-deny", {"type": "Deny", "reason": "no"}, "Deny", "Deny", 1236),
        ("conditional-deny", cmap(deny=["label:sensitive=yes"]), "Conditional", "Deny", 1251)):
    steps = []
    for ep in ("SubjectAccessReview", "SelfSubjectAccessReview", "LocalSubjectAccessReview"):
        st = sar("create", aware, inactive=classic, members=MEMBER if aware == "Conditional" else None)
        st["endpoint"] = ep
        steps.append(st)
        st = sar("create", classic, handled="classic")
        st["endpoint"] = ep
        steps.append(st)
    fold.append(case(
        "st-review-endpoints-" + tag, f"SubjectAccessReview, SelfSubjectAccessReview and LocalSubjectAccessReview for {tag}: conditions-aware client gets {aware}, classic client gets {classic}",
        [CT + f"{src} '{tag.replace('-', ' ')}' (all three endpoints x conditional-client/unconditional-client)"],
        [{"decision": d}], steps))
fold.append(case(
    "st-fold-down-get-with-deny-condition-is-forbidden", "a conditional decision for a non-admission verb (get) folds down: Deny condition gives 403 even without RBAC",
    [CT + "1340 'conditional with deny condition folds to deny'"],
    [{"verbs": ["get"], "decision": cmap(deny=["true"], allow=["true"])}],
    [{"verb": "get", **CM, "name": "st-fold-get-1", "expect": {"outcome": "forbidden"}, "acr_reviews": 0}],
    setup=[admin_create("st-fold-get-1")]))
fold.append(case(
    "st-fold-down-get-without-deny-falls-through-to-rbac", "a conditional decision without Deny conditions folds to NoOpinion for get, RBAC allows",
    [CT + "1363 'conditional without deny folds to no-opinion, RBAC allows'"],
    [{"verbs": ["get"], "decision": cmap(allow=["true"])}],
    [{"verb": "get", **CM, "name": "st-fold-get-2", "expect": {"outcome": "allowed"}, "acr_reviews": 0}],
    setup=[admin_create("st-fold-get-2")] + rbac("st-fold-down-get-without-deny-falls-through-to-rbac", user("st-fold-down-get-without-deny-falls-through-to-rbac"), ["get"], ["configmaps"])))
SARCREATE = {"verb": "create", "resource": "subjectaccessreviews", "group": "authorization.k8s.io", "version": "v1", "cluster_scoped": True,
             "body": {"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
                      "spec": {"user": "some-subject", "resourceAttributes": {"verb": "get", "resource": "configmaps", "namespace": "e2e-ns", "version": "v1"}}}}
for tag, dmap, with_rbac, outcome, src in (
        ("deny-no-rbac", cmap(deny=["true"]), False, "forbidden", 1450),
        ("deny-with-rbac", cmap(deny=["true"]), True, "forbidden", 1462),
        ("noopinion-no-rbac", cmap(allow=["true"]), False, "forbidden", 1484),
        ("noopinion-with-rbac", cmap(allow=["true"]), True, "allowed", 1496)):
    cid = "st-fold-down-subjectaccessreview-create-" + tag
    fold.append(case(
        cid, f"create SubjectAccessReview is excluded from admission, so the conditional decision folds down ({tag}): {outcome}",
        [CT + f"{src} 'fold to {tag.replace('-', ' ')}'"],
        [{"decision": dmap}],
        [sar("create", "Allow" if tag == "noopinion-with-rbac" else "Conditional", inactive={"deny-no-rbac": "Deny", "deny-with-rbac": "Deny", "noopinion-no-rbac": "NoOpinion", "noopinion-with-rbac": "Allow"}[tag],
             members=None if tag == "noopinion-with-rbac" else MEMBER, resource="subjectaccessreviews", group="authorization.k8s.io") | {"cluster_scoped": True},
         dict(SARCREATE, expect={"outcome": outcome}, acr_reviews=0)],
        setup=(rbac(cid, user(cid), ["create"], ["subjectaccessreviews"], group="authorization.k8s.io", cluster=True) if with_rbac else None),
        cleanup=([{"verb": "delete", "resource": "clusterrolebindings", "group": "rbac.authorization.k8s.io", "version": "v1", "cluster_scoped": True, "name": "rbac-" + cid},
                  {"verb": "delete", "resource": "clusterroles", "group": "rbac.authorization.k8s.io", "version": "v1", "cluster_scoped": True, "name": "rbac-" + cid}] if with_rbac else None)))

# ------------------------------------------------------------------ failure modes
failure.append(case(
    "st-webhook-error-fails-closed", "the webhook fails the SubjectAccessReview: failurePolicy Deny refuses the request (500, the error is surfaced) even though RBAC allows",
    ["task brief: webhook down (PLAN.md stage 6)", "k8s webhook.go failurePolicy handling"],
    [{"behavior": "http500", "decision": {"type": "Allow"}}],
    [create("st-whfail-1", "status-500", msg=["stand-in: injected failure"]), {"type": "sar", "attrs": {"verb": "create", "version": "v1", "resource": "configmaps"}, "expect": {"decision": "Deny"}}],
    setup=rbac("st-webhook-error-fails-closed", user("st-webhook-error-fails-closed"), ["create"], ["configmaps"])))
failure.append(case(
    "st-webhook-down-fails-closed", "the webhook is down: failurePolicy Deny refuses the e2e users' writes even where RBAC allows; other users are unaffected; back up, requests work again",
    ["PLAN.md stage 6 'webhook down'", "k8s staging/src/k8s.io/apiserver/plugin/pkg/authorizer/webhook/webhook.go (failurePolicy)"],
    [{"decision": {"type": "Allow"}}],
    [create("st-down-0", "allowed", inactive="allowed"),
     {"type": "webhook-down"},
     create("st-down-1", "status-500", inactive="status-500"),
     dict(admin_create("st-down-admin"), **{"as": "admin", "expect": {"outcome": "allowed"}}),
     {"type": "webhook-up"},
     create("st-down-2", "allowed", inactive="allowed")],
    setup=rbac("st-webhook-down-fails-closed", user("st-webhook-down-fails-closed"), ["create"], ["configmaps"]),
    cleanup=[{"type": "webhook-up"}]))
failure.append(case(
    "st-conditions-review-error-allow-only-never-allows", "AuthorizationConditionsReview fails for an allow-only map whose condition is true: the request is refused, never allowed",
    ["k8s webhook.go:520-530 (FailureDecision of the decision being evaluated)", "docs/interface.md Change 1 clause 5 (Deny-faithful)"],
    [{"acrBehavior": "http500", "decision": cmap(allow=["true"])}],
    [create("st-acrfail-1", "status-500", inactive="forbidden")]))
failure.append(case(
    "st-conditions-review-error-with-deny-condition-is-deny", "AuthorizationConditionsReview fails for a map with a Deny condition: refused (failure decision Deny) even though RBAC allows",
    ["k8s webhook.go:520-530 (FailureDecision of the decision being evaluated)", "docs/interface.md Change 1 clause 5 (Deny-faithful)"],
    [{"acrBehavior": "http500", "decision": cmap(allow=["true"], deny=["label:restricted=true"])}],
    [create("st-acrfail-2", "status-500", msg=["stand-in: injected failure"], inactive="forbidden")],
    setup=rbac("st-conditions-review-error-with-deny-condition-is-deny", user("st-conditions-review-error-with-deny-condition-is-deny"), ["create"], ["configmaps"])))
failure.append(case(
    "st-conditions-review-without-response-with-deny-condition-is-deny", "AuthorizationConditionsReview answered without a response: fails closed to Deny",
    ["k8s webhook.go:525 'must be set in AuthorizationConditionsReview responses'"],
    [{"acrBehavior": "malformed", "decision": cmap(allow=["true"], deny=["label:restricted=true"])}],
    [create("st-acrfail-3", "status-500", msg=["must be set in AuthorizationConditionsReview responses"], acr=1, inactive="forbidden")],
    setup=rbac("st-conditions-review-without-response-with-deny-condition-is-deny", user("st-conditions-review-without-response-with-deny-condition-is-deny"), ["create"], ["configmaps"])))

# ------------------------------------------------------------------ fixtures: HPA conversion, multi-version CRD, unsafe delete
def hpa_v1(name, pct):
    return {"apiVersion": "autoscaling/v1", "kind": "HorizontalPodAutoscaler", "metadata": {"name": name},
            "spec": {"scaleTargetRef": {"apiVersion": "apps/v1", "kind": "Deployment", "name": "d"}, "maxReplicas": 10, "targetCPUUtilizationPercentage": pct}}


def hpa_v2(name, pct):
    return {"apiVersion": "autoscaling/v2", "kind": "HorizontalPodAutoscaler", "metadata": {"name": name},
            "spec": {"scaleTargetRef": {"apiVersion": "apps/v1", "kind": "Deployment", "name": "d"}, "maxReplicas": 10,
                     "metrics": [{"type": "Resource", "resource": {"name": "cpu", "target": {"type": "Utilization", "averageUtilization": pct}}}]}}


HPA = dict(resource="horizontalpodautoscalers", group="autoscaling")
fixtures.append(case(
    "st-hpa-version-specific-conditions", "built-in conversion: conditions written for the request version (v1 or v2) are evaluated on the object in that version",
    [K8S + "hpa_conversion_test.go:39 'hpa v1 cpu utilization - allow'", K8S + "hpa_conversion_test.go:62 'hpa v1 ... - deny'", K8S + "hpa_conversion_test.go:84 'hpa v2 ... - allow'", K8S + "hpa_conversion_test.go:118 'hpa v2 ... - deny'"],
    [{"verbs": ["create"], "versions": ["v1"], "decision": cmap(allow=["field:spec.targetCPUUtilizationPercentage<=80"])},
     {"verbs": ["create"], "versions": ["v2"], "decision": cmap(allow=["field:spec.metrics.0.resource.target.averageUtilization<=80"])}],
    [dict(verb="create", version="v1", body=hpa_v1("st-hpa-v1-ok", 80), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="create", version="v1", body=hpa_v1("st-hpa-v1-bad", 90), expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="create", version="v2", body=hpa_v2("st-hpa-v2-ok", 80), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="create", version="v2", body=hpa_v2("st-hpa-v2-bad", 90), expect={"outcome": "forbidden"}, acr_reviews=1, **HPA)]))
fixtures.append(case(
    "st-hpa-update-checks-old-and-new-object", "update: both the stored object and the new object must satisfy the (version-specific) condition",
    [K8S + "hpa_conversion_test.go:151 'hpa v1 cpu utilization - update allowed'", K8S + "hpa_conversion_test.go:181 'hpa v1 cpu utilization - update denied'", K8S + "hpa_conversion_test.go:210 'hpa v2 ... update allowed'", K8S + "hpa_conversion_test.go:251 'hpa v2 ... update denied'"],
    [{"verbs": ["update"], "versions": ["v1"], "decision": cmap(allow=["field:spec.targetCPUUtilizationPercentage<=80 && old-field:spec.targetCPUUtilizationPercentage<=80"])},
     {"verbs": ["update"], "versions": ["v2"], "decision": cmap(allow=["field:spec.metrics.0.resource.target.averageUtilization<=80 && old-field:spec.metrics.0.resource.target.averageUtilization<=80"])}],
    [dict(verb="update", version="v1", name="st-hpau-ok", merge={"spec": {"maxReplicas": 11}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v1", name="st-hpau-badnew", merge={"spec": {"targetCPUUtilizationPercentage": 90}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v1", name="st-hpau-badold", merge={"spec": {"targetCPUUtilizationPercentage": 70}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="st-hpau-ok2", merge={"spec": {"maxReplicas": 11}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="st-hpau-ok2", merge={"spec": {"metrics": [{"type": "Resource", "resource": {"name": "cpu", "target": {"type": "Utilization", "averageUtilization": 95}}}]}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="st-hpau-badold2", merge={"spec": {"metrics": [{"type": "Resource", "resource": {"name": "cpu", "target": {"type": "Utilization", "averageUtilization": 70}}}]}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA)],
    setup=[dict(verb="create", version="v1", body=hpa_v1("st-hpau-ok", 70), **HPA),
           dict(verb="create", version="v1", body=hpa_v1("st-hpau-badold", 90), **HPA),
           dict(verb="create", version="v2", body=hpa_v2("st-hpau-badold2", 90), **HPA),
           dict(verb="create", version="v1", body=hpa_v1("st-hpau-badnew", 70), **HPA),
           dict(verb="create", version="v2", body=hpa_v2("st-hpau-ok2", 70), **HPA)]))

CRD = {"apiVersion": "apiextensions.k8s.io/v1", "kind": "CustomResourceDefinition", "metadata": {"name": "scalablewidgets.example.com"},
       "spec": {"group": "example.com", "scope": "Namespaced",
                "names": {"plural": "scalablewidgets", "singular": "scalablewidget", "kind": "ScalableWidget", "listKind": "ScalableWidgetList"},
                "conversion": {"strategy": "Webhook", "webhook": {"conversionReviewVersions": ["v1"],
                                                                  "clientConfig": {"url": "https://127.0.0.1:8444/convert", "caBundle": "${CA_BUNDLE}"}}},
                "versions": [
                    {"name": "v1", "served": True, "storage": True, "schema": {"openAPIV3Schema": {"type": "object", "properties": {"spec": {"type": "object", "properties": {"replicas": {"type": "integer"}}}}}}},
                    {"name": "v2", "served": True, "storage": False, "schema": {"openAPIV3Schema": {"type": "object", "properties": {"spec": {"type": "object", "properties": {"replicas": {"type": "object", "properties": {"max": {"type": "integer"}}}}}}}}}]}}
W = dict(resource="scalablewidgets", group="example.com")


def widget(name, v, n):
    return {"apiVersion": "example.com/" + v, "kind": "ScalableWidget", "metadata": {"name": name},
            "spec": {"replicas": n if v == "v1" else {"max": n}}}


fixtures.append(case(
    "st-crd-version-specific-conditions", "multi-version CRD with a conversion webhook: conditions for the request version are evaluated on the object in that version, on create and update",
    [K8S + "crd_conversion_test.go:190 'crd v1 replicas - create allowed'", K8S + "crd_conversion_test.go:221 '... create denied'", K8S + "crd_conversion_test.go:251 'crd v2 replicas.max - create allowed'", K8S + "crd_conversion_test.go:284 '... create denied'",
     K8S + "crd_conversion_test.go:316 'crd v1 replicas - update allowed'", K8S + "crd_conversion_test.go:354 '... update denied'", K8S + "crd_conversion_test.go:391 'crd v2 replicas.max - update allowed'", K8S + "crd_conversion_test.go:435 '... update denied'"],
    [{"verbs": ["create"], "versions": ["v1"], "decision": cmap(allow=["field:spec.replicas<=10"])},
     {"verbs": ["create"], "versions": ["v2"], "decision": cmap(allow=["field:spec.replicas.max<=10"])},
     {"verbs": ["update"], "versions": ["v1"], "decision": cmap(allow=["field:spec.replicas<=10 && old-field:spec.replicas<=10"])},
     {"verbs": ["update"], "versions": ["v2"], "decision": cmap(allow=["field:spec.replicas.max<=10 && old-field:spec.replicas.max<=10"])}],
    [dict(verb="create", version="v1", body=widget("st-w-v1-ok", "v1", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v1", body=widget("st-w-v1-bad", "v1", 15), expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v2", body=widget("st-w-v2-ok", "v2", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v2", body=widget("st-w-v2-bad", "v2", 15), expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v1", name="st-w-u1", merge={"spec": {"replicas": 6}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v1", name="st-w-u1", merge={"spec": {"replicas": 16}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="st-w-u2", merge={"spec": {"replicas": {"max": 6}}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="st-w-u2", merge={"spec": {"replicas": {"max": 16}}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v1", name="st-w-badold", merge={"spec": {"replicas": 5}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="st-w-badold", merge={"spec": {"replicas": {"max": 5}}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W)],
    setup=[{"verb": "create", "resource": "customresourcedefinitions", "group": "apiextensions.k8s.io", "version": "v1", "cluster_scoped": True, "body": CRD, "ignore_conflict": True},
           {"type": "wait", "verb": "create", "resource": "scalablewidgets", "group": "example.com", "version": "v1", "dry_run": True,
            "body": widget("st-w-probe", "v1", 1), "until": {"outcome": "allowed"}, "timeout": 90},
           {"verb": "create", "version": "v1", "body": widget("st-w-badold", "v1", 50), **W},
           {"verb": "create", "version": "v1", "body": widget("st-w-u1", "v1", 5), **W},
           {"verb": "create", "version": "v2", "body": widget("st-w-u2", "v2", 5), **W}]))

fixtures.append(case(
    "st-unsafe-delete-conditional-is-refused", "delete with ignoreStoreReadErrorWithClusterBreakingPotential is refused when the delete is only conditionally authorized",
    [CT + "1015 'unsafe delete requires an unconditional decision'", CT + "1531 testUnsafeDeleteRequiresUnconditionalDecision (readable objects)"],
    [{"verbs": ["unsafe-delete-ignore-read-errors"], "decision": {"type": "Allow", "reason": "may unsafe-delete"}},
     {"verbs": ["delete"], "decision": cmap(allow=["true"])}],
    [{"title": "dryRun=All", "verb": "delete", **CM, "name": "st-unsafe-1", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True, "dryRun": ["All"]},
      "expect": {"outcome": "forbidden", "message_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"]},
      "expect_inactive": {"outcome": "forbidden", "message_not_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"]},
      "after": [{"resource": "configmaps", "name": "st-unsafe-1", "exists": True}]},
     {"verb": "delete", **CM, "name": "st-unsafe-1", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True},
      "expect": {"outcome": "forbidden", "message_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"]},
      "expect_inactive": {"outcome": "forbidden", "message_not_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"]},
      "after": [{"resource": "configmaps", "name": "st-unsafe-1", "exists": True}]}],
    setup=[admin_create("st-unsafe-1")]))
fixtures.append(case(
    "st-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter", "the same delete with unconditional Allow passes the guard and is refused by the corrupt-object deleter (409), the object is readable",
    [CT + "1600 'readable' x unconditional user"],
    [{"verbs": ["unsafe-delete-ignore-read-errors", "delete"], "decision": {"type": "Allow", "reason": "ok"}}],
    [{"title": "dryRun=All", "verb": "delete", **CM, "name": "st-unsafe-2", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True, "dryRun": ["All"]},
      "expect": {"outcome": "status-409"}, "after": [{"resource": "configmaps", "name": "st-unsafe-2", "exists": True}]},
     {"verb": "delete", **CM, "name": "st-unsafe-2", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True},
      "expect": {"outcome": "status-409"}, "after": [{"resource": "configmaps", "name": "st-unsafe-2", "exists": True}]}],
    setup=[admin_create("st-unsafe-2")]))

UNSAFE = {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True}
for tag, rules, outcome, msg in (
        ("conditional-is-refused", [{"verbs": ["unsafe-delete-ignore-read-errors"], "decision": {"type": "Allow"}}, {"verbs": ["delete"], "decision": cmap(allow=["true"])}],
         "forbidden", ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"]),
        ("unconditional-succeeds", [{"verbs": ["unsafe-delete-ignore-read-errors", "delete"], "decision": {"type": "Allow"}}], "allowed", None)):
    name = "st-unsafe-unreadable-" + tag.split("-")[0]
    key = f"/registry/configmaps/e2e-ns/{name}"
    exp = {"outcome": outcome}
    inact = {"outcome": "allowed" if outcome == "allowed" else "forbidden"}
    if msg:
        exp["message_contains"] = msg
        inact["message_not_contains"] = ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"]
    fixtures.append(case(
        "st-unsafe-delete-unreadable-" + tag, f"unsafe delete of an unreadable (corrupt) object: {tag.replace('-', ' ')}; storage checked directly, dry run keeps the object",
        [CT + "1608 'unreadable'", CT + "1531 testUnsafeDeleteRequiresUnconditionalDecision"],
        rules,
        [{"title": "dryRun=All", "verb": "delete", **CM, "name": name, "options": dict(UNSAFE, dryRun=["All"]), "expect": exp, "expect_inactive": inact,
          "after_etcd": [{"key": key, "exists": True}]},
         {"verb": "delete", **CM, "name": name, "options": UNSAFE, "expect": exp, "expect_inactive": inact,
          "after_etcd": [{"key": key, "exists": outcome != "allowed", "exists_inactive": inact["outcome"] != "allowed"}]}],
        setup=[{"type": "etcd-put", "key": key, "value": "undecodable"},
               {"type": "wait", "verb": "get", **CM, "name": name, "until": {"outcome": "status-500"}, "timeout": 30}],
        cleanup=[{"type": "etcd-delete", "key": key}]))

for name, cases in (("basic", basic), ("conditional", conditional), ("verbs", verbs), ("fold", fold), ("failure", failure), ("fixtures", fixtures)):
    with open(os.path.join(OUT, name + ".json"), "w") as f:
        json.dump({"cases": cases}, f, indent=1)
        f.write("\n")
print(sum(len(c) for c in (basic, conditional, verbs, fold, failure, fixtures)), "cases")
