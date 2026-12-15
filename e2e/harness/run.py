#!/usr/bin/env python3
"""Runs the end-to-end cases against a kind cluster whose API server asks the Cedar webhook.

A case file in cases/old/ names a policy set (policies/old/<name>.cedar) and lists cases. The webhook is
restarted once per policy set. A case is a list of steps that a user (impersonated by the admin) sends
to the API server, each with the expected outcome. A case with "status": "pending" is not run and
needs a "reason"; it is listed in the summary and never counted as passed.

Exit codes: 0 every live case passed, 1 a live case failed, 2 setup error.
"""

import argparse
import glob
import json
import os
import sys
import time
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import api  # noqa: E402
import cluster  # noqa: E402

E2E = cluster.E2E
NAMESPACE = "e2e-ns"
SCHEMA = os.path.join(cluster.REPO, "localdev", "mount", "e2e.cedarschema")


def load_cases(patterns):
    """Returns (policy_set -> [case]) in file order. Raises on a malformed case."""
    sets = {}
    for path in sorted(p for pat in patterns for p in glob.glob(pat)):
        doc = json.load(open(path))
        for c in doc["cases"]:
            validate_case(c, path)
            c["policy_set"] = doc["policy_set"]
            sets.setdefault(doc["policy_set"], []).append(c)
    ids = [c["id"] for cs in sets.values() for c in cs]
    dup = {i for i in ids if ids.count(i) > 1}
    if dup:
        raise ValueError(f"duplicate case ids: {sorted(dup)}")
    return sets


def validate_case(c, path):
    for k in ("id", "title", "steps"):
        if k not in c:
            raise ValueError(f"{path}: case without '{k}': {c}")
    if c.get("status", "run") not in ("run", "pending"):
        raise ValueError(f"{path}: case {c['id']}: status must be run or pending")
    if c.get("status") == "pending" and not c.get("reason"):
        raise ValueError(f"{path}: pending case {c['id']} needs a reason")
    for s in c["steps"]:
        if s.get("expect") not in ("allowed", "forbidden"):
            raise ValueError(f"{path}: case {c['id']}: step needs expect allowed or forbidden")


def do_step(a, step, user, default_groups):
    group, version = step.get("group", ""), step.get("version", "v1")
    ns = step.get("namespace", NAMESPACE) if not step.get("cluster_scoped") else None
    path = api.resource_path(group, version, step["resource"], ns, step.get("name"), step.get("subresource"))
    verb = step["verb"]
    query = {}
    if step.get("label_selector"):
        query["labelSelector"] = step["label_selector"]
    if step.get("field_selector"):
        query["fieldSelector"] = step["field_selector"]
    method = {"create": "POST", "get": "GET", "list": "GET", "watch": "GET", "update": "PUT",
              "patch": "PATCH", "delete": "DELETE"}[verb]
    if verb == "watch":
        query.update({"watch": "true", "timeoutSeconds": "1"})
    if query:
        path += "?" + urllib.parse.urlencode(query)
    ctype = "application/merge-patch+json" if verb == "patch" else "application/json"
    return a.request(method, path, step.get("body"), user=user, groups=step.get("groups", default_groups), content_type=ctype)


def admin_step(a, step):
    r = do_step(a, dict(step), None, ())
    if r.status >= 300 and r.status != 409 and not (step["verb"] == "delete" and r.status == 404):
        raise RuntimeError(f"admin step failed ({r.status}): {step} -> {r.message}")


