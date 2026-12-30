# Review of PR 3 (#20, `upstream-3-core` at `cdc5b41`, diff `9a194b9..cdc5b41`)

Blind, report-only. cvc5 1.3.1 throughout (copy of the 1.3.1 static binary, `This is cvc5 version 1.3.1 [git ea1b484]`). Evidence (logs, mutant script, lock script): `impl/review_pr3_evidence/`. Worktrees and cluster removed, `cargo clean` done.

## Findings

### Blocker
None.

### Major
None.

### Minor

**m1. A Lean theorem name survives in a code comment.** `crates/core/src/cedar_adapter.rs`, in `encode`: `// the law `CodecRoundTrip`, checked for this text: it decodes, to the same JSON`. `CodecRoundTrip` is the Lean law name (the pre-scrub header said "in Lean is abstract with the law `CodecRoundTrip`"). The plan 7.2 gate regex does not match it, so the author's "0 matches" is true but the gate is too narrow.
Evidence: `git diff 9a194b9..cdc5b41 -- crates | grep -n CodecRoundTrip` -> line 797 of the diff.
Fix: `// the encoded text must decode, and to the same JSON`. Also add `CodecRoundTrip|CamelCase-Lean-names` to the gate, or grep once for the Lean identifiers of the old header (`CodecRoundTrip`, `cedarWorld`, `Consistent`, `staticResult`, `conditionOutcome`).

**m2. Three deprecation warnings in `model_decoding.rs`.** `WellTypedPolicies` (twice) and `check_implies_with_counterexample` are deprecated on the pin (`use CompiledPolicySet` / `check_implies_with_counterexample_opt()`).
Evidence: `warning: `kca-core` (test "model_decoding") generated 3 warnings` in both toolchain logs. Harmless today; it breaks a future `-D warnings` and the repinned PR will have to touch the test anyway.
Fix: either `#![allow(deprecated)]` on that file with a one-line reason, or use the new API (the compile path of `CompiledPolicySet` was not checked by me).

**m3. `model_decoding.rs` reaches into the old webhook crate's test support.** `#[path = "../../webhook/tests/support/cvc5.rs"] mod cvc5;` makes kca-core's test depend on a file of `kca-webhook`. PR 6 deletes or moves the old webhook tests/support (the cvc5 1.4.1 bump is also done there), which then breaks `kca-core`'s test target.
Fix: say so in PR 6's plan section (the file must move to a place both can use) or copy the 25-line helper into `crates/core/tests/common/`. Not a PR 3 defect today (it builds and is green).

**m4. Lock bumps the PR text does not name.** The commit-2 lock also adds `num-bigint` 0.5.1 (second version beside 0.4.6) and `windows-sys` 0.61.2, and removes `io-uring` 0.7.9 besides `backtrace` and its chain. The author's PR3_REPORT names them; the PR text and commit message name only part (backtrace chain is in the commit; `io-uring`, `num-bigint` 0.5.1, `windows-sys` 0.61.2 are not in either). None affects Linux behaviour beyond tokio itself, but the brief says the PR text names all.
Evidence: `python3 review_pr3_evidence/kca-review-pr3-lock.py e64bba0 cdc5b41`.
Fix: add one line to the PR text.

### Nit

**n1. The vectors data file has no description.** `crates/core/tests/data/reference_vectors.json` is a bare JSON object with `issued`, `evaluated`, `conditionsMap`. That is neutral (no leaks), but there is nowhere in the file or beside it that says how it was produced or how to regenerate it; the test doc says "decisions computed outside this repository by an independent model of the same rules". A reader cannot reproduce or audit that claim. Fix: a sentence in the `reference_vectors.rs` doc stating that the file is fixed data and that changing it requires an independent recomputation (without naming the tool).

**n2. Size above the plan.** By `git diff --stat` (non-data, non-lock): `cedar_adapter.rs` 815 + `authorizer.rs` 332 + 5 test files 1,428 (+ lib/Cargo/README ~30) = about 2,600 lines against the plan's "about 1,960". The excess is mostly rustfmt default width (the pre-scrub files were formatted wider: 937 plan lines became 1,147) plus 77 lines of `model_decoding`. No logic is added. Fine, but the plan's number should be corrected.

**n3. `cargo fmt` is not installed for the 1.89 toolchain on this host** (`error: 'cargo-fmt' is not installed for the toolchain '1.89.0'`), so `cargo +1.89.0 fmt --check` cannot run here. `cargo fmt --all --check` on stable passes at both commits. Not a defect of the PR; CI should run fmt on stable only (check `ci.yml` in PR 0 does, I did not read it).

**n4. PR text and commit say "17 old tests" / "23 tests".** Commit message: "The 17 tests of the old code pass"; PR text: "The 23 tests of the old code and of the HTTP boundary" (8+8+1 old, plus 2+4 HTTP, plus 0 bins = 23). Consistent with the lock log, only the two numbers differ between commit and PR text. Fix: none needed, optionally align.

