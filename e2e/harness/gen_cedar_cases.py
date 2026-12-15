#!/usr/bin/env python3
"""Generates cases/cedar/*.json and cases/cedar/policies/*.cedar (committed; the harness reads those).

Every case here is an adaptation to Cedar of a Kubernetes integration test case or of a test of
this repository before the rebuild (see the "source" of each case and e2e/README.md). They are
all pending-on-webhook: they run only when `run.py cedar --webhook-image IMG` is given the real
Cedar webhook. Their expected outcomes are fixed here and must not change to make a webhook pass.

Every policy names its user in its condition (`principal.username == "<user>"`), so that the
policies of all cases can be loaded into one policy set without affecting each other.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from casekit import CM, admin_create, case, cm, create, rbac, sar  # noqa: E402

E2E = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
OUT = os.path.join(E2E, "cases", "cedar")
POL = os.path.join(OUT, "policies")
K8S = "k8s v1.38.0-rc.0 test/integration/apiserver/conditionalauthorization/"
CT = K8S + "conditionalauthorization_test.go:"
LEG = "legacy-pre-1.38 "
AUTHZ = LEG + "src/cedar_authorizer/authorizer.rs:759 test_is_authorized "
GS = "docs/legacy/GETTING_STARTED.md"
MEMBER = {"cedar": "ConditionsMap"}
SA_GROUPS = ["system:serviceaccounts", "system:serviceaccounts:e2e-ns", "system:authenticated"]

policies = {}
groups = {"writes": [], "conditional": [], "verbs": [], "fold": [], "fixtures": [], "failures": [], "legacy": [], "reads": [], "skipped": []}


def pol(cid, text):
    policies[cid] = text.strip() + "\n"
    return [cid + ".cedar"]


def u(cid):
    return "e2e-" + cid


def add(group, cid, title, source, policy, steps, **kw):
    c = case(cid, title, source, None, steps, status="pending-on-webhook", **kw)
    if policy is not None:
        c["policies"] = pol(cid, policy)
    groups[group].append(c)


def skip(cid, title, source, reason):
    groups["skipped"].append({"id": cid, "title": title, "source": source, "status": "skipped", "reason": reason, "steps": []})


# ============================================================ unconditional decisions
cid = "cedar-permit-is-allow"
add("writes", cid, "a permit that matches on authorization-time attributes only is an unconditional Allow",
    [CT + "229 'unconditional allow from webhook'"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};''',
    [sar("create", "Allow"), create("cedar-allow-1", "allowed", acr=0)])

cid = "cedar-forbid-is-deny"
add("writes", cid, "a matching forbid is Deny, even though a permit matches and RBAC would allow",
    [CT + "245 'unconditional deny from webhook'", "task brief: a matching forbid is Deny"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has namespace && resource.namespace == "e2e-ns" }};''',
    [sar("create", "Deny"), create("cedar-deny-1", "forbidden")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]))

cid = "cedar-no-policy-falls-through-to-rbac"
add("writes", cid, "no policy applies: NoOpinion, RBAC allows",
    [CT + "261 'webhook no-opinion falls through to RBAC allow'"],
    None,
    [sar("create", "Allow"), create("cedar-noop-1", "allowed", acr=0)],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]))

cid = "cedar-no-policy-without-rbac-is-forbidden"
add("writes", cid, "no policy applies and no RBAC rule: NoOpinion, forbidden",
    [CT + "261 (negative control)"], None,
    [sar("create", "NoOpinion"), create("cedar-noop-2", "forbidden")])

cid = "cedar-forbid-error-at-authorization-is-deny"
add("writes", cid, "a forbid whose condition errors with authorization-time data only (Long overflow) fails closed to Deny; depends-on-D-2",
    ["task brief: a forbid that errors fails closed to Deny in both phases", "PLAN.md D-2 (reference semantics would skip the forbid)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && 9223372036854775807 + 1 > 0 }};''',
    [sar("create", "Deny"), create("cedar-forbid-err-1", "forbidden")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]), depends_on="PLAN.md D-2, 3.2/D-10")

cid = "cedar-permit-error-never-allows"
add("writes", cid, "a permit whose condition errors (Long overflow) never allows: NoOpinion, so only RBAC can allow",
    ["task brief: an erroring permit never allows"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && 9223372036854775807 + 1 > 0 }};''',
    [sar("create", "NoOpinion"), create("cedar-permit-err-1", "forbidden")])

# ============================================================ conditional: decided at admission
cid = "cedar-name-on-create-decided-at-admission"
add("conditional", cid, "create without a subresource: the name is unknown at authorization, so a name condition is decided at admission",
    [CT + "388 'cel allow by name pattern'", CT + "414 'cel deny by name pattern mismatch'", "task brief: on create without subresource the name is unknown", "PLAN.md D-9"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name like "safe-*" }};''',
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER),
     create("safe-cedar-1", "allowed", inactive="forbidden", acr=1),
     create("unsafe-cedar-1", "forbidden", acr=1),
     {"verb": "create", **CM, "body": {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"generateName": "safe-"}},
      "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1}])

cid = "cedar-request-data-condition"
add("conditional", cid, "a permit on the request object's data: allowed only with data.approved == yes",
    [CT + "477 'cel allow by data content'", CT + "506 'cel deny by data content missing'", CT + "288 'conditional allow - condition evaluates to allow'"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.data.approved && resource.request.v1.data.approved == "yes" }};''',
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER),
     create("cedar-data-yes", "allowed", data={"approved": "yes"}, inactive="forbidden", acr=1),
     create("cedar-data-no", "forbidden", data={"approved": "no"}, acr=1),
     create("cedar-data-none", "forbidden", acr=1)])

cid = "cedar-forbid-label-overrides-permit"
add("conditional", cid, "a forbid on a request label beats a matching permit: the forbid becomes a Deny condition",
    [CT + "439 'cel deny by label overrides allow'", CT + "316 'conditional deny - condition evaluates to deny'"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.metadata.labels.restricted && resource.request.v1.metadata.labels.restricted == "true" }};''',
    [sar("create", "Conditional", inactive="Deny", members=MEMBER),
     sar("create", "Deny", handled="classic"),
     create("cedar-restricted", "forbidden", labels={"restricted": "true"}, acr=1),
     create("cedar-unrestricted", "allowed", labels={"restricted": "no"}, inactive="forbidden", acr=1)])

cid = "cedar-forbid-only-conditional-deny-survives"
add("conditional", cid, "a forbid with a residual and no permit: a map with only Deny conditions; true at admission is Deny even though RBAC allows",
    ["PLAN.md 3.2 case split (a map with only Deny conditions is intended)", CT + "576 'cel deny overrides allow and noopinion' (adapted: Cedar has no NoOpinion effect)"],
    f'''
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.metadata.labels.restricted }};''',
    [sar("create", "Conditional", inactive="Deny", members=MEMBER),
     create("cedar-fonly-restricted", "forbidden", labels={"restricted": "x"}, acr=1, inactive="forbidden"),
     create("cedar-fonly-free", "allowed", acr=1, inactive="forbidden")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]))

cid = "cedar-forbid-error-at-admission-is-deny"
add("conditional", cid, "a forbid whose residual errors at admission (Long overflow on the request object) fails closed to Deny; depends-on-D-2",
    ["task brief: a forbid that errors fails closed to Deny in both phases", "PLAN.md D-2, D-10"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is example::ScalableWidget)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is example::ScalableWidget)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.replicas && resource.request.v1.spec.replicas * 4611686018427387904 < 0 }};''',
    [dict(verb="create", group="example.com", resource="scalablewidgets", version="v1",
          body={"apiVersion": "example.com/v1", "kind": "ScalableWidget", "metadata": {"name": "cedar-ferr-1"}, "spec": {"replicas": 1}},
          expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, title="replicas 1: no overflow, the forbid is false"),
     dict(verb="create", group="example.com", resource="scalablewidgets", version="v1",
          body={"apiVersion": "example.com/v1", "kind": "ScalableWidget", "metadata": {"name": "cedar-ferr-2"}, "spec": {"replicas": 4}},
          expect={"outcome": "forbidden"}, acr_reviews=1, title="replicas 4: the forbid overflows")],
    setup=rbac(cid, u(cid), ["create"], ["scalablewidgets"], group="example.com"), depends_on="PLAN.md D-2, 3.2/D-10", needs_fixture="scalablewidgets CRD (cedar-crd-version-specific-policies setup)")

cid = "cedar-permit-error-at-admission-never-allows"
add("conditional", cid, "a permit whose residual errors at admission never allows",
    ["task brief: an erroring permit never allows", "k8s evaluate.go:183"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is example::ScalableWidget)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.replicas && resource.request.v1.spec.replicas * 4611686018427387904 > 0 }};''',
    [dict(verb="create", group="example.com", resource="scalablewidgets", version="v1",
          body={"apiVersion": "example.com/v1", "kind": "ScalableWidget", "metadata": {"name": "cedar-perr-1"}, "spec": {"replicas": 1}},
          expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, title="replicas 1: true"),
     dict(verb="create", group="example.com", resource="scalablewidgets", version="v1",
          body={"apiVersion": "example.com/v1", "kind": "ScalableWidget", "metadata": {"name": "cedar-perr-2"}, "spec": {"replicas": 4}},
          expect={"outcome": "forbidden"}, acr_reviews=1, title="replicas 4: overflow, never Allow")],
    needs_fixture="scalablewidgets CRD")

cid = "cedar-false-permit-with-rbac-is-allowed"
add("conditional", cid, "a permit residual followed by an RBAC Allow: allowed, and the residual is not even evaluated (whatever it gives, RBAC allows)",
    [CT + "349 'conditional no-opinion falls through to RBAC allow'", CT + "414 (with RBAC)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ ["{u(cid)}", "e2e-cedar-false-permit-without-rbac"].contains(principal.username) && resource has name && resource.name like "safe-*" }};''',
    [sar("create", "Allow", inactive="Allow"),
     sar("create", "Conditional", inactive="NoOpinion", members=MEMBER) | {"user": "e2e-cedar-false-permit-without-rbac", "title": "the same policy without RBAC is conditional"},
     create("unsafe-cedar-rbac", "allowed", acr=0, inactive="allowed")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]))

cid = "cedar-vap-runs-before-conditions-enforcer"
add("conditional", cid, "a ValidatingAdmissionPolicy rejects before the Cedar conditions are sent for evaluation",
    [K8S + "vap_ordering_test.go:123", K8S + "vap_ordering_test.go:137"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name like "vap-*" }};''',
    [create("vap-denied-cedar-1", "status-422", acr=0, msg=["rejected by the cedar-vap policy"], inactive="forbidden"),
     create("vap-allowed-cedar-1", "allowed", acr=1, inactive="forbidden")],
    setup=[
        {"verb": "create", "resource": "validatingadmissionpolicies", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True,
         "body": {"apiVersion": "admissionregistration.k8s.io/v1", "kind": "ValidatingAdmissionPolicy", "metadata": {"name": "cedar-vap"},
                  "spec": {"failurePolicy": "Fail",
                           "matchConstraints": {"resourceRules": [{"apiGroups": [""], "apiVersions": ["v1"], "operations": ["CREATE"], "resources": ["configmaps"]}]},
                           "validations": [{"expression": "!object.metadata.name.startsWith('vap-denied-')", "message": "rejected by the cedar-vap policy"}]}}},
        {"verb": "create", "resource": "validatingadmissionpolicybindings", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True,
         "body": {"apiVersion": "admissionregistration.k8s.io/v1", "kind": "ValidatingAdmissionPolicyBinding", "metadata": {"name": "cedar-vap"},
                  "spec": {"policyName": "cedar-vap", "validationActions": ["Deny"]}}},
        {"type": "wait", "verb": "create", "resource": "configmaps", "body": cm("vap-denied-probe"), "dry_run": True,
         "until": {"outcome": "status-422", "message_contains": ["rejected by the cedar-vap policy"]}, "timeout": 60}],
    cleanup=[{"verb": "delete", "resource": "validatingadmissionpolicybindings", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True, "name": "cedar-vap"},
             {"verb": "delete", "resource": "validatingadmissionpolicies", "group": "admissionregistration.k8s.io", "version": "v1", "cluster_scoped": True, "name": "cedar-vap"}])

# ============================================================ verbs
cid = "cedar-update-stored-object-condition"
add("verbs", cid, "update: a condition on the stored object is decided at admission; the name is known at authorization",
    ["task brief: a condition on the stored object is decided at admission", "PLAN.md 1.3 (update: stored unknown, name known)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"update", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.tier && resource.stored.v1.metadata.labels.tier == "gold" }};''',
    [sar("update", "Conditional", inactive="NoOpinion", members=MEMBER, name="cedar-upd-gold"),
     {"verb": "update", **CM, "name": "cedar-upd-gold", "merge": {"data": {"mode": "x"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "update", **CM, "name": "cedar-upd-silver", "merge": {"data": {"mode": "x"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("cedar-upd-gold", {"tier": "gold"}), admin_create("cedar-upd-silver", {"tier": "silver"})])

cid = "cedar-update-request-object-condition"
add("verbs", cid, "update: a condition on the request (new) object is decided at admission",
    ["task brief: a condition on the request object is decided at admission"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"update", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.data.mode && resource.request.v1.data.mode == "ok" }};''',
    [{"verb": "update", **CM, "name": "cedar-updreq", "merge": {"data": {"mode": "ok"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "update", **CM, "name": "cedar-updreq", "merge": {"data": {"mode": "bad"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("cedar-updreq", data={"mode": "start"})])

cid = "cedar-patch-is-in-the-update-group"
add("verbs", cid, "patch: a policy on action in update covers patch (D-13); the condition sees the patched object",
    ["task brief: patch covered", "PLAN.md D-13"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"update", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.data.mode && resource.request.v1.data.mode == "ok" }};''',
    [sar("patch", "Conditional", inactive="NoOpinion", members=MEMBER, name="cedar-patch"),
     {"verb": "patch", **CM, "name": "cedar-patch", "patch": {"data": {"mode": "ok"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "patch", **CM, "name": "cedar-patch", "patch": {"data": {"mode": "bad"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "patch", **CM, "name": "cedar-patch", "patch_type": "json", "patch": [{"op": "replace", "path": "/data/mode", "value": "ok"}], "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1}],
    setup=[admin_create("cedar-patch", data={"mode": "start"})])

cid = "cedar-update-is-deny-at-authorization"
add("verbs", cid, "an action-scoped forbid on update is decided at authorization (Cedar sees the verb, not the admission operation); create stays conditional",
    [CT + "534 'cel operation-aware deny update' (adapted: the verb is known at authorization)"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"create", k8s::Action::"update"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.data }};
forbid(principal is k8s::User, action in k8s::Action::"update", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};''',
    [sar("update", "Deny", name="cedar-op-2"),
     create("cedar-op-1", "allowed", data={"k": "v"}, inactive="forbidden", acr=1),
     {"verb": "update", **CM, "name": "cedar-op-2", "merge": {"data": {"k": "w"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 0}],
    setup=[admin_create("cedar-op-2", data={"k": "v"})])

cid = "cedar-delete-stored-object-condition"
add("verbs", cid, "delete: no request object; a condition on the stored object is decided at admission",
    ["task brief: delete covered", "PLAN.md 1.3 (delete: request absent, stored unknown)"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.disposable && resource.stored.v1.metadata.labels.disposable == "yes" }};''',
    [sar("delete", "Conditional", inactive="NoOpinion", members=MEMBER, name="cedar-del-yes"),
     {"verb": "delete", **CM, "name": "cedar-del-no", "expect": {"outcome": "forbidden"}, "acr_reviews": 1, "after": [{"resource": "configmaps", "name": "cedar-del-no", "exists": True}]},
     {"verb": "delete", **CM, "name": "cedar-del-yes", "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1,
      "after": [{"resource": "configmaps", "name": "cedar-del-yes", "exists": False, "exists_inactive": True}]}],
    setup=[admin_create("cedar-del-yes", {"disposable": "yes"}), admin_create("cedar-del-no", {"disposable": "no"})])

cid = "cedar-delete-request-is-absent"
add("verbs", cid, "delete: `resource has request` is false at authorization, so a permit requiring a request object never matches",
    ["PLAN.md 1.3 (delete: request absent)"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request }};''',
    [sar("delete", "NoOpinion", name="cedar-del-absent"),
     {"verb": "delete", **CM, "name": "cedar-del-absent", "expect": {"outcome": "forbidden"}, "acr_reviews": 0}],
    setup=[admin_create("cedar-del-absent")])

cid = "cedar-create-stored-is-absent"
add("verbs", cid, "create: `resource has stored` is false at authorization (no update-to-create on configmaps), so a forbid on it never applies",
    ["PLAN.md 1.3 (create: stored absent)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored }};''',
    [sar("create", "Allow"), create("cedar-stored-absent", "allowed", acr=0)])

cid = "cedar-deletecollection-is-in-the-delete-group"
add("verbs", cid, "deletecollection: covered by action in delete (D-13), name unknown, the stored-object condition is evaluated per object",
    ["task brief: deletecollection covered", "kep.md:3451-3460", "PLAN.md D-9, D-13"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.disposable && resource.stored.v1.metadata.labels.disposable == "yes" }};''',
    [sar("deletecollection", "Conditional", inactive="NoOpinion", members=MEMBER),
     {"verb": "deletecollection", **CM, "label_selector": "batch=cedar-dc-yes", "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "cedar-dc-yes-1", "exists": False, "exists_inactive": True},
                {"resource": "configmaps", "name": "cedar-dc-yes-2", "exists": False, "exists_inactive": True}]},
     {"verb": "deletecollection", **CM, "label_selector": "batch=cedar-dc-mixed", "expect": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "cedar-dc-mixed-no", "exists": True}]}],
    setup=[admin_create("cedar-dc-yes-1", {"batch": "cedar-dc-yes", "disposable": "yes"}), admin_create("cedar-dc-yes-2", {"batch": "cedar-dc-yes", "disposable": "yes"}),
           admin_create("cedar-dc-mixed-yes", {"batch": "cedar-dc-mixed", "disposable": "yes"}), admin_create("cedar-dc-mixed-no", {"batch": "cedar-dc-mixed", "disposable": "no"})])

cid = "cedar-name-known-for-update-and-delete"
add("verbs", cid, "the name is a value at authorization for update and delete: a name policy is an unconditional Allow there",
    ["PLAN.md 1.3 (name is a value for update, patch, delete)"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"update", k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name == "cedar-named" }};''',
    [sar("update", "Allow", name="cedar-named"), sar("update", "NoOpinion", name="cedar-other"), sar("delete", "Allow", name="cedar-named"),
     {"verb": "update", **CM, "name": "cedar-named", "merge": {"data": {"k": "v"}}, "expect": {"outcome": "allowed"}, "acr_reviews": 0},
     {"verb": "delete", **CM, "name": "cedar-named", "expect": {"outcome": "allowed"}, "acr_reviews": 0}],
    setup=[admin_create("cedar-named")])

TOKEN_SETUP = [{"verb": "create", "resource": "serviceaccounts", "body": {"apiVersion": "v1", "kind": "ServiceAccount", "metadata": {"name": "token-sa"}}, "ignore_conflict": True},
               {"verb": "create", "resource": "serviceaccounts", "body": {"apiVersion": "v1", "kind": "ServiceAccount", "metadata": {"name": "other-sa"}}, "ignore_conflict": True}]
TOKEN_BODY = {"apiVersion": "authentication.k8s.io/v1", "kind": "TokenRequest", "spec": {"audiences": ["api"], "expirationSeconds": 600}}
cid = "cedar-create-on-subresource-name-known"
add("verbs", cid, "create on a subresource (serviceaccounts/token): the name is in the URL, so a name policy is an unconditional Allow at authorization",
    ["PLAN.md 1.3 table (name is a value for create with a subresource)", "task brief: on create WITHOUT subresource the name is unknown (the contrast)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ServiceAccountToken)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name == "token-sa" }};''',
    [sar("create", "Allow", resource="serviceaccounts", subresource="token", name="token-sa"),
     sar("create", "NoOpinion", resource="serviceaccounts", subresource="token", name="other-sa"),
     {"verb": "create", "resource": "serviceaccounts", "subresource": "token", "name": "token-sa", "body": TOKEN_BODY, "expect": {"outcome": "allowed"}, "acr_reviews": 0},
     {"verb": "create", "resource": "serviceaccounts", "subresource": "token", "name": "other-sa", "body": TOKEN_BODY, "expect": {"outcome": "forbidden"}, "acr_reviews": 0}],
    setup=TOKEN_SETUP)
cid = "cedar-deletecollection-name-unknown"
add("verbs", cid, "deletecollection: the name is unknown at authorization (D-9), so a name policy is conditional and judged per object; delete of one object is decided at authorization",
    ["PLAN.md 1.3 table (name unknown for deletecollection)", "PLAN.md D-9"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name like "dcn-ok-*" }};''',
    [sar("deletecollection", "Conditional", inactive="NoOpinion", members=MEMBER),
     sar("delete", "Allow", name="dcn-ok-1"), sar("delete", "NoOpinion", name="dcn-no-1"),
     {"verb": "deletecollection", **CM, "label_selector": "batch=cedar-dcn-ok", "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "dcn-ok-1", "exists": False, "exists_inactive": True}, {"resource": "configmaps", "name": "dcn-ok-2", "exists": False, "exists_inactive": True}]},
     {"verb": "deletecollection", **CM, "label_selector": "batch=cedar-dcn-mixed", "expect": {"outcome": "forbidden"},
      "after": [{"resource": "configmaps", "name": "dcn-no-1", "exists": True}]}],
    setup=[admin_create("dcn-ok-1", {"batch": "cedar-dcn-ok"}), admin_create("dcn-ok-2", {"batch": "cedar-dcn-ok"}),
           admin_create("dcn-ok-3", {"batch": "cedar-dcn-mixed"}), admin_create("dcn-no-1", {"batch": "cedar-dcn-mixed"})])

LEASE = dict(resource="leases", group="coordination.k8s.io", version="v1")
cid = "cedar-update-to-create-conditional-create-is-denied"
add("verbs", cid, "PUT of a missing Lease: the update is allowed, the create it becomes is only conditional, which v1.38 denies (unconditional Authorize)",
    [CT + "662,717,768 (commented-out update-to-create cases)", "PLAN.md 1.3 (update-to-create)"],
    f'''
permit(principal is k8s::User, action in k8s::Action::"update", resource is coordination::Lease)
when {{ principal.username == "{u(cid)}" }};
permit(principal is k8s::User, action == k8s::Action::"create", resource is coordination::Lease)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.holderIdentity && resource.request.v1.spec.holderIdentity == "x" }};''',
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER, resource="leases", group="coordination.k8s.io"),
     sar("update", "Allow", resource="leases", group="coordination.k8s.io", name="cedar-u2c-existing"),
     {"verb": "update", **LEASE, "name": "cedar-u2c-existing", "merge": {"spec": {"holderIdentity": "y"}}, "expect": {"outcome": "allowed"}, "title": "the update half is allowed"},
     {"verb": "update", **LEASE, "name": "cedar-u2c-1", "create_if_missing": {"apiVersion": "coordination.k8s.io/v1", "kind": "Lease", "metadata": {"name": "cedar-u2c-1"}, "spec": {"holderIdentity": "x"}},
      "expect": {"outcome": "forbidden"}, "title": "PUT of a missing Lease becomes a create, denied"}],
    setup=[{"verb": "create", **LEASE, "body": {"apiVersion": "coordination.k8s.io/v1", "kind": "Lease", "metadata": {"name": "cedar-u2c-existing"}, "spec": {"holderIdentity": "x"}}}])

# ============================================================ review endpoints and fold-down
for tag, policy, aware, classic, src in (
        ("conditional-allow", 'permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when {{ principal.username == "{u}" && resource has name && resource.name like "safe-*" }};', "Conditional", "NoOpinion", 1210),
        ("unconditional-allow", 'permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when {{ principal.username == "{u}" }};', "Allow", "Allow", 1221),
        ("unconditional-deny", 'forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when {{ principal.username == "{u}" }};', "Deny", "Deny", 1236),
        ("conditional-deny", 'forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when {{ principal.username == "{u}" && resource has request.v1.metadata.labels.sensitive }};', "Conditional", "Deny", 1251)):
    cid = "cedar-review-endpoints-" + tag
    steps = []
    for ep in ("SubjectAccessReview", "SelfSubjectAccessReview", "LocalSubjectAccessReview"):
        st = sar("create", aware, inactive=classic, members=MEMBER if aware == "Conditional" else None)
        st["endpoint"] = ep
        steps.append(st)
        st = sar("create", classic, handled="classic")
        st["endpoint"] = ep
        steps.append(st)
    add("fold", cid, f"the three review endpoints for {tag}: conditions-aware client gets {aware}, classic client gets the fail-closed {classic}",
        [CT + f"{src} '{tag.replace('-', ' ')}'", "PLAN.md stage 6 (SelfSubjectAccessReview with handledDecisionTypes)"],
        policy.format(u=u(cid)), steps)

SARCREATE = {"verb": "create", "resource": "subjectaccessreviews", "group": "authorization.k8s.io", "version": "v1", "cluster_scoped": True,
             "body": {"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
                      "spec": {"user": "some-subject", "resourceAttributes": {"verb": "get", "resource": "configmaps", "namespace": "e2e-ns", "version": "v1"}}}}
for tag, effect, with_rbac, outcome, src in (("deny-no-rbac", "forbid", False, "forbidden", 1450), ("deny-with-rbac", "forbid", True, "forbidden", 1462),
                                             ("noopinion-no-rbac", "permit", False, "forbidden", 1484), ("noopinion-with-rbac", "permit", True, "allowed", 1496)):
    cid = "cedar-fold-down-subjectaccessreview-create-" + tag
    add("fold", cid, f"create SubjectAccessReview is excluded from admission: a conditional {effect} folds down ({tag}): {outcome}",
        [CT + f"{src} 'fold to {tag.replace('-', ' ')}'"],
        f'''
{effect}(principal is k8s::User, action == k8s::Action::"create", resource is authorization::SubjectAccessReview)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.user && resource.request.v1.spec.user == "some-subject" }};''',
        # An Allow-only map before an RBAC Allow is answered Allow by the union (nothing it can give changes that).
        [sar("create", "Allow" if (effect == "permit" and with_rbac) else "Conditional",
             inactive=("Deny" if effect == "forbid" else ("Allow" if with_rbac else "NoOpinion")),
             members=None if (effect == "permit" and with_rbac) else {"cedar": "ConditionsMap"},
             resource="subjectaccessreviews", group="authorization.k8s.io") | {"cluster_scoped": True},
         dict(SARCREATE, expect={"outcome": outcome}, acr_reviews=0)],
        setup=(rbac(cid, u(cid), ["create"], ["subjectaccessreviews"], group="authorization.k8s.io", cluster=True) if with_rbac else None),
        cleanup=([{"verb": "delete", "resource": "clusterrolebindings", "group": "rbac.authorization.k8s.io", "version": "v1", "cluster_scoped": True, "name": "rbac-" + cid},
                  {"verb": "delete", "resource": "clusterroles", "group": "rbac.authorization.k8s.io", "version": "v1", "cluster_scoped": True, "name": "rbac-" + cid}] if with_rbac else None))

# ============================================================ fixtures: HPA, CRD, unsafe delete
HPA = dict(resource="horizontalpodautoscalers", group="autoscaling")


def hpa_v1(name, pct):
    return {"apiVersion": "autoscaling/v1", "kind": "HorizontalPodAutoscaler", "metadata": {"name": name},
            "spec": {"scaleTargetRef": {"apiVersion": "apps/v1", "kind": "Deployment", "name": "d"}, "maxReplicas": 10, "targetCPUUtilizationPercentage": pct}}


def hpa_v2(name, pct, max_replicas=10):
    return {"apiVersion": "autoscaling/v2", "kind": "HorizontalPodAutoscaler", "metadata": {"name": name},
            "spec": {"scaleTargetRef": {"apiVersion": "apps/v1", "kind": "Deployment", "name": "d"}, "maxReplicas": max_replicas,
                     "metrics": [{"type": "Resource", "resource": {"name": "cpu", "target": {"type": "Utilization", "averageUtilization": pct}}}]}}


cid = "cedar-hpa-version-specific-policies"
add("fixtures", cid, "HPA v1 and v2: the policy reads the object in the request's version (v1: CPU target <= 80%, v2: maxReplicas <= 10), on create and update (old and new)",
    [K8S + "hpa_conversion_test.go:39", K8S + "hpa_conversion_test.go:62", K8S + "hpa_conversion_test.go:84", K8S + "hpa_conversion_test.go:118",
     K8S + "hpa_conversion_test.go:151", K8S + "hpa_conversion_test.go:181", K8S + "hpa_conversion_test.go:210", K8S + "hpa_conversion_test.go:251"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"create", k8s::Action::"update"], resource is autoscaling::HorizontalPodAutoscaler)
when {{ principal.username == "{u(cid)}" &&
  (if resource has request.v1 then (resource.request.v1 has spec.targetCPUUtilizationPercentage && resource.request.v1.spec.targetCPUUtilizationPercentage <= 80) else true) &&
  (if resource has request.v2 then (resource.request.v2 has spec.maxReplicas && resource.request.v2.spec.maxReplicas <= 10) else true) &&
  (if resource has stored.v1 then (resource.stored.v1 has spec.targetCPUUtilizationPercentage && resource.stored.v1.spec.targetCPUUtilizationPercentage <= 80) else true) &&
  (if resource has stored.v2 then (resource.stored.v2 has spec.maxReplicas && resource.stored.v2.spec.maxReplicas <= 10) else true) }};''',
    [dict(verb="create", version="v1", body=hpa_v1("cedar-hpa-v1-ok", 80), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="create", version="v1", body=hpa_v1("cedar-hpa-v1-bad", 90), expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="create", version="v2", body=hpa_v2("cedar-hpa-v2-ok", 90, 10), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1,
          title="v2: the v1 CPU rule does not apply (90%), maxReplicas 10 is fine", **HPA),
     dict(verb="create", version="v2", body=hpa_v2("cedar-hpa-v2-bad", 50, 20), expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v1", name="cedar-hpau-ok", merge={"spec": {"maxReplicas": 11}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v1", name="cedar-hpau-ok", merge={"spec": {"targetCPUUtilizationPercentage": 90}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v1", name="cedar-hpau-badold", merge={"spec": {"targetCPUUtilizationPercentage": 70}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="cedar-hpau-ok2", merge={"spec": {"maxReplicas": 9}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="cedar-hpau-ok2", merge={"spec": {"maxReplicas": 11}}, expect={"outcome": "forbidden"}, acr_reviews=1, **HPA),
     dict(verb="update", version="v2", name="cedar-hpau-badold2", merge={"spec": {"maxReplicas": 5}}, expect={"outcome": "forbidden"}, acr_reviews=1, title="v2 stored object over the bound", **HPA)],
    setup=[dict(verb="create", version="v1", body=hpa_v1("cedar-hpau-ok", 70), **HPA), dict(verb="create", version="v1", body=hpa_v1("cedar-hpau-badold", 90), **HPA),
           dict(verb="create", version="v2", body=hpa_v2("cedar-hpau-ok2", 70), **HPA), dict(verb="create", version="v2", body=hpa_v2("cedar-hpau-badold2", 70, 20), **HPA)],
    note="the v2 rule bounds spec.maxReplicas, not the CPU target inside spec.metrics: Cedar has no loops over lists (spike R-9, D-14); see skip-k8s-hpa-v2-metrics-list")

W = dict(resource="scalablewidgets", group="example.com")
CRD = {"apiVersion": "apiextensions.k8s.io/v1", "kind": "CustomResourceDefinition", "metadata": {"name": "scalablewidgets.example.com"},
       "spec": {"group": "example.com", "scope": "Namespaced",
                "names": {"plural": "scalablewidgets", "singular": "scalablewidget", "kind": "ScalableWidget", "listKind": "ScalableWidgetList"},
                "conversion": {"strategy": "Webhook", "webhook": {"conversionReviewVersions": ["v1"], "clientConfig": {"url": "https://127.0.0.1:8444/convert", "caBundle": "${CA_BUNDLE}"}}},
                "versions": [
                    {"name": "v1", "served": True, "storage": True, "schema": {"openAPIV3Schema": {"type": "object", "properties": {"spec": {"type": "object", "properties": {"replicas": {"type": "integer"}}}}}}},
                    {"name": "v2", "served": True, "storage": False, "schema": {"openAPIV3Schema": {"type": "object", "properties": {"spec": {"type": "object", "properties": {"replicas": {"type": "object", "properties": {"max": {"type": "integer"}}}}}}}}}]}}


def widget(name, v, n):
    return {"apiVersion": "example.com/" + v, "kind": "ScalableWidget", "metadata": {"name": name}, "spec": {"replicas": n if v == "v1" else {"max": n}}}


CRD_SETUP = [{"verb": "create", "resource": "customresourcedefinitions", "group": "apiextensions.k8s.io", "version": "v1", "cluster_scoped": True, "body": CRD, "ignore_conflict": True},
             {"type": "wait", "verb": "create", "resource": "scalablewidgets", "group": "example.com", "version": "v1", "dry_run": True,
              "body": widget("probe", "v1", 1), "until": {"outcome": "allowed"}, "timeout": 90}]
cid = "cedar-crd-version-specific-policies"
add("fixtures", cid, "multi-version CRD with a conversion webhook: the policy reads the object in the request's version (v1 replicas, v2 replicas.max), on create and update",
    [K8S + "crd_conversion_test.go:190", K8S + "crd_conversion_test.go:221", K8S + "crd_conversion_test.go:251", K8S + "crd_conversion_test.go:284",
     K8S + "crd_conversion_test.go:316", K8S + "crd_conversion_test.go:354", K8S + "crd_conversion_test.go:391", K8S + "crd_conversion_test.go:435"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"create", k8s::Action::"update"], resource is example::ScalableWidget)
when {{ principal.username == "{u(cid)}" &&
  (if resource has request.v1 then (resource.request.v1 has spec.replicas && resource.request.v1.spec.replicas <= 10) else true) &&
  (if resource has request.v2 then (resource.request.v2 has spec.replicas.max && resource.request.v2.spec.replicas.max <= 10) else true) &&
  (if resource has stored.v1 then (resource.stored.v1 has spec.replicas && resource.stored.v1.spec.replicas <= 10) else true) &&
  (if resource has stored.v2 then (resource.stored.v2 has spec.replicas.max && resource.stored.v2.spec.replicas.max <= 10) else true) }};''',
    [dict(verb="create", version="v1", body=widget("cedar-w-v1-ok", "v1", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v1", body=widget("cedar-w-v1-bad", "v1", 15), expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v2", body=widget("cedar-w-v2-ok", "v2", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="create", version="v2", body=widget("cedar-w-v2-bad", "v2", 15), expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v1", name="cedar-w-u1", merge={"spec": {"replicas": 6}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v1", name="cedar-w-u1", merge={"spec": {"replicas": 16}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="cedar-w-u2", merge={"spec": {"replicas": {"max": 6}}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="cedar-w-u2", merge={"spec": {"replicas": {"max": 16}}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W),
     dict(verb="update", version="v2", name="cedar-w-badold", merge={"spec": {"replicas": {"max": 5}}}, expect={"outcome": "forbidden"}, acr_reviews=1, **W)],
    setup=CRD_SETUP + [{"verb": "create", "version": "v1", "body": widget("cedar-w-u1", "v1", 5), **W},
                       {"verb": "create", "version": "v2", "body": widget("cedar-w-u2", "v2", 5), **W},
                       {"verb": "create", "version": "v1", "body": widget("cedar-w-badold", "v1", 50), **W}])
# The two error cases on ScalableWidget need the CRD: give them the same setup.
for c in groups["conditional"]:
    if c.get("needs_fixture"):
        c["setup"] = CRD_SETUP + c.get("setup", [])
        del c["needs_fixture"]

cid = "cedar-unsafe-delete-conditional-is-refused"
add("fixtures", cid, "delete with ignoreStoreReadErrorWithClusterBreakingPotential is refused when the delete is only conditionally authorized",
    [CT + "1015", CT + "1531 testUnsafeDeleteRequiresUnconditionalDecision (readable object x conditional user)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"unsafe-delete-ignore-read-errors", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
permit(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.disposable }};''',
    [{"title": "dryRun=All", "verb": "delete", **CM, "name": "cedar-unsafe-1", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True, "dryRun": ["All"]},
      "expect": {"outcome": "forbidden", "message_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"]},
      "expect_inactive": {"outcome": "forbidden", "message_not_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"]},
      "after": [{"resource": "configmaps", "name": "cedar-unsafe-1", "exists": True}]},
     {"verb": "delete", **CM, "name": "cedar-unsafe-1", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True},
      "expect": {"outcome": "forbidden", "message_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"]},
      "expect_inactive": {"outcome": "forbidden", "message_not_contains": ["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"]},
      "after": [{"resource": "configmaps", "name": "cedar-unsafe-1", "exists": True}]}],
    setup=[admin_create("cedar-unsafe-1", {"disposable": "yes"})])

cid = "cedar-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter"
add("fixtures", cid, "with an unconditional Allow the same delete passes the guard and is refused by the corrupt-object deleter (409) for a readable object",
    [CT + "1600 'readable' x unconditional user"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"unsafe-delete-ignore-read-errors", k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};''',
    [{"title": "dryRun=All", "verb": "delete", **CM, "name": "cedar-unsafe-2", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True, "dryRun": ["All"]},
      "expect": {"outcome": "status-409"}, "after": [{"resource": "configmaps", "name": "cedar-unsafe-2", "exists": True}]},
     {"verb": "delete", **CM, "name": "cedar-unsafe-2", "options": {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True},
      "expect": {"outcome": "status-409"}, "after": [{"resource": "configmaps", "name": "cedar-unsafe-2", "exists": True}]}],
    setup=[admin_create("cedar-unsafe-2")])

# ============================================================ failure modes and limits (PLAN.md stage 6)
cid = "cedar-webhook-down-fails-closed"
add("failures", cid, "the Cedar webhook is down: failurePolicy Deny refuses the e2e users' writes even where RBAC allows; the admin is unaffected",
    ["PLAN.md stage 6 'webhook down'"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};''',
    [create("cedar-down-0", "allowed", inactive="allowed"),
     {"type": "webhook-down"},
     create("cedar-down-1", "status-500", inactive="status-500"),
     dict(admin_create("cedar-down-admin"), **{"as": "admin", "expect": {"outcome": "allowed"}}),
     {"type": "webhook-up"},
     create("cedar-down-2", "allowed", inactive="allowed")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]), cleanup=[{"type": "webhook-up"}])

many = "\n".join(
    f'permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when {{{{ principal.username == "{{u}}" && resource has name && resource.name like "p{i:03d}-*" }}}};'
    for i in range(129))
cid = "cedar-limits-too-many-permit-conditions-fails-closed-to-noopinion"
add("failures", cid, "129 permit residuals exceed MaxConditionsPerMap (128): fail closed to NoOpinion, never Allow (pins the outcome; the API server would fail a 129-condition answer closed the same way)",
    ["PLAN.md 3.2 'Size limits'", "k8s staging/src/k8s.io/apiserver/pkg/authorization/authorizer/conditionsmap.go:116 MaxConditionsPerMap, :157"],
    many.format(u=u(cid)),
    [sar("create", "NoOpinion"), create("p000-matching-name", "forbidden", acr=0, inactive="forbidden")])
cid = "cedar-limits-too-many-conditions-with-a-forbid-fails-closed-to-deny"
add("failures", cid, "128 permit residuals and 1 forbid residual (129 conditions): fail closed to Deny, even though RBAC allows (pins the outcome, as above)",
    ["PLAN.md 3.2 'Size limits'", "k8s conditionsmap.go:146-151 (fail closed with Deny when there is a Deny condition)"],
    "\n".join(many.split("\n")[:128]).format(u=u(cid)) + f'''
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has request.v1.metadata.labels.restricted }};''',
    [sar("create", "Deny"), create("p000-other", "forbidden", inactive="forbidden")],
    setup=rbac(cid, u(cid), ["create"], ["configmaps"]))

LOOSE_CRD = {"apiVersion": "apiextensions.k8s.io/v1", "kind": "CustomResourceDefinition", "metadata": {"name": "loosewidgets.example.com"},
             "spec": {"group": "example.com", "scope": "Namespaced",
                      "names": {"plural": "loosewidgets", "singular": "loosewidget", "kind": "LooseWidget", "listKind": "LooseWidgetList"},
                      "versions": [{"name": "v1", "served": True, "storage": True,
                                    "schema": {"openAPIV3Schema": {"type": "object", "properties": {"spec": {"type": "object", "x-kubernetes-preserve-unknown-fields": True}}}}}]}}
LOOSE = dict(resource="loosewidgets", group="example.com", version="v1")
LOOSE_SETUP = [{"verb": "create", "resource": "customresourcedefinitions", "group": "apiextensions.k8s.io", "version": "v1", "cluster_scoped": True, "body": LOOSE_CRD, "ignore_conflict": True},
               {"type": "wait", "verb": "create", "dry_run": True, "body": {"apiVersion": "example.com/v1", "kind": "LooseWidget", "metadata": {"name": "probe"}, "spec": {}},
                "until": {"outcome": "allowed"}, "timeout": 90, **LOOSE}]


def loose(name, size):
    return {"apiVersion": "example.com/v1", "kind": "LooseWidget", "metadata": {"name": name}, "spec": {"size": size}}


cid = "cedar-invalid-object-permit-fails-closed"
add("failures", cid, "an object that does not fit the Cedar schema (spec.size is a string, the schema says Long; the CRD preserves unknown fields) never allows",
    ["PLAN.md stage 6 'invalid object'", "PLAN.md 3.2 (an entity build failure fails closed to FailureDecision)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is example::LooseWidget)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.size && resource.request.v1.spec.size <= 10 }};''',
    [dict(verb="create", body=loose("cedar-loose-ok", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **LOOSE),
     dict(verb="create", body=loose("cedar-loose-bad", "five"), expect={"outcome": "forbidden"}, acr_reviews=1, **LOOSE)],
    setup=LOOSE_SETUP)
cid = "cedar-invalid-object-forbid-fails-closed-to-deny"
add("failures", cid, "the same invalid object under a forbid residual is Deny (FailureDecision with a Deny condition), even though a permit and RBAC allow",
    ["PLAN.md stage 6 'invalid object'", "docs/interface.md Change 1 clause 5 (Deny-faithful)"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is example::LooseWidget)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"create", resource is example::LooseWidget)
when {{ principal.username == "{u(cid)}" && resource has request.v1.spec.size && resource.request.v1.spec.size > 10 }};''',
    [dict(verb="create", body=loose("cedar-loose-ok2", 5), expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **LOOSE),
     dict(verb="create", body=loose("cedar-loose-bad2", "five"), expect={"outcome": "forbidden"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1, **LOOSE)],
    setup=LOOSE_SETUP + rbac(cid, u(cid), ["create"], ["loosewidgets"], group="example.com"))

UNSAFE = {"apiVersion": "v1", "kind": "DeleteOptions", "ignoreStoreReadErrorWithClusterBreakingPotential": True}


def unreadable_steps(name, outcome_active, outcome_inactive, msg=None, msg_not=None):
    key = f"/registry/configmaps/e2e-ns/{name}"
    exp = {"outcome": outcome_active}
    if msg:
        exp["message_contains"] = msg
    inact = {"outcome": outcome_inactive}
    if msg_not:
        inact["message_not_contains"] = msg_not
    gone = outcome_active == "allowed"
    return ([{"verb": "delete", **CM, "name": name, "title": "dryRun=All", "options": dict(UNSAFE, dryRun=["All"]), "expect": exp, "expect_inactive": inact,
              "after_etcd": [{"key": key, "exists": True}]},
             {"verb": "delete", **CM, "name": name, "options": UNSAFE, "expect": exp, "expect_inactive": inact,
              "after_etcd": [{"key": key, "exists": not gone, "exists_inactive": not (outcome_inactive == "allowed")}]}],
            [{"type": "etcd-put", "key": key, "value": "undecodable"},
             {"type": "wait", "verb": "get", **CM, "name": name, "until": {"outcome": "status-500"}, "timeout": 30}],
            [{"type": "etcd-delete", "key": key}])


steps, setup, cleanup = unreadable_steps("cedar-unsafe-3", "forbidden", "forbidden",
                                         msg=["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed for a conditionally authorized request"],
                                         msg_not=["ignoreStoreReadErrorWithClusterBreakingPotential is not allowed"])
cid = "cedar-unsafe-delete-unreadable-conditional-is-refused"
add("fixtures", cid, "unsafe delete of an unreadable (corrupt) object, conditional delete: refused by the guard, the object stays in storage",
    [CT + "1608 'unreadable' x conditional user"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"unsafe-delete-ignore-read-errors", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
permit(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.disposable }};''',
    steps, setup=setup, cleanup=cleanup)
steps, setup, cleanup = unreadable_steps("cedar-unsafe-4", "allowed", "allowed")
cid = "cedar-unsafe-delete-unreadable-unconditional-succeeds"
add("fixtures", cid, "unsafe delete of an unreadable (corrupt) object with an unconditional Allow: succeeds, the object is gone from storage (dry run keeps it)",
    [CT + "1608 'unreadable' x unconditional user"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"unsafe-delete-ignore-read-errors", k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};''',
    steps, setup=setup, cleanup=cleanup)

# ============================================================ legacy repository tests (legacy-pre-1.38 == main)
SA_DEFAULT = "system:serviceaccount:e2e-ns:default"
cid = "cedar-legacy-localdev-serviceaccount-secret-type"
add("legacy", cid, "localdev/mount/e2e.cedar policy 1 with demo/secret.yaml: the default ServiceAccount may create Secrets in its namespace only of type crossplane.io/connection-secret",
    [LEG + "localdev/mount/e2e.cedar:1-10", LEG + "demo/secret.yaml (type crossplane.io/connection-secret1: forbidden)"],
    '''
permit(principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::Secret)
when {
  principal.serviceAccountName == "default" && principal.serviceAccountNamespace == "e2e-ns" &&
  resource has namespace && resource.namespace == principal.serviceAccountNamespace &&
  resource has request.v1.type && resource.request.v1.type == "crossplane.io/connection-secret"
};''',
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER, resource="secrets"),
     {"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "my-secret"}, "stringData": {"hello": "hello"}, "type": "crossplane.io/connection-secret1"},
      "expect": {"outcome": "forbidden"}, "acr_reviews": 1, "title": "demo/secret.yaml as shipped"},
     {"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "my-secret-ok"}, "stringData": {"hello": "hello"}, "type": "crossplane.io/connection-secret"},
      "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1}],
    user=SA_DEFAULT, groups=SA_GROUPS)

cid = "cedar-legacy-localdev-selfsubjectaccessreview"
add("legacy", cid, "localdev/mount/e2e.cedar policy 2: any principal may create selfsubjectaccessreviews (the SubjectAccessReview carries no system:authenticated group, so RBAC's system:basic-user cannot be what allows)",
    [LEG + "localdev/mount/e2e.cedar:15-22"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is authorization::SelfSubjectAccessReview)
when {{ principal.username == "{u(cid)}" }};''',
    [sar("create", "Allow", resource="selfsubjectaccessreviews", group="authorization.k8s.io") | {"cluster_scoped": True},
     {"type": "sar", "endpoint": "SelfSubjectAccessReview", "attrs": {"verb": "create", "version": "v1", "resource": "configmaps"}, "expect": {"decision": "NoOpinion"}}])

for who, outcome_ns, outcome_secret, src in (("superadmin", "allowed", "allowed", "'superadmin can do anything on any verb'"),
                                             ("admin", "allowed", "forbidden", "'admin can't do anything on any verb, as they are forbidden ... supersecret namespace'")):
    cid = f"cedar-legacy-{who}-writes"
    add("legacy", cid, f"{who}: permitted any action; the forbid on the e2e-supersecret namespace (unless superadmin) is now Deny (was NoOpinion before the rebuild)",
        [AUTHZ + src, LEG + "src/cedar_authorizer/testfiles/simple.cedar:1-20"],
        f'''
permit(principal is k8s::User, action, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has namespace && resource.namespace == "e2e-supersecret" }}
unless {{ principal.groups.contains("e2e-superadmin") }};''',
        [create("cedar-" + who + "-1", "allowed"),
         {"verb": "update", **CM, "name": "cedar-" + who + "-1", "merge": {"data": {"k": "v"}}, "expect": {"outcome": "allowed"}},
         {"verb": "delete", **CM, "name": "cedar-" + who + "-1", "expect": {"outcome": "allowed"}},
         create("cedar-" + who + "-2", outcome_secret, namespace="e2e-supersecret"),
         {"type": "sar", "attrs": {"verb": "create", "version": "v1", "resource": "configmaps", "namespace": "e2e-supersecret"},
          "expect": {"decision": "Allow" if who == "superadmin" else "Deny"}}],
        groups=(["e2e-superadmin"] if who == "superadmin" else []),
        setup=[{"verb": "create", "resource": "namespaces", "cluster_scoped": True, "body": {"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": "e2e-supersecret"}}, "ignore_conflict": True}],
        note="adapted from Verb::Any (no such request exists) to create, update and delete; the superadmin exception uses a group because the username is per case")

cid = "cedar-legacy-serviceaccount-own-namespace"
add("legacy", cid, "a ServiceAccount may create in its own namespace (namespace label part skipped: no namespace object, D-5), not in another; the forbid on e2e-supersecret is Deny",
    [AUTHZ + "'serviceaccount can create pods in its own namespace, if the namespace has the label' (label part skipped)",
     AUTHZ + "'serviceaccount cannot create pods in another namespace'", AUTHZ + "'serviceaccount cannot create pods in the supersecret namespace'"],
    '''
permit(principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.serviceAccountName == "legacy-sa" && resource has namespace && resource.namespace == principal.serviceAccountNamespace };
forbid(principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.serviceAccountName == "legacy-sa" && resource has namespace && resource.namespace == "e2e-supersecret" };''',
    [create("cedar-sa-own", "allowed"),
     create("cedar-sa-other", "forbidden", namespace="e2e-other"),
     {"type": "sar", "attrs": {"verb": "create", "version": "v1", "resource": "configmaps", "namespace": "e2e-other"}, "expect": {"decision": "NoOpinion"}},
     {"type": "sar", "attrs": {"verb": "create", "version": "v1", "resource": "configmaps", "namespace": "e2e-supersecret"}, "expect": {"decision": "Deny"}}],
    user="system:serviceaccount:e2e-ns:legacy-sa", groups=SA_GROUPS,
    setup=[{"verb": "create", "resource": "namespaces", "cluster_scoped": True, "body": {"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": "e2e-other"}}, "ignore_conflict": True},
           {"verb": "create", "resource": "namespaces", "cluster_scoped": True, "body": {"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": "e2e-supersecret"}}, "ignore_conflict": True}],
    note="pods replaced by configmaps (no pod spec needed); the namespace-label condition needs the namespace object, which v1.38 does not send (D-5)")

cid = "cedar-legacy-group-namespace-scope"
add("legacy", cid, "group lucas may write in the notinstorage namespace (adapted: e2e-ns), not elsewhere",
    [AUTHZ + "'lucas can get pods in the notinstorage namespace' (adapted to create)", LEG + "simple.cedar 'notinstorage' policy", GS + ":389 'Scoping authorizations to a given namespace'"],
    f'''
permit(principal is k8s::User, action, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && principal.groups.contains("lucas") && resource has namespace && ["e2e-ns", "dev", "staging"].contains(resource.namespace) }};''',
    [create("cedar-lucas-1", "allowed"), create("cedar-lucas-2", "forbidden", namespace="e2e-other"),
     sar("create", "NoOpinion") | {"attrs": {"verb": "create", "version": "v1", "resource": "configmaps", "namespace": "e2e-other"}}],
    groups=["lucas"],
    setup=[{"verb": "create", "resource": "namespaces", "cluster_scoped": True, "body": {"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": "e2e-other"}}, "ignore_conflict": True}])

cid = "cedar-legacy-explicit-wildcard-never-matches"
OMIT = "e2e-cedar-legacy-omitted-group"
add("legacy", cid, "a policy that compares apiGroup to the literal \"*\" never matches a real request; a policy without a resource condition matches every group",
    [AUTHZ + "'user should not be able to get resource foo across all API groups when resource.apiGroup='*'' (adapted to create)",
     AUTHZ + "'user should be able to get resource foo across all API groups when resource.apiGroup is omitted' (adapted to create)", GS + ":332"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource.apiGroup == "*" }};
permit(principal is k8s::User, action == k8s::Action::"create", resource)
when {{ principal.username == "{OMIT}" }};''',
    [sar("create", "NoOpinion"), create("cedar-wildcard-1", "forbidden"),
     sar("create", "Allow") | {"user": OMIT},
     sar("create", "Allow", resource="leases", group="coordination.k8s.io") | {"user": OMIT},
     sar("create", "Allow", resource="deployments", group="apps") | {"user": OMIT},
     create("cedar-omitted-1", "allowed") | {"user": OMIT},
     {"verb": "create", **LEASE, "user": OMIT, "body": {"apiVersion": "coordination.k8s.io/v1", "kind": "Lease", "metadata": {"name": "cedar-omitted-2"}}, "expect": {"outcome": "allowed"}}])

cid = "cedar-legacy-cluster-admin-group"
add("legacy", cid, "the cluster-admin example: a group that may do any write anywhere (group e2e-masters stands in for system:masters, which RBAC already allows)",
    [GS + ":332 'Expressing wildcards and the cluster-admin Role'"],
    f'''
permit(principal is k8s::User, action, resource)
when {{ principal.username == "{u(cid)}" && principal.groups.contains("e2e-masters") }};''',
    [create("cedar-admin-1", "allowed"), {"verb": "delete", **CM, "name": "cedar-admin-1", "expect": {"outcome": "allowed"}},
     {"verb": "create", **LEASE, "body": {"apiVersion": "coordination.k8s.io/v1", "kind": "Lease", "metadata": {"name": "cedar-admin-2"}}, "expect": {"outcome": "allowed"}}],
    groups=["e2e-masters"])

cid = "cedar-legacy-scale-subresource-replicas"
add("legacy", cid, "deployments/scale: the request object is an autoscaling/v1 Scale; the autoscaler may scale up to 50 replicas",
    [GS + ":438 'Authorizing access to subresources'", GS + ":940 'Restricting a subresource write'"],
    '''
permit(principal is k8s::ServiceAccount, action in [k8s::Action::"update", k8s::Action::"patch"], resource is apps::DeploymentScale)
when {
  principal.serviceAccountName == "my-autoscaler" && principal.serviceAccountNamespace == "e2e-ns" &&
  resource has request.v1.spec.replicas && resource.request.v1.spec.replicas <= 50
};''',
    [{"verb": "update", "group": "apps", "resource": "deployments", "subresource": "scale", "name": "cedar-scale", "merge": {"spec": {"replicas": 10}},
      "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "patch", "group": "apps", "resource": "deployments", "subresource": "scale", "name": "cedar-scale", "patch": {"spec": {"replicas": 60}},
      "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    user="system:serviceaccount:e2e-ns:my-autoscaler", groups=SA_GROUPS,
    setup=[{"verb": "create", "group": "apps", "resource": "deployments",
            "body": {"apiVersion": "apps/v1", "kind": "Deployment", "metadata": {"name": "cedar-scale"},
                     "spec": {"replicas": 0, "selector": {"matchLabels": {"app": "cedar-scale"}},
                              "template": {"metadata": {"labels": {"app": "cedar-scale"}}, "spec": {"containers": [{"name": "c", "image": "registry.k8s.io/pause:3.10"}]}}}}}])

cid = "cedar-legacy-extra-mfa-delete"
add("legacy", cid, "delete only with userinfo extra mfa-authenticated=true and the namespace as a group",
    [GS + ":553 'Using principal UID or extra information'"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && principal.groups.contains("admin") &&
  resource has namespace && principal.groups.contains(resource.namespace) &&
  principal.extra has "mfa-authenticated" && principal.extra["mfa-authenticated"] == ["true"] }};''',
    [sar("delete", "Allow", name="cedar-mfa-1"), {"verb": "delete", **CM, "name": "cedar-mfa-1", "expect": {"outcome": "allowed"}}],
    groups=["admin", "e2e-ns"], extra={"mfa-authenticated": ["true"]},
    setup=[admin_create("cedar-mfa-1")])

cid = "cedar-legacy-extra-mfa-missing"
add("legacy", cid, "the same policy without the mfa extra: NoOpinion, forbidden",
    [GS + ":553 (negative)"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && principal.extra has "mfa-authenticated" && principal.extra["mfa-authenticated"] == ["true"] }};''',
    [sar("delete", "NoOpinion", name="cedar-mfa-2"), {"verb": "delete", **CM, "name": "cedar-mfa-2", "expect": {"outcome": "forbidden"}}],
    groups=["admin", "e2e-ns"], setup=[admin_create("cedar-mfa-2")])

cid = "cedar-legacy-anded-groups-delete"
add("legacy", cid, "ANDed principal constraints: delete needs both the namespace group and oncall",
    [GS + ":629 'ANDed principal constraints' (pods adapted to configmaps)"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"delete"], resource is core::ConfigMap)
when {{ principal.username like "{u(cid)}*" && resource has namespace && principal.groups.contains(resource.namespace) && principal.groups.contains("oncall") }};''',
    [sar("delete", "Allow", name="cedar-oncall-1"),
     sar("delete", "NoOpinion", name="cedar-oncall-1") | {"groups": ["oncall"]},
     sar("delete", "NoOpinion", name="cedar-oncall-1") | {"groups": ["e2e-ns"]},
     {"verb": "delete", **CM, "name": "cedar-oncall-1", "groups": ["oncall"], "expect": {"outcome": "forbidden"}, "title": "only oncall"},
     {"verb": "delete", **CM, "name": "cedar-oncall-1", "groups": ["e2e-ns"], "expect": {"outcome": "forbidden"}, "title": "only the namespace group"},
     {"verb": "delete", **CM, "name": "cedar-oncall-1", "expect": {"outcome": "allowed"}, "title": "both groups"}],
    groups=["e2e-ns", "oncall"], setup=[admin_create("cedar-oncall-1")])

cid = "cedar-legacy-pvc-storage-class"
add("legacy", cid, "PVCs of storage class development only: create (request), update (request and stored), delete (stored)",
    [GS + ":837 'Only allowing usage of a certain class'"],
    f'''
permit(principal is k8s::User, action in [k8s::Action::"create", k8s::Action::"update", k8s::Action::"delete"], resource is core::PersistentVolumeClaim)
when {{ principal.username == "{u(cid)}" && principal.groups.contains("engineers") && resource has namespace && principal.groups.contains(resource.namespace) &&
  (if resource has request then resource.request has v1.spec.storageClassName && resource.request.v1.spec.storageClassName == "development" else true) &&
  (if resource has stored then resource.stored has v1.spec.storageClassName && resource.stored.v1.spec.storageClassName == "development" else true) }};''',
    [dict(verb="create", resource="persistentvolumeclaims", body={"apiVersion": "v1", "kind": "PersistentVolumeClaim", "metadata": {"name": "cedar-pvc-dev"},
                                                                    "spec": {"storageClassName": "development", "accessModes": ["ReadWriteOnce"], "resources": {"requests": {"storage": "1Mi"}}}},
          expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1),
     dict(verb="create", resource="persistentvolumeclaims", body={"apiVersion": "v1", "kind": "PersistentVolumeClaim", "metadata": {"name": "cedar-pvc-prod"},
                                                                    "spec": {"storageClassName": "production", "accessModes": ["ReadWriteOnce"], "resources": {"requests": {"storage": "1Mi"}}}},
          expect={"outcome": "forbidden"}, acr_reviews=1),
     dict(verb="update", resource="persistentvolumeclaims", name="cedar-pvc-dev0", merge={"metadata": {"labels": {"tier": "x"}}}, expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1),
     dict(verb="update", resource="persistentvolumeclaims", name="cedar-pvc-prod0", merge={"metadata": {"labels": {"tier": "x"}}}, expect={"outcome": "forbidden"}, acr_reviews=1),
     dict(verb="delete", resource="persistentvolumeclaims", name="cedar-pvc-prod0", expect={"outcome": "forbidden"}, acr_reviews=1),
     dict(verb="delete", resource="persistentvolumeclaims", name="cedar-pvc-dev0", expect={"outcome": "allowed"}, expect_inactive={"outcome": "forbidden"}, acr_reviews=1)],
    groups=["engineers", "e2e-ns"],
    setup=[dict(verb="create", resource="persistentvolumeclaims", body={"apiVersion": "v1", "kind": "PersistentVolumeClaim", "metadata": {"name": "cedar-pvc-dev0"},
                                                                          "spec": {"storageClassName": "development", "accessModes": ["ReadWriteOnce"], "resources": {"requests": {"storage": "1Mi"}}}}),
           dict(verb="create", resource="persistentvolumeclaims", body={"apiVersion": "v1", "kind": "PersistentVolumeClaim", "metadata": {"name": "cedar-pvc-prod0"},
                                                                          "spec": {"storageClassName": "production", "accessModes": ["ReadWriteOnce"], "resources": {"requests": {"storage": "1Mi"}}}})])

cid = "cedar-legacy-secret-name-on-create"
add("legacy", cid, "a controller may create, update and delete only the Secret named foo-controller: on create the name is decided at admission (kubernetes#54080)",
    [GS + ":1005 'Restricting a name on a create'"],
    '''
permit(principal is k8s::ServiceAccount, action in [k8s::Action::"create", k8s::Action::"update", k8s::Action::"patch", k8s::Action::"delete"], resource is core::Secret)
when { principal.serviceAccountName == "foo-controller" && principal.serviceAccountNamespace == "e2e-ns" &&
  resource has namespace && resource.namespace == "e2e-ns" && resource has name && resource.name == "foo-controller" };''',
    [sar("create", "Conditional", inactive="NoOpinion", members=MEMBER, resource="secrets"),
     sar("update", "Allow", resource="secrets", name="foo-controller"),
     sar("update", "NoOpinion", resource="secrets", name="bar-controller"),
     {"verb": "update", "resource": "secrets", "name": "foo-controller", "merge": {"metadata": {"labels": {"tier": "x"}}}, "expect": {"outcome": "allowed"}, "acr_reviews": 0},
     {"verb": "update", "resource": "secrets", "name": "bar-controller", "merge": {"metadata": {"labels": {"tier": "x"}}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 0},
     {"verb": "delete", "resource": "secrets", "name": "foo-controller", "expect": {"outcome": "allowed"}, "acr_reviews": 0,
      "after": [{"resource": "secrets", "name": "foo-controller", "exists": False}]},
     {"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "foo-controller"}}, "expect": {"outcome": "allowed"}, "expect_inactive": {"outcome": "forbidden"}, "acr_reviews": 1},
     {"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "baz-controller"}}, "expect": {"outcome": "forbidden"}, "acr_reviews": 1}],
    user="system:serviceaccount:e2e-ns:foo-controller", groups=SA_GROUPS,
    setup=[{"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "foo-controller"}}},
           {"verb": "create", "resource": "secrets", "body": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "bar-controller"}}}])

cid = "cedar-legacy-impersonate-oidc-prefix"
add("legacy", cid, "impersonate: a proxy group may impersonate only users with the oidc: prefix; groups get no policy (SubjectAccessReview only, impersonation is not an admission write)",
    [AUTHZ + "'oidc-front-proxy group members can impersonate users with the oidc: prefix'", AUTHZ + "'... cannot impersonate users without the oidc: prefix'",
     AUTHZ + "'... cannot impersonate groups with the oidc: prefix'", GS + ":665 'Prefix matching'"],
    f'''
permit(principal is k8s::User, action == k8s::Action::"impersonate", resource is authentication::ImpersonatedUser)
when {{ principal.username == "{u(cid)}" && principal.groups.contains("oidc-front-proxy") && resource has name && resource.name like "oidc:*" }};''',
    [sar("impersonate", "Allow", resource="users", name="oidc:user-1") | {"cluster_scoped": True},
     sar("impersonate", "NoOpinion", resource="users", name="user-1") | {"cluster_scoped": True},
     sar("impersonate", "NoOpinion", resource="groups", name="oidc:group-1") | {"cluster_scoped": True},
     sar("impersonate", "NoOpinion", resource="users", name="oidc:user-1") | {"cluster_scoped": True, "groups": [], "title": "without the proxy group"}],
    groups=["oidc-front-proxy"])

# ============================================================ reads: get, list, watch with selectors
# A read is answered without conditions (KEP v1.38: nothing evaluates conditions for it). What partial evaluation
# leaves open is answered by a SymCC check that every object the selectors can match is authorized
# (docs/reads/READS_PLAN.md R-3). Allow: the selected objects are all allowed. Deny: a forbid may apply to a
# selected object (also if the solver cannot tell). NoOpinion: not provably allowed, no forbid applies: RBAC decides.
# The decision is the same in every profile: the feature gate and the enforcer do not touch reads.
K8S_READS = "docs/reads/READS_PLAN.md R-3; k8s v1.38.0-rc.0 pkg/controlplane/apiserver/config.go:299-326 (reads are not classified conditional)"
READ_ACTIONS = 'action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"]'
LABELS = "resource.stored.v1.metadata.labels"


def lbl(key, operator, *values):
    return {"key": key, "operator": operator, **({"values": list(values)} if values else {})}


def read(verb, outcome, label=None, field=None, name=None, cluster=False, **kw):
    s = {"verb": verb, **CM, "expect": {"outcome": outcome}}
    if label:
        s["label_selector"] = label
    if field:
        s["field_selector"] = field
    if name:
        s["name"] = name
    if cluster:
        s["cluster_scoped"] = True
    s.update(kw)
    return s


def rsar(verb, decision, labels=None, fields=None, name=None, cluster=False, **kw):
    s = sar(verb, decision, labels=labels, fields=fields, name=name)
    if cluster:
        s["cluster_scoped"] = True
    s.update(kw)
    return s


cid = "cedar-read-subset-holds"
add("reads", cid, "list and watch: allowed when every object the selector can match is allowed by a permit; a wider selector, or none, is not",
    [K8S_READS, "KEP-5681 Appendix B (every object returned must be authorized)"],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.tier && {LABELS}.tier == "a" }};''',
    [rsar("list", "Allow", labels=[lbl("tier", "In", "a")]),
     rsar("list", "NoOpinion"),
     rsar("list", "NoOpinion", labels=[lbl("tier", "In", "a", "b")]),
     rsar("watch", "Allow", labels=[lbl("tier", "In", "a")]),
     rsar("watch", "NoOpinion"),
     read("list", "allowed", label="tier=a"),
     read("list", "forbidden"),
     read("list", "forbidden", label="tier in (a,b)"),
     read("watch", "allowed", label="tier=a"),
     read("watch", "forbidden")])

cid = "cedar-read-forbid-overlap"
add("reads", cid, "list: a forbid that may apply to a selected object denies the read; a selector that excludes the forbidden objects removes the overlap",
    [K8S_READS],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.restricted && {LABELS}.restricted == "yes" }};''',
    [rsar("list", "Deny"),
     rsar("list", "Deny", labels=[lbl("restricted", "In", "yes", "no")]),
     rsar("list", "Allow", labels=[lbl("restricted", "NotIn", "yes")]),
     rsar("list", "Allow", labels=[lbl("restricted", "DoesNotExist")]),
     rsar("list", "Allow", labels=[lbl("restricted", "In", "no")]),
     read("list", "forbidden"),
     read("list", "forbidden", label="restricted in (yes,no)"),
     read("list", "allowed", label="restricted!=yes"),
     read("list", "allowed", label="!restricted"),
     read("watch", "forbidden"),
     read("watch", "allowed", label="restricted=no")])

cid = "cedar-read-no-opinion-falls-through-to-rbac"
add("reads", cid, "list: not provably allowed and no forbid applies is NoOpinion, so RBAC decides; the policies still allow what they can prove",
    [K8S_READS],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.tier && {LABELS}.tier == "a" }};''',
    [rsar("list", "Allow", labels=[lbl("tier", "In", "a", "b")], title="the webhook says NoOpinion (the read is not provably allowed, no forbid applies); RBAC allows"),
     read("list", "allowed", label="tier in (a,b)"),
     read("list", "allowed", label="tier=a"),
     read("list", "allowed")],
    setup=rbac(cid, u(cid), ["list", "watch"], ["configmaps"]))

cid = "cedar-read-deny-beats-rbac"
add("reads", cid, "list: a forbid that may apply to a selected object is a Deny, which RBAC cannot overrule",
    [K8S_READS],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.restricted && {LABELS}.restricted == "yes" }};''',
    [rsar("list", "Deny"),
     read("list", "forbidden"),
     read("list", "allowed", label="restricted!=yes")],
    setup=rbac(cid, u(cid), ["list", "watch"], ["configmaps"]))

cid = "cedar-read-all-namespaces-is-unknown-not-absent"
add("reads", cid, "list over all namespaces: namespace \"\" means every namespace, so a forbid on one namespace applies unless the selector excludes it",
    [K8S_READS, "types.go:107-109 (namespace \"\" means all)"],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has namespace && resource.namespace == "kube-system" }};''',
    [rsar("list", "Allow"),
     rsar("list", "Deny", cluster=True),
     rsar("list", "Allow", cluster=True, fields=[lbl("metadata.namespace", "NotIn", "kube-system")]),
     rsar("list", "Allow", cluster=True, fields=[lbl("metadata.namespace", "In", "e2e-ns")]),
     read("list", "allowed"),
     read("list", "forbidden", cluster=True),
     read("list", "allowed", cluster=True, field="metadata.namespace!=kube-system"),
     read("list", "allowed", namespace="kube-public"),
     read("list", "forbidden", namespace="kube-system")])

cid = "cedar-read-name-from-the-field-selector"
add("reads", cid, "list: a field selector on metadata.name names the object; without it the name is unknown",
    [K8S_READS, "requestinfo.go:246-249 (an exact metadata.name selector sets the name)"],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name == "web" }};''',
    [rsar("list", "Allow", name="web"),
     rsar("list", "Allow", fields=[lbl("metadata.name", "In", "web")]),
     rsar("list", "NoOpinion", fields=[lbl("metadata.name", "In", "web", "db")]),
     rsar("list", "NoOpinion"),
     read("list", "allowed", field="metadata.name=web"),
     read("list", "forbidden"),
     read("get", "allowed", name="web"),
     read("get", "forbidden", name="db")],
    setup=[admin_create("web")])

cid = "cedar-read-get-is-decided-without-selectors"
add("reads", cid, "get: the name is in the URL; a policy on the name decides it, a policy on the stored object cannot be proven for one name",
    [K8S_READS, "requestinfo.go:88 (get has no selectors)"],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" }};
forbid(principal is k8s::User, action == k8s::Action::"get", resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has name && resource.name == "locked" }};''',
    [rsar("get", "Deny", name="locked"),
     rsar("get", "Allow", name="open"),
     read("get", "forbidden", name="locked"),
     read("get", "allowed", name="open"),
     read("list", "allowed")],
    setup=[admin_create("locked"), admin_create("open")])

cid = "cedar-read-opt-in-gets-no-conditions"
add("reads", cid, "SelfSubjectAccessReview that handles conditions: a read still gets an unconditional decision, never a conditionalDecision",
    [K8S_READS, "kep.md:217-221 and 4898-4903 (conditions on reads are not part of this KEP)"],
    f'''
permit(principal is k8s::User, {READ_ACTIONS}, resource is core::ConfigMap)
when {{ principal.username == "{u(cid)}" && resource has stored.v1.metadata.labels.tier && {LABELS}.tier == "a" }};''',
    [rsar("list", "Allow", labels=[lbl("tier", "In", "a")], endpoint="SelfSubjectAccessReview"),
     rsar("list", "NoOpinion", endpoint="SelfSubjectAccessReview"),
     rsar("get", "NoOpinion", name="x", endpoint="SelfSubjectAccessReview")])

# ============================================================ skipped, with the reason
READ = ("read request over a type the end-to-end schema does not describe (pods, nodes, secrets with these labels): the shape is covered by the "
        "cedar-read-* cases (docs/reads/READS_PLAN.md section 5), the policy itself by the solver tests of crates/symcc")
NONRESOURCE = "non-resource request (a URL path, not a resource): not implemented in this item, which covers reads of resources (docs/reads/READS_PLAN.md 1.3)"
CEL = "CEL-specific: no in-process CEL path in this milestone (PLAN.md D-4); Cedar conditions are Cedar residuals (D-3)"
skip("skip-k8s-cel-variants-in-process", "variant in-process-eval-only of every celConditionalAuthorizerVariants case (conditions of type authorizer.kubernetes.io/cel evaluated by the API server)",
     [CT + "1702-1730 celConditionalAuthorizerVariants", CT + "1713"], CEL + "; Cedar conditions have their own type and always go to the webhook (the using-webhook-only variant is the one adapted)")
skip("skip-k8s-cel-variants-fallback", "variant if-in-process-fails-call-webhook of every celConditionalAuthorizerVariants case (in-tree CEL fails, the webhook evaluates)",
     [CT + "1702-1730 celConditionalAuthorizerVariants", CT + "1718"], CEL + "; needs conditions of the built-in CEL type")
skip("skip-k8s-hpa-v2-metrics-list", "hpa v2 cpu utilization: the condition iterates spec.metrics (metrics.exists(...))", [K8S + "hpa_conversion_test.go:84", K8S + "hpa_conversion_test.go:299-325 hpaCPUUtilizationDecision"],
     "Cedar has no loops over lists (spike R-9; list typing is D-14, open); the version-selection part is adapted in cedar-hpa-version-specific-policies with a scalar v2 field")
skip("skip-k8s-cel-compound-authorization-allow", "cel authorizer compound authorization - allow", [CT + "839"], CEL + "; the condition calls the CEL authorizer() library, evaluated in-process only")
skip("skip-k8s-cel-compound-authorization-deny", "cel authorizer compound authorization - deny", [CT + "857"], CEL + "; in-process only")
skip("skip-k8s-cel-namespaceobject-positive", "cel namespaceObject - positive match", [CT + "877"], CEL + "; namespaceObject exists only in the in-process CEL evaluator, AdmissionRequest has no namespace object, and D-5 excludes it")
skip("skip-k8s-cel-namespaceobject-negative", "cel namespaceObject - negative match", [CT + "901"], CEL + "; as above")
skip("skip-k8s-cel-noopinion-overrides-allow", "cel noopinion overrides allow", [CT + "616"],
     "not expressible: Cedar has no NoOpinion-effect policies, so a Cedar ConditionsMap never has NoOpinion conditions (PLAN.md 3.2); the NoOpinion precedence is covered by the self-test case st-conditional-noopinion-overrides-allow")
skip("skip-k8s-fold-down-get-deny", "fold down for non-admission verb (GET configmap): conditional with deny condition folds to deny", [CT + "1340"], "this authorizer returns no conditions for a read, so there is nothing to fold (cedar-read-opt-in-gets-no-conditions pins that); the fold-down itself is covered by the self-test case st-fold-down-get-with-deny-condition-is-forbidden")
skip("skip-k8s-fold-down-get-noopinion", "fold down for non-admission verb (GET configmap): without deny folds to no-opinion, RBAC allows", [CT + "1363"], "this authorizer returns no conditions for a read, so there is nothing to fold (cedar-read-no-opinion-falls-through-to-rbac is the Cedar side); covered by st-fold-down-get-without-deny-falls-through-to-rbac")
skip("skip-k8s-update-to-create-allow", "update-to-create conditional allow by label (and the two sibling cases)", [CT + "662", CT + "717", CT + "768"],
     "commented out at the tag (TODO(luxas): update/patch to create conditions); the v1.38 behaviour (conditional create is denied) is pinned by cedar-update-to-create-conditional-create-is-denied")
skip("skip-legacy-admin-get", "admin can't do anything on the get verb, as they are forbidden to get in the supersecret namespace", [AUTHZ + "'admin can't do anything on the get verb ...'"],
     READ + "; the write part of the same policies is cedar-legacy-admin-writes")
skip("skip-legacy-namespace-label-create", "serviceaccount can create pods in its own namespace, if the namespace has the label", [AUTHZ + "case 4"],
     "needs the namespace object (resource.namespaceMetadata), which v1.38 does not send (D-5); the namespace part is in cedar-legacy-serviceaccount-own-namespace")
for n, title in ((1, "anonymous user can get openapi v2"), (2, "anonymous user can get openapi v3"), (3, "anonymous user cannot get other paths"), (4, "anonymous user cannot get any path")):
    skip(f"skip-legacy-nonresource-{n}", title, [AUTHZ + f"'{title}'"], NONRESOURCE)
for n, title in ((1, "a node can only get its own node object"), (2, "a node cannot get other nodes"),
                 (3, "node-1 can watch its own pods cluster-wide, except in the supersecret namespace"), (4, "node-1 cannot watch all pods cluster-wide"),
                 (5, "node-1 cannot watch pods cluster-wide when spec.nodeName is either node-1 or node-2"),
                 (6, "lucas should not be able to get pods in all namespaces"), (7, "singleitemwatch can watch pod bar in the foo namespace"),
                 (8, "singleitemwatch cannot get pod bar in the foo namespace"), (9, "contour can list secrets cluster-wide ... correct labels"),
                 (10, "contour cannot list istio's secrets cluster-wide"), (11, "contour cannot list secrets cluster-wide, if confidential secrets could match"),
                 (12, "contour cannot list secrets cluster-wide, if confidential or supersecret secrets could match (clearancelevel omitted)"),
                 (13, "oidc:foo can watch public secrets cluster-wide, except in the supersecret namespace")):
    skip(f"skip-legacy-read-{n}", title, [AUTHZ + f"'{title}'"], READ + " (label and field selectors)")
for n, title in ((4, "... can constrained impersonate users with the oidc: prefix"),
                 (5, "... cannot constrained impersonate users without the oidc: prefix"), (6, "... can constrained impersonate groups ... when the impersonated user also has the oidc: prefix")):
    skip(f"skip-legacy-impersonate-{n}", title, [AUTHZ + f"'{title}'"],
         "constrained impersonation (KEP-5284, verbs impersonate-on:*) is 'Later' in PLAN.md and needs its own context (the impersonated principal), which the schema does not have; plain impersonate is covered by cedar-legacy-impersonate-oidc-prefix")
skip("skip-legacy-getting-started-readers", "allowing two subjects to get, list and watch pods and deployments", [GS + ":258"], READ)
skip("skip-legacy-getting-started-readonly-connect", "readonly Role vs pods/exec connect", [GS + ":438 (connect part)", GS + ":970 'Restricting a connect request'"],
     "CONNECT (pods/exec, nodes/proxy) needs a running pod or the kubelet proxy, and connect is dropped from the first schema build (PLAN.md section 4, src/schema/connect.rs)")
skip("skip-legacy-getting-started-node-agent", "using principal data for restricting authorized resources (node agent gets its node)", [GS + ":596"], READ)
skip("skip-legacy-getting-started-namespace-metadata", "utilizing namespace metadata for write requests (DRA adminAccess)", [GS + ":1085"],
     "needs the namespace object (D-5) and loops over a list (pseudo-code in the guide)")
skip("skip-legacy-getting-started-selectors", "label and field selectors for reads", [GS + ":1148"], READ)
skip("skip-legacy-getting-started-constrained-impersonation", "constraining impersonation", [GS + ":1143", LEG + "docs/impersonation.md"], "constrained impersonation is 'Later' (PLAN.md)")

os.makedirs(POL, exist_ok=True)
for f in os.listdir(POL):
    if f.endswith(".cedar"):
        os.remove(os.path.join(POL, f))
for cid, text in policies.items():
    with open(os.path.join(POL, cid + ".cedar"), "w") as f:
        f.write(f"// Policies of the e2e case {cid} (e2e/cases/cedar). Generated by e2e/harness/gen_cedar_cases.py.\n" + text)
for name, cases in groups.items():
    with open(os.path.join(OUT, name + ".json"), "w") as f:
        json.dump({"cases": cases}, f, indent=1)
        f.write("\n")
n = sum(len(c) for c in groups.values())
print(f"{n} cases ({n - len(groups['skipped'])} pending-on-webhook, {len(groups['skipped'])} skipped), {len(policies)} policy files")
