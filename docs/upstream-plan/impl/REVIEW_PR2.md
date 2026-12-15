# Blind review of PR 2 (#19, `upstream-2-layout` at `9a194b9`, base `a85f08b`)

Reviewer: blind, report-only. Scratch worktrees `kca-review-pr2` and `kca-review-pr2-mut` (detached; removed after the review, `cargo clean` done), nothing committed or pushed. Raw logs in `/local/home/luxask/code/wt/kca-review-pr2-out/` (`test_<sha>.log`, `test_189.log`, `ignored_run.log`, `e2e_run.log`, `docker_nocache.log`, `move.diff`, `mutate.sh`). Tools: cvc5 1.3.1 (`[git ea1b484]`, copied from the PR 1 review's checkout and put first on `PATH`), Rust 1.99 stable and 1.89.0, kind v0.33.0, cgroup v1 host. I read `PR2_REPORT.md` only after forming the findings below.

## Findings

### Blocker
None.

### Major

**M1. The scrub leaks review ids that the plan 7.2 regex cannot see.** Plan 7.2 says "plan, decision and review ids; ... mutant ids" go. Two comments carry them, in the form `G5` / `D1`, which the gate (`\b[A-Z]{1,2}-[0-9]+\b`, `\b[MN][0-9]{1,3}\b`) does not match, so the "0 matches" in PR2_REPORT is true and still misses them:
```
crates/core/tests/kubernetes_builder.rs:249:  /// Service accounts and nodes carry the username as `name` and their groups (mutation check 3: G5, G6, G8).
crates/core/src/decision.rs:139:             /// Mutation check 3: D1.
```
Found with `git diff -M a85f08b 9a194b9 -- . ':!Cargo.lock' ':!*.json' | grep '^+' | grep -nE "\b[A-Z]{1,3}[0-9]{1,3}\b|[Cc]heck [0-9]"` (only these two hits).
Fix: delete `(mutation check 3: G5, G6, G8)` and the doc line `/// Mutation check 3: D1.` (the `#[test]` needs no doc). Extend the gate with `\b[A-Z]{1,2}[0-9]{1,2}\b` and `[Mm]utation check`, reviewing hits by eye (it will also hit `SHA-256`-like words, `X-509`, `V1`).

### Minor

**m1. A Lean theorem name and a dangling "spec" remain in `conditions_map.rs`.**
```
crates/core/src/conditions_map.rs:12:  /// Go `Condition` as data. A condition of the Cedar authorizer never carries an evaluate function (`ConditionOfCarriesPolicy`).
crates/core/src/conditions_map.rs:97: /// This is the spec's rule, which differs from Go's in the Allow effect (a known difference, to be linked to
crates/core/src/conditions_map.rs:98: /// the Kubernetes issue): an
```
`ConditionOfCarriesPolicy` is a Lean theorem name (it is not defined anywhere in this repo). "the spec's rule" refers to a spec that is not in the repo. "to be linked to the Kubernetes issue" is a placeholder; the sentence also has a stray line break after `an`. Fix: line 12 drop the parenthesis. Lines 97-99: "This differs from Go's rule in the Allow effect (known difference, tracked in <issue URL once filed>): an unevaluatable Allow condition takes precedence over an error." Use the real link, or say nothing, before the PR leaves draft (the owner said the issue will be filed before launch).

**m2. Five empty doc comments (`///` alone) in `decision.rs` and `conditions_aware_decision.rs`.** These are what is left after deleting "Lean `X`" from one-line docs. `cargo clippy --locked -p kca-core --all-targets` reports `5 x warning: empty doc comment` (plus 2 x `this if has identical blocks`, which are in the code from `7-reads`, not new). Locations: `DecisionSet::{has,singleton,union,empty}` and `ConditionsAwareDecision::of_conditions_map`. Fix: write the sentence the Lean name stood for, e.g. `/// Whether the set holds the decision.`, or drop the line. Does not affect CI today (no clippy step in `ci.yml`).

**m3. The PR text names "plan section 6.3" and "(#18)".** `gh pr view 19 --json body` starts `PR 2 of the stack (plan section 6.3), base ...`. The PR text goes upstream; plan references are in the scrub list. Fix: replace by `PR 2 of the stack; base #18`.

**m4. Commit 1 (`38289a7`) fails `make check-test-targets`, the first CI step.** `kca-core` is an empty lib there.
```
== 38289a7
kca_core: 0 tests
test target kca_core lists no tests
make: *** [check-test-targets] Error 1
```
`cargo test --workspace` passes at all three commits (below), and CI runs the tip, so nothing breaks on the PR. If someone bisects with the full `ci.yml` steps, commit 1 is red. Fix (optional): in commit 1 leave `crates/core` out of `members` and add it in commit 2, or accept and say so in the PR text. At `6dfa8d4` and `9a194b9` the target check passes.

**m5. The gate `check-test-targets` counts ignored tests as tests** (`--list` prints `: test` for them). A target whose tests are all `#[ignore]` still passes the gate. For this PR it is intended (the 18 are listed), but the gate then does not protect the four interface test files from staying ignored after PR 4. PR 4's stated edit ("delete `#[ignore]`, nothing else") should be checked by the PR 4 review with `--include-ignored` off. No fix here; a note for PR 4: assert `0 ignored` for those four targets in its report.

**m6. Public method `KubernetesAuthorizer::condition_limit()` is not in the plan 6.3 table and has no caller anywhere.**
```
git grep -n "condition_limit()" 7-reads -- crates   (no output)
```
The author lists it as deviation 2 (it keeps the field from being dead code). It is public API of a crate that PR 4 turns real. Fix: delete the field and the getter and name the argument `_condition_limit` like the other unused arguments. If the author keeps it, PR 4 must keep or delete it deliberately.

### Nit

**n1.** `kubernetes_builder.rs` module doc says "one test per row of the table of what is known when": no such table exists in this repo (it was the plan's 1.3). Say "one test per attribute that is known (or not) at authorization time".

**n2.** The reformatting of `PRINCIPAL_SERVICEACCOUNT` and `RESOURCE_NONRESOURCEURL` in `crates/schema/src/core.rs` (about 60 lines re-indented, because `pub static ... LazyLock::new(|| EntityWrapper {` now fits on one line) makes the move diff larger than the edit. I checked it is whitespace only (see "Pure move" below). Could be avoided with `#[rustfmt::skip]`, but rustfmt output is the repo's convention; leave it.

**n3.** Test names renamed to avoid the substring `lean_` (`boolean_by_letter` to `outcome_by_letter`, `boolean_or_error_to_condition_evaluation_result` to `outcome_to_condition_evaluation_result`). Harmless; it will show up as a rename diff against `7-reads` in PR 3/4 (the 15 in-file tests are otherwise identical). A one-line note in the PR text would save the PR 3 reviewer time.

**n4.** `title_case` and `assert_golden` now exist twice (`kca-schema` and `kca-webhook` `util.rs`). Documented, and PR 6 deletes the webhook side; fine.

## Answers to the central questions

1. **Pure move: yes, with the edits listed.** `git diff -M --numstat a85f08b 38289a7` shows 58 renames, 44 of them at 100% similarity; the other 14 renames and the 6 new files (3 `Cargo.toml`, `crates/core/src/lib.rs`, plus root files) I read line by line (`move.diff`, 860 lines):
   - `kca-schema`: `pub(crate)` to `pub` for `RESOURCE_ACTION_ANY`, `NONRESOURCE_ACTION_ANY`, `PRINCIPALS`, `PRINCIPAL_{USER,UNAUTHENTICATEDUSER,SERVICEACCOUNT,NODE}`, `ENTITY_NAMESPACE`, `RESOURCE_{RESOURCE,NONRESOURCEURL}`, `MAP_STRINGSTRING{,SET}` (12, not "8" as plan 6.3 says, justified: compile-driven; note `ENTITY_OBJECTMETA` was already `pub`), `pub(crate) mod core` to `pub mod core`, `EntityWrapper` and `name` `pub`; `use crate::schema;` to `use crate as schema;`; `crate::schema::core::` to `crate::core::`; golden/fixture paths lose `src/schema/`; `schema_gen.rs` imports `kca_schema::{..}`; `util.rs` gains `title_case` and `assert_golden` (copied byte for byte from the webhook's `util.rs`, checked by eye); whitespace-only re-wrap of 2 statics in `core.rs`, and of 4 `assert_golden(...)` calls.
   - `kca-webhook`: `crate::schema::core` to `kca_schema::core` in `authorizer.rs`, `entitybuilder.rs`, `kube_invariants/schema.rs` (3 places incl. the test); `pub mod schema;` removed from `lib.rs`. Nothing else in the old code changed (the other files of the old code are 100% renames).
   - Root: `Cargo.toml` to a workspace with `[workspace.dependencies]` (dependency lines unchanged), `Dockerfile` (`COPY crates/`, `-p kca-webhook --bin kubernetes-cedar-authorizer`), `Makefile` (`--workspace` twice), README (Layout section, paths), `e2e/README.md` (one path).
   - Behaviour: none changed. Golden and `include_str!` path of `authorizer.rs:781` (`../../tests/data/symcc/simple.cedarschema`) still resolves (tests pass). `[lib] name = "kubernetes_cedar_authorizer"` and the bin name keep every `use kubernetes_cedar_authorizer::` and `-p`/`--bin` consumer working; I grepped `Makefile`, `Dockerfile`, `README.md`, `e2e/`, `localdev/`, workflows for `src/`, `cargo`, `target/`, `-p`: no stale reference.
2. **Stub: fail-closed, signatures match plan 6.3.** `new(&str, &[(&str,&str)], Vec<ResourceType>, usize) -> Result<Self, String>` returns `Ok`; `authorize` returns `NoOpinion`; `conditions_aware_authorize` returns `Unconditional(NoOpinion)`; `evaluate_conditions(&ConditionsAwareDecision, &ConditionsData)` returns `Deny`. Matches the table. `7-reads` has no `KubernetesAuthorizer` (it has `CedarConfiguration<Builder>` with `authorize(&Attributes) -> Decision`, `conditions_aware_authorize(&Attributes) -> ConditionsAwareDecision`, `evaluate_conditions(&ConditionsAwareDecision, &ConditionsData) -> Decision`), and the stub's argument and return types match those. `Attributes`, `ConditionsData`, `UserInfo`, `SelectorRequirement`, `ResourceType` are field-for-field the `7-reads` structs (diffed). Constructor drops the `Schema`/`Policies` parse errors of the real implementation (stub accepts anything, including an invalid schema): fine for a stub, and the 2 `is_err()` asserts then fail against it, as they should. The caveat is m6.
3. **Non-vacuity: yes.** `cargo test --locked -p kca-core --no-fail-fast --test kubernetes_builder --test kubernetes_builder_absent_attributes --test kubernetes_builder_name_and_schema --test kubernetes_principal_version_verbs -- --include-ignored`:
   ```
   kubernetes_builder:                    0 passed; 6 failed
   kubernetes_builder_absent_attributes:  0 passed; 3 failed
   kubernetes_builder_name_and_schema:    0 passed; 2 failed
   kubernetes_principal_version_verbs:    0 passed; 7 failed        (18 of 18 fail)
   ```
   The failures are assertion failures on the decision or on `is_err()`/`ConditionsMap` shape (`assertion left == right failed` x6, `!issued.is_unconditional()` x3, `panic!("expected a ConditionsMap")` x2, one per remaining test), not panics from construction. Bodies versus `7-reads` (both sides rustfmt'ed, `diff`): only the constructor rewrite, the `use` lines, the `#[ignore]` lines, comment scrubbing, and removal of the 3 `builder_to_concrete_is_none` asserts plus their helper trait (`kubernetes_principal_version_verbs.rs` lines 209, 214, 241 of the original; the plan says "two", the author says three, I count three; this agrees with the author). Tests RUN per target at the tip (cvc5 1.3.1): `kca_core` 15, `facade_stub` 1, 4 interface targets 0 run / 6, 3, 2, 7 ignored, `kca_schema` 8, `schema_gen` 0 (bin), `kubernetes_cedar_authorizer` lib 8, bin 0, `authorize_cases` 2, `http_contract` 4, `symcc_smoke` 1. No non-bin target runs 0 tests except the 4 interface targets, which hold the 18 ignored. Totals: 39 passed, 18 ignored (matches PR 1 baseline of 23 plus 15 plus 1). **Not done:** running the 18 against a real implementation (none exists on this branch; the original tests on `7-reads` use a different constructor).
4. **Each commit passes.** `cargo test --workspace --locked --all-targets -- --test-threads=1`, stable 1.99, run at each: `38289a7` exit 0 (23 passed), `6dfa8d4` exit 0 (39 passed), `9a194b9` exit 0 (39 passed, 18 ignored); 0 compiler warnings in all three logs. Tip also on Rust 1.89.0: all targets ok, same counts (`test_189.log`). `cargo fmt --all --check` clean. See m4 for `make check-test-targets` at `38289a7`.
5. **`Cargo.lock`: no third-party change.** `git diff a85f08b 9a194b9 -- Cargo.lock`: the only changed lines are the removed `kubernetes-cedar-authorizer` package and the added `kca-core`, `kca-schema`, `kca-webhook` packages (their dependency lists are the old package's list, split). No `version =`/`checksum` line of a third-party package changed.
6. **Flow.** `docker build --no-cache -t kca-review-pr2-img:nocache .` ok (cargo build 1m09s; the image's `cvc5 --version` prints 1.3.1). `CLUSTER_NAME=kca-review-pr2-e2e ./e2e/run.sh` (cgroup v1 handled by the harness) printed `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3`; 31 `PASS` lines in `e2e_run.log`; the 6 pending are the same 6 as PR 1 (hasTag translation x3, serviceaccounts/token x2, forbid-beats-grant). The harness deleted its cluster; `kind get clusters` afterwards lists only `kca-review-pr1` and `wp-e2e`, which I did not touch. The node image `kindest/node:luxas_conditional_authz_4_latest` was already present (built 39 minutes before I started, I did not rebuild it, so I cannot vouch for its provenance beyond the tag).
7. **Scrub.** Plan 7.2 gate over the whole tree at `9a194b9` (`git grep -nIE '<gate>' 9a194b9 -- . ':!Cargo.lock' ':!*openapi-core-v1.json'`, ignoring `docs/`): 0 matches. Extra greps (`claude|kiro|anthropic|plan|review|F-n|D-n`) find only `SubjectAccessReview`, `reviewable` (an existing Makefile target) and test data. Commit messages of the 3 commits are clean except the `Co-authored-by: Claude` trailer (required). Hits beyond the gate: M1, m1, m3, n1.
8. **Mutations, deterministic** (scratch worktree `...-mut`, one edit to `crates/core/src/facade.rs` each, `cargo test -p kca-core --test facade_stub`, `mutate.sh`):
   ```
   M1 authorize->Allow                              FAILED (1 failed)
   M2 authorize->Deny                               FAILED
   M3 conditions_aware_authorize->Unconditional(Allow)  FAILED
   M4 conditions_aware_authorize->Unconditional(Deny)   FAILED
   M5 evaluate_conditions->Allow                    FAILED
   M6 evaluate_conditions->NoOpinion                FAILED
   ```
   All 6 caught. The test pins the exact values, so it also fails on safer-looking changes (Deny from `authorize`); that is deliberate for a stub test. The test does not pass a `ConditionsMap` to `evaluate_conditions`, so "Allow only when given a ConditionsMap" is not covered; irrelevant for a stub that ignores its input.
9. **Workflow copies correct.** `diff` against PR 0's `ci.yml`: one line, `--workspace` added to the `cargo test` step. `check-test-targets` (called in `ci.yml`) carries `--workspace` in the Makefile. `e2e.yml` against PR 1's: the two `src/**` path filters (push and pull_request) become `crates/**`; `e2e/**`, `Cargo.toml`, `Cargo.lock`, `Dockerfile`, `Makefile`, `localdev/**` and the workflow file stay; `demo/**` is not in either list (not touched by the layout). Complete. The workflows are not on the branch (as stated); not run on Actions.

## Checked and correct (summary)
- Rename detection: 44 of 58 renames at 100%; the 14 with edits each read; no logic change in old code.
- Stub values, signatures, field-for-field data types versus `7-reads`; the 15 in-file tests of the three pure files are identical to `7-reads` after rustfmt, apart from comments and the two renamed test helpers (`diff` of both sides).
- 18 tests: 6+3+2+7, all `#[ignore = "..."]`, all fail against the stub with real assertions.
- 3 commits x `cargo test --workspace --locked --all-targets -- --test-threads=1`; tip also on 1.89.0; fmt clean; no warnings.
- `Cargo.lock` third-party versions; Dockerfile (no-cache) and kind e2e 31/31 live, 6 pending, cgroup v1.
- Tests leave the tree clean: `git status --short` empty after every run.
- Both workflow copies.

## Not checked
- GitHub Actions run of either workflow (no Actions access); cgroup v2; arm64 image build.
- `make e2e` through make (I ran `e2e/run.sh`, which `make e2e` calls), `--repeat 5`, `make kind demo`, `make local-docker`.
- The 18 tests against a real authorizer (none on this branch). Whether PR 4 can make them pass is outside this PR.
- The node image's content (reused as found).
- `docs/`, PR 1 files and case JSON for scrub (out of this PR's diff except as listed).
- clippy on `kca-schema`/`kca-webhook` (moved code, not a changed behaviour).

## Verdict
1 major (M1), 6 minor (m1 to m6), 4 nit (n1 to n4); no blocker.
