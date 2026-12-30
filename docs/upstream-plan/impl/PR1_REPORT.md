# PR 1 report: `upstream-1-tests-e2e`

Date 2026-12-15. Base: `upstream-0-working-baseline` at `8c477e3` (PR 0 after its fix round, cvc5 1.3.1).

## Branches and PR

| Branch | Head | PR |
|---|---|---|
| `upstream-1-tests-e2e` | `a85f08b` | [#18](https://github.com/luxas/kubernetes-cedar-authorizer/pull/18), draft, base `upstream-0-working-baseline` |
| `upstream-1-with-ci` (local, `/local/home/luxask/code/wt/kca-upstream-1`) | e2e.yml commit on top of `e6e6145` | not pushed: GitHub rejects workflow files from the App; the owner pushes it |
| `upstream-plan-files` | updated with this report, the FOLLOWUPS and the plan | PR #16 |

Workflow copy: `/local/home/luxask/code/wt/kca-upstream-notes/impl/workflows/upstream-1-tests-e2e/.github/workflows/e2e.yml` (PR 0's `ci.yml` is in `impl/workflows/upstream-0-working-baseline/`). `e2e.yml` was not run on Actions.

## Commits (all with the Co-authored-by trailer)

1. `4f94dd8` Test the real binary over HTTPS: 32-case table and contract tests
2. `e6e6145` Add the kind end-to-end harness and 37 cases for conditional_authz_4 (also the `make e2e` target and the README text)
3. `a85f08b` Wait at most 10 seconds for the server to be ready (so a mutant that never becomes ready fails in 40 s, not 150 s)

## Tests run per target (cvc5 1.3.1 first on `PATH`; run at each of the 3 commits)

| Target | Tests |
|---|---|
| `src/lib.rs` | 16 passed |
| `src/main.rs`, `src/bin/schema_gen.rs` | 0 (bin targets, exempt) |
| `tests/authorize_cases.rs` | 2 passed (`cases_with_the_default_response_type`, `cases_with_the_cel_response_type`) |
| `tests/http_contract.rs` | 4 passed |
| `tests/symcc_smoke.rs` | 1 passed |

Total 23 (17 of PR 0 + 6). `make check-test-targets` lists them all with at least 1 test. The tree is clean after a run.

Case counts printed by `authorize_cases`: **32 cases: live 32, ignored 0, vacuous 0**; 6 response-type rows (3 `cedar`, 3 `cel`), of which 4 check the conditional detail (one condition set, `allowed` false, `denied` unset, one condition, effect `Allow`, type, and the condition text). The plan counted 38 rows (32 + 6) and 4 contract tests.

The 2 cases that gave HTTP 500 on cvc5 1.4.1 (node-1 watch pods without selectors; nodeName in {1,2}) are **live** and pass on 1.3.1. cvc5 off `PATH`: `test_is_authorized`, `test_symcc`, both `authorize_cases` tests and `a_review_gets_a_review_back` fail with the "cvc5 not found" message; the other 3 contract tests do not need cvc5 and pass.

## Mutation checks (scratch worktree, all reverted)

- `main.rs`: `allowed` flipped to `!=`: both `authorize_cases` tests fail; the 4 contract tests still pass (the contract test checks the shape, not the value).
- `main.rs`: default `AUTHORIZATION_RESPONSE_TYPE` changed from `cedar` to `cel`: `cases_with_the_default_response_type` fails, the cel one passes.
- `main.rs`: the `/readyz` route removed: all 4 contract tests fail ("the server did not start: the server was not ready after 10s").
- e2e, one expected outcome flipped (`demo-secret-list-field-selector-allowed` expects `forbidden`): the run fails that case (exit 1).
- e2e without `AUTHORIZATION_RESPONSE_TYPE=cel` (`--response-type cedar`, demo set): 4 of 14 live cases fail (creates answer HTTP 500: the API server cannot read a Cedar condition), exit 1.
- Not done: mutants of the case table's fixtures; a mutant that makes a non-JSON body return 200.

## kind end-to-end

The kubelet of `conditional_authz_4` starts on this cgroup v1 host with `failCgroupV1: false`, `cgroupDriver: cgroupfs` and containerd `SystemdCgroup = false` (kept in the harness, applied only when `/sys/fs/cgroup/cgroup.controllers` is missing; kind's defaults on cgroup v2). I also tried `cgroupsPerQOS: false` and `enforceNodeAllocatable: ["none"]` first: they are not needed. Took about 25 minutes of the 45.

Run: `e2e/run.sh --repeat 5` (fresh cluster `kca-e2e`, node image `kindest/node:luxas_conditional_authz_4_latest` built by `make node-image`, webhook image built from the PR 1 tree):

```
summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 5, webhook restarts 3
```

155 PASS lines (31 cases x 5), 0 FAIL. Cluster up in 35 s. Full log: `impl/PR1_e2e_run.log`. Case counts: **37 cases, 31 live, 6 pending, 0 ignored**. The three sets and their live counts: demo 14 (+1 pending), rbac 10 (+3 pending), conditional 7 (+2 pending).

Pending cases, each with its reason in the JSON:
- `demo-configmap-owner-label-create-allowed`, `cond-create-data-key-allowed`, `cond-forbid-request-body`: the old translation emits `has(map['key'])` for `hasTag`; the API server rejects it as CEL (checked with a ValidatingAdmissionPolicy: "invalid argument to has() macro"), so such a condition never allows. A forbid with it makes every create fail with HTTP 500.
- `rbac-forbid-beats-rbac-grant`: the old core answers NoOpinion for a forbid (the reason says "denied by policies" but `status.denied` is unset), so the RBAC grant allows. The old unit table expects `no_opinion` for it too.
- `rbac-subresource-token-create-allowed` and `rbac-subresource-other-user-forbidden` (vacuous without the first): a policy on `core::serviceaccounts_token` does not match a request on `serviceaccounts/token` ("no allow policy matched"); policies on `resource.resourceCombined`, `resource.name` or `resource.namespace` fail validation with the generated schema and make the old core answer 500 for every request of that kind. The rbac policy file therefore avoids name and namespace conditions.

Honesty notes: "forbidden" expectations are 403 from the chain. Most of them would also hold with no webhook (no RBAC grant), so a dead webhook is caught by the "allowed" cases and the forbid/RBAC control (`rbac-rbac-grant-alone-allows`), not by those. Reads: the demo set lists and watches secrets and configmaps with and without selectors (live).

## Deviations from the plan

1. **Case table**: the runner uses `curl` and `openssl` and a per-server certificate under `target/tmp`; the fixture is the existing `src/cedar_authorizer/testfiles/simple.cedar` + `tests/data/symcc/simple.cedarschema` (no copy). Two libtest functions, not 38; the 38 rows are inside them.
2. **Harness not copied from `7-reads`**: that harness targets Kubernetes v1.38 (`conditionsReview`, counters, the Go stand-in). I wrote a smaller one for the old API server and reused `api.py` and the kind and cgroup v1 pieces of `cluster.py`. No `casekit.py`, no generators, no `mutate.sh`, no self-test (`test_run.py`): the case JSON is hand-maintained (generated once by scripts kept outside the repo, in `impl/tools/`).
3. **37 cases** (the plan said about 25), of which 6 pending. Names: `e2e/cases/old/{demo,rbac,conditional}.json`, `e2e/policies/old/{demo,rbac,conditional}.cedar`. `e2e/.gitignore` un-ignores `old` (the root `.gitignore` ignores a directory named `old`).
4. **Contract test 4**: one test for each of `/healthz` and `/readyz`, so 4 tests as planned (healthz, readyz, non-JSON, review shape). I dropped a fifth test (a review without attributes): the old binary answers 500, not 4xx (FOLLOWUPS 27).
5. **`make e2e`** target, and `e2e/run.sh` builds the image with `docker build` and loads it with `kind load`; no registry.
6. **Schema for the e2e**: `localdev/mount/e2e.cedarschema`, not a copy.
7. **No `e2e.yml` on the branch** (permission); no flake run on Actions.
8. The plan's "6 response-type cases: 3 with cel, 3 with the cedar default" are the rows above; the "4 conditional-detail checks" are the 4 rows with a conditional answer.
9. Scrub gate (plan 7.2) over the added lines of `8c477e3..a85f08b`, excluding `Cargo.lock`: 0 matches (run on the staged diff before commit 2 and the tests before commit 1).

## Follow-ups added to FOLLOWUPS.md

Items 24 to 29 (cvc5 and decoder; PR 0 fix round; the old-core limits behind the 6 pending cases; HTTP 500 for a review without attributes; the unit-test error handling; `e2e.yml` not run).

## Not run or not checked

`e2e.yml` on Actions; cgroup v2; kind v0.29.0 and v0.31.0 (only v0.33.0 used); `docker build` of the final PR 1 tree on arm64; the e2e with `--repeat 5` after the last commit (`a85f08b` only touches `tests/support/server.rs`, not the e2e); fmt of PR 1 files was run with `rustfmt` on the three new Rust files, not on the whole tree (`cargo fmt -- --check` is clean at PR 1's tip too).
