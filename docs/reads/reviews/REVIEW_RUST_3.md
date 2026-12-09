# Blind review 3 of the Rust read support (branch 7-reads, commit 22dcae9, diff 3863cbe..HEAD)

Copy: `$KIROCREW_SCRATCH/rust-review-3` (target dir `rust-review-3-target`). Nothing in the worktree was edited. I did not open the Lean files
(question 1 is answered from the Rust arms only, see "Not checked"). The MCP server `chorus:chorus` failed to start; it was not needed.

## Findings

No blocker and no major finding. I found no path that returns Allow without the solver proving the subset.

1. **minor, `crates/symcc/src/lib.rs` `run` (lines ~200-240): a solver is not discarded when the `answer` future is dropped (or a panic unwinds) while a query is running.**
   Discarding happens only in the two match arms after the inner `timeout_at`. If the caller drops `answer()` during `check_*_opt`, `compiler` (and its
   `PooledSolver`) is dropped normally. `PooledSolver::drop` then spawns "write `(reset)`, push back into the pool" while cvc5 may still be solving, and `permit` is
   released at once. Probe `crates/symcc/tests/probe3.rs::cancelled_answer_discards_solver` (a source whose solver never answers, `answer` wrapped in a 300 ms
   `tokio::time::timeout`, counting `discard` calls) FAILS: discards 0, expected 1. I did not show that the next query then reads the old verdict (cvc5 has to be
   mid-query for that), so the stale answer is a risk, not a demonstrated bug.
   Reachability today: the webhook calls `answer` through `Handle::block_on` inside `spawn_blocking`, so a dropped HTTP request does not cancel it. A panic inside
   the future (caught by `catch_unwind` in `service.rs`) and any other caller of the public `SymccOracle::answer` do reach it.
   Fix: hold the solver in a guard whose `Drop` calls `Source::discard` unless the query completed with `Ok`; the guard also moves the slot hold (the 60 s `spawn`) into `Drop`.
   Same shape, smaller: `CedarSymCompiler::new(solver)` failing returns without discarding (it cannot fail today).

2. **minor (availability, fails closed), `crates/core/src/kubernetes.rs:239-244` and the tie at `:466-470`: reads of cluster-scoped objects are judged as if the namespace could be any value.**
   namespace "" is "unknown" for every read; the builder has no scope information. A forbid such as
   `forbid(..., resource is core::ConfigMap) when { resource has namespace && resource.namespace == "kube-system" }` therefore denies `get configmaps/x` with namespace "" (probe
   `probe3.rs::cluster_scoped_get_vs_ns_forbid` printed `Deny`), and would deny every get/list/watch of a cluster-scoped type (nodes, namespaces) whose policy has such a
   forbid, although those objects never have a namespace. A namespaced `get` always has a namespace, so `get` with "" is certainly cluster-scoped.
   Fix: add the scope to `ResourceType`; for a cluster-scoped type leave `namespace` absent and use only the "both absent" branch of the tie; at least treat `get` with "" as absent.
   There is no e2e or unit case for this (e2e cases only use ConfigMap, which is namespaced).

3. **minor (design limit, needs a ruling), universe of the proof = schema-valid objects.** The solver quantifies over objects that satisfy the schema. For
   `example::LooseWidget` (CRD preserves unknown fields; schema says `spec.size: Long`) a stored object with `spec.size: "abc"` is outside that universe, so a forbid
   on `spec.size` is never judged on it, while the write path denies such an object (converter error). The same holds for any attribute the generated schema types more narrowly than the stored data.
   Not demonstrated with a test (the stored object never reaches Cedar in a read). If READS_PLAN section 0 already accepts this, say so in `crates/symcc/src/lib.rs` header; if not, the permit
   query should be restricted to types whose schema has no open spots, or the forbid query should treat a type with `preserve unknown` as non-provable.

