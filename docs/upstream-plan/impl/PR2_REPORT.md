# PR 2 report: `upstream-2-layout`

Date 2026-12-15. Base: `upstream-1-tests-e2e` at `a85f08b` (PR 1). cvc5 1.3.1 throughout.

## Branches and PR

| Branch | Head | PR |
|---|---|---|
| `upstream-2-layout` | `9a194b9` | [#19](https://github.com/luxas/kubernetes-cedar-authorizer/pull/19), draft, base `upstream-1-tests-e2e` |
| `upstream-2-with-ci` (local, `/local/home/luxask/code/wt/kca-upstream-2`) | one workflow commit on top of `9a194b9` | not pushed (workflow permission) |

Worktree: `/local/home/luxask/code/wt/kca-upstream-2`.

## Workflow files: PR 2 changes both

Copies: `impl/workflows/upstream-2-layout/.github/workflows/{ci.yml,e2e.yml}`.
- `ci.yml`: `cargo test --workspace --locked --all-targets -- --test-threads=1` (it was without `--workspace`; the check step calls `make check-test-targets`, which now has `--workspace`). Not run on Actions.
- `e2e.yml`: the path filter watches `crates/**` instead of `src/**`.
The owner pushes PR 0's `ci.yml` and PR 1's `e2e.yml` first; these two are modifications of them.

## Commits (all with the Co-authored-by trailer; each ran `cargo test --workspace --locked --all-targets` on its own, via `git rebase -x`)

1. `38289a7` Move the code into the crates kca-schema, kca-webhook and kca-core. Result: 23 passed, 0 failed (= PR 0 + PR 1).
2. `6dfa8d4` Add the pure decision types and the fail-closed KubernetesAuthorizer stub. Result: 39 passed (23 + 15 + 1).
3. `9a194b9` Add the 18 interface tests of the authorizer, ignored until it is real. Result: 39 passed, 18 ignored.

## Tests per target (tip `9a194b9`)

| Target | Passed | Ignored |
|---|---|---|
| `kca-core` lib (decision types, in-file) | 15 | 0 |
| `kca-core` `tests/facade_stub.rs` | 1 | 0 |
| `kca-core` `kubernetes_builder` | 0 | 6 |
| `kca-core` `kubernetes_builder_absent_attributes` | 0 | 3 |
| `kca-core` `kubernetes_builder_name_and_schema` | 0 | 2 |
| `kca-core` `kubernetes_principal_version_verbs` | 0 | 7 |
| `kca-schema` lib | 8 | 0 |
| `kca-schema` `schema_gen` | 0 (bin) | 0 |
| `kca-webhook` lib | 8 | 0 |
| `kca-webhook` bin | 0 (bin) | 0 |
| `kca-webhook` `authorize_cases` | 2 | 0 |
| `kca-webhook` `http_contract` | 4 | 0 |
| `kca-webhook` `symcc_smoke` | 1 | 0 |

PR 0 + PR 1 tests, unchanged: the 16 of the old lib are now 8 (`kca-schema`) + 8 (`kca-webhook`); the other 7 are the same files. 23 in all, same names. New live: 15 + 1. Ignored: 18, each with the reason "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion". Run with `--include-ignored` against the stub, **all 18 fail** (non-vacuous): `cargo test -p kca-core --locked --tests -- --include-ignored` gives 6 + 3 + 2 + 7 failures. `make check-test-targets` lists every target with at least one test (the two bin targets exempt).

`Cargo.lock`: only the workspace packages change (`kubernetes-cedar-authorizer` out; `kca-core`, `kca-schema`, `kca-webhook` in); no third-party version changed. `cargo fmt --all -- --check` is clean.

## Flow checks on this host (cgroup v1 settings)

- `docker build .` (BuildKit): ok; the binary is built with `-p kca-webhook --bin kubernetes-cedar-authorizer`.
- `e2e/run.sh`: `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3` (log `impl/PR2_e2e_run.log`).
- `make kind demo KIND_CONFIG=localdev/kind-cgroupv1.yaml`: all 5 checks passed (log `impl/PR2_make_kind_demo.log`). Not run: `make e2e` as such (it calls `e2e/run.sh`, which I ran), `make local-docker`.
- Another chat's cluster `kca-review-pr1-control-plane` and `wp-e2e-control-plane` were running; I did not touch them. The shared `kind-registry` container was running and reused.

## What the move changed (edits beyond paths)

- `kca-schema`: `pub mod core`; the `core` statics that the old code uses (`PRINCIPAL_*`, `RESOURCE_*`, `ENTITY_NAMESPACE`, `MAP_*`, ...) went from `pub(crate)` to `pub`; `EntityWrapper` and its `name` are `pub`; `use crate::schema;` in tests became `use crate as schema;`; `title_case` and `assert_golden` copied into its `util.rs`; golden and fixture paths in the tests lost their `src/schema/` prefix. `rustfmt` then re-wrapped a few statics whose line length changed (about 60 lines in `core.rs`).
- `kca-webhook`: `crate::schema::` became `kca_schema::` (4 files); `pub mod schema;` removed from the lib; `[lib] name = "kubernetes_cedar_authorizer"` keeps `main.rs` unchanged. Its `util.rs` keeps `title_case` and `assert_golden`.
- Both crates take their dependencies from `[workspace.dependencies]` in the root `Cargo.toml`.
- `kca-core` scrub: the three pure-type files were taken from `7-reads` and the Lean, plan and review references removed from comments (doc comments say "Go `X`" only); one function and one test were renamed because the scrub regex `lean_` matches `boolean_` (`boolean_by_letter` to `outcome_by_letter`, `boolean_or_error_to_...` to `outcome_to_...`). The GO-1 note reads "a known difference, to be linked to the Kubernetes issue" (FOLLOWUPS 11). The 18 tests were rewritten: `CedarConfiguration { .. }` became `KubernetesAuthorizer::new(SCHEMA, policies, resource_types, 128)`, `KubernetesEntityBuilder::new(..).is_ok()/is_err()` became `KubernetesAuthorizer::new(..)`, header comments neutral. The three `builder_to_concrete_is_none` asserts (and their trait) were removed for the PR 4 module test (the plan said two; there are three).
- Scrub gate (plan 7.2) over the added lines of `a85f08b..HEAD` (`-M`, `Cargo.lock` excluded): 0 matches.

## Deviations from the plan

1. `kca-core` has `serde_json` as its only dependency (for `ConditionsData`); plan said no Cedar, no I/O: true. `sha2` is not in it (PR 4 needs it).
2. The façade lives in `crates/core/src/facade.rs`, re-exported as `kca_core::kubernetes::KubernetesAuthorizer` as planned. It also has `condition_limit()` (the stub keeps the value, so the field is not dead code).
3. No `kca-legacy` crate (as decided); `kca-webhook` does not depend on `kca-core` yet.
4. The plan's README and Dockerfile edits: done; no `.dockerignore` change (`**/target` covers `crates/*/target`).
5. The plan said "Edits: 8 statics `pub`": it is the set the old code imports, found by compiling (every `pub(crate) static` of `core.rs` became `pub`).
6. The e2e ran once (31 of 31), not 5 times; the code the e2e exercises is unchanged by the move.

## Follow-ups

None new for the stack. `FOLLOWUPS.md` 11 (GO-1 link) applies to `conditions_map.rs` as before.

## Not run or not checked

`make e2e` through make (ran `e2e/run.sh`); the e2e with `--repeat 5`; `make local-docker`; GitHub Actions; cgroup v2; arm64 image; mutation checks for the stub (the stub test and the 18 failing tests are the check).
