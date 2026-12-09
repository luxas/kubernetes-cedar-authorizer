# Blind review 4 of the Rust read support (7-reads @ bb13f7b, diff 3863cbe..HEAD)

Copy: `$KIROCREW_SCRATCH/rust-review-4` (target dir `rust-review-4-target`). Probes live only there:
`crates/symcc/tests/probe4b.rs` (selection/Allow probes), `$KIROCREW_SCRATCH/probe4.rs.keep` (runtime-less drop probe, moved out of the tree after use). Mutation harness: `$KIROCREW_SCRATCH/mut4.py`, output `mut4.out`.
Unavailable MCP server: `chorus:chorus` (failed to start; not needed).

## Findings

1. **minor** `crates/symcc/src/lib.rs` (`Running::drop`, the `Err(_) => std::mem::forget(permit)` arm) plus `PooledSolver::drop` (cedar-policy-symcc `solver_pool.rs:305`): the "runtime-less drop keeps the slot for good" branch is dead for the real source and the claim "fewer solvers, never more" does not hold.
   `Running::drop` calls `drop(compiler)` BEFORE it looks for a runtime. `PooledSolver::drop` calls `tokio::spawn` unconditionally, so dropping an unfinished answer outside a runtime panics there (`there is no reactor running`). During that unwind the `permit` field is dropped normally, so the slot is released at once, while cvc5 may still be running.
   Evidence: probe `drop_outside_runtime_with_pool_solver` (a pool whose `CVC5` is a script doing `exec sleep 30`; poll `answer` 1.5 s in a runtime, return the future out of `block_on`, drop it outside): `drop outside runtime panicked: true`, panic at solver_pool.rs:305.
   Reachability in the webhook: none found (the answer always lives inside `Handle::block_on` on a `spawn_blocking` thread, which enters the runtime context). Real only for a caller that drops the future from a plain thread (tests, a future embedding).
   Fix: take the permit out of the guard first, `let handle = Handle::try_current()`; if `Err`, `forget(permit)`, `mem::forget(compiler)` (or kill the process) before dropping anything that spawns; also guard `Source::discard` + `drop(compiler)` with `catch_unwind` or document that the guard needs a runtime. No test covers either branch (nothing fails if the `forget` arm is changed).

2. **minor** `crates/core/src/kubernetes.rs` `selection_policy` + `crates/core/src/authorizer.rs` `plan_read` (Open with an empty permit list) + `crates/symcc/src/lib.rs` Q-permit: **Allow with no permit at all when the selection is unsatisfiable.**
   `plan_read` returns `Open` for a policy set that has only an open forbid (no permit residual). Q-permit is then `check_implies([selection], [])`, which holds exactly when the selection matches nothing. Contradictory selectors make it so.
   Evidence (probe `probes`, real cvc5, list in `ns`, user alice, forbid-only policy `FORBID_RESTRICTED`): `labelSelector tier In a AND tier In b` gives **Allow**; name `x` plus field `metadata.name In y` gives **Allow**. Same Allow with only `TIER_A` (the permit is irrelevant, the set is empty). A plain `get` of the same policy set gives NoOpinion.
   Impact: the real result set is empty, so no object leaks; but a user with no grant at all gets Allow (which beats RBAC NoOpinion, and an RBAC-less cluster then authorizes the call). It is also the way any selection that is wrongly unsatisfiable (a selector key mapped to a declared String field whose Go meaning differs, a future schema narrowing) turns into an unrestricted Allow with zero permits. Check against Lean: `readDecision` is Holds-based, so it is vacuously the same, but `OracleSound` talks about "all non-false forbids and permits"; with no permits the vacuous case is not an intended Allow. Not a hole on the numbers of objects, a hole on the "Allow needs a permit" reading.
   Fix: in `finish_read`/`plan_read`, no non-false permit residual means `Decided(NoOpinion)` (or Deny if a forbid is open); or in the oracle return `NoAnswer` for Q-permit when `open.permits.is_empty()`. Add the probe as a test (it fails today).

3. **minor** `crates/core/src/kubernetes.rs` (namespace `else if READ_VERBS.contains(&verb)` marker): mutation (d) survives. The partial marker is redundant at the pinned Cedar rev (partial evaluation keeps a missing optional attribute open anyway, as the comment says), so no test can fail when it is reverted. State it as an equivalent mutant, or add a test that fails: assert the built partial entity text for namespace "" carries the unknown marker (a builder-level test), not only the decision.

4. **minor** `crates/webhook/src/service.rs` `with_read_oracle` / `warm`: the `warm` call and its warning are untested (mutation `warm-skipped` survives); `warm` also caches `None` for good (a schema that fails once never retries). Intended, but add a test that a non-compiling schema logs/answers NoAnswer, or drop the claim. No security effect.