4. **minor, test gaps (surviving mutants, see table).**
   - `plan_read` passing only the first permit (`.take(1)`) survives all 206 tests. Probe `two_permits_union` (two permits tier=a / tier=b, selector `tier in (a,b)`, expect Allow) fails under the mutation and passes on HEAD.
   - Removing the discard in the `Ok(Err(_))` arm of `run` survives (no test counts discards after a solver error; `DISCARDS` is only checked for the deadline case).
   - Dropping the name tie for reads (`... || READ_VERBS.contains(verb)` removed in `selection_policy`) survives. Probe `name_tie_for_a_list_with_a_name_field_selector`
     (list, no `name`, field selector `metadata.name In [web]`, permit `resource.name == "web"`; expect Allow, and NoOpinion for `In [web, db]`) fails under the mutation. Only the e2e case covers it today.
   - Removing the timeout around `source.acquire()` does not fail a test: it hangs `solver.rs` forever (a never-finishing suite, not a red test). Put a `tokio::time::timeout` around the oracle calls in `common::decide` so the regression is a failure.

5. **minor, `crates/webhook/src/config.rs:58-60` and `crates/symcc/src/lib.rs:243-247`: the time budget is thinner than the comment says.**
   T is accepted up to 4749 ms, so the answer may take 2T+500 = 9998 ms against a 10 s webhook timeout, and that excludes policy compilation (CPU, on the blocking thread, shortcut-commented),
   queueing for a blocking thread and the first `CompiledSchema::new` (done lazily inside the first read; `deadline` is taken before `compile`, so a slow first compile leaves later steps with
   an elapsed deadline and gives NoAnswer = Deny for a forbid-open read). Warm the schema cache at startup (`PoolSource::new` time) and cap T lower (default 2000 is fine; reject above ~3000), or compute the deadline after compile.

6. **nit, `crates/symcc/src/lib.rs` `compile`: `compiled_schema: OnceLock` ignores the `schema` argument after the first call.** A second `Schema` handed to the same oracle (tests, a future reload) is judged against the first one's compiled form. Store the `Arc` pointer or the schema text next to the cache and fail closed on mismatch.

7. **nit (availability, fails closed): slots.** Each timed-out query holds one of 4 slots for 60 s. Four slow queries make every solver-needing read wait `T` for a slot and then get NoAnswer (Deny with a forbid open, NoOpinion otherwise) for a minute. It is deliberate (bounds cvc5 processes); the cost is worth a line in docs.

8. **nit, `crates/core/src/kubernetes.rs:239-244`: the `partial_marker("unknown")` for namespace is redundant** at the pinned Cedar rev (mutation (d) survives: a missing optional attribute stays open anyway). It is documented as such; no fix needed, but no test can pin it and a future Cedar bump is the only thing that would make it matter. Same for the `version != "*"` guard (`w_star_version_ok` survives: `declared(["stored","*"])` is already `None`).

9. **nit, `crates/webhook/build-image.sh`:** the cvc5 sha256 is checked only when the binary is downloaded; a cached `crates/webhook/cvc5/cvc5` is never re-verified before it is copied into the image.

### Things I looked for and did not find
- Cancelled solver on the timeout paths: the three timeout arms and the deadline arm all discard (`the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded` fails when the discard is removed, mutation h). Only the external-cancel path in finding 1 is open.
- Stale answers: after `Ok(true/false)` the pooled solver is reset by `PooledSolver::drop`; after a timeout or error it is discarded. A solver cut off by the overall deadline is discarded (mutation o fails a test).
- Selection narrower than the real object set: I checked clause precedence (the tie is parenthesised; mutation l fails 15 tests), `NotIn`/`In []`/empty-string field values (m, n fail the exact-selection test), label `NotIn` (g fails), known/unknown name and namespace ties, versions `""`, `*`, undeclared (`v9`), keys with quotes or dots (`cedar_string`, `path.split('.')`), label keys not in the record (dropped = broader). The `unless` and `when ... unless` residual forms are handled (`probe3.rs::unless_*` pass; TPE emits a single `when`).
- Vacuous Allow from an unsatisfiable selection: probe `selection_is_never_unsatisfiable_per_type` runs get/list/watch over every entity type of `e2e/cases/cedar/schema.cedarschema` (all 9 with `stored`, with the declared versions v1/v2, plus the 3 without: ServiceAccountToken, SubjectAccessReview, SelfSubjectAccessReview), with namespace "" / "ns", name "" / "x", and version `""`, `*`, `v9`, against a permit that only matches name "zzz": never Allow (3 probes pass on HEAD).
- Types without `stored`: selection is `when { true }`; mutation q (require `has stored` again) fails `a_type_without_stored_is_judged_on_everything_of_the_type`.
- forbid_open with an empty forbid list: `disjunction(vec![])` is `None` -> `Some(Err)` -> NoAnswer -> Deny. Selection `None` or unparsable: NoAnswer. Mutation y (forbid never asked) fails 9+ tests.
- Subresources: a read of a subresource the resource-types file does not list is out of scope (NoOpinion); `deployments/scale` gets its own entity type and selection (version v1).

