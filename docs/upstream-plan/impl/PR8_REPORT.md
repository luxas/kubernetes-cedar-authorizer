# PR 8 report: `upstream-8-reads`

- **PR:** #26 (draft), https://github.com/luxas/kubernetes-cedar-authorizer/pull/26
- **Base:** `upstream-7-webhook-hardening` at `f5b8044`. That is #25's tip: `45df105` plus the owner's README commit, as the resume asked.
- **Head:** `3b759ef`.
- **Worktree:** `/local/home/luxask/code/wt/kca-upstream-8`.
- **Source:** `7-reads` at `f357068`, the Rust part of `ea3e84b..f357068`.
- **Timing:** resumed 16 Dec 08:19 UTC; pushed at about 09:20.

## 1. How the port was done

I stashed the first attempt (`stash@{0}` in the worktree, 22 files on `45df105`, 13 of them with unresolved conflicts) and redid the port on `f5b8044`. Most of those conflicts were rustfmt and scrub differences. This time each file was merged with `git merge-file`, with its `7-reads` base (`ea3e84b`) and target (`f357068`) formatted by rustfmt first. That left 3 one-hunk conflicts in core, each new code on the `7-reads` side, and the webhook files, which I resolved by hand.

- **Façade.** Reads go through `KubernetesAuthorizer` (owner ruling F1), not through `CedarConfiguration` as in `7-reads`. The façade gains four methods: `is_read`, `plan_read`, `finish_read` and `schema`.
- **Cedar pin.** `kca-symcc` and the read code compile on `ea938ca` unchanged, with no deprecation warnings. `7-reads` was on `99a88d5`.
- **Test data.** The `kca-symcc` tests read the e2e schema and the resource-types file of `7-reads`, which this stack does not have; the e2e case files wait for #18, and PR 5 replaced the resource-types file with annotations. Both files are copied into `crates/symcc/tests/data/`, with a neutral header.
- **Read vectors.** The `reads` section of the reference vectors (63 vectors) is `crates/core/tests/data/reference_read_vectors.json`, checked by `reference_read_vectors.rs` (renamed from `lean_read_vectors.rs`). PR 3's `reference_vectors.json` is unchanged.
- **`symcc_smoke`** and its fixtures move to `crates/symcc/tests/`, as the plan says. The webhook loses its `cedar-policy*` dev-dependencies.
- **cvc5 checks.** `crates/symcc/tests/support/cvc5.rs` is a copy of the webhook's helper; the solver tests and `symcc_smoke` call `require_cvc5` (1.4.1). `authorize_cases.rs` calls `require_cvc5` again, because the binary answers reads with cvc5. The PR 6 fix round had removed that call as unused.
- **`make check-test-targets`** skips the `kca_symcc` lib target, which has no unit tests; its tests are integration tests.
- **Scrub.** All references to the formal model, the plan documents and the review ids are removed or rewritten.

## 2. Commits

| Commit | Title | stable | 1.89 | `check-test-targets` | fmt |
|---|---|---|---|---|---|
| `09d58a4` | Answer reads in kca-core and add the kca-symcc solver crate | 203 / 0 / 0 | 203 / 0 / 0 | ok, 27 targets, each ≥ 1 | ok |
| `3b759ef` | Answer reads in the webhook with the solver pool | 210 / 0 / 0 | 210 / 0 / 0 | ok, 28 targets, each ≥ 1 | ok |

The runs are `cargo test --locked --workspace --all-targets -- --test-threads=1` with cvc5 1.4.1, with 0 warnings; the numbers are passed / failed / ignored. Log: `impl/PR8_per_commit.log`. The scrub gate over `f5b8044..3b759ef` has 0 hits.

**Commit 1** adds 39 tests to #25's 164:
- `solver` 29 and `selection` 6 (`kca-symcc`);
- `reference_read_vectors` 1 (63 vectors) and `cluster_scoped_reads` 3 (`kca-core`).

`symcc_smoke` (1) moves, so it is counted on both sides. For this commit only, the webhook answers reads NoOpinion explicitly (a 4-line stopgap with a `shortcut:` comment), so the table keeps its #25 answers. Commit 2 removes the stopgap.

