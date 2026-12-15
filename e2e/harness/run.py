#!/usr/bin/env python3
"""Kind end-to-end harness for the Cedar authorizer. Cases are data (see e2e/README.md).

  run.py selftest                      bring up the cluster with the stand-in webhook, run cases/selftest
  run.py cedar --webhook-image IMG     bring up the cluster with the real webhook image, run cases/cedar
  run.py cedar                         no image: list the cases and report them as pending-on-webhook
"""

import argparse
import base64
import copy
import urllib.parse
import hashlib
import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
E2E = os.path.dirname(HERE)
sys.path.insert(0, HERE)

from api import Api, deep_merge, resource_path  # noqa: E402
from cluster import Cluster, sh  # noqa: E402

NAMESPACE = "e2e-ns"
CONDITION_TYPE = "standin.example.com/v1"
ALL_TYPES = ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"]


class Fail(Exception):
    pass


# ---------------------------------------------------------------- case loading

def load_cases(directory):
    cases = []
    for path in sorted(glob.glob(os.path.join(directory, "*.json"))):
        for c in json.load(open(path))["cases"]:
            c["_file"] = os.path.basename(path)
            c.setdefault("status", "run")
            c.setdefault("user", "e2e-" + c["id"])
            c.setdefault("groups", [])
            cases.append(c)
    ids = [c["id"] for c in cases]
    dup = {i for i in ids if ids.count(i) > 1}
    if dup:
        raise SystemExit(f"duplicate case ids: {sorted(dup)}")
    for c in cases:
        if not (c["user"].startswith("e2e-") or c["user"].startswith("system:serviceaccount:e2e-ns:")):
            raise SystemExit(f"case {c['id']}: user must start with e2e- or be a service account of e2e-ns (the webhook matchCondition)")
        if c["status"] not in ("run", "pending-on-webhook", "skipped"):
            raise SystemExit(f"case {c['id']}: unknown status {c['status']!r}")
        if c["status"] == "skipped" and not c.get("reason"):
            raise SystemExit(f"case {c['id']}: a skipped case needs a reason")
    return cases


def expand_decision(d):
    """Shorthand for the stand-in rules into the v1 wire format of ConditionsAwareDecision."""
    typ = d["type"]
    if typ in ("Allow", "Deny", "NoOpinion"):
        return {"type": typ, typ[0].lower() + typ[1:]: {"reason": d.get("reason", "stand-in rule")}}
    assert typ == "ConditionsMap", typ
    cm, n = {}, 0
    for effect in ("deny", "noOpinion", "allow"):
        conds = []
        for expr in d.get(effect, []):
            n += 1
            conds.append({"id": f"example.com/c{n}", "condition": expr, "type": CONDITION_TYPE})
        if conds:
            cm[effect + "Conditions"] = conds
    return {"type": "ConditionsMap", "conditionsMap": cm}


def standin_rules(cases):
    rules = []
    for c in cases:
        for r in c.get("standin", []):
            rule = {"user": c["user"]}
            for k in ("verbs", "versions", "behavior", "acrBehavior"):
                if k in r:
                    rule[k] = r[k]
            if "decision" in r:
                rule["decision"] = expand_decision(r["decision"])
            rules.append(rule)
    return {"rules": rules}


# ---------------------------------------------------------------- running

class _Bound:
    """The API client with the case's impersonated extra attached to every request made as the user."""

    def __init__(self, api, extra):
        self.api, self.extra = api, extra

    def request(self, method, path, body=None, user=None, groups=(), content_type="application/json"):
        return self.api.request(method, path, body, user, groups, content_type, extra=self.extra if user else None)


