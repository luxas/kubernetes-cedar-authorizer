# PR 4 report: `upstream-4-kubernetes-builder`

Date 2026-12-15. Base: `upstream-3-core` at `a86a949` (PR 3 final, as the conductor said; `710bb9b` is its parent). cvc5 1.3.1 throughout.

## Branch and PR

| Branch | Head | PR |
|---|---|---|
| `upstream-4-kubernetes-builder` | `9eea13b` | [#22](https://github.com/luxas/kubernetes-cedar-authorizer/pull/22), draft, base `upstream-3-core` |

Worktree: `/local/home/luxask/code/wt/kca-upstream-4`. Workflow copies: `impl/workflows/upstream-4-kubernetes-builder/.github/workflows/{ci.yml,e2e.yml}`, identical to PR 3's. PR 4 changes no workflow.

## Commits (Co-authored-by trailer, `git commit -F`)

| Commit | What | `cargo test --workspace --locked --all-targets` | Warnings | `check-test-targets` | fmt |
|---|---|---|---|---|---|
| `4fde0d0` | Add the Kubernetes entity builder and the object converter (with `kubernetes_builder_details`, `kubernetes_shapes`, fixtures, `shapes.json`) | 110 passed, 0 failed, 18 ignored | 0 | exit 0 | clean |
| `e49ee3b` | Mark declared extra keys the user lacks as absent at authorization time (with `extra_closed_record`) | 111 passed, 0 failed, 18 ignored | 0 | exit 0 | clean |
| `9eea13b` | Make KubernetesAuthorizer real and run the 18 interface tests (stub and its test removed; `kubernetes_to_concrete`) | **130 passed, 0 failed, 0 ignored** | 0 | exit 0 | clean |

## Tests run per target (tip `9eea13b`)

| Crate | Target | Passed | Ignored |
|---|---|---|---|
| kca-core | lib (decision types 15, authorizer and adapter 15, object converter 9) | 39 | 0 |
| kca-core | `differential` | 1 | 0 |
| kca-core | `extra_closed_record` (new) | 1 | 0 |
| kca-core | `fail_closed` | 16 | 0 |
| kca-core | `kubernetes_builder` | 6 | **0** |
| kca-core | `kubernetes_builder_absent_attributes` | 3 | **0** |
| kca-core | `kubernetes_builder_details` (new) | 19 | 0 |
| kca-core | `kubernetes_builder_name_and_schema` | 2 | **0** |
| kca-core | `kubernetes_principal_version_verbs` | 7 | **0** |
| kca-core | `kubernetes_shapes` (new) | 5 | 0 |
| kca-core | `kubernetes_to_concrete` (new) | 2 | 0 |
| kca-core | `model_decoding` | 3 | 0 |
| kca-core | `reference_vectors` | 3 | 0 |
| kca-schema | lib / `schema_gen` (bin) | 8 / 0 | 0 |
| kca-webhook | lib / bin / `authorize_cases` / `http_contract` / `symcc_smoke` | 8 / 0 / 2 / 4 / 1 | 0 |

The four interface targets show **0 ignored** (the PR 2 review check, m5). The `facade_stub` target is gone, as planned. New in PR 4: in-file 9, `details` 19, `shapes` 5, `to_concrete` 2, `extra_closed_record` 1 = **36**, as the plan says. 18 interface tests are now live. The only change to the four interface files is the removal of the 18 `#[ignore = ...]` lines (`git diff` shows 18 deletions and nothing else).

## Mutants (deterministic, scratch worktree at `9eea13b`, each reverted; log `impl/PR4_mutants.log`)

| Mutant | Tests that fail |
|---|---|
| M1 no closed-record fix | `extra_closed_record::a_declared_extra_key_...`, `kubernetes_principal_version_verbs::username_uid_and_extra_are_principal_attributes_in_both_phases` |
| M2 markers only when `extra` is empty | `extra_closed_record` (the user with key `b`) |
| M3 markers also in the concrete path | 4: `kubernetes_to_concrete::a_version_...`, 3 in `kubernetes_principal_version_verbs` |
| M4 deletecollection stored-name branch removed | 2 in `kubernetes_principal_version_verbs` (`the_name_of_an_object_of_a_deletecollection_...`, `the_stored_name_is_taken_only_for_...`) |
| M5 empty `requestKind` version does not fail closed | `kubernetes_to_concrete::an_empty_request_kind_version_cannot_be_built`, `kubernetes_principal_version_verbs::an_empty_request_kind_version_fails_closed` |
| M6 `extra` dropped | 6, among them `username_uid_and_extra_...` and `extra_closed_record` |
| M7 `uid` dropped | `username_uid_and_extra_are_principal_attributes_in_both_phases` |
| M8 `groups` dropped | `kubernetes_builder::service_account_and_node_principals_carry_groups_and_names`, `kubernetes_shapes::every_shape_is_consistent_...` |
| M9 builder error not failing closed (an unknown version is skipped instead of an error) | both `kubernetes_to_concrete` tests. The interface test `a_version_the_schema_does_not_have_fails_closed` alone does not kill it: without the object the residual forbid errors at evaluation, which is also Deny. The `to_concrete` test is the one that sees it. |
| M10 missing version: the object goes under the first version | 4: both `kubernetes_to_concrete` tests and both version tests of `kubernetes_principal_version_verbs` |

## The `extra` fix

In `build_partial` only, after the principal is built, every key that the schema declares for the principal's `extra` record and that the user lacks gets `{"__extn": {"fn": "partial", "arg": "absent"}}`. The concrete request is unchanged. The fix is `mark_absent_extra_keys` in `kubernetes.rs`: 21 lines with its doc, against the plan's ≈ 12. `tests/extra_closed_record.rs` has one test with 4 assertions:
- user with `extra = {b}` under `!(principal.extra has a)`: `Unconditional(Allow)`;
- user with no `extra`: Allow;
- user with `a`: `Unconditional(NoOpinion)`;
- the partial request with the marker is built.
Without the fix, the first assertion gets a `ConditionsMap` with the policy as an Allow condition.

## Flow

- e2e (`e2e/run.sh` on `9eea13b`, cgroup v1 settings): `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3` (log `impl/PR4_e2e_run.log`). The webhook binary is unchanged by this PR.
- Server, env, binary, image, Dockerfile, Makefile, localdev, e2e: unchanged (`git diff --stat upstream-3-core HEAD` lists only `crates/core/**` and one README line). `Cargo.lock`: unchanged.

## Scrub

Sources are from `5-rust-webhook` (the state without reads): `kubernetes.rs` (builder part; the data structs stay as PR 2 made them), `object_converter.rs`, `kubernetes_builder_details.rs`, `kubernetes_shapes.rs`, `tests/fixtures/*`, `conformance/shapes.json` -> `crates/core/tests/data/shapes.json`. Removed: the Lean, plan and stage references in the module docs, plan decision ids, mutant ids (`C10`, `C11`, `E1`, `H9`, the M/N list of the details test), "spike", and two plan/review notes in `shapes.json`. The widened gate (`impl/tools/scrub_gate.sh`, with the Lean names) over the added lines of `a86a949..9eea13b`: **0 hits**. The commit messages and the PR text: 0 hits for the gate regex plus "stack", "plan", "spike".

## Deviations from plan 6.5

1. **Two `..Default::default()` lines** in `kubernetes_builder_details.rs` and `kubernetes_shapes.rs`: PR 2's `Attributes` has the read fields (`api_version`, selectors) that the `5-rust-webhook` tests do not set.
2. **`kubernetes_to_concrete.rs` has 2 tests with the 3 asserts** removed from the interface tests in PR 2 (the plan said 2 asserts; there were 3), each with a control (a version the schema has is built).
3. **Commit order**: the builder, then the fix, then the façade with the 18 tests. The 18 tests need both the builder and the fix (`username_uid_and_extra_...` fails without the fix), so each commit is green only in this order.
4. **Size**: about 1,980 non-data lines added (plan ≈ 1,150), because of rustfmt's default width, as in PR 3; 64 deleted (the stub, its test, the 18 ignore lines). Data: `shapes.json` 1,645 lines.
5. **Base** `a86a949`, not `710bb9b` (the conductor's correction).
6. README: the `crates/core` line now says the authorizer is real and that the webhook does not use it yet.

## Not run or not checked

GitHub Actions; cgroup v2; arm64; `make kind demo` (no change to the flow); `--repeat 5`; the façade's `new` error paths beyond the two `is_err()` asserts of the interface tests.