## Mutations (single-threaded `cargo test -p kca-symcc -p kca-webhook -p kca-core --no-fail-fast`, one at a time, reverted)

| id | mutation | result (failing tests, abbreviated) |
|---|---|---|
| a | `run`: every NoAnswer becomes Holds | FAILS 8: `a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed`, `a_read_with_only_permits_open_is_no_opinion_...`, `a_solver_that_errors_does_not_keep_its_slot`, `the_whole_answer_has_one_deadline`, ... |
| b | swap Holds/Fails of `Ok(bool)` | FAILS 17: `subset_holds_every_selected_object_is_allowed`, `subset_fails_by_one_object_is_no_opinion`, `a_forbid_that_may_apply_to_a_selected_object_denies_the_read`, ... |
| c | forbid query not asked (forbid = Holds) | FAILS 12: `a_forbid_that_may_apply_to_a_selected_object_denies_the_read`, `every_open_forbid_counts_not_only_the_first`, ... |
| d | namespace absent for a read with "" | SURVIVED (redundant, finding 8) |
| e | `read_decision` NoOpinion instead of Deny when forbid is not Holds | FAILS 14 incl. `reads_agree_with_lean`, `without_a_solver_a_read_that_needs_one_is_never_allowed` |
| f | `selection_policy` drops label requirements | FAILS 12 incl. `the_selection_is_exactly_what_the_selectors_match_for_requirements_the_schema_expresses`, `label_selector_semantics_follow_go` |
| g | label `NotIn` as `In` | FAILS 2: `a_selector_that_excludes_the_forbid_removes_the_overlap`, `the_selection_is_exactly_what_...` |
| h | no discard after a timeout | FAILS 2: `a_timeout_leaves_no_stale_verdict_for_the_next_read`, `the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded` |
| i | conditional path for a read when the client opts in (core early return and service branch removed) | FAILS 4: `a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open`, `reads_agree_with_lean`, `selectors_reach_the_selection_policy_...`, `the_answers_of_the_solver_decide_...` |
| j | `plan_read` keeps only the first permit | **SURVIVED** (probe `two_permits_union` fails) |
| k | no timeout around `source.acquire()` | **HANG** (`solver.rs` never finishes, killed after 15 min; no named failing test) |
| l | tie clause without parentheses (`A && B && C \|\| D`) | FAILS 15 incl. `a_field_selector_on_the_name_scopes_the_objects`, `no_selector_means_the_policies_must_allow_everything_in_scope` |
| m | field `In` with an empty value listed treated as without | FAILS 1: `the_selection_is_exactly_what_...` |
| n | field `NotIn` without the "missing field" alternative | FAILS 1: `the_selection_is_exactly_what_...` |
| o | step deadline ignores the answer's deadline | FAILS 1: `the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded` |
| q | type without `stored` gets the `has stored` selection again | FAILS 1: `a_type_without_stored_is_judged_on_everything_of_the_type` |
| s | an exactly-`error` permit kept in the permit set | FAILS 1: `a_permit_that_errors_takes_nothing_from_the_permit_that_allows` |
| t | config bound `>= 10_000` -> `> 10_000` | FAILS 1: `the_solver_timeout_is_validated` |
| u | forbid query only over the first forbid | FAILS 1: `every_open_forbid_counts_not_only_the_first` |
| v | slot of a timed-out solver released at once | FAILS 1: `the_slot_of_a_solver_that_timed_out_stays_taken` |
| w | `version != "*"` guard removed | SURVIVED (redundant, finding 8) |
| x | known namespace/name not tied to the object | FAILS 1: `a_known_name_and_namespace_are_ties_to_the_object` |
| y | forbid query never asked (`forbid_needed` false) | FAILS 9+ incl. `a_forbid_that_may_apply_to_a_selected_object_denies_the_read` |
| z | name tie dropped for list/watch (`READ_VERBS` branch removed) | **SURVIVED** (probe `name_tie_for_a_list_with_a_name_field_selector` fails) |
| own | no discard in the `Ok(Err(_))` arm | **SURVIVED** (no probe written; the discard counter is only asserted for the deadline case) |
| own | `answer` future dropped mid query | probe `cancelled_answer_discards_solver` FAILS on HEAD (finding 1) |