5. **minor (availability, fail-closed)** `crates/symcc/src/lib.rs` `SOLVER_SLOTS = 4` + 60 s hold: 4 timeouts (an expensive selector issued 4 times, by anyone who may call `list`) make every read that needs the solver wait one `query_timeout` and then be answered NoAnswer for 60 s: Deny for forbid-open reads, NoOpinion otherwise, for all users. Documented in the module doc; there is no per-principal limit and no metric. Under plain load, more than 4 concurrent solver reads queue on the slots and turn into Deny after `query_timeout`. Fix: counter at `/debug/counters` for NoAnswer causes; consider a queue bound.

6. **nit** `crates/symcc/src/lib.rs` `compile` runs on the blocking thread before the deadline starts and the SMT encoding inside `check_*_opt` is synchronous CPU between awaits, so `timeout_at` cannot cut it (`shortcut:` comment exists for `compile` only). Bounded by policy size.

7. **nit** `crates/symcc/src/lib.rs` `run`: `Ok(Err(_))` calls `discard_now`, which frees the slot at once. Safe for `SolverUnknown` (cvc5 answered, `symcc.rs:173`), a dead pipe and a compile error; it would be unsafe for any error returned while cvc5 still solves. I found none in the pinned cedar-policy-symcc, but nothing enforces it; a comment naming that assumption would help.

8. **nit** mutation (m13) `version_ok` without `!version.is_empty() && version != "*"` survives: `declared(&["stored", "", ...])` is `None` anyway, so the guard is redundant (equivalent mutant), harmless.

Verified without finding: guard paths. `finish` / `discard_now` take both fields, so `Drop` returns early (no double discard, no double permit drop). Panic inside the query unwinds through `Drop` inside `block_on` where `Handle::try_current` works, and `service.rs` `catch_unwind` turns it into Deny. A solver is never returned to the pool while cvc5 solves: the timeout, error and cancel paths all call `mark_failed` before the `PooledSolver` is dropped (cancel test, mutation h). `SolverPool::acquire` is cancel-safe (no await after the pooled solver is popped). The pool permit is released early by `PooledSolver::drop`, but the 4 oracle slots held for 60 s bound the number of live cvc5 to 4 plus the replacement. Deadline: `2T + 500 ms` after the compile, every step is `min(now+T, deadline)`, tokio polls the inner future before the timer, so a step whose deadline has passed still takes a ready slot/solver and then times out: bounded by `2T + 0.5 s` (6.5 s at the 3000 ms cap; config rejects 0 and > 3000). `Duration * 2` cannot overflow under the cap. `block_on` from `spawn_blocking` is valid. No `tokio::spawn` in `Running::drop` outside a runtime on the webhook path (see 1). `build-image.sh` checks the binary hash on every run (`set -euo pipefail`, `sha256sum -c`), before the build context is used.
Selection hunt (clause precedence, `In []`/`NotIn []` skipped = broader, empty values, `*`/empty version = broader, label `NotIn` with absent label, keys with quotes via `cedar_string`, name/namespace ties, namespace "" unknown, Namespace-type get): no narrower-than-real selection found; every skipped requirement widens. Unsatisfiable selections are finding 2.
Allow without a solver Holds: none found. `conditions_aware_authorize` for a read uses the NoAnswer oracle (NoOpinion/Deny), a compile failure gives (Holds only when `!forbid_open`, NoAnswer), `selection None` gives NoAnswer for Q-permit.

## Lean equivalence (question 1)
Arms mirror readOfIssued as far as read in the Rust: out of scope NoOpinion, `Failed`/adapter error Deny, unconditional kept, open map goes to `read_decision`; `plan_read` asks about every non-false forbid, and every non-false permit except a permit that is exactly `error` (this exclusion is Rust-side and matches `fullDecision`). Divergence to confirm in Lean: a map with a Deny condition and NO allow condition is Open here (finding 2).

## e2e (question 5)
`e2e/cases/cedar/reads.json` / `gen_cedar_cases.py` reads section: each expected decision checked by hand against the Lean/KEP semantics (subset-holds, forbid-overlap incl. NotIn/DoesNotExist/`!=`, all-namespaces with cluster=True, name from field selector, get with a name forbid, opt-in no conditions): all consistent. None of them exercises an unsatisfiable selector (finding 2) or a forbid-only policy set.

## MUTATIONS (one at a time; full `cargo test --workspace --no-fail-fast -- --test-threads=1`)

