# Fixes for PR 2 (#19): review `REVIEW_PR2.md`

PR 2 tip: `ddc3347` on `upstream-2-layout` (was `9a194b9`), **then restacked onto the PR 1 fixes as `3f7a476`** (pure rebase; `017a4b4`, `b7fd424`, `4b9a083`, `916956f`, `3f7a476` are the commits below in the same order; see `FIXES_PR1.md`). PR 3 is now `c5b2aa5`, `081c4fc`. Commits 1 and 2 were rewritten (m4), the fixes are two new commits on top, and the branch was force-pushed with lease. Before the push I checked that PR 3's head (`cdc5b41`) is not an ancestor of the new base. PR 3 was then restacked: `upstream-3-core` is now `823a749`, `e990bb4` (#20), also force-pushed with lease.

New PR 2 commits:

| Commit | What |
|---|---|
| `d341b16` | Move the code into the crates kca-schema and kca-webhook (kca-core no longer created here) |
| `2ffcdd0` | Add kca-core: the pure decision types and the fail-closed KubernetesAuthorizer stub (crate, workspace member and lock entry now here) |
| `33c9ea3` | Add the 18 interface tests, ignored until the authorizer is real (unchanged) |
| `a82c896` | Clean up comments of the decision types and interface tests (M1, m1, m2, n1) |
| `ddc3347` | Drop the unused condition_limit of the KubernetesAuthorizer stub (m6) |

The tip of the first three commits is byte-identical to the old tip `9a194b9` (`git diff 9a194b9 33c9ea3` is empty).

| Finding | Commit or place | Evidence |
|---|---|---|
| **M1** review ids the gate misses (`G5, G6, G8`, `D1`, "mutation check 3") | `a82c896` | Both comments removed. Gate widened with `\b[A-Z]{1,2}[0-9]{1,2}\b\|[Mm]utation check\|[Cc]heck [0-9]` in `impl/tools/scrub_gate.sh` (the old and the widened regex, added lines, `Cargo.lock` and `openapi-core-v1.json` excluded) and in plan 7.2 on `upstream-plan-files`. Run on every pushed branch: PR 0 (`0543dde..upstream-0-working-baseline`) 0 hits; PR 1 (`..upstream-1-tests-e2e`) 0 hits; PR 2 (`..upstream-2-layout`, new tip) 0 hits (2 before the fix: exactly M1's lines); PR 3 (`..upstream-3-core`) 2 hits, both the cvc5 datatype name `R1` in the doc of `model_decoding.rs` (`((as some (Option R1)) R1)`, `Symbol("R1")`), which the eye check allows. |
| **m1** proof name and "spec" in `conditions_map.rs` | `a82c896` | `(`ConditionOfCarriesPolicy`)` removed. The `partially_evaluate` doc now reads "This differs from Go's rule in the Allow effect: here an unevaluatable Allow condition takes precedence over an error." The placeholder is gone (no issue link yet); FOLLOWUPS 11 says to add the link when the owner files the issue. |
| **m2** five empty doc comments | `a82c896` | `DecisionSet::{has, singleton, union, empty}` and `BooleanOrError::to_condition_evaluation_result` got their sentence; the trailing empty doc line of `ConditionsAwareDecision::of_conditions_map` became a second sentence. `cargo clippy --locked -p kca-core --all-targets`: no `empty doc comment` warning left. The 2 `this if has identical blocks` warnings remain (code from the source branch, not new). |
| **m3** "plan section 6.x" in PR texts | PR bodies | Removed from #17, #18, #19 and #20 (`gh pr edit`). #17 also said "Deviation from the plan, which kept the AL2023 runtime"; now "The AL2023 runtime image is replaced because its glibc ...". `grep -cE "plan section\|from the plan"` on all four bodies: 0. |
| **m4** commit 1 fails `make check-test-targets` | `d341b16`, `2ffcdd0` | `crates/core` is created in commit 2 with its workspace member and lock entry, not in commit 1. `git rebase -x` over all 5 commits, each running `cargo test --workspace --locked --all-targets --no-fail-fast` and `make check-test-targets` (cvc5 1.3.1): `d341b16` 23 passed, check exit 0; `2ffcdd0` 39 passed, exit 0; `33c9ea3` 39 passed / 18 ignored, exit 0; `a82c896` 39 / 18, exit 0; `ddc3347` 39 / 18, exit 0. |
| **m5** ignored tests count for the target gate | plan, PR 4 section | No code change. The plan's PR 4 section now says: the report must show **0 ignored** in the four interface targets after `#[ignore]` is deleted. I will put it in PR 4's checklist. |
| **m6** unused `condition_limit()` | `ddc3347` | Field and getter removed; the argument is `_condition_limit` like the others. Neither PR 4 nor PR 5 needs the getter: PR 4's real façade passes the limit to `CedarConfiguration`, which has its own `condition_limit` field. |
| **n1** "the table of what is known when" | `a82c896` | Module doc of `kubernetes_builder.rs`: "one test per attribute that is known (or not) then". |
| **n3** renamed test helpers | PR #19 text | One line: the two helpers renamed against their source, tests otherwise unchanged. |
| n2, n4 | not done | As the review says (rustfmt re-wrap kept; the duplicate helpers go in PR 6). |

## Checks on the new tips

- PR 2 `ddc3347`: tests per target as before (kca-core 15 + 1, 18 ignored; kca-schema 8; kca-webhook 8 + 2 + 4 + 1). `cargo fmt --all -- --check` clean. `facade_stub` passes without the field.
- PR 3 `e990bb4` after the restack: `git rebase -x` over its 2 commits: `823a749` 74 passed / 18 ignored, `e990bb4` 77 / 18, `make check-test-targets` exit 0 at both, fmt clean. The e2e on the restacked tip is in `PR3_REPORT.md`.

## Workflow copies

No workflow changes in the fix round. `impl/workflows/upstream-2-layout/` is unchanged. The local side branch `upstream-2-with-ci` was re-cut on `ddc3347` (`a61e2b8`).