Probes (copy only): `$KIROCREW_SCRATCH/probe3.rs.keep` (cancel, unless, cluster-scoped), `$KIROCREW_SCRATCH/probe3b.rs` (two permits, per-type vacuity, name tie); mutation driver `$KIROCREW_SCRATCH/mut.py`.

## Test quality and counts
`cargo test --workspace -- --test-threads=1` on HEAD: **206 passed, 0 failed, 1 ignored** (the ignored one is the old `openapi::test::test_core_schema`), 36 result lines; symcc `solver.rs` 23, `selection.rs` 6, webhook `reads.rs` 7... (per-binary counts in `base.log` of the copy).
Non-vacuous: the solver tests assert `Decision::Allow` with the real cvc5 before asserting the failure variants (so an always-NoAnswer solver fails many of them, as mutation a/b show); the exact-selection test enumerates objects against the Go semantics. Weak spots: findings 4. The webhook tests use doubles, so `SolverPool` + cancel is not covered at all.

## e2e (question 5, read only)
`e2e/cases/cedar/reads.json` / `gen_cedar_cases.py` lines 850-990: each expected decision matches the semantics I derived from the selection policy (subset holds -> Allow; wider selector -> NoOpinion, "forbidden" at the API level without RBAC; forbid overlap -> Deny, `NotIn`/`DoesNotExist` remove it; all-namespaces forbid; name from field selector; get decided by name; opt-in never gets Conditional). I did not run them.
Gaps: no case for a cluster-scoped type (finding 2), a type without `stored`, a subresource read, or a version other than v1.

## Not checked
The Lean files (arm-by-arm equivalence of `readOfIssued`, question 1, is judged from the Rust arms only: OutOfScope -> NoOpinion, Failed or tpe error -> Deny, non-map result -> `fold_down`, over-limit map -> failure decision, open map -> forbid query only if a deny condition is left, permits/forbids = all non-false residuals minus exactly-error permits); Go webhook client selector conversion; the real Docker image; a stale-answer reproduction on a real busy cvc5 (finding 1); a get/list/watch of `users`/`groups` (Impersonated* types lack `namespace`, the builder inserts it for reads without `declares`, probably a Deny instead of NoOpinion; unverified).

## Summary
1. No Allow without a proof found; every error, timeout, exhaustion and compile failure ends in NoAnswer (Deny or NoOpinion).
2. Cancelling `answer()` (or a panic) mid query leaves the solver undiscarded and returns it to the pool; unreachable from the webhook's current `block_on`, probe fails.
3. Cluster-scoped reads are over-denied by any forbid that names a namespace (confirmed with a probe; fails closed).
4. Schema-valid-only universe leaves objects with non-schema data (LooseWidget) unjudged; needs a ruling.
5. Selection policy: no narrowing found (precedence, `In []`, `NotIn`, empty values, versions, ties, types without `stored`); no vacuous Allow for any of the 12 entity types.
6. 24 lettered mutations plus 2 own: 3 survive (j one-permit, z name tie, discard on solver error) plus one hang (k); d and w are equivalent mutants.
7. Time budget: T may be 4749 ms = 9998 ms worst case against 10 s, with compile and first schema compile outside it.
8. Schema cache ignores its argument after the first call (nit); cached cvc5 binary not re-verified (nit); slots held 60 s per timeout (nit).
9. Tests: 206 passed, 0 failed, 1 ignored (pre-existing).
10. e2e expectations are right; they lack cluster-scoped, stored-less, subresource and non-v1 cases.

ACTIONABLE: 5