| id | mutation | result |
|---|---|---|
| a | symcc `run`: NoAnswer returns Holds | FAILED: a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed, a_read_with_only_permits_open_is_no_opinion_when_the_solver_fails_never_allowed, a_solver_that_answered_with_an_error_is_discarded, solvers_that_timed_out_do_not_hold_later_reads_for_ever, the_whole_answer_has_one_deadline (+4) |
| b | swap Holds/Fails of Ok(bool) | FAILED (19 tests), e.g. subset_holds_every_selected_object_is_allowed, a_forbid_that_may_apply_to_a_selected_object_denies_the_read |
| c | forbid query dropped (Holds) | FAILED (13), e.g. a_forbid_that_may_apply_to_a_selected_object_denies_the_read, namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open |
| d | namespace absent instead of unknown for a read with "" | **SURVIVED** (equivalent mutant, finding 3) |
| e | read_decision NoOpinion instead of Deny | FAILED (15), e.g. reads_agree_with_lean, without_a_solver_a_read_that_needs_one_is_never_allowed |
| f | selection drops label requirements | FAILED (13), e.g. label_selector_semantics_follow_go, selectors_reach_the_selection_policy_and_the_raw_selector_does_not |
| g | label NotIn becomes In | FAILED: a_selector_that_excludes_the_forbid_removes_the_overlap, the_selection_is_exactly_what_the_selectors_match_for_requirements_the_schema_expresses |
| h | no discard in `Running::drop` (timeout) | FAILED: a_solver_cancelled_from_outside_in_the_middle_of_a_query_is_discarded, a_timeout_leaves_no_stale_verdict_for_the_next_read, the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded |
| i | service.rs read branch removed (the authorizer's own read branch stays, so a conditional status needs both removed; not run) | FAILED: a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open, selectors_reach_the_selection_policy_and_the_raw_selector_does_not, the_answers_of_the_solver_decide_what_partial_evaluation_left_open |
| j | plan_read keeps only the first permit | FAILED: two_permits_together_cover_the_selection |
| k | no timeout around `acquire` (first try did not compile; redone) | FAILED: a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed, a_read_with_only_permits_open_is_no_opinion_when_the_solver_fails_never_allowed, the_whole_answer_has_one_deadline |
| m1 | the slot of a timed-out solver is released at once | FAILED: the_slot_of_a_solver_that_timed_out_stays_taken |
| m3 | `step_deadline` ignores the whole-answer deadline | FAILED: the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded |
| m4 | `Ok(Err)` not discarded | FAILED: a_solver_that_answered_with_an_error_is_discarded |
| m6 | hold lasts 0 s | FAILED: the_slot_of_a_solver_that_timed_out_stays_taken |
| m7 | no 3000 ms cap | FAILED: the_solver_timeout_is_validated |
| m8 | answer deadline 20T | FAILED: the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded |
| m9 | compile failure returns (Holds, Holds) | FAILED: a_selection_that_cannot_be_built_gives_no_answer |
| m10 | an erroring permit kept in the permit set | FAILED: a_permit_that_errors_takes_nothing_from_the_permit_that_allows |
| m11 | `forbid_open` always false | FAILED (19), e.g. namespace_all_keeps_the_forbid_on_a_namespace_open |
| m12 | `stored`-less type guard removed | FAILED: a_type_without_stored_is_judged_on_everything_of_the_type |
| m13 | version `""`/`*` not checked | **SURVIVED** (equivalent mutant, finding 8) |
| warm | `warm` result ignored in `with_read_oracle` | **SURVIVED** (finding 4) |

Not tested at all (no mutation can fail): the runtime-less `forget` arm of `Running::drop` (finding 1), the panic-in-query path of the guard (only the cancel path is tested).

## Test counts
Baseline `cargo test --workspace -- --test-threads=1` at bb13f7b: **210 passed, 0 failed, 1 ignored** (36 result lines, 0 empty suites except doc tests). The symcc tests are non-vacuous: each solver-failure test first asserts the Allow with a working solver, then the Deny/NoOpinion with the failing one (mutation a fails 9 tests). A test that would pass with an always-NoAnswer solver: none among the "Allow" cases (they assert Allow).

ACTIONABLE: 5

Summary:
1. Guard paths are sound inside a runtime: finish/discard_now/Drop never double-discard, a timed-out/cancelled/panicked solver is discarded and its slot held 60 s.
2. Outside a runtime the guard panics in `PooledSolver::drop` and releases the slot at once (the forget arm is dead); unreachable in the webhook (finding 1).
3. New hole: forbid-only (or any) policy set plus an unsatisfiable selector (tier In a AND tier In b; name x and metadata.name In y) gives Allow with no permit (finding 2); fix in plan_read/finish_read.
4. No selection narrower than the real object set found; every dropped requirement widens it.
5. Deadline arithmetic bounded by 2T+0.5 s (6.5 s at the 3000 ms cap), config rejects 0 and over 3000.
6. Mutations a-c, e-h, j, k, m1-m12 are killed by named tests; d, m13 (equivalent) and warm survive.
7. Slots: four timeouts cost 60 s of fail-closed solver reads for everyone (finding 5, documented).
8. build-image.sh checks the cvc5 binary hash on every run.
9. e2e cases are consistent with Lean/KEP; none covers unsatisfiable selectors.
10. Tests: 210 passed, 0 failed, 1 ignored.
