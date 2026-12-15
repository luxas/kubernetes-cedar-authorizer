# Blind Rust review 2: READ support, branch 7-reads, commit 4980506

Copy: `$KIROCREW_SCRATCH/rust-review-2` (= /home/luxask/.kiro/crew/scratch/cba0e6a9/rust-review-2), target dir `...-target`. The worktree was not touched.
Probe tests I wrote (not in the worktree): /local/home/luxask/code/wt/kca-reads-notes/PROBE_RUST_2.rs (copy of `crates/symcc/tests/probe.rs` of my copy; run `cargo test -p kca-symcc --test probe -- --test-threads=1 --nocapture`).
Unavailable MCP server: chorus (failed to start); not needed.

## Findings

### R2-1 BLOCKER: the selection is empty (vacuous) for an entity type that has no `stored` attribute, so the read is Allow with no permit proving anything, and forbids are ignored
- Where: /local/home/luxask/code/wt/kca-7-reads/crates/core/src/kubernetes.rs:415 (`let mut clauses ... = vec![format!("{resource} has \"stored\"")]`), consumed by crates/symcc/src/lib.rs `check_implies_opt` (Q-permit) and `check_always_matches_opt` (Q-forbid).
- What: the first clause is added unconditionally. For a type whose schema does not declare `stored`, `Type::"id" has "stored"` is statically false, so the selection matches no object. `check_implies([selection], permits)` is then vacuously true and the forbid query `!(sel && F)` is vacuously true: Q-permit = Holds, Q-forbid = Holds, whatever the policies say. This is a selection narrower than the real set of objects (the brief's "security bug"), and it contradicts Lean `OracleSound` (answers must hold for every Consistent object).
- Which types: in the e2e schema (e2e/cases/cedar/schema.cedarschema) `get|list|watch` apply to `core::ServiceAccountToken` (serviceaccounts/token), `authorization::SubjectAccessReview`, `authorization::SelfSubjectAccessReview`, none of which declares `stored`. A schema generator that emits no `stored` for subresources such as pods/log, pods/proxy, nodes/proxy (get) has the same hole.
- Evidence (PROBE_RUST_2.rs `t1_...`, real cvc5): policy `permit (principal, action == list, resource is core::ServiceAccountToken) when { resource has name && resource.name == "x" }`; `list serviceaccounts/token` in namespace ns with no name (all names) gives `Allow`. Same for `list subjectaccessreviews` with a permit on `resource.name == "x"`: `Allow`. Correct answer: NoOpinion (names other than x are not permitted). A `forbid` open on `resource.name`/`namespace` for those types would be ignored the same way.
- Reachable by a real request when the type is readable with an unknown name or namespace (list/watch, all namespaces) and by any SubjectAccessReview/`can-i` check for those types.
- Fix: add the `has "stored"` clause only when `self.schema_types.path_type(entity_type, &["stored"])` is a declared record; otherwise the selection is `true` (all objects of the type) so the permits must cover everything. Add a test: list of core::ServiceAccountToken with an open permit must not be Allow.

### R2-2 MAJOR: the whole-answer deadline cancels a running query without discarding the solver (stale answer for the next query) and frees the slot while cvc5 runs on
- Where: /local/home/luxask/code/wt/kca-7-reads/crates/symcc/src/lib.rs:225-227 (`answer`: `timeout(2*T+500ms, answer_within)`) against `run` (lib.rs:184-215).
- What: `run` can spend up to T waiting for a slot, T for a solver and T for the query (3T), but the outer deadline is 2T+0.5 s. When the outer timeout fires during the query, the future is dropped: `Source::discard` (`mark_failed`) is never called and the slot `permit` is dropped at once (the 60 s hold only exists on the inner-timeout path). `PooledSolver::drop` (cedar-policy-symcc solver_pool.rs `impl Drop`) then sends `(reset)` and puts the cvc5 back in the pool; cvc5 is still computing the cancelled check-sat and its late `sat`/`unsat` line is the first line the next `check_sat` reads (`LocalSolver::check_sat` reads one line). A late `unsat` is a false `Holds` for the next read: a wrong Allow. The same happens when the process-wide slots (4) are then exceeded because the slot was released early.
- Evidence (probe `t3_...`, `Tracked` solver that records whether `discard` ran before drop): acquire delayed 0.9 s twice, T = 1 s. The decision came back after 2.51 s (the outer deadline) and the drop log of the two solvers was `[false, false]`: the hung solver went back to the pool unmarked. Test fails ("the solver cut off mid-query went back unmarked"). I did not reproduce the wrong Allow end to end with a real hard query.
- Fix: one `Instant` deadline for the whole answer and `timeout_at` in each step of `run` (so no inner step outlives the outer), or make the query future own a guard that calls `discard` and moves the `permit` into the 60 s hold on Drop unless the query finished.

### R2-3 MAJOR (tests): several security-relevant mutations SURVIVE (see table). Narrowing or weakening changes that no test catches:
- `m6` forbid query uses only the first forbid residual (a second forbid is ignored, wrong Allow). No test has two open forbids.
- `m3` field-selector `NotIn` without the `|| !has` branch (selection narrower for objects lacking the field). `m14` `empty_listed` ignored. `m4` namespace tie without the `!resource has && !object has` branch. Cause: `selection.rs` field templates cover only `metadata.name` / `metadata.namespace`, which every object in its object set has, so the "field absent = empty string" branches never run.
- `a5` a residual that does not compile (forbid or permit) treated as Holds: survived. Nothing tests `Some(Err(()))` / `Err(())` of `answer_within`. (Probe `t4`: `forbids` cleared with `forbid_open` true gives NoAnswer, so the branch itself is right; it is only unpinned.)
- `a6` / `m1` the whole-answer deadline returning `(Holds, Holds)` or being removed: survived. `the_whole_answer_has_one_deadline` is passed by the per-step timeouts alone (Exhausted source; `k1`/`k2` also survive for the same reason: the outer deadline covers them). This is why R2-2 was not found.
- `j` plan_read passing only one permit: survived (safe direction, but no test needs two permits jointly covering the selection).
- `m12` slot not held after a timeout: survived (no test counts running solvers).
- Fix: add one test per item; for m3/m14 add objects without `metadata.namespace`-like optional fields (e.g. `spec.replicas`-style String field absent) to the selection object set.

### R2-4 MINOR: `CompiledSchema::new(schema)` and all policy compilation run synchronously on every read, inside `block_on`, outside any deadline
- crates/symcc/src/lib.rs:145-147 (`compile`, called from `answer_within` before the first await). The `timeout` cannot interrupt CPU work, so the "whole answer bounded by 2T+0.5" comment is not true for a large schema or many open policies (the schema compile is repeated per read). Fix: compile the schema once at startup (cache in `SymccOracle`), and run compile under `spawn_blocking`+timeout or document the limit (`shortcut:` comment).

### R2-5 MINOR: `CEDAR_READ_SOLVER_TIMEOUT_MS` is not validated
- /local/home/luxask/code/wt/kca-7-reads/crates/webhook/src/config.rs (read_solver_timeout_milliseconds): 0 makes every read NoAnswer (fail closed, fine), but a value over ~4500 ms breaks the stated 10 s webhook bound with 2T+0.5 (e.g. 60000 gives two minutes, and R2-4). Reject `0` and values where `2*T+500ms >= 10 s`, or document. The oracle is built with hard-coded `4` slots (main.rs) equal to the pool default `max_solvers` 4; tie the two to one constant.

### R2-6 NIT: mutation (d) namespace "" unknown vs absent is an equivalent mutant at the pinned Cedar rev
- kubernetes.rs:~239 (`else if READ_VERBS.contains(&verb)` marker). Replacing the marker with nothing changes no test result: partial evaluation already keeps a missing optional attribute open. The code comment says so and `selection.rs::namespace_all_keeps_the_forbid_on_a_namespace_open` / `solver.rs::namespace_all_is_unknown_...` pin the behaviour, not the marker. Fine as is; it would only matter on a Cedar bump, and those tests would catch the behaviour change then.

## Q1 Lean equivalence (checked, no finding)
- `plan_read` (authorizer.rs:254) mirrors Lean `conditionsAwareAuthorize` + `readOfIssued` arm by arm: OutOfScope -> NoOpinion (Lean `toPartial = none`), Failed and a partial-evaluation error -> Deny, map -> `read_decision(if deny_conditions.is_empty() {Holds} else forbid, permit)`, any non-map issue (unconditional kept, over-limit map -> `failure_decision`) -> `fold_down`. `conditions_aware_authorize` answers a read with a NoAnswer oracle and never returns a map (Lean default `readOracle`).
- The solver is asked about all non-false forbids and all non-false permits except permits that are exactly `error` (they never allow, Lean `fullDecision`; test `a_permit_that_errors_takes_nothing_from_the_permit_that_allows` kills `m9`). Forbids that error are decided Deny before this point. Same set as Lean `OracleSound`, with the R2-1 exception: `OracleSound` quantifies over Consistent objects, and the selection of R2-1 is empty where a consistent object exists.
- `forbid_open` is `!map.deny_conditions.is_empty()` as in Lean; mutation `m10` is killed.

## Q2 Fail-closed hunt (other results)
- Errors, timeouts, no solver, pool exhaustion, a solver error: NoAnswer, never Allow (a1-a4 killed). A panic anywhere in the read path: `catch_unwind` in service.rs gives Deny. `handle.block_on` runs on `spawn_blocking` (server.rs:101). Non-resource `get` has `into_attributes() == None`: NoOpinion.
- `forbid_open` with an empty forbid list: `disjunction(..).ok_or(())` -> NoAnswer -> Deny (probe t4). `selection == None` or unparsable: NoAnswer (test exists). Empty/`*`/undeclared version: selection falls back to the broad one (`m13` equivalent mutant because `stored."*"` is undeclared).
- Selection precedence: every clause is parenthesised or a pure `&&` chain; `NotIn`/`DoesNotExist`/`In []`/empty values are handled (`In []` and `NotIn []` are dropped = broader); keys with dots are split only for fields, label keys are string-indexed through `cedar_string` (escapes `"`, `\`, control chars). Requirements the Go client drops are absent on the wire, so the selection is broader or equal. No narrowing found besides R2-1 and the optional chain `has stored/has version/has metadata` (a stored object without `metadata` is not selected; real objects always have it, nit).
- Namespace "" for a read is `unknown` marker (see R2-6); name unknown for list/watch is tied to `object.metadata.name`; subresource reads get the entity type of the subresource (R2-1 applies to them if the type lacks `stored`).
- Yet to note: unrelated to selection, `PooledSolver` drop after cancel is the stale-answer path of R2-2.

## Q3 MUTATIONS (one at a time, reverted each; tests `-p kca-symcc -p kca-core -p kca-webhook` single-threaded unless noted)
| id | mutation | result |
|---|---|---|
| a1 | every NoAnswer of `run` (slot, solver, compiler, error, timeout) -> Holds | KILLED: a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed, a_read_with_only_permits_open_..., a_solver_that_errors_does_not_keep_its_slot, a_timeout_leaves_no_stale_verdict_for_the_next_read, solvers_that_timed_out_do_not_hold_later_reads_for_ever, the_whole_answer_has_one_deadline |
| a2 | timeout -> Holds | KILLED: same two never_allowed tests, a_timeout_leaves_no_stale_verdict_for_the_next_read, solvers_that_timed_out_do_not_hold_later_reads_for_ever |
| a3 | solver error -> Holds | KILLED: the two never_allowed tests, a_solver_that_errors_does_not_keep_its_slot |
| a4 | solver acquire failure/timeout -> Holds | KILLED: the two never_allowed tests, the_whole_answer_has_one_deadline |
| a5 | residual that does not compile (forbid or permit) -> Holds | SURVIVED |
| a6 | whole-answer deadline -> (Holds, Holds) | SURVIVED |
| b | swap Ok(true)/Ok(false) | KILLED (14 tests, e.g. subset_holds_every_selected_object_is_allowed, subset_fails_by_one_object_is_no_opinion) |
| c | drop forbid query (forbid = Holds) | KILLED: a_forbid_that_may_apply_to_a_selected_object_denies_the_read, a_forbid_that_errors_on_a_selected_object_denies, a_selector_that_excludes_the_forbid_removes_the_overlap, namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open, + 4 more |
| d | namespace "" absent instead of unknown | SURVIVED (equivalent mutant, R2-6) |
| e | read_decision NoOpinion instead of Deny when forbid not Holds | KILLED: 11 tests, e.g. reads_agree_with_lean, without_a_solver_a_read_that_needs_one_is_never_allowed, a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed |
| f | selection_policy drops label requirements | KILLED: label_selector_semantics_follow_go, the_selection_is_exactly_what_the_selectors_match_..., selectors_reach_the_selection_policy_and_the_raw_selector_does_not, subset_holds_..., + 6 more |
| g1 | label NotIn -> In | KILLED: a_selector_that_excludes_the_forbid_removes_the_overlap, the_selection_is_exactly_what_the_selectors_match_... |
| g2 | field NotIn -> In | KILLED: namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open, the_selection_is_exactly_... |
| h | never discard a solver (both places) | KILLED: a_timeout_leaves_no_stale_verdict_for_the_next_read |
| h2 | no discard after the timeout only | KILLED: same test |
| i1 | service.rs: an opted-in client's read goes to `conditions_aware_authorize` | KILLED: a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open |
| i2 | core: `conditions_aware_authorize` stops answering reads unconditionally (read gets a map) | KILLED: reads_agree_with_lean only (no webhook test; the service routes reads before `aware`, so i1 is the one that matters there) |
| j | plan_read gives only the first permit | SURVIVED (safe direction) |
| k1 | no timeout around `source.acquire` | SURVIVED (covered by the outer deadline; see R2-3) |
| k2 | no timeout around the slot wait | SURVIVED (same) |
| m1 | no whole-answer deadline | SURVIVED |
| m2 | label NotIn without the `|| !has` branch | KILLED: the_selection_is_exactly_what_the_selectors_match_... |
| m3 | field NotIn without the `|| !has` branch | SURVIVED |
| m4 | namespace tie without the both-absent branch | SURVIVED |
| m5 | known name/namespace not tied to the object | KILLED: a_known_name_and_namespace_are_ties_to_the_object |
| m6 | forbid query uses only the first forbid | SURVIVED |
| m7 | forbid query without `selection &&` | KILLED: a_selector_that_excludes_the_forbid_removes_the_overlap, namespace_all_..., + 2 |
| m8 | `check_implies(permits, selected)` swapped | KILLED: 11 tests |
| m9 | keep exactly-`error` permits in the permit set | KILLED: a_permit_that_errors_takes_nothing_from_the_permit_that_allows |
| m10 | `finish_read` ignores `forbid_open` | KILLED: without_a_solver_a_read_that_needs_one_is_never_allowed |
| m11 | undeclared read action not out of scope | KILLED: reads_and_resources_outside_the_schema_are_out_of_scope, unconditional_decisions_have_the_status_shape_of_their_type |
| m12 | slot not held 60 s after a timeout | SURVIVED |
| m13 | version `*` accepted | SURVIVED (equivalent: `stored."*"` is undeclared) |
| m14 | field `In/NotIn` ignores an empty listed value | SURVIVED |
| m15 | no namespace tie when namespace unknown | KILLED: namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open |
| m16 | label `Exists` -> `DoesNotExist` | KILLED: the_selection_is_exactly_what_the_selectors_match_... |
Probes that FAIL on this commit (tests that would pass after the fixes): t1 (R2-1), t3 (R2-2). t2 (scope/`unless`/two `when` residual shapes: NoOpinion/NoOpinion/Deny/Allow, as expected) and t4 pass: residual bodies with `unless` or several `when` clauses are handled.

## Q4 Test quality and counts
`cargo test --workspace -- --test-threads=1` at 4980506: 198 passed, 0 failed, 1 ignored (kca_schema). Per binary of the read work: kca-core lib 39, lean_read_vectors 1 (63 vectors; asserts `compared == 63` and vacuity guards "the oracle matters"), kca-symcc selection 6, solver 18, kca-webhook reads 6, service 18, mapping 5.
- Non-vacuous: `selection.rs` asserts >4000 pairs compared, >500 selected, >500 rejected, against a Go-semantics matcher. The solver tests first assert the Allow with a working solver, then the failing solvers, so a solver that always answers NoAnswer fails them. `lean_read_vectors` guards vacuity.
- Gaps: R2-3 (survivors), and no test of a type without `stored` (R2-1). The selection tests run the selection under Cedar's evaluator on a fixed object set; they cannot see the "empty selection" problem (it needs the solver and a type without `stored`).

## Q5 e2e (e2e/cases/cedar/reads.json, gen_cedar_cases.py reads section; not run)
Each expected decision checks out by the Lean/KEP semantics: subset-holds (tier In a: Allow; none or In a,b: NoOpinion -> forbidden without RBAC); forbid-overlap (no selector or `restricted In yes,no`: Deny; `NotIn yes`, `DoesNotExist`, `In no`: Allow); no-opinion falls through to RBAC; deny beats RBAC; get decided at partial evaluation by name; list with `metadata.name` field selector or name on the request names the object (`In web,db`: NoOpinion); all-namespaces forbid on `kube-system` (`list` cluster-wide Deny, `metadata.namespace NotIn kube-system` or `In e2e-ns`: Allow); opt-in SelfSubjectAccessReview gets an unconditional status. Nothing wrong found. Missing: no case reads a type without `stored` (R2-1).

ACTIONABLE: 5
