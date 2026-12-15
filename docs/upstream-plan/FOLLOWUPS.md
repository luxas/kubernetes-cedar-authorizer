# Follow-ups: work deliberately left for later

Created 2026-12-15 with `UPSTREAM_PLAN.md`; updated for plan rev 5 the same day. Rev 5 uses plain PR numbers 0 to 8: old 3a/3b/3c are now 3/4/5, old 4/5/6 are now 6/7/8. Each item names the PR that leaves it open.

1. **Align schema generation with the authorizer (after the stack).**
   - Source: [issue #16](https://github.com/cedar-policy/kubernetes-cedar-authorizer/issues/16), "Align schema generation with the authorizer". The issue has no checkbox list. Its text: "While developing the authorizer, a couple of changes needed to be applied to the schema. Thus does the schema generation need slight updating. This issue tracks that the work needed before both can be used together such that the schema generator runs as a controller in the Cedar webhook authorizer, and updates the schema (alongside the policies) on-demand for the authorizer, using Rust's interior mutability pattern."
   - Tasks taken from it:
     - The generator (`crates/schema`) emits the shape the authorizer reads: principal `username/uid/extra`, `request`/`stored` per version, and kind-named entity types.
     - The generator emits the resource annotations PR 5 introduced: entity `@resource`/`@subresource`, next to the namespace `@apiGroup` and entity `@kind` it already writes.
     - The generator runs as a controller inside the webhook.
     - The schema and the policies are updated on demand, with interior mutability.
2. **Add automation to install cvc5** (after PR 0). CI and the image install cvc5 (1.3.1 in PR 0 to PR 2, 1.4.1 from PR 3) with a sha256 check, picking the asset by `TARGETARCH`. Missing: a local `make cvc5` or a script that installs the right 1.4.1 asset and prints the `CVC5=` line.
3. **Reads can time out on the 3-second webhook limit.** `localdev` sets `timeout: 3s`, and each read spawns cvc5. PR 0 and PR 1 measure it. Fixed with PR 8 (solver pool) or later.
4. **Rust conversion fixture for the CRD and HPA cases** (after PR 5). `cedar-hpa-version-specific-policies` and `cedar-crd-version-specific-policies` stay `pending-on-fixture`. The only fixture today is Go, in `7-reads` `e2e/standin/main.go:369-415`.
5. **One webhook restart per policy set in the e2e** (PR 1 on). This is fine at first. It is solved by the policy directory (PR 7) or by reloading at run time (item 1).
6. **Repin Cedar when #2581 merges** (PR 3 on). The owner keeps `cedar-policy/cedar@ea938ca`, the head of the open PR #2581 on branch `stack/tpe-api-json-cli`, and accepts that a force-push can make it unfetchable. Move to the merged commit or a release once it has `PartialContext` and the partial entity JSON. Check the API diff then.
7. **Cache or publish the e2e node images** (PR 1 on). Every run rebuilds `conditional_authz_4`, and from PR 5 on the v1.38.0-rc.0 image too.
8. **Precision limit of partial inputs** (PR 4). A missing `uid`, `subresource` or `namespace` stays unknown at authorization time on both pins, so the decision moves to admission. That is not a regression, and no `absent` markers are added for them in this stack. Revisit if earlier decisions matter.
9. **Reads not granted, read forbids not enforced, in PR 5 to PR 7.** PR 8 restores resource reads. PRs 5 to 8 are held for one upstream merge.
10. **Lost support after the last PR of the stack (owner decision 5).** Five cases of the old 32-case table stay ignored or vacuous, because the new core answers NoOpinion for:
    - non-resource reads: `anonymous user can get openapi v2`, `… v3` (allow, ignored); `anonymous user cannot get other paths` and `… any path` (no_opinion, vacuous);
    - the `*` verb: `superadmin can do anything on any verb` (allow, ignored); `admin can't do anything on any verb …` (no_opinion, vacuous);
    - constrained impersonation: `… can constrained impersonate users with the oidc: prefix` (allow, ignored); `… groups with the oidc: prefix, when …` (conditional, ignored); `… cannot constrained impersonate users without …` (no_opinion, vacuous).

    The owner's "five" counts the allow and conditional cases that lose their answer (2 + 1 + 2). The 4 no_opinion cases stay as vacuous passes. Restoring them needs non-resource attributes, `*`, and `constrained-impersonate` in the core's verbs and the wire.
11. **`GO-1` in `conditions_map.rs:92`**: replace with a link to the Kubernetes issue once the owner files it.
12. **`docs/GETTING_STARTED.md` and `docs/impersonation.md`** describe the wire before v1.38. From PR 5 the README says so. A later PR rewrites them.
13. **Generated data without generators**: `shapes.json`, 66 policy files and the case JSON are hand-maintained.
14. **Not yet run**: `make node-image kind demo` on `conditional_authz_4`, and whether kind v0.29.0 builds a 1.35-dev tree (fallback v0.31.0). PR 0 starts with this.
15. **Third-party lock bumps from PR 3** (`semver`, `pretty`, `chrono`, `stacker`, `either`, `regex`, `serde_with`, `enum-ordinalize`) reach the old code and the binary until PR 6. The list works; it is not known to be minimal.
16. **Harness policy ids** with one `CEDAR_POLICY_FILE` per group (PR 5): check that the `@id` annotations give the same condition ids as `7-reads`. This goes away with the policy directory in PR 7.
17. **Licence/SPDX headers, crate READMEs, `cargo deny`/`audit`, `cargo fmt`/`clippy`, upstream CLA rules**: not checked.
18. **luxas-bot lacks the `workflows` permission** (found in PR 0). GitHub rejects a push that adds or changes `.github/workflows/*`. `ci.yml` is on the local branch `upstream-0-with-ci` (0b3820d) in `kca-upstream`, one commit above PR 0's tip. The same applies to `e2e.yml` in PR 1 and later edits to both. The owner either grants the App `workflows: write` or pushes those commits.
19. **The kind flow cannot run on this host** (found in PR 0). The host is on cgroup v1 (`/sys/fs/cgroup` is tmpfs, OpenSSL 1.0.2k). The `conditional_authz_4` kubelet refuses cgroup v1, and with `failCgroupV1: false` it fails at ContainerManager (`kubelet-kubepods.slice` missing). A cgroup v2 host is needed for `make kind demo` on that tree. Not run: the demo outcomes on `conditional_authz_4`.
20. **`make node-image` needs Kubernetes tags** (found in PR 0). `kind build node-image` fails with `could not parse "" as version` on a shallow clone without tags; the README says to fetch tags. With `KUBE_GIT_VERSION=v1.35.0-alpha.3.0+38ee8060` set, it built the image on this host.
21. **Demo timing** (PR 0). On a v1.38.0-rc.0 node image, with the old binary, demo calls took 4 to 32 s each, so the 3 s webhook timeout is likely hit. Not measured on `conditional_authz_4`. `localdev/demo.sh` prints the time of each call.
22. **Runtime image changed** (PR 0). The AL2023 runtime image has glibc 2.34 and could not run a binary from `rust:1.89-slim`. PR 0 builds on `rust:1.89-slim-bookworm` and runs on `distroless/cc-debian12`. PR 7's "digest-pinned base images" applies to these two.
23. **`cargo fmt` is not clean on `0543dde`** (PR 0 left the existing `make reviewable` as it was). Not checked.
24. **Old Cedar fork cannot decode cvc5 1.4.1 models** (found in PR 1). With 792e6d2, `(get-model)` output containing `((as some (Option R1)) R1)` gives `DecodeModel(UnknownLiteral(Symbol("R1")))` and HTTP 500. Owner decision: PR 0 to PR 2 use cvc5 1.3.1; PR 3 moves to 1.4.1 with the Cedar pin `ea938ca` and a decoder test for that model.
25. **PR 0 fix round** (`impl/FIXES_PR0.md`): `test_is_authorized` fails on errors; cgroup v1 kind config `localdev/kind-cgroupv1.yaml`; the kind flow was observed once on a cgroup v1 host, not on cgroup v2.
26. **Old CEL translation limits seen by the PR 1 e2e** (`impl/PR1_REPORT.md`): a forbid with a condition on the request body gives "unexpected internal error compiling expression" and breaks every create while it is loaded.
