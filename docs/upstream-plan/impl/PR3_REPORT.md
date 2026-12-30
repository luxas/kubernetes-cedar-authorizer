# PR 3 report: `upstream-3-core`

Date 2026-12-15. Base: `upstream-2-layout` at `ddc3347` (PR 2 after its fix round, `FIXES_PR2.md`; PR 3 was restacked onto it, first written on `9a194b9` as `e64bba0`, `cdc5b41`). cvc5 **1.3.1** (owner decision during this PR, below).

## Branch and PR

| Branch | Head | PR |
|---|---|---|
| `upstream-3-core` | `e990bb4` | [#20](https://github.com/luxas/kubernetes-cedar-authorizer/pull/20), draft, base `upstream-2-layout` |

Worktree: `/local/home/luxask/code/wt/kca-upstream-3`. Workflow copies: `impl/workflows/upstream-3-core/.github/workflows/{ci.yml,e2e.yml}`, identical to PR 2's (cvc5 1.3.1, sha256 `1a1cda20…3ed1`): PR 3 changes no workflow.

## Commits (Co-authored-by trailer on each; each tested on its own with cvc5 1.3.1)

1. `823a749` Add the Cedar authorizer for writes, on Cedar ea938ca. `cargo test --workspace --locked --all-targets`: **74 passed, 0 failed, 18 ignored**.
2. `e990bb4` Test that the pinned symbolic compiler decodes an empty-record model (and the tokio bump its dev-dependency needs). **77 passed, 0 failed, 18 ignored**.

## Tests run per target (tip `e990bb4`, cvc5 1.3.1)

| Crate | Target | Passed | Ignored |
|---|---|---|---|
| kca-core | lib (decision types 15 + authorizer and adapter 15) | 30 | 0 |
| kca-core | `differential` | 1 | 0 |
| kca-core | `facade_stub` | 1 | 0 |
| kca-core | `fail_closed` | 16 | 0 |
| kca-core | `kubernetes_builder` / `_absent_attributes` / `_name_and_schema` / `kubernetes_principal_version_verbs` | 0 | 6 / 3 / 2 / 7 |
| kca-core | `model_decoding` | 3 | 0 |
| kca-core | `reference_vectors` | 3 | 0 |
| kca-schema | lib | 8 | 0 |
| kca-schema | `schema_gen` (bin) | 0 | 0 |
| kca-webhook | lib | 8 | 0 |
| kca-webhook | bin | 0 | 0 |
| kca-webhook | `authorize_cases` | 2 | 0 |
| kca-webhook | `http_contract` | 4 | 0 |
| kca-webhook | `symcc_smoke` | 1 | 0 |

New in PR 3: 15 (in-file) + 16 + 1 + 3 = 35 as planned, plus 3 `model_decoding` = 38. The 17 tests of the old code (8 + 8 lib + `symcc_smoke`) and the 6 HTTP tests of PR 1 pass on the bumped lock, at both commits. `cargo fmt --all -- --check` clean. `reference_vectors` reads 432 issued, 1296 evaluated and 2205 conditions-map vectors (the file of `5-rust-webhook`, without the read vectors, which come in PR 8).

## Cedar pin and lock

- `cedar-policy` at `ea938ca4f27fbfed10dd9d9c75c8feda0c3b5598`, feature `tpe`, in `crates/core/Cargo.toml` only; `cedar-policy-symcc` at the same rev as a dev-dependency. kca-webhook and kca-schema stay on the fork `792e6d2`.
- Without bumps the lock does not resolve (`semver` conflict). `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize` (the measured list, nothing more) resolves it: 37 packages change version, 13 are added, 1 removed (`android-tzdata`). The lock holds `cedar-policy` 4.5.1 (fork) and 4.15.0 (pin).
- The dev-dependency `cedar-policy-symcc@ea938ca` needs tokio 1.52 or newer: `cargo update -p tokio` moved tokio 1.47.1 -> 1.54.2, tokio-macros 2.5.0 -> 2.7.2, libc 0.2.175 -> 0.2.191, mio 1.0.4 -> 1.2.6, socket2 0.6.0 -> 0.6.7, added `num-bigint` 0.5.1 and `windows-sys` 0.61.2, and removed backtrace and its dependencies (addr2line, adler2, gimli, miniz_oxide, object, rustc-demangle) and io-uring, which tokio 1.54 does not use. These reach the shipped binary. Owner: fine.
- Both lists are in the PR text, with the pin risk (head of an open PR, may be force-pushed; FOLLOWUPS 6).

## cvc5 and the decoder (owner decision 18:50)

Finding (reported as a question): on this PR with cvc5 1.4.1, the old code still fails the two table cases (HTTP 500 "failed to decode model") and `test_is_authorized`, because the old binary still runs on the fork. Measured with scratch tests on the fork: a model in which an optional empty-record attribute is present is never decoded, on cvc5 1.3.1 and 1.4.1 alike (`resource has status` -> `DecodeModel(UnknownLiteral(Symbol("R0")))`); 1.4.1 only picks such a model for the two cases where 1.3.1 does not.

Owner decision: keep cvc5 1.3.1 until PR 6, which removes the fork and moves to 1.4.1; mark nothing known-failing. So this PR has **no cvc5 change**: the 1.4.1 edits (Dockerfile and checksums, `require_cvc5`, README, the `ci.yml` copy) were reverted before commit.

`crates/core/tests/model_decoding.rs` (3 tests): policies that require `resource has status` (a `status?: {}` attribute), `status` without `spec`, and `spec` only. On cvc5 1.3.1 the solver answers (`(get-model)` captured with a wrapper around cvc5, file `impl/PR3_model_decoding_cvc5_1.3.1_models.txt`):

```
(define-fun f0 ((_arg_1 E3)) R2 (R2 (as none (Option R1)) ((as some (Option R0)) R0)))     <- first test
(define-fun f0 ((_arg_1 E3)) R2 (R2 (as none (Option R1)) ((as some (Option R0)) R0)))     <- second test
(define-fun f0 ((_arg_1 E3)) R2 (R2 ((as some (Option R0)) (R0 "")) (as none (Option R1)))) <- third test
```

The datatype number depends on the schema: here the empty record is `R0` (`((as some (Option R0)) R0)`); in the table case it was `R1`. Same shape: a present attribute whose value is the bare constructor of an empty record. The pin decodes all three, and each test checks that the counterexample's resource has (or lacks) the attribute. The same three policies on the fork, in a scratch test of kca-webhook (removed): the first two fail with `DecodeModel(UnknownLiteral(Symbol("R0")))`, the third decodes. With cvc5 1.4.1 on the pin all 3 pass too (run before the revert).

## Mutation checks (deterministic, in a scratch worktree of `823a749`, each reverted)

| Mutant | Tests that fail |
|---|---|
| An erroring forbid is not a Deny (`full_decision`: `outcome.is_true()` only) | `authorizer::tests::full_decision_is_kubernetes_semantics`, `differential`, `fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true`, `reference_vectors::evaluated_decisions_full_and_consistent_agree_with_the_reference` |
| The fold drops the Deny conditions (`deny_conditions: vec![]`) | `differential`, 6 of `fail_closed` (among them `a_forbid_that_is_true_at_authorization_time_is_deny_whatever_is_unknown`, `a_residual_with_an_error_node_inside_fails_closed`) |
| Effects flipped (Deny conditions from permits, Allow conditions from forbids) | `differential`, 6 of `fail_closed` (among them `a_permit_that_errors_never_allows_...`, `conditions_carry_the_policy_id_...`) |
| One vector edited (the first `"kind": "Allow"` set to `NoOpinion`) | `reference_vectors::issued_decisions_agree_with_the_reference` |

## Scrub

The code is from `5-rust-webhook` (`cedar_adapter.rs`, `authorizer.rs` without the read additions of `7-reads`; tests identical in both). Lean, plan and review references were removed from comments; `lean_vectors.rs` became `reference_vectors.rs`, its three test names end in `_agree_with_the_reference`, and the vectors file is `crates/core/tests/data/reference_vectors.json`, described as "decisions computed outside this repository by an independent model of the same rules". A local closure `boolean_of` became `outcome_of` (the gate's `lean_` matches `boolean_`). Gate (plan 7.2) over the added lines of `9a194b9..cdc5b41`, `Cargo.lock` excluded: 0 matches.

## e2e

`e2e/run.sh` on the tip (the lock bumps reach the binary; image built from `e990bb4`): `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3` (log `impl/PR3_e2e_run.log`, run on the restacked tip `e990bb4`; the run on the first tip `cdc5b41` gave the same summary).

## Deviations from plan 6.4

1. **cvc5 stays 1.3.1** (owner decision during this PR; the plan and the brief said 1.4.1 from PR 3). The bump moves to PR 6. Recorded in the plan's cvc5 decision, its PR 3 and PR 6 sections, and FOLLOWUPS 2, 15 and 24 on `upstream-plan-files`.
2. **The decoder test** runs on 1.3.1 with a policy that forces the model, instead of the 1.4.1 model of the table case.
3. **The tokio bump** (5 packages) comes on top of the measured 8-package list, from the `cedar-policy-symcc` dev-dependency.
4. Sources from `5-rust-webhook` (the plan's "state without reads"), so `CedarConfiguration` has no read plan yet.
5. `reference_vectors.json` has 3941 lines, not 4006 (the plan counted the `7-reads` file with read vectors).

## PR 2 fix round

Done alongside this PR: `impl/FIXES_PR2.md`. PR 3 was restacked onto the fixed PR 2 (`ddc3347`); both commits pass on their own after the restack (74 / 77 passed, 18 ignored, `make check-test-targets` exit 0). The widened scrub gate gives 2 hits on PR 3, the cvc5 datatype name `R1` in the doc of `model_decoding.rs`, allowed by the eye check.

## Follow-ups

FOLLOWUPS 2, 15, 24 updated (cvc5 schedule, the tokio bump, the narrowed decoder finding). No new item.

## Not run or not checked

GitHub Actions; arm64; `make kind demo` on this tip (the webhook is the same code as in PR 2, on a new lock; the e2e covers the binary); cgroup v2; the mutants were not run against the webhook tests (they only touch kca-core).