class Runner:
    def __init__(self, cluster, api, profile, counters_available):
        self.cluster, self.api, self.profile = cluster, api, profile
        self.counters_available = counters_available
        self.assertions = 0
        self.steps = 0
        self.cleanup_failures = 0
        self.acr_checks_made = 0
        self.acr_checks_skipped = 0
        with open(os.path.join(cluster.hostdir, "certs", "ca.crt"), "rb") as f:
            self.ca_bundle = base64.b64encode(f.read()).decode()

    def check(self, cond, msg):
        self.assertions += 1
        if not cond:
            raise Fail(msg)

    def run_case(self, case):
        user, groups = case["user"], case["groups"]
        self.extra = case.get("extra")
        ns = case.get("namespace", NAMESPACE)
        try:
            for s in case.get("setup", []):
                self.step(case, dict(s, **{"as": "admin"}), ns, user, groups, setup=True)
            for i, s in enumerate(case["steps"]):
                try:
                    self.step(case, s, ns, user, groups)
                except Fail as e:
                    raise Fail(f"step {i + 1} ({s.get('title', s.get('verb', s.get('type')))}): {e}")
        finally:
            for s in case.get("cleanup", []):
                try:
                    self.step(case, dict(s, **{"as": "admin"}), ns, user, groups, setup=True)
                except Exception as e:  # a leftover can change later cases: report it, count it
                    self.cleanup_failures += 1
                    print(f"CLEANUP-FAILED {case['id']} {s.get('type', s.get('verb'))}: {e}")

    def subst(self, obj):
        """Replace ${CA_BUNDLE} (base64 of the test CA) in any string of the manifest."""
        if isinstance(obj, str):
            return obj.replace("${CA_BUNDLE}", self.ca_bundle)
        if isinstance(obj, list):
            return [self.subst(x) for x in obj]
        if isinstance(obj, dict):
            return {k: self.subst(v) for k, v in obj.items()}
        return obj

    def expectation(self, s):
        """expect_inactive applies when conditional authorization is not active (gate off, or the
        AuthorizationConditionsEnforcer disabled). SubjectAccessReview answers only depend on the
        feature gate, not on the admission plugin, so for "sar" steps it applies to gate-off only."""
        inactive = self.profile == "gate-off" if s.get("type") == "sar" else self.profile != "active"
        if inactive and "expect_inactive" in s:
            return s["expect_inactive"]
        return s.get("expect", {})

    def step(self, case, s, ns, user, groups, setup=False):
        self.steps += 1
        user, groups = s.get("user", user), s.get("groups", groups)  # a step may act as another user
        typ = s.get("type", "request")
        if typ == "sar":
            return self.sar_step(s, user, groups, ns)
        if typ == "wait":
            return self.wait_step(s, ns)
        if typ == "etcd-put":
            return self.cluster.etcdctl("put", s["key"], s["value"])
        if typ == "etcd-delete":
            return self.cluster.etcdctl("del", s["key"])
        if typ == "webhook-down":
            return self.cluster.webhook_down()
        if typ == "webhook-up":
            return self.cluster.webhook_up()
        return self.request_step(case, s, ns, user, groups, setup)

    # --- requests
    def do(self, s, ns, user, groups):
        verb = s["verb"]
        group, version, resource = s.get("group", ""), s.get("version", "v1"), s["resource"]
        namespace = None if s.get("cluster_scoped") else s.get("namespace", ns)
        name = s.get("name")
        sub = s.get("subresource")
        who = None if s.get("as") == "admin" else user
        grp = [] if who is None else groups
        ext = None if who is None else self.extra
        api = _Bound(self.api, ext)
        if verb == "create":
            body = self.subst(copy.deepcopy(s["body"]))
            q = "?dryRun=All" if s.get("dry_run") else ""
            # A create on a subresource names its parent in the URL (serviceaccounts/token, pods/eviction).
            return api.request("POST", resource_path(group, version, resource, namespace, name if sub else None, sub) + q, body, who, grp)
        if verb == "update" and "create_if_missing" in s:
            # PUT of an object that does not exist: the update becomes a create (update-to-create).
            return api.request("PUT", resource_path(group, version, resource, namespace, name, sub), copy.deepcopy(s["create_if_missing"]), who, grp)
        if verb == "update":
            # GET then PUT with the resourceVersion read. A controller can write the object in
            # between (the Deployment controller after a create): the PUT then gets 409 Conflict from
            # storage, before admission, so no conditions review is sent. Read and write again once;
            # only a 409 is retried, and the second answer is the one checked.
            for attempt in (1, 2):
                cur = self.api.request("GET", resource_path(group, version, resource, namespace, name, sub))
                if cur.status != 200:
                    raise Fail(f"cannot read {name} for update: {cur.status} {cur.message}")
                body = deep_merge(cur.body, copy.deepcopy(s.get("merge", {})))
                r = api.request("PUT", resource_path(group, version, resource, namespace, name, sub), body, who, grp)
                if r.status != 409 or attempt == 2:
                    return r
        if verb == "patch":
            ct = {"merge": "application/merge-patch+json", "json": "application/json-patch+json"}[s.get("patch_type", "merge")]
            return api.request("PATCH", resource_path(group, version, resource, namespace, name, sub), copy.deepcopy(s["patch"]), who, grp, ct)
        if verb == "delete":
            return api.request("DELETE", resource_path(group, version, resource, namespace, name), s.get("options"), who, grp)
        if verb == "deletecollection":
            q = "?labelSelector=" + s["label_selector"]
            return api.request("DELETE", resource_path(group, version, resource, namespace) + q, s.get("options"), who, grp)
        if verb == "get":
            return api.request("GET", resource_path(group, version, resource, namespace, name), None, who, grp)
        if verb in ("list", "watch"):
            # a read of the collection, with the selectors the API server turns into SubjectAccessReview requirements
            query = []
            if verb == "watch":
                query += ["watch=true", "timeoutSeconds=1"]
            for key, parameter in (("label_selector", "labelSelector"), ("field_selector", "fieldSelector")):
                if key in s:
                    query.append(f"{parameter}={urllib.parse.quote(s[key], safe='')}")
            q = ("?" + "&".join(query)) if query else ""
            return api.request("GET", resource_path(group, version, resource, namespace) + q, None, who, grp)
        raise Fail(f"unknown verb {verb}")

    def request_step(self, case, s, ns, user, groups, setup):
        before = self.reviews(user) if "acr_reviews" in s and not setup and self.counters_available else None
        r = self.do(s, ns, user, groups)
        if setup:
            if not (200 <= r.status < 300 or (r.status == 409 and s.get("ignore_conflict"))):
                raise Fail(f"setup step failed: {r.status} {r.message}")
            return
        exp = self.expectation(s)
        self.check(r.outcome == exp["outcome"],
                   f"{s['verb']} {s.get('resource')}: expected {exp['outcome']}, got {r.outcome} ({r.status}): {r.message}")
        for sub in exp.get("message_contains", []):
            self.check(sub in r.message, f"message {r.message!r} does not contain {sub!r}")
        for sub in exp.get("message_not_contains", []):
            self.check(sub not in r.message, f"message {r.message!r} contains {sub!r}")
        if "acr_reviews" in s and self.counters_available:
            # Conditions are only sent for evaluation when something enforces them.
            want = s["acr_reviews"] if self.profile == "active" else 0
            got = self.reviews(user) - before
            self.acr_checks_made += 1
            self.check(got == want, f"expected {want} AuthorizationConditionsReviews, got {got}")
        elif "acr_reviews" in s:
            self.acr_checks_skipped += 1
        for a in s.get("after", []):
            g = self.api.request("GET", resource_path(a.get("group", ""), a.get("version", "v1"), a["resource"], a.get("namespace", ns), a["name"]))
            want = a["exists"]
            if self.profile != "active" and "exists_inactive" in a:
                want = a["exists_inactive"]
            self.check(g.status == 200 if want else g.status == 404, f"after: {a['name']} GET status {g.status}, expected it to {'exist' if want else 'be gone (404)'}")
        for a in s.get("after_etcd", []):
            # For objects the API cannot read (a corrupt value), look at storage directly.
            got = bool(self.cluster.etcdctl("get", a["key"], "--keys-only").stdout.strip())
            want = a["exists"]
            if self.profile != "active" and "exists_inactive" in a:
                want = a["exists_inactive"]
            self.check(got == want, f"after: etcd key {a['key']} exists={got}, expected {want}")

    def reviews(self, user):
        # The counters live in the webhook process; they restart from zero if the webhook restarts.
        c = self.cluster.counters()
        if c is None or "conditionsReviewsByUser" not in c:
            raise Fail("--webhook-counters was given but GET /debug/counters did not answer with conditionsReviewsByUser")
        return c["conditionsReviewsByUser"].get(user, 0)

    # --- SubjectAccessReview as admin: pins the authorization-time decision
    def sar_step(self, s, user, groups, ns):
        attrs = dict(s["attrs"])
        if not s.get("cluster_scoped"):
            attrs.setdefault("namespace", ns)
        endpoint = s.get("endpoint", "SubjectAccessReview")
        spec = {"resourceAttributes": attrs}
        if endpoint != "SelfSubjectAccessReview":
            spec.update({"user": user, "groups": groups})
            if self.extra:
                spec["extra"] = self.extra
        if s.get("handled", "conditional") == "conditional":
            spec["authorizationOptions"] = {"handledDecisionTypes": ALL_TYPES}
        body = {"apiVersion": "authorization.k8s.io/v1", "kind": endpoint, "spec": spec}
        if endpoint == "SelfSubjectAccessReview":
            r = _Bound(self.api, self.extra).request("POST", "/apis/authorization.k8s.io/v1/selfsubjectaccessreviews", body, user, groups)
        elif endpoint == "LocalSubjectAccessReview":
            body["metadata"] = {"namespace": attrs["namespace"]}
            r = self.api.request("POST", f"/apis/authorization.k8s.io/v1/namespaces/{attrs['namespace']}/localsubjectaccessreviews", body)
        else:
            r = self.api.request("POST", "/apis/authorization.k8s.io/v1/subjectaccessreviews", body)
        self.check(r.status in (200, 201), f"{endpoint} failed: {r.status} {r.message}")
        st = r.body.get("status", {})
        if st.get("conditionalDecision"):
            got = "Conditional"
        elif st.get("allowed"):
            got = "Allow"
        elif st.get("denied"):
            got = "Deny"
        else:
            got = "NoOpinion"
        exp = self.expectation(s)
        self.check(got == exp["decision"], f"SubjectAccessReview decision: expected {exp['decision']}, got {got}: {json.dumps(st)}")
        union = {m["authorizerName"]: m["decision"]["type"] for m in (st.get("conditionalDecision") or {}).get("union", [])}
        for name, typ in exp.get("members", {}).items():
            self.check(union.get(name) == typ, f"union member {name}: expected {typ}, got {union.get(name)} in {union}")

    # --- retry an admin request until it has the expected outcome (for eventually consistent setup)
    def wait_step(self, s, ns):
        end = time.time() + s.get("timeout", 60)
        last = None
        while time.time() < end:
            r = self.do(dict(s, **{"as": "admin"}), ns, None, [])
            last = r
            if r.outcome == s["until"]["outcome"] and all(x in r.message for x in s["until"].get("message_contains", [])):
                return
            time.sleep(1)
        raise Fail(f"wait timed out, last: {last.status if last else None} {last.message if last else ''}")