**Commit 2** adds `reads` 7, and `read_pins.rs` (2) becomes `no_opinion_pins.rs` (2). Its two tests had passed with reads on only because the shared test schema declares no read actions. It now pins what is still true: the verb `*` and non-resource requests are NoOpinion.

**Per target at the head:** core unit 39, `cluster_scoped_reads` 3, `differential` 1, `extra_closed_record` 1, `fail_closed` 16, the four interface targets 6 + 3 + 2 + 7, `kubernetes_builder_details` 19, `kubernetes_shapes` 5, `kubernetes_to_concrete` 2, `model_decoding` 3, `reference_read_vectors` 1, `reference_vectors` 3, schema unit 8, `selection` 6, `solver` 29, `symcc_smoke` 1, `annotations` 4, `authorize_cases` 1, `config` 6, `http_contract` 4, `mapping` 7, `no_opinion_pins` 2, `reads` 7, `service` 16, `tls` 8. **Total 210.**

**Size:** 39 files, +5,164 / −89. Data files (`*.json`, `*.cedarschema`, `*.cedar`) are +1,998 / −36 of that. Commit 1 is 26 files, +4,649 / −23; commit 2 is 16 files, +517 / −68.

**Lock:** the only change is the workspace crate `kca-symcc`. No third-party package is added, removed or changed.

## 3. The rule, and where it is

A read never gets conditions. The read path:
1. The service checks `is_read`.
2. `plan_read` builds the partial input with the selection policy, then:
   - out of scope → NoOpinion;
   - the build fails → Deny;
   - a forbid errors → Deny;
   - decided by partial evaluation → that decision;
   - else `Open`.
3. The oracle answers the forbid query (asked only if a Deny condition is open) and the permit query.
4. `read_decision`: Deny unless the forbid query `Holds`; then Allow if the permit query `Holds`; else NoOpinion.

**Fails closed:**
- a solver error, a timeout, an exhausted pool or a policy that does not compile is `NoAnswer`, which never allows;
- an open read with no permit is `Fails` (contradictory selectors cannot allow);
- without a runtime or an oracle, both answers are `NoAnswer`.

**One addition beyond `7-reads`** (owner ruling 2; I took the fix path, not the Deny-with-a-follow-up path): a type the schema gives no `namespace` is cluster-scoped, so a read of it has no namespace. Before, it had the unknown namespace of a read in all namespaces (`kubernetes.rs`, `build_partial`). A request that names a namespace for such a type does not build, which is a Deny. `tests/cluster_scoped_reads.rs` (3) covers this, and its main test fails with the change reverted.

## 4. The 33-case table, now 34 (owner ruling of 08:35)

