# Fixes for PR 3 (#20): review `REVIEW_PR3.md`

The review was of `cdc5b41`. The same patches are now `c5b2aa5` and `081c4fc` (pure restacks onto the fixed PR 1 and PR 2). The fixes are two new commits on top, normal pushes (no rewrite): **`710bb9b`** (m1, m3, n1, and first m2 as `allow(deprecated)`) and **`a86a949`** (m2 with the new API). #20 head: `a86a949`. Each passes `cargo test --workspace --locked --all-targets` on cvc5 1.3.1 with 77 passed, 0 failed, 18 ignored.

| Finding | Commit or place | Evidence |
|---|---|---|
| **m1** Lean law name in a comment | `710bb9b` | `cedar_adapter.rs` `encode`: the comment reads "the encoded text must decode, and to the same JSON". `impl/tools/scrub_gate.sh` gets a third regex, `lean_names`: every name that follows "Lean" in a comment of the source branches (`5-rust-webhook`, `7-reads`) and is not a Rust identifier here: `CodecRoundTrip`, `cedarWorld`, `Consistent`, `staticResult`, `conditionOutcome`, `ResidualCodec`, `ConditionOfCarriesPolicy`, `ErroringForbidIsDenyAtAuthorization`, `OutOfScopeIsNoOpinion`, `partiallyEvaluateWithErrorCount`, `possibleDecisions`, `foldDown`, `conditionsAwareAuthorize`, `K8sAuthz` and 30 more. Positive control: on the unscrubbed `5-rust-webhook:crates/core/src/authorizer.rs` it matches 14 lines. On PR 3 before the fix it finds the `CodecRoundTrip` line; after the fix only the two allowed `R1` lines. PR 0, PR 1, PR 2: 0 hits each. |
| **m2** deprecation warnings | `710bb9b`, then `a86a949` | `710bb9b` added `#![allow(deprecated)]`; `a86a949` replaces that with the new API: `CompiledSchema::new`, `CompiledPolicySet::compile` and `check_implies_with_counterexample_opt` instead of `WellTypedPolicies` and `check_implies_with_counterexample` (a 6-line change), and removes the allow. cvc5 1.3.1 still answers with the same models, captured with a wrapper: tests 1 and 2 `(R2 (as none (Option R1)) ((as some (Option R0)) R0))`, test 3 `(R2 ((as some (Option R0)) (R0 "")) (as none (Option R1)))`. Workspace build: 0 warnings. |
| **m3** kca-core test uses a kca-webhook file | `710bb9b` | `crates/core/tests/support/cvc5.rs` is a copy of the webhook's helper, with a header that says so. `model_decoding.rs` uses `#[path = "support/cvc5.rs"]`. With cvc5 off `PATH` it fails with "cvc5 not found: put it on PATH or set CVC5 ... version 1.3.1 is required". The plan's PR 6 section now says the webhook copy goes with the old tests and that the cvc5 1.4.1 bump changes both copies. |
| **m4** lock items not in the PR text | PR #20 text | The tokio line now also names: added num-bigint 0.5.1 (beside 0.4.6) and windows-sys 0.61.2; removed io-uring 0.7.9 and backtrace with addr2line, adler2, gimli, miniz_oxide, object, rustc-demangle. |
| **n1** no description of the vectors file | `710bb9b` | `reference_vectors.rs` doc: "The file is fixed data. Do not edit it to make a test pass: a change of the rules needs the vectors to be computed again by an independent model, not by this code." |
| **n2** size above the plan | plan | Plan table and PR 3 section: about 2,600 non-data lines measured (rustfmt default width, plus `model_decoding`); data 3,941 lines, not 4,006. |
| n3 fmt on 1.89 | no action | `ci.yml` runs no fmt step; fmt is run on stable by hand (clean). |
| n4 "17" vs "23" | PR #20 text | Aligned: "The 17 tests of the old code (8 + 8 lib tests and `symcc_smoke`) and the 6 tests at the HTTP boundary pass on this lock". |

## Checks (cvc5 1.3.1)

- At `710bb9b` and `a86a949`: `cargo test --workspace --locked --all-targets --no-fail-fast` 77 passed, 0 failed, 18 ignored (same as before the fix; `model_decoding` 3, `reference_vectors` 3). At `a86a949` 0 compiler warnings.
- `make check-test-targets`: every target lists at least one test (`model_decoding: 3 tests`).
- `cargo fmt --all -- --check`: clean.
- No workflow file changes. The copies in `impl/workflows/upstream-3-core/` stay as they are.
- PR 3 content: only these files change: `710bb9b` (`cedar_adapter.rs` one comment line, `model_decoding.rs`, `reference_vectors.rs` doc, new `tests/support/cvc5.rs`).
- `a86a949` changes `model_decoding.rs` only. #18 and #19 were not touched. No PR head is an ancestor of its base (both pushes are fast-forwards of `upstream-3-core`, which is no PR's base).