def global_setup(api):
    ns = {"apiVersion": "v1", "kind": "Namespace",
          "metadata": {"name": NAMESPACE, "labels": {"env": "production", "team": "platform"}}}
    r = api.request("POST", "/api/v1/namespaces", ns)
    if r.status not in (201, 409):
        raise SystemExit(f"cannot create namespace: {r.status} {r.message}")
    # Wait for the default service account (namespace controller), so that nothing races it.
    for _ in range(60):
        if api.request("GET", f"/api/v1/namespaces/{NAMESPACE}/serviceaccounts/default").status == 200:
            return
        time.sleep(1)


def build_standin(workdir):
    out = os.path.join(workdir, "standin-build")
    os.makedirs(out, exist_ok=True)
    src = os.path.join(E2E, "standin")
    env = dict(os.environ, CGO_ENABLED="0", GOOS="linux")
    subprocess.run(["go", "build", "-o", os.path.join(out, "standin"), "."], cwd=src, env=env, check=True)
    shutil.copy(os.path.join(src, "Dockerfile"), out)
    # The tag is the hash of the source, so that different stand-in builds never share an image.
    digest = hashlib.sha256(open(os.path.join(src, "main.go"), "rb").read()).hexdigest()[:12]
    image = "kca-e2e-standin:" + digest
    sh("docker", "build", "-q", "-t", image, out)
    return image


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["selftest", "cedar"])
    ap.add_argument("--webhook-image", help="image of the webhook to test (cedar mode); must exist in the local docker")
    ap.add_argument("--webhook-arg", action="append", default=[], help="argument passed to the webhook container (repeatable)")
    ap.add_argument("--webhook-env", action="append", default=[], help="KEY=VALUE for the webhook container (repeatable)")
    ap.add_argument("--webhook-counters", action="store_true", help="the webhook serves GET /debug/counters (enables acr_reviews checks)")
    ap.add_argument("--allow-no-counters", action="store_true",
                    help="cedar mode without --webhook-counters: accept that acr_reviews checks are not made (otherwise the run exits 4)")
    ap.add_argument("--profile", choices=["active", "gate-off", "enforcer-off"], default="active")
    ap.add_argument("--cases", help="case directory (default cases/<mode>)")
    ap.add_argument("--only", action="append", default=[], help="run only these case ids")
    ap.add_argument("--workdir", default=None, help="default: $KIROCREW_SCRATCH/kca-e2e, else a new mktemp directory")
    ap.epilog = "A kind cluster named $CLUSTER_NAME (default kca-e2e) is deleted before and after the run."
    ap.add_argument("--keep-cluster", action="store_true")
    ap.add_argument("--report", help="write a JSON report here")
    args = ap.parse_args()

    cases = load_cases(args.cases or os.path.join(E2E, "cases", args.mode))
    if args.only:
        cases = [c for c in cases if c["id"] in args.only]
    skipped = [c for c in cases if c["status"] == "skipped"]
    pending = [c for c in cases if c["status"] == "pending-on-webhook"]
    todo = [c for c in cases if c["status"] in ("run", "pending-on-webhook")]
    if args.mode == "cedar" and not args.webhook_image:
        print(f"no --webhook-image: nothing can run. cases={len(cases)} pending-on-webhook={len(pending)} skipped={len(skipped)}")
        for c in pending:
            print(f"  PENDING {c['id']}: {c['title']}")
        return 3
    if args.mode == "selftest":
        todo = [c for c in todo if c["status"] == "run"]
    # In cedar mode with --webhook-image the pending-on-webhook cases run.

    if args.workdir is None:
        scratch = os.environ.get("KIROCREW_SCRATCH")
        args.workdir = os.path.join(scratch, "kca-e2e") if scratch else tempfile.mkdtemp(prefix="kca-e2e-")
    os.makedirs(args.workdir, mode=0o700, exist_ok=True)
    cluster_dir = os.path.join(args.workdir, "cluster")
    extra_env = dict(kv.split("=", 1) for kv in args.webhook_env)
    standin_image = build_standin(args.workdir)
    if args.mode == "selftest":
        cl = Cluster(cluster_dir, args.profile, standin_image, [], extra_env, fixture_image=standin_image)
        up = lambda: cl.up(standin_rules=standin_rules(todo))
        counters = True
    else:
        policies = os.path.join(args.workdir, "policies")
        shutil.rmtree(policies, ignore_errors=True)
        os.makedirs(policies)
        for c in todo:
            for p in c.get("policies", []):
                shutil.copy(os.path.join(E2E, "cases", "cedar", "policies", p), policies)
        if args.webhook_counters:
            extra_env.setdefault("CEDAR_DEBUG_COUNTERS", "1")  # /debug/counters is off in the webhook unless asked for
        cl = Cluster(cluster_dir, args.profile, args.webhook_image, args.webhook_arg, extra_env, fixture_image=standin_image)
        up = lambda: cl.up(policies_dir=policies, schema_file=os.path.join(E2E, "cases", "cedar", "schema.cedarschema"),
                           resource_types_file=os.path.join(E2E, "cases", "cedar-resource-types.json"))
        counters = args.webhook_counters
    results = []
    total_reviews = None
    runner = None
    try:
        try:
            up()  # inside the outer try, so that a failed bring-up still deletes the cluster
        except Exception as e:
            print(f"ERROR bring-up failed, no case ran: {e}"[:4000])
            return 5
        api = Api(cl.kubeconfig, args.workdir)
        global_setup(api)
        runner = Runner(cl, api, args.profile, counters)
        for c in todo:
            t0 = time.time()
            try:
                runner.run_case(c)
                results.append({"id": c["id"], "result": "PASS"})
                print(f"PASS {c['id']} ({time.time() - t0:.1f}s)")
            except Fail as e:
                results.append({"id": c["id"], "result": "FAIL", "error": str(e)})
                print(f"FAIL {c['id']}: {e}")
        c = cl.counters() if counters else None
        total_reviews = sum(c["conditionsReviewsByUser"].values()) if c and "conditionsReviewsByUser" in c else None
    finally:
        if not args.keep_cluster:
            cl.down()
    if counters and total_reviews is None:
        print("FAIL run-total-conditions-reviews: --webhook-counters was given but the counters could not be read")
        results.append({"id": "run-total-conditions-reviews", "result": "FAIL"})
    elif counters and not args.only:
        # Whole-run check, as in the Kubernetes integration test: reviews happen if and only if active.
        ok = total_reviews > 0 if args.profile == "active" else total_reviews == 0
        print(f"{'PASS' if ok else 'FAIL'} run-total-conditions-reviews: {total_reviews} in profile {args.profile}")
        results.append({"id": "run-total-conditions-reviews", "result": "PASS" if ok else "FAIL"})
    case_results = [r for r in results if r["id"] != "run-total-conditions-reviews"]
    passed = sum(r["result"] == "PASS" for r in case_results)
    failed = sum(r["result"] != "PASS" for r in results)
    summary = {"mode": args.mode, "profile": args.profile, "cases_listed": len(cases), "cases_run": len(case_results),
               "cases_passed": passed, "cases_failed": len(case_results) - passed,
               "run_checks": len(results) - len(case_results), "run_checks_failed": failed - (len(case_results) - passed),
               "skipped_listed": len(skipped), "pending_on_webhook_listed": len(pending),
               "steps_run": runner.steps if runner else 0, "assertions": runner.assertions if runner else 0,
               "acr_checks_made": runner.acr_checks_made if runner else 0, "acr_checks_skipped": runner.acr_checks_skipped if runner else 0,
               "cleanup_failures": runner.cleanup_failures if runner else 0}
    if summary["acr_checks_skipped"]:
        print(f"WARNING {summary['acr_checks_skipped']} acr_reviews checks were not made: the webhook was not run with --webhook-counters")
    print("SUMMARY " + json.dumps(summary))
    if args.report:
        json.dump({"summary": summary, "results": results, "skipped": [{"id": c["id"], "reason": c["reason"]} for c in skipped]},
                  open(args.report, "w"), indent=1)
    not_run = len(cases) - len(case_results) - len(skipped) - (len(pending) if args.mode == "selftest" else 0)
    if not_run and not args.only:
        print(f"FAIL accounting: {not_run} listed cases were neither run, skipped nor pending")
        failed += 1
    if not case_results:
        print("nothing ran: failing, a run of zero cases proves nothing")
        return 2
    if failed or summary["cleanup_failures"]:
        return 1
    if summary["acr_checks_skipped"] and not args.allow_no_counters:
        print("PARTIAL: review-count checks were skipped; run with --webhook-counters, or accept with --allow-no-counters")
        return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