## Answers to the central questions

**1. Equivalence with `5-rust-backport` `b5f4b5d`.** The five code files (`cedar_adapter.rs`, `authorizer.rs`, `tests/common/mod.rs`, `tests/differential.rs`, `tests/fail_closed.rs`): I rustfmt-normalised both sides (stdin, default width) after dropping full-line and trailing `//` comments and diffed. **Zero differences** in all five: no non-comment, non-whitespace change, including string literals, test names and identifiers. The vectors file: parsed both as JSON and diffed with sorted keys, **identical** to `conformance/cedar-authorizer/vectors.json` at `b5f4b5d` (432 issued, 1,296 evaluated, 2,205 conditionsMap vectors, 3,933 in all). `lean_vectors.rs` vs `reference_vectors.rs` (same normalisation): differences are the data path, the three test names (`..._agree_with_lean` -> `..._agree_with_the_reference`) and one closure rename (`boolean_of` -> `outcome_of`). None can change a decision. The only new code is `tests/model_decoding.rs`, `lib.rs` module lines, `Cargo.toml`.

**2. Fail-closed.** Read `authorizer.rs` in full. Paths: `ToPartial::Failed` -> Deny; `residual_policies` error -> Deny; out of scope -> NoOpinion (builder says "not a write"); `conditions_map_of_residuals` drops only `is_false` residuals, so a forbid that errors or cannot be encoded stays as a Deny condition (type `unencodable-residual-policy`, static result Error -> `partially_evaluate` Deny, evaluation Error -> Deny in `ConditionsMap::evaluate`: `fires = true || error`); permit errors only count for Allow via `is_true()`; a map over the limit gets `failure_decision()`; `evaluate_conditions` on a non-map gives `failure_decision()` and a builder that cannot build data makes every condition `Error`, so a Deny condition fires. I found no path to Allow that the reference `full_decision` would not give. The mutants below back this up. (`conditions_map.rs` and `decision.rs` come from PR 2 and were not in this diff.)

**3. Non-vacuity.**
Tests run per target, tip `cdc5b41`, `--test-threads=1`, stable 1.99 and Rust 1.89 identical, 77 passed / 0 failed / 18 ignored in both:

