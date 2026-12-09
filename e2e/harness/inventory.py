#!/usr/bin/env python3
"""The inventory: every earlier test of this repository and every Kubernetes conditional
authorization integration test case, mapped to harness cases.

  inventory.py check      every referenced case id exists, every Cedar case is referenced
  inventory.py markdown   print the tables for e2e/README.md (between the INVENTORY markers)
  inventory.py update     rewrite the tables in e2e/README.md

A row: (source, test name, Cedar adaptation, Cedar case ids, self-test case ids). Cedar case ids
that are skip-* are skipped cases (their reason is in cases/cedar/skipped.json).
"""

import glob
import json
import os
import sys

E2E = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
TAG = "v1.38.0-rc.0"
CT = "conditionalauthorization_test.go"
CRD = "crd_conversion_test.go"
HPA = "hpa_conversion_test.go"
VAP = "vap_ordering_test.go"
AZ = "authorizer.rs"
GS = "docs/legacy/GETTING_STARTED.md"

# ---------------------------------------------------------------- (b) Kubernetes, test/integration/apiserver/conditionalauthorization at the tag
K8S = [
    (f"{CT}:70", "TestConditionalAuthorizationEnabled (gate on, enforcer on)", "profile `active` (default) for every case", [], ["profile:active"]),
    (f"{CT}:77", "TestConditionalAuthorizationDisabled (gate off)", "profile `gate-off`: `expect_inactive` outcomes, no AuthorizationConditionsReview", [], ["profile:gate-off"]),
    (f"{CT}:86", "TestConditionalAuthorizationEnforcerDisabled (plugin off)", "profile `enforcer-off`", [], ["profile:enforcer-off"]),
    (f"{CT}:229", "unconditional allow from webhook", "permit on authorization-time attributes: Allow", ["cedar-permit-is-allow"], ["st-unconditional-allow-create"]),
    (f"{CT}:245", "unconditional deny from webhook", "matching forbid: Deny, even with a permit and RBAC", ["cedar-forbid-is-deny"], ["st-unconditional-deny-create"]),
    (f"{CT}:261", "webhook no-opinion falls through to RBAC allow", "no policy: NoOpinion, RBAC decides (with and without a rule)",
     ["cedar-no-policy-falls-through-to-rbac", "cedar-no-policy-without-rbac-is-forbidden"], ["st-noopinion-falls-through-to-rbac-allow", "st-noopinion-without-rbac-is-forbidden"]),
    (f"{CT}:288", "conditional allow - condition evaluates to allow", "permit residual on request data, true at admission", ["cedar-request-data-condition", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-allow-always-true"]),
    (f"{CT}:316", "conditional deny - condition evaluates to deny", "forbid residual true at admission beats a permit", ["cedar-forbid-label-overrides-permit", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-deny-overrides-allow"]),
    (f"{CT}:349", "conditional no-opinion falls through to RBAC allow", "Cedar has no NoOpinion effect: the related Allow-only map before an RBAC Allow (answered Allow, never evaluated); the original NoOpinion-only map is in the self-test",
     ["cedar-false-permit-with-rbac-is-allowed", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-noopinion-only-folds-to-noopinion", "st-conditional-noopinion-falls-through-to-rbac"]),
    (f"{CT}:388", "cel allow by name pattern", "`resource.name like \"safe-*\"` on create: name unknown, decided at admission", ["cedar-name-on-create-decided-at-admission", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-allow-by-name-prefix"]),
    (f"{CT}:414", "cel deny by name pattern mismatch", "same policy, unsafe- name forbidden", ["cedar-name-on-create-decided-at-admission", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-allow-by-name-prefix", "st-conditional-allow-no-match-falls-through-to-rbac"]),
    (f"{CT}:439", "cel deny by label overrides allow", "forbid on a request label beats permit", ["cedar-forbid-label-overrides-permit", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-deny-overrides-allow"]),
    (f"{CT}:477", "cel allow by data content", "permit on data.approved == yes", ["cedar-request-data-condition", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-allow-by-data"]),
    (f"{CT}:506", "cel deny by data content missing", "same policy, approved=no and missing are forbidden", ["cedar-request-data-condition", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-allow-by-data"]),
    (f"{CT}:534", "cel operation-aware deny update", "Cedar sees the verb at authorization: an update forbid is an unconditional Deny; create stays conditional",
     ["cedar-update-is-deny-at-authorization", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-update-operation-aware"]),
    (f"{CT}:576", "cel deny overrides allow and noopinion", "Cedar has no NoOpinion effect: forbid residual with permit, and a forbid-only map",
     ["cedar-forbid-label-overrides-permit", "cedar-forbid-only-conditional-deny-survives", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-deny-overrides-allow-and-noopinion"]),
    (f"{CT}:616", "cel noopinion overrides allow", "not expressible in Cedar (no NoOpinion-effect policies)", ["skip-k8s-cel-noopinion-overrides-allow", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-conditional-noopinion-overrides-allow"]),
    (f"{CT}:662,717,768", "update-to-create (3 cases, commented out at the tag)", "the v1.38 behaviour: a conditional create behind an update is denied",
     ["cedar-update-to-create-conditional-create-is-denied", "skip-k8s-update-to-create-allow", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-update-to-create-conditional-create-is-denied", "st-update-to-create-unconditional-create-is-allowed"]),
    (f"{CT}:839", "cel authorizer compound authorization - allow", "CEL authorizer() library, in-process only", ["skip-k8s-cel-compound-authorization-allow"], []),
    (f"{CT}:857", "cel authorizer compound authorization - deny", "as above", ["skip-k8s-cel-compound-authorization-deny"], []),
    (f"{CT}:877", "cel namespaceObject - positive match", "in-process CEL only; no namespace object (D-5)", ["skip-k8s-cel-namespaceobject-positive"], []),
    (f"{CT}:901", "cel namespaceObject - negative match", "as above", ["skip-k8s-cel-namespaceobject-negative"], []),
    (f"{CT}:957-1003", "webhookEvaluations per case and the run-total AuthorizationConditionsReview count", "`acr_reviews` per step (needs GET /debug/counters) and `run-total-conditions-reviews`",
     [], ["acr_reviews", "run-total-conditions-reviews"]),
    (f"{CT}:1010, {VAP}:123", "ValidatingAdmissionPolicy runs before the AuthorizationConditionsEnforcer: policy rejects before conditions are evaluated",
     "VAP rejects (422) with no conditions review", ["cedar-vap-runs-before-conditions-enforcer"], ["st-vap-runs-before-conditions-enforcer"]),
    (f"{VAP}:137", "conditions are evaluated after the policy admits", "same case, second step", ["cedar-vap-runs-before-conditions-enforcer"], ["st-vap-runs-before-conditions-enforcer"]),
    (f"{CT}:1015,1600 x conditional user", "unsafe delete requires an unconditional decision: readable object, conditional user", "guard refuses (dryRun and real)",
     ["cedar-unsafe-delete-conditional-is-refused"], ["st-unsafe-delete-conditional-is-refused"]),
    (f"{CT}:1600 x unconditional user", "unsafe delete: readable object, unconditional user", "reaches the corrupt-object deleter: 409",
     ["cedar-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter"], ["st-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter"]),
    (f"{CT}:1608 x conditional user", "unsafe delete: unreadable (corrupt) object, conditional user", "corrupt value written with etcdctl; guard refuses, the key stays",
     ["cedar-unsafe-delete-unreadable-conditional-is-refused"], ["st-unsafe-delete-unreadable-conditional-is-refused"]),
    (f"{CT}:1608 x unconditional user", "unsafe delete: unreadable (corrupt) object, unconditional user", "succeeds; the key is gone after the real delete, kept by the dry run",
     ["cedar-unsafe-delete-unreadable-unconditional-succeeds"], ["st-unsafe-delete-unreadable-unconditional-succeeds"]),
    (f"{CT}:1210", "review endpoints: conditional allow (SAR, SSAR, LSAR x conditional/unconditional client)", "permit residual",
     ["cedar-review-endpoints-conditional-allow"], ["st-review-endpoints-conditional-allow", "st-fold-down-allow-condition-for-unaware-client"]),
    (f"{CT}:1221", "review endpoints: unconditional allow", "permit", ["cedar-review-endpoints-unconditional-allow"], ["st-review-endpoints-unconditional-allow", "st-fold-down-unconditional-decisions-unchanged"]),
    (f"{CT}:1236", "review endpoints: unconditional deny", "forbid", ["cedar-review-endpoints-unconditional-deny"], ["st-review-endpoints-unconditional-deny", "st-fold-down-unconditional-decisions-unchanged"]),
    (f"{CT}:1251", "review endpoints: conditional deny", "forbid residual", ["cedar-review-endpoints-conditional-deny"], ["st-review-endpoints-conditional-deny", "st-fold-down-deny-condition-for-unaware-client"]),
    (f"{CT}:1340", "fold down for GET: conditional with deny condition folds to deny", "read request", ["skip-k8s-fold-down-get-deny"], ["st-fold-down-get-with-deny-condition-is-forbidden"]),
    (f"{CT}:1363", "fold down for GET: without deny folds to no-opinion, RBAC allows", "read request", ["skip-k8s-fold-down-get-noopinion"], ["st-fold-down-get-without-deny-falls-through-to-rbac"]),
    (f"{CT}:1450", "fold down for SubjectAccessReview create: fold to deny, no RBAC", "forbid residual on the SAR body", ["cedar-fold-down-subjectaccessreview-create-deny-no-rbac"], ["st-fold-down-subjectaccessreview-create-deny-no-rbac"]),
    (f"{CT}:1462", "fold to deny, RBAC allows SAR creates", "as above with RBAC", ["cedar-fold-down-subjectaccessreview-create-deny-with-rbac"], ["st-fold-down-subjectaccessreview-create-deny-with-rbac"]),
    (f"{CT}:1484", "fold to no-opinion, no RBAC", "permit residual", ["cedar-fold-down-subjectaccessreview-create-noopinion-no-rbac"], ["st-fold-down-subjectaccessreview-create-noopinion-no-rbac"]),
    (f"{CT}:1496", "fold to no-opinion, RBAC allows SAR creates", "permit residual with RBAC", ["cedar-fold-down-subjectaccessreview-create-noopinion-with-rbac"], ["st-fold-down-subjectaccessreview-create-noopinion-with-rbac"]),
] + [
    (f"{CRD}:{line}", name, "policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new)", ["cedar-crd-version-specific-policies", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"], ["st-crd-version-specific-conditions"])
    for line, name in ((190, "crd v1 replicas - create allowed"), (221, "crd v1 replicas - create denied"), (251, "crd v2 replicas.max - create allowed"), (284, "crd v2 replicas.max - create denied"),
                       (316, "crd v1 replicas - update allowed"), (354, "crd v1 replicas - update denied"), (391, "crd v2 replicas.max - update allowed"), (435, "crd v2 replicas.max - update denied"))
] + [
    (f"{HPA}:{line}", name, "policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible)", ["cedar-hpa-version-specific-policies", "skip-k8s-hpa-v2-metrics-list", "skip-k8s-cel-variants-in-process", "skip-k8s-cel-variants-fallback"],
     ["st-hpa-version-specific-conditions"] if "update" not in name else ["st-hpa-update-checks-old-and-new-object"])
    for line, name in ((39, "hpa v1 cpu utilization - allow"), (62, "hpa v1 cpu utilization - deny"), (84, "hpa v2 cpu utilization - allow"), (118, "hpa v2 cpu utilization - deny"),
                       (151, "hpa v1 cpu utilization - update allowed"), (181, "hpa v1 cpu utilization - update denied"), (210, "hpa v2 cpu utilization - update allowed"), (251, "hpa v2 cpu utilization - update denied"))
]

# ---------------------------------------------------------------- (a) this repository before the rebuild (legacy-pre-1.38 == main, c1ce0f6)
LEGACY = [
    ("localdev/mount/e2e.cedar:1-10, demo/secret.yaml", "manual kind e2e (Makefile `kind`): default ServiceAccount creates a Secret of type crossplane.io/connection-secret; demo/secret.yaml (type ...secret1) must be denied",
     "conditional permit on request.v1.type", ["cedar-legacy-localdev-serviceaccount-secret-type"], []),
    ("localdev/mount/e2e.cedar:15-22", "manual kind e2e: any principal may create selfsubjectaccessreviews", "permit; decided by the cedar authorizer", ["cedar-legacy-localdev-selfsubjectaccessreview"], []),
] + [
    (f"src/cedar_authorizer/{AZ}:{line}", name, adaptation, cases, [])
    for line, name, adaptation, cases in (
        (792, "superadmin can do anything on any verb", "Verb::Any becomes create, update, delete; also in the forbidden namespace", ["cedar-legacy-superadmin-writes"]),
        (800, "admin can't do anything on any verb (forbid in supersecret)", "writes; the forbid is now Deny (was NoOpinion)", ["cedar-legacy-admin-writes"]),
        (808, "admin can't do anything on the get verb", "read", ["skip-legacy-admin-get"]),
        (816, "serviceaccount can create pods in its own namespace, if the namespace has the label", "own-namespace part adapted; label part needs the namespace object (D-5)",
         ["cedar-legacy-serviceaccount-own-namespace", "skip-legacy-namespace-label-create"]),
        (837, "serviceaccount cannot create pods in another namespace", "NoOpinion", ["cedar-legacy-serviceaccount-own-namespace"]),
        (845, "serviceaccount cannot create pods in the supersecret namespace", "forbid: Deny (was NoOpinion)", ["cedar-legacy-serviceaccount-own-namespace"]),
        (853, "anonymous user can get openapi v2", "non-resource read", ["skip-legacy-nonresource-1"]),
        (857, "anonymous user can get openapi v3", "non-resource read", ["skip-legacy-nonresource-2"]),
        (861, "anonymous user cannot get other paths", "non-resource read", ["skip-legacy-nonresource-3"]),
        (865, "anonymous user cannot get any path", "non-resource read", ["skip-legacy-nonresource-4"]),
        (869, "a node can only get its own node object", "read", ["skip-legacy-read-1"]),
        (877, "a node cannot get other nodes", "read", ["skip-legacy-read-2"]),
        (885, "node-1 can watch its own pods cluster-wide, except in the supersecret namespace", "read with selectors", ["skip-legacy-read-3"]),
        (898, "node-1 cannot watch all pods cluster-wide", "read", ["skip-legacy-read-4"]),
        (908, "node-1 cannot watch pods when spec.nodeName is either node-1 or node-2", "read", ["skip-legacy-read-5"]),
        (921, "lucas can get pods in the notinstorage namespace", "adapted to writes in the group's namespace", ["cedar-legacy-group-namespace-scope"]),
        (930, "lucas should not be able to get pods in all namespaces", "read", ["skip-legacy-read-6"]),
        (939, "apiGroup='*' literal never matches", "adapted to create", ["cedar-legacy-explicit-wildcard-never-matches"]),
        (948, "apiGroup omitted matches every group", "adapted to create", ["cedar-legacy-explicit-wildcard-never-matches"]),
        (957, "singleitemwatch can watch pod bar in the foo namespace", "read", ["skip-legacy-read-7"]),
        (971, "singleitemwatch cannot get pod bar", "read", ["skip-legacy-read-8"]),
        (985, "contour can list secrets cluster-wide if the secret has the correct labels", "read with selectors", ["skip-legacy-read-9"]),
        (1000, "contour cannot list istio's secrets cluster-wide", "read", ["skip-legacy-read-10"]),
        (1015, "contour cannot list secrets if confidential secrets could match", "read", ["skip-legacy-read-11"]),
        (1030, "contour cannot list secrets if confidential or supersecret could match", "read", ["skip-legacy-read-12"]),
        (1044, "oidc:foo can watch public secrets cluster-wide", "read", ["skip-legacy-read-13"]),
        (1061, "oidc-front-proxy can impersonate users with the oidc: prefix", "impersonate SubjectAccessReview: Allow", ["cedar-legacy-impersonate-oidc-prefix"]),
        (1070, "oidc-front-proxy cannot impersonate users without the prefix", "NoOpinion", ["cedar-legacy-impersonate-oidc-prefix"]),
        (1079, "oidc-front-proxy cannot impersonate groups with the prefix", "NoOpinion (no group policy)", ["cedar-legacy-impersonate-oidc-prefix"]),
        (1088, "oidc-front-proxy can constrained impersonate users with the prefix", "constrained impersonate", ["skip-legacy-impersonate-4"]),
        (1097, "oidc-front-proxy cannot constrained impersonate users without the prefix", "constrained impersonate", ["skip-legacy-impersonate-5"]),
        (1106, "oidc-front-proxy can constrained impersonate groups when the user has the prefix", "constrained impersonate", ["skip-legacy-impersonate-6"]))
] + [
    (f"{GS}:{line}", name, adaptation, cases, [])
    for line, name, adaptation, cases in (
        (258, "two subjects get, list, watch pods and deployments", "read", ["skip-legacy-getting-started-readers"]),
        (332, "wildcards and the cluster-admin Role", "group with every write", ["cedar-legacy-cluster-admin-group", "cedar-legacy-explicit-wildcard-never-matches"]),
        (389, "scoping authorizations to a namespace", "writes in listed namespaces only", ["cedar-legacy-group-namespace-scope"]),
        (438, "subresources: autoscaler updates */scale; pods/exec via get", "deployments/scale with the Scale object; connect skipped",
         ["cedar-legacy-scale-subresource-replicas", "skip-legacy-getting-started-readonly-connect"]),
        (553, "principal UID or extra (MFA delete)", "Impersonate-Extra header", ["cedar-legacy-extra-mfa-delete", "cedar-legacy-extra-mfa-missing"]),
        (596, "principal data restricts resources (node agent gets its node)", "read", ["skip-legacy-getting-started-node-agent"]),
        (629, "ANDed principal constraints (oncall deletes)", "delete with two groups", ["cedar-legacy-anded-groups-delete"]),
        (665, "prefix matching for impersonation", "impersonate SubjectAccessReview", ["cedar-legacy-impersonate-oidc-prefix"]),
        (837, "only allowing a certain storage class (PVC create, update, delete)", "request and stored conditions", ["cedar-legacy-pvc-storage-class"]),
        (940, "restricting a subresource write (scale <= 50)", "Scale request object", ["cedar-legacy-scale-subresource-replicas"]),
        (970, "restricting a connect request (nodes/proxy)", "connect", ["skip-legacy-getting-started-readonly-connect"]),
        (1005, "restricting a name on a create (foo-controller Secret)", "name decided at admission on create, known on update/delete", ["cedar-legacy-secret-name-on-create"]),
        (1085, "namespace metadata for write requests (DRA adminAccess)", "namespace object", ["skip-legacy-getting-started-namespace-metadata"]),
        (1143, "constraining impersonation (and docs/legacy/impersonation.md)", "constrained impersonation", ["skip-legacy-getting-started-constrained-impersonation"]),
        (1148, "label and field selectors for reads", "read", ["skip-legacy-getting-started-selectors"]))
]

# Cases that pin semantics from the task brief or PLAN.md and have no single source test.
EXTRA = {
    "cedar-forbid-error-at-authorization-is-deny": "brief: an erroring forbid fails closed to Deny (phase 1); depends on D-2",
    "cedar-forbid-error-at-admission-is-deny": "brief: an erroring forbid fails closed to Deny (phase 2); depends on D-2",
    "cedar-permit-error-never-allows": "brief: an erroring permit never allows (phase 1)",
    "cedar-permit-error-at-admission-never-allows": "brief: an erroring permit never allows (phase 2)",
    "cedar-update-stored-object-condition": "brief: a stored-object condition is decided at admission",
    "cedar-update-request-object-condition": "brief: a request-object condition is decided at admission",
    "cedar-patch-is-in-the-update-group": "brief: patch; PLAN.md D-13",
    "cedar-delete-stored-object-condition": "brief: delete",
    "cedar-delete-request-is-absent": "PLAN.md 1.3: request absent on delete",
    "cedar-create-stored-is-absent": "PLAN.md 1.3: stored absent on create",
    "cedar-deletecollection-is-in-the-delete-group": "brief: deletecollection; kep.md:3451-3460; D-9, D-13",
    "cedar-name-known-for-update-and-delete": "PLAN.md 1.3: name known for update and delete",
    "cedar-create-on-subresource-name-known": "PLAN.md 1.3: name known for create on a subresource (the contrast to create without one)",
    "cedar-deletecollection-name-unknown": "PLAN.md 1.3, D-9: name unknown for deletecollection",
    "cedar-webhook-down-fails-closed": "PLAN.md stage 6: webhook down",
    "cedar-limits-too-many-permit-conditions-fails-closed-to-noopinion": "PLAN.md stage 6: limits (MaxConditionsPerMap)",
    "cedar-limits-too-many-conditions-with-a-forbid-fails-closed-to-deny": "PLAN.md stage 6: limits, with a Deny condition",
    "cedar-invalid-object-permit-fails-closed": "PLAN.md stage 6: invalid object",
    "cedar-invalid-object-forbid-fails-closed-to-deny": "PLAN.md stage 6: invalid object, with a forbid",
    "cedar-read-subset-holds": "docs/reads/READS_PLAN.md R-3: a read is allowed iff every object the selectors can match is allowed",
    "cedar-read-forbid-overlap": "docs/reads/READS_PLAN.md R-3: a forbid that may apply to a selected object is a Deny",
    "cedar-read-no-opinion-falls-through-to-rbac": "docs/reads/READS_PLAN.md R-3: not provably allowed, no forbid: NoOpinion",
    "cedar-read-deny-beats-rbac": "docs/reads/READS_PLAN.md R-3: a Deny of a read cannot be overruled by RBAC",
    "cedar-read-all-namespaces-is-unknown-not-absent": "docs/reads/READS_PLAN.md R-5: namespace \"\" on a read is all namespaces (unknown, not absent)",
    "cedar-read-name-from-the-field-selector": "docs/reads/READS_PLAN.md R-5: requestinfo.go:246 puts an exact metadata.name selector into the name",
    "cedar-read-get-is-decided-without-selectors": "docs/reads/READS_PLAN.md R-3: get has no selectors; the name is the scope",
    "cedar-read-opt-in-gets-no-conditions": "KEP-5681 kep.md:217-221, 4898-4903: a read gets no conditions, also for a client that handles them",
}

OUT_OF_SCOPE = [
    ("k8s test/e2e, test/e2e_node at the tag", "no conditional authorization test exists there (`grep -rl 'ConditionalAuthorization\\|AuthorizationConditions' test/e2e test/e2e_node` is empty)"),
    ("k8s review branch impl-conditional-authz-review (f6cd4fe), same directory", "same five files; conditionalauthorization_test.go differs from the tag only by the unsafe-delete test, which the tag has and the branch lacks; no case on the branch is missing at the tag"),
    ("k8s test/declarative_validation/authorization/{authorizationconditionsreview,subjectaccessreview,selfsubjectaccessreview,localsubjectaccessreview}, test/compatibility_lifecycle/reference/*",
     "match the search terms, but are in-process API validation tests and the feature list; no cluster behaviour"),
    ("k8s test/integration/auth/accessreview_test.go:50-56, auth/auth_test.go:817-823,1852-1858, apiserver/flowcontrol/concurrency_util_test.go:135-141",
     "match the search terms only through ConditionsAwareAuthorize adapters of non-conditional test authorizers; they test no conditional behaviour"),
    ("k8s unit tests (webhook_conditional_test.go: 9 Test funcs, conditionsenforcer: 3, union, authorizer/evaluate, cel)", "unit tests, not integration or e2e tests; they run in-process against fakes and have no cluster counterpart"),
    ("legacy unit tests other than test_is_authorized (cel.rs 6, symcc.rs 3, kube_invariants 3, schema/*.rs 8)", "no request-level behaviour: CEL translation (removed, D-3/D-4), SymCC selector rewriting (reads), schema generation (crates/schema owns it)"),
]


def load(d):
    out = {}
    for p in glob.glob(os.path.join(E2E, "cases", d, "*.json")):
        for c in json.load(open(p))["cases"]:
            out[c["id"]] = c
    return out


def check():
    cedar, st = load("cedar"), load("selftest")
    errors = []
    referenced = set()
    for rows in (K8S, LEGACY):
        for src, name, _, cids, sids in rows:
            for c in cids:
                referenced.add(c)
                if c not in cedar:
                    errors.append(f"{src}: Cedar case {c} does not exist")
            for s in sids:
                if s.startswith("profile:") or s in ("acr_reviews", "run-total-conditions-reviews"):
                    continue
                if s not in st:
                    errors.append(f"{src}: self-test case {s} does not exist")
            if not cids and not sids:
                errors.append(f"{src}: row maps to nothing")
    for c in cedar:
        if c not in referenced and c not in EXTRA:
            errors.append(f"Cedar case {c} is in no inventory row and not in EXTRA")
    for c in EXTRA:
        if c not in cedar:
            errors.append(f"EXTRA case {c} does not exist")
    return errors, cedar, st


def status(cedar, cid):
    c = cedar[cid]
    return "skipped" if c["status"] == "skipped" else c["status"]


def markdown():
    errors, cedar, st = check()
    if errors:
        raise SystemExit("\n".join(errors))
    lines = []

    def table(title, rows, prefix):
        lines.append(f"#### {title}\n")
        lines.append("| # | Source (file:line) | Test | Cedar adaptation | Cedar case (status) | Self-test case |")
        lines.append("|---|---|---|---|---|---|")
        for i, (src, name, adapt, cids, sids) in enumerate(rows, 1):
            cc = "<br>".join(f"`{c}` ({status(cedar, c)})" for c in cids) or "n/a (profile)"
            ss = "<br>".join(f"`{s}`" for s in sids) or "none"
            lines.append(f"| {prefix}{i} | {prefix and ''}{src} | {name} | {adapt} | {cc} | {ss} |")
        lines.append("")

    table(f"(b) Kubernetes {TAG}, test/integration/apiserver/conditionalauthorization", K8S, "K")
    table("(a) This repository before the rebuild (tag legacy-pre-1.38, identical to main)", LEGACY, "L")
    lines.append("#### Cedar cases that pin semantics with no single source test\n")
    lines.append("| Cedar case | Why |")
    lines.append("|---|---|")
    for c, why in EXTRA.items():
        lines.append(f"| `{c}` ({status(cedar, c)}) | {why} |")
    lines.append("")
    lines.append("#### Looked at, not test cases of this kind\n")
    lines.append("| Source | Why it has no row |")
    lines.append("|---|---|")
    for a, b in OUT_OF_SCOPE:
        lines.append(f"| {a} | {b} |")
    lines.append("")
    n_c = sum(c["status"] == "pending-on-webhook" for c in cedar.values())
    n_s = sum(c["status"] == "skipped" for c in cedar.values())
    lines.append(f"Counts: {len(K8S)} Kubernetes rows, {len(LEGACY)} repository rows; Cedar cases: {n_c} pending-on-webhook, {n_s} skipped with a reason, "
                 f"0 covered (no Cedar webhook exists yet); self-test cases: {len(st)}, all run against the stand-in.")
    return "\n".join(lines)


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "check":
        errors, cedar, st = check()
        if not errors:
            readme = open(os.path.join(E2E, "README.md")).read()
            a, b = "<!-- INVENTORY:BEGIN (generated by harness/inventory.py update) -->", "<!-- INVENTORY:END -->"
            if readme[readme.index(a) + len(a):readme.index(b)].strip() != markdown().strip():
                errors.append("README.md inventory is stale: run harness/inventory.py update")
        print("\n".join(errors) or f"inventory ok: {len(K8S)} Kubernetes rows, {len(LEGACY)} repository rows, {len(cedar)} Cedar cases, {len(st)} self-test cases")
        return 1 if errors else 0
    md = markdown()
    if cmd == "markdown":
        print(md)
        return 0
    if cmd == "update":
        p = os.path.join(E2E, "README.md")
        s = open(p).read()
        a, b = "<!-- INVENTORY:BEGIN (generated by harness/inventory.py update) -->", "<!-- INVENTORY:END -->"
        i, j = s.index(a) + len(a), s.index(b)
        open(p, "w").write(s[:i] + "\n" + md + "\n" + s[j:])
        return 0
    raise SystemExit(__doc__)


if __name__ == "__main__":
    sys.exit(main())