def run_case(a, c):
    """Returns None when the case passed, else a message."""
    user = "e2e-" + c.get("user", c["id"])
    problems = []
    try:
        for s in c.get("setup", []):
            admin_step(a, s)
        for i, s in enumerate(c["steps"]):
            r = do_step(a, s, user, c.get("groups", ()))
            if r.outcome != s["expect"]:
                problems.append(f"step {i + 1} ({s['verb']} {s['resource']}): expected {s['expect']}, got {r.outcome}: {r.message[:300]}")
            elif s.get("message_contains") and s["message_contains"] not in r.message:
                problems.append(f"step {i + 1}: message does not contain {s['message_contains']!r}: {r.message[:300]}")
            elif s.get("expect_items") is not None and s["verb"] == "list":
                names = sorted(x["metadata"]["name"] for x in r.body.get("items", []))
                if names != sorted(s["expect_items"]):
                    problems.append(f"step {i + 1}: expected items {s['expect_items']}, got {names}")
    finally:
        for s in c.get("cleanup", []):
            try:
                admin_step(a, s)
            except Exception as e:  # a failed cleanup must not hide the result
                problems.append(f"cleanup failed: {e}")
    return "; ".join(problems) or None


def ensure_namespace(a):
    a.request("POST", "/api/v1/namespaces", {"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": NAMESPACE}})


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--webhook-image", required=True, help="docker image of the webhook, already built")
    ap.add_argument("--node-image", default=os.environ.get("NODE_IMAGE", "kindest/node:luxas_conditional_authz_4_latest"))
    ap.add_argument("--cases", action="append", help="glob of case files (default: cases/old/*.json)")
    ap.add_argument("--repeat", type=int, default=1, help="run every live case this many times; all must pass")
    ap.add_argument("--response-type", default="cel", help="AUTHORIZATION_RESPONSE_TYPE of the webhook (cel or cedar)")
    ap.add_argument("--keep", action="store_true", help="leave the cluster running")
    ap.add_argument("--reuse", action="store_true", help="use the cluster a --keep run left behind (for development)")
    ap.add_argument("--list", action="store_true", help="only validate the case files and print the counts")
    args = ap.parse_args()

    sets = load_cases(args.cases or [os.path.join(E2E, "cases", "old", "*.json")])
    cases = [c for cs in sets.values() for c in cs]
    live = [c for c in cases if c.get("status", "run") == "run"]
    pending = [c for c in cases if c.get("status") == "pending"]
    print(f"{len(cases)} cases in {len(sets)} policy sets: {len(live)} live, {len(pending)} pending")
    for c in pending:
        print(f"  pending {c['id']}: {c['reason']}")
    if args.list:
        return 0

    workdir = os.environ.get("E2E_WORKDIR", os.path.join(E2E, ".work"))
    cl = cluster.Cluster(workdir, os.environ.get("CLUSTER_NAME", "kca-e2e"), args.node_image, args.webhook_image,
                         SCHEMA, args.response_type)
    results = {}  # case id -> list of messages (None = pass), one per repetition
    try:
        t0 = time.time()
        if not args.reuse:
            cl.up()
        print(f"cluster up in {time.time() - t0:.0f}s")
        a = api.Api(cl.kubeconfig, workdir)
        ensure_namespace(a)
        for name, cs in sets.items():
            runnable = [c for c in cs if c.get("status", "run") == "run"]
            if not runnable:
                continue
            cl.set_policies(os.path.join(E2E, "policies", "old", name + ".cedar"))
            for rep in range(args.repeat):
                for c in runnable:
                    msg = run_case(a, c)
                    results.setdefault(c["id"], []).append(msg)
                    print(f"{'PASS' if msg is None else 'FAIL'} {c['id']}" + (f": {msg}" if msg else ""))
    except Exception as e:
        print(f"setup error: {e}", file=sys.stderr)
        return 2
    finally:
        if not (args.keep or args.reuse):
            cl.down()

    failed = [i for i, ms in results.items() if any(ms)]
    passed = [i for i, ms in results.items() if not any(ms)]
    print(f"summary: live {len(live)}, run {len(results)}, passed {len(passed)}, failed {len(failed)}, "
          f"pending {len(pending)}, repetitions {args.repeat}, webhook restarts {cl.restarts}")
    if len(results) != len(live):
        print("not every live case ran", file=sys.stderr)
        return 2
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