| Target | Passed | Ignored |
|---|---|---|
| kca-core lib | 30 | 0 |
| differential | 1 | 0 |
| facade_stub | 1 | 0 |
| fail_closed | 16 | 0 |
| kubernetes_builder, _absent_attributes, _name_and_schema, kubernetes_principal_version_verbs | 0 | 6 / 3 / 2 / 7 (PR 2's interface tests, ignored by design) |
| model_decoding | 3 | 0 |
| reference_vectors | 3 | 0 |
| kca-schema lib / bin | 8 / 0 | 0 |
| kca-webhook lib / bin / authorize_cases / http_contract / symcc_smoke | 8 / 0 / 2 / 4 / 1 | 0 |

No target runs 0 tests except the 4 interface targets that are ignored by PR 2's design (18 ignored; they come alive in PR 4).
`reference_vectors` iterates all vectors: each test asserts its loop count equals a constant (432 / 1,296 / 2,205) and I counted 432 / 1,296 / 2,205 in the JSON, plus vacuity guards (each kind >= 10, >= 60 consistent pairs, >= 500 maps and >= 600 evaluated). `differential` asserts 2,000 cases and per-class minimums with fixed seeds.

My mutants, deterministic, in a scratch worktree at `cdc5b41`, restored after each; command `cargo test -p kca-core --locked --lib --test fail_closed --test differential --test reference_vectors --no-fail-fast`:

| Mutant | Result |
|---|---|
| M1 erroring forbid dropped from the map (phase 1) | killed (4 tests: `a_forbid_that_errors_at_authorization_time_is_deny_...`, differential, both vector tests) |
| M2 error outcome read as False (phase 2, erroring forbid not Deny) | killed (5) |
| M3 Deny conditions dropped | killed (15) |
| M4 effect flipped in `effect_of` | killed (19) |
| M5 one vector edited (first issued `ConditionsMap` -> `Allow`) | killed (`issued_decisions_agree_with_the_reference`) |
| M6 a permit error treated as true (phase 2) | killed (6) |
| M7 reference `full_decision` ignores an erroring forbid | killed (4, incl. the in-file unit test) |
| M8 `ToPartial::Failed` -> NoOpinion | killed (1) |
| M9 failed partial evaluation -> NoOpinion | killed (2+) |
| M10 over-limit map not folded | killed |
| M11 condition with no residual: static result True | killed |
| M12 undecodable condition: outcome True | killed |
| M13 out of scope -> Allow | killed (2) |
| M14 adapter counts an erroring policy as satisfied | killed only by the in-file unit test `residual_policies_classifies_true_false_error_and_open` |
| M15 unencodable forbid gets the encoded type | killed (1: `a_residual_with_an_error_node_inside_fails_closed`) |
| M16 `decode` without the `has_error_node` check | **survives, equivalent**: Cedar's `Policy::from_json` itself rejects a body `{"error": ..}` (`unknown variant 'error'`), so the check is redundant on this pin (defence in depth) |
| M17 `evaluate_conditions` of a non-map -> NoOpinion | killed (2) |

`model_decoding`: with a wrapper that tees cvc5 1.3.1's output, test 1 and test 2 produce `(define-fun f0 ((_arg_1 E3)) R2 (R2 (as none (Option R1)) ((as some (Option R0)) R0)))`, i.e. the `((as some (Option R..)) R..)` model; test 3 produces `((as some (Option R0)) (R0 ""))` (the non-empty case). The same first policy in a scratch test of `kca-webhook` (the fork) gives `Err(DecodeModel(UnknownLiteral(Symbol("R0"))))`, so the test fails on the fork and passes on the pin: it is not vacuous. `require_cvc5` (webhook support file) also refuses a cvc5 that is not 1.3.1.

**4. Each commit green.** `cargo test --workspace --locked --all-targets -- --test-threads=1` exit 0 on `e64bba0` (stable 1.99 and 1.89: 74 passed, 18 ignored) and on `cdc5b41` (stable and 1.89: 77 passed, 18 ignored). `cargo fmt --all --check` clean on stable at both commits. Only warnings: m2.

**5. Lock.** `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize` on the `9a194b9` lock with the commit-1 manifests reproduces the commit-1 `Cargo.lock` byte for byte (`git diff` empty). Counted from the lock: 24 packages replaced + 13 second versions = 37 moved, 13 brand-new crate names, 1 removed (`android-tzdata`): matches the PR text. Commit 2 adds tokio 1.54.2, tokio-macros 2.7.2, libc 0.2.191, mio 1.2.6, socket2 0.6.7 as named, plus the unnamed items of m4. The PR text names serde 1.0.230 and serde_json 1.0.157. Two Cedars coexist: `cargo tree --locked`: kca-core -> cedar-policy 4.15.0 and cedar-policy-symcc 0.9.0 (pin); kca-webhook -> 4.5.1, core 4.5.1, symcc 0.1.0 (fork); kca-schema -> core 4.5.1 (fork). The old tests pass on the lock (8+8+1 lib/symcc, 2 authorize cases, 4 http contract).

**6. Server unchanged.** `git diff --stat 9a194b9..cdc5b41` over `crates/webhook crates/schema Dockerfile Makefile localdev e2e .github` is empty. `docker build --no-cache .` at `cdc5b41` succeeds; its image config (env, entrypoint, user, ports) equals the `9a194b9` image (size 77,735,293 -> 77,802,133 bytes from the bumped crates). e2e (my own cluster `kca-review-pr3`, harness run directly with my image, then deleted): `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3`.

**7. Scrub.** Plan 7.2 gate over added lines (excluding `Cargo.lock`): 0 matches. Extra checks for Claude/Kiro, `G5`/`D1`/`F-11`/`D-14`/`M3` forms, plan, review, mutant, owner, `FOLLOWUPS`, Lean, theorem/proof words in code, comments, test names, file names, both commit messages and the PR text (read live with `gh pr view 20`): clean, except m1. Both commit messages carry only the `Co-authored-by: Claude <noreply@anthropic.com>` trailer. The data file contains only vector rows.

**8. Scope.** Files: `Cargo.lock`, `README.md` (one line for the crate description), `crates/core/{Cargo.toml,src/lib.rs,src/authorizer.rs,src/cedar_adapter.rs}`, five test files, the data file, `model_decoding.rs`. All in plan 6.4 except the README line (a needed doc fix, trivial) and `model_decoding.rs` (the owner's cvc5 decision). No workflow, Dockerfile, webhook or schema change. cvc5 is not moved (Dockerfile and `require_cvc5` untouched). Size: n2.

## Author's report claims checked
`PR3_REPORT.md` was read after my findings. Its test table, 77/74 counts, mutation table, lock description, model-decoding output, e2e summary and scrub claim all reproduced. It was written for the restacked tip `e990bb4` (base `ddc3347`); I reviewed `cdc5b41` as asked, and the reported numbers are the same as mine, as expected for a pure restack. I did not review `e990bb4`.

## Not checked
- GitHub Actions (`ci.yml` was not read or run), arm64, cgroup v2, cvc5 1.4.1 (the PR must not use it; `require_cvc5` rejects it).
- The restacked tip `e990bb4` and the PR 2 fixes.
- `cargo fmt` on 1.89 (n3).
- The fix of m2 (new `CompiledPolicySet` API) was not tried.
- Whether `ea938ca` stays reachable if the Cedar PR is force-pushed (accepted risk in the plan).
- I did not re-derive the claim that the vectors came from an independent model (n1).

0 blockers, 0 major, 4 minor (m1-m4), 4 nit (n1-n4).