Before (#25): 33 cases, live 6, ignored 12, vacuous 15. After: 34 cases, **live 19, ignored 7, vacuous 8**, asserted by the test.

**Fixture data** (translation, no semantic change for writes):
- `meta::ObjectMeta` declares `namespace`, so a `metadata.namespace` field selector can narrow.
- `Labels` declares `allowed-ingress` and `clearancelevel`.
- `core::Node` has no `namespace`.
- The ingress controllers' permit (`ingress-secrets`) is translated from the old policy file. PR 5 had left it out while reads were NoOpinion.

**Ignored → live with the expected answer (4, all allow):**
- `a-node-can-only-get-its-own-node-object`
- `node-1-can-watch-its-own-pods-cluster-wide-except-in-the-sup`
- `lucas-can-get-pods-in-the-notinstorage-namespace`
- `oidc-foo-can-watch-public-secrets-cluster-wide-except-in-the`

**Vacuous → live with the expected answer (5, all no_opinion):**
- `a-node-cannot-get-other-nodes` (through the cluster-scoped change; no case that expects Allow for a cluster-scoped read changed, and `a-node-can-only-get-its-own-node-object` went from ignored to live Allow)
- `node-1-cannot-watch-pods-cluster-wide-when-spec-nodename-is`
- `contour-cannot-list-istio-s-secrets-cluster-wide-if-the-secr`
- `contour-cannot-list-secrets-cluster-wide-if-confidential-sec`
- `contour-cannot-list-secrets-cluster-wide-if-confidential-or`

**Expected answer changed (each with a `note` in the JSON, as ruled):**
- `node-1-cannot-watch-all-pods-cluster-wide`, `singleitemwatch-cannot-get-pod-bar-in-the-foo-namespace-as-t`: no_opinion → **deny**. The supersecret forbid may apply to an object these reads can return (no selector; version `*`).
- `contour-can-list-secrets-cluster-wide-except-the-supersecret`: allow → **no_opinion**. The policy requires a `clearancelevel` label, and `clearancelevel NotIn (supersecret, confidential)` also matches secrets without it (Kubernetes semantics). With the label made optional, the case passes, which I checked with a throwaway variant of the policy.
- **New:** `contour-can-list-secrets-with-a-clearancelevel-cluster-wide` adds `clearancelevel Exists` and expects **allow**.

**Still ignored (7), with their reasons:**
- `superadmin-can-do-anything-on-any-verb`: the verb `*`.
- `anonymous-user-can-get-openapi-v2`, `anonymous-user-can-get-openapi-v3`: non-resource requests.
- `oidc-front-proxy-group-members-can-constrained-impersonate-u` and `…-g`: constrained impersonation.
- `user-should-be-able-to-get-resource-foo-across-all-api-group`: group `*` (and a resource the schema does not map) is out of scope.
- `singleitemwatch-can-watch-pod-bar-in-the-foo-namespace`: with the version `*` the selectors cannot narrow the objects, and the supersecret forbid may apply, so Deny (fails closed).

The first five are the lost support of `FOLLOWUPS.md` 10.

**Still vacuous (8):**
- the verb `*`: `admin-can-t-do-anything-on-any-verb…` and `admin-cannot-do-anything-in-the-supersecret-namespace`;
- group or resource `*`: `admin-can-t-do-anything-on-the-get-verb…`, `lucas-should-not-be-able-to-get-pods-in-all-namespaces…` and `user-should-not-be-able-to-get-resource-foo…`;
- non-resource: `anonymous-user-cannot-get-other-paths` and `…-any-path`;
- constrained impersonation: `oidc-front-proxy-group-members-cannot-constrained-impersonat…`.

**The 2 cases that gave HTTP 500 on cvc5 1.4.1 with the old fork** (`PR1_REPORT.md`): `node-1-cannot-watch-pods-cluster-wide-when-spec-nodename-is` passes with its expected no_opinion. `node-1-cannot-watch-all-pods-cluster-wide` decodes now, with no 500, and expects deny by the ruling. Its old no_opinion was the earlier authorizer's answer to a forbid that may apply.

## 5. Mutants (log `impl/PR8_mutants.log`)

All 15 were killed. They are deterministic: each is a fixed edit to the source, followed by a run of the targets named.

| Mutant | Rule | Failing tests |
|---|---|---|
| a solver error is Holds | solver error | 4 in `solver` (forbid open is Deny, only permits open is NoOpinion, the errored solver is discarded, its slot is freed) |
| a timeout is Holds | solver timeout | 5+ in `solver` (both "never allowed" tests, no stale verdict, slots after timeouts, the deadline) |
| a pool without a solver is Holds | no solver | 3 in `solver` |
| no answer to the forbid query is not Deny | solver failure with a forbid open | 5+ in `solver` |
| the forbid query is not asked | forbid overlap | `a_forbid_that_may_apply_to_a_selected_object_denies_the_read`, `a_forbid_that_errors_on_a_selected_object_denies`, and more |
| an open forbid is ignored by `finish_read` | forbid overlap | same, in `solver` |
| no selector selects nothing | no selector | `no_selector_means_the_policies_must_allow_everything_in_scope`, `namespace_all_is_unknown…`, and `selection` tests |
| contradictory selectors with no permit are allowed | contradictory selectors | `contradictory_selectors_are_not_allowed_without_a_permit` |
| an open forbid is ignored (table) | ruling 1 | table cases `node-1-cannot-watch-all-pods-cluster-wide` and `singleitemwatch-cannot-get-pod-bar…`; 2 in `reads` |
| `NotIn` requires the label | ruling 3 | table case `contour-can-list-secrets-cluster-wide-except-the-supersecret` |
| `Exists` dropped | ruling 3 | table case `contour-can-list-secrets-with-a-clearancelevel-cluster-wide` |
| a cluster-scoped type gets an unknown namespace | ruling 2 | table cases `a-node-can-only-get-its-own-node-object` and `a-node-cannot-get-other-nodes`; `a_read_of_a_cluster_scoped_type_has_no_namespace` |
| the webhook without a solver answers Holds | no solver | `without_a_solver_a_read_that_needs_one_is_never_allowed` |
| a read gets conditions | no conditions | 3 in `reads`, and 7 table cases |
| the subset check is off (the permit query never holds) | ruling 3 | table cases `contour-can-list-secrets-with-a-clearancelevel-cluster-wide`, `node-1-can-watch-its-own-pods…`, `oidc-foo-can-watch-public-secrets…` |

## 6. Local flow

**Changes:**
- `localdev/apiserver-authz-config-with-webhook.yaml`: the webhook `timeout` goes from `3s` to `10s`. A read may take twice `CEDAR_READ_SOLVER_TIMEOUT_MS` (default 2 s) plus 0.5 s, which is above 3 s. This was `FOLLOWUPS.md` 3.
- `localdev/demo.sh`: command 5 runs live again.
- `localdev/mount/policies/e2e.cedar`: the read policy's comment.
- README: how reads are decided, the new setting, and the test list.

**`make kind demo`** on v1.38.0-rc.0 (cgroup v1 config). Log: `impl/PR8_make_kind_demo.log`.
- Run under my own cluster name `kca-pr8` and image tag `localhost:5002/kubernetes-cedar-authorizer:pr8-reads`, from a throwaway detached worktree with four renamed lines (the local flow hard-codes the name and the tag, `FOLLOWUPS.md` 32).
- Commands 1 to 5 PASS. Command 5 (a list of secrets with `--field-selector type=kubernetes.io/basic-auth`) is allowed through the solver.
- The webhook log shows `Read solver ready (timeout 2000 ms)`. A cvc5 process runs on the node, and the image's cvc5 prints `cvc5 1.4.1`.
- Extra probe: `--field-selector type=Opaque` is Forbidden.
- Afterwards I deleted the cluster and the worktree. `wp-e2e` (another chat) was not touched. The Dockerfile's base images are as on PR 7.

## 7. For the restack: the e2e read cases to bring

These are from `7-reads` `e2e/cases/cedar/reads.json`, each with its policy file under `e2e/cases/cedar/policies/`. They go to the Rust harness of #18, which needs list and watch steps for them (`7-reads` commit `3640e19` added those to the Python harness):
- `cedar-read-subset-holds`
- `cedar-read-forbid-overlap`
- `cedar-read-no-opinion-falls-through-to-rbac`
- `cedar-read-deny-beats-rbac`
- `cedar-read-all-namespaces-is-unknown-not-absent`
- `cedar-read-name-from-the-field-selector`
- `cedar-read-get-is-decided-without-selectors`
- `cedar-read-opt-in-gets-no-conditions`

The e2e schema in `7-reads` is the one copied to `crates/symcc/tests/data/schema.cedarschema`. It needs the `@apiGroup`/`@resource` annotations before the webhook can load it; the resource list is `crates/symcc/tests/data/resource-types.json`.

At the restack, `crates/symcc/tests/common/mod.rs` can point at the harness's copy instead.

## 8. Not done, not checked

- **Not run:** the kind e2e (the harness waits for the restack); GitHub Actions; arm64; cgroup v2; reads under load against the API server's timeout.
- **`kca-symcc` tests without `--test-threads=1`:** the source branch said to run them single-threaded. I ran everything with `--test-threads=1` only.
- **`7-reads` documents:** the formal-model proofs and the review documents are not brought (plan 7.2).
- **Leftovers:** the old attempt is in `stash@{0}`, and the full working tree in the local branch `pr8-wip-full`. Both are local only and not pushed.
