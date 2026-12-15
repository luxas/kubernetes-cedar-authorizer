# Blind Rust review 1: READ support, branch 7-reads @ ba9e6f3 (base 74dc17d)

Reviewed read-only in /local/home/luxask/code/wt/kca-7-reads. Builds and mutations ran in a copy ($KIROCREW_SCRATCH/rust-review-1, target dir rust-review-1-target), single-threaded, cvc5 at /home/linuxbrew/.linuxbrew/bin/cvc5. No docker or kind. The copy was diffed against the worktree after the mutations (`diff -r crates` clean). MCP server `chorus` failed to start; it was not needed.

Result: no path found that returns Allow for a read without a `Holds` from the solver. No selection narrower than the real object set was found. Findings are an availability problem, test gaps and one dead rationale.

## Findings

1. **major** `crates/symcc/src/lib.rs:183` and `:201-207`. Availability: solver slots can be exhausted, and waiting for a slot has no bound.
   - `self.slots.clone().acquire_owned().await` (line 183) has no timeout. The comment on `query_timeout` says "acquiring a solver is bounded by the pool's own acquire_timeout", but that bound covers only `source.acquire()` (line 185), not the semaphore.
   - `Ok(Err(_)) | Err(_)` (line 200 onward) holds the slot for `DISCARDED_SOLVER_LIFETIME` (60 s) after any error or timeout. `main.rs:32` gives 4 slots.
   - Four reads whose queries take longer than `CEDAR_READ_SOLVER_TIMEOUT_MS` (default 2000) leave every later open read blocked in a `spawn_blocking` thread with no deadline, until the API server's webhook timeout fires. The webhook never answers Allow here, so this is fail-closed, but any user who can issue list or watch requests can block open reads for everyone for about 60 s per batch of four.
   - A selector with many requirements gives the solver more work, so it can raise the chance of a timeout.
   - Fix: wrap the semaphore acquire in `tokio::time::timeout(query_timeout, ...)` and return `NoAnswer`. Release the slot at once after a plain solver error, and hold it only after a timeout. Bound the number of read requests in flight.
   - No test covers the semaphore wait. Mutation (k) is caught only because `Exhausted` makes the test hang.

2. **minor** `crates/symcc/src/lib.rs:145,183-190` and `crates/webhook/src/config.rs:30`. The documented latency bound is wrong.
   - `CEDAR_READ_SOLVER_TIMEOUT_MS` is documented as "the bound on one solver query" and "must stay below the webhook timeout".
   - One read can take: the semaphore wait (finding 1), plus 2 queries, each up to one timeout for `acquire` and one for the query. That is up to 4× the value, about 8 s by default and close to the API server's 10 s default webhook timeout.
   - `CompiledSchema::new(schema)` runs on every open read, synchronously, inside `block_on`, with no deadline. The compiled schema could be cached per schema.
   - Fix: give the whole read one deadline (`tokio::time::timeout(total, oracle.answer(..))` in `service.rs:90`) and cache the compiled schema.

3. **minor** `crates/core/src/kubernetes.rs:241-243`. The stated rationale for `namespace` "unknown, not absent" does not hold at the pinned Cedar rev (99a88d5).
   - Mutation (d) survives. With the unknown marker removed, `plan_read` for `list` with namespace "" still returns `Open` with `forbids=1, forbid_open=true`. Cedar TPE leaves `resource has namespace` open for a missing optional attribute of a partial entity.
   - Behaviour is correct, but the comment ("Absent would let Cedar prune every forbid ... to false") is not observable. No test can fail on the unknown marker, and the explicit marker is untested defence in depth.
   - Fix: either correct the comment and say it is defence in depth, or add a test that pins the TPE behaviour (so an upgrade that changes it is noticed). The `namespace_all_is_unknown...` test passes either way.

4. **minor** Test gap: `selection_policy` (`crates/core/src/kubernetes.rs:410-500`), the riskiest new code, has no direct unit tests.
   - The Lean vectors (`crates/core/tests/lean_read_vectors.rs`) use a toy `ReadBuilder`, so Lean never sees `selection_policy`.
   - The only tests that cover it are 5 solver tests (`label_selector_semantics_follow_go`, `a_requirement_that_cannot_be_expressed...`, `a_field_selector_on_the_name...`, `namespace_all...`, `a_selector_that_excludes...`) and one webhook substring test.
   - No test covers:
     - field `In`/`NotIn` with an empty-string value (`empty_listed` branches);
     - label `In`/`NotIn` with `values: []`;
     - `version` "" or "*" (broader selection);
     - a known `name` or `namespace` clause;
     - a subresource read;
     - the escapes in `cedar_string` (quote, backslash, control characters, DEL);
     - keys with dots or quotes;
     - the Go `Requirement.Matches` semantics against Cedar evaluation of the selection on concrete objects.
   - Mutation (g) (label NotIn to In) is caught by only one test, `a_selector_that_excludes_the_forbid_removes_the_overlap`.
   - Fix: a table test that evaluates the selection text concretely against sample objects and compares with a Go-semantics reference (`labels.Requirement.Matches`, `fields.Requirement.Matches`).

5. **minor** `crates/symcc/src/lib.rs:118`, `:152`, `:169`. A residual with an `error` node makes the whole permit query `NoAnswer`.
   - `body_of` reads only `conditions[0]`. That is safe, because `Residual::to_policy` builds exactly one `when` clause (cedar `tpe/response.rs:77`).
   - A residual that is exactly `error` (`has_error`) has an `error` node in its JSON (see `has_error_node` in `cedar_adapter.rs`), which `Policy::from_json` is expected to reject (not run). Then `?` fails the entire permit set and a read that another permit fully covers becomes NoOpinion.
   - Lean says an erroring permit simply does not allow. This is over-conservative, not unsafe. The case is not tested; I did not run it. A forbid with an error residual is decided Deny earlier.
   - Fix: skip `has_error` permits when building the permit set.

6. **nit** `crates/core/src/kubernetes.rs:473-480`. The field selector key is assumed to be the JSON path of the object.
   - Go keys are not always JSON paths for built-ins. For example, Event `source` selects `source.component`.
   - Narrowing needs a schema that declares a String at exactly that key path and a different Go meaning. That is unlikely, so it is not a security bug today.
   - Fix: add a comment, or restrict field requirements to `metadata.name` and `metadata.namespace` plus an allowlist.

7. **nit** `crates/webhook/build-image.sh`, `crates/webhook/Dockerfile:15`. The image copies the untracked `crates/webhook/cvc5/cvc5`, so `docker build` without `build-image.sh` fails. The cvc5 URL is x86_64 only. The archive sha256 is checked. Add a gitignore entry if there is none.

No finding for the empty or `*` version, `namespace ""`, name for list/watch, subresource reads, unknown operators, unknown label keys or field paths, or `||` precedence: the selection is built from parenthesised clauses joined by `&&`, and any dropped requirement only broadens it. Details are in the answers below.

## Answers to the questions

**1. Lean equivalence.** Arm-by-arm mirror, no difference found.
- OutOfScope gives NoOpinion. Builder `Failed` and a partial-evaluation error give Deny (`authorizer.rs:256-260`, Lean `conditionsAwareAuthorize`).
- `ConditionsMap` gives `read_decision(forbid_open ? forbid : Holds, permit)` (`:286-288`, Lean `readOfIssued`). Anything else gives `fold_down`.
- An over-limit map is cut by `issue_from_residuals` (`limit_conditions`) before the read arm, as in Lean. `is_read` is checked before `to_partial` in Rust, after it in Lean. The result is identical, because `is_read` depends only on the attributes.
- Which policies are asked about: `OpenRead.forbids` and `.permits` are all non-false residuals (`authorizer.rs:264-266`). That matches Lean's `full`/`OracleSound` (all forbids that are true or error, all permits that are true).
  - After `partially_evaluate`, a true or erroring forbid has already returned Deny, so the forbids in the query are exactly the open ones.
  - The permits in the query equal the refined map's permits. Mutation (j) is therefore equivalent, see the table.
- Forbid query: `check_always_matches(!(selection && (F1 || F2...)))`. An erroring forbid on a selected object fails the query, which is Lean's "true or error".
- Permit query: `check_implies([selection], permits)`.

**2. Fail-closed.** I walked every listed path; none returns Allow without `Holds`.
- Errors, timeouts, no solver, a pool with no free solver, a policy that does not compile, `selection` None (`compile` uses `ok_or`) and a non-parsing selection all give `NoAnswer`. Allow needs both answers `Holds`; `read_decision` is the only place that returns Allow.
- `forbid_open` with an empty forbid list gives `disjunction(..)` None, then Err, then `NoAnswer`, then Deny.
- A panic inside the read path is caught by `catch_unwind` and gives Deny (`service.rs:131`; test `a_panic_while_deciding_a_read_is_a_deny`).
- `block_on` runs on a `spawn_blocking` thread (`server.rs:101`). Called from an async thread it would panic and give Deny, which fails closed.
- Selection narrower than the real set: not found.
  - Every clause is parenthesised, or is `a && b`, so there is no `||` precedence trap.
  - Label `NotIn` is `(has && !contains) || !has`; `DoesNotExist` is `!has`; `Exists` is `has`.
  - Field `In`/`NotIn` treat a missing field as "" like Go.
  - `In []` and `NotIn []` are skipped (broader).
  - Unknown operators, undeclared label keys and undeclared field paths are skipped (broader). This agrees with Go `webhook.go:558-658`, which also drops unknown operators.
  - Version "", "*" or undeclared gives only `resource has "stored"`, which is the broadest selection.
  - Name and namespace of the object are tied to `resource.name` and `resource.namespace` when unknown, and equal to the request value when known.
  - A read with namespace "" has an unknown namespace: Cedar TPE keeps `resource has namespace` open, with or without the marker (finding 3).
  - Subresource reads use the entity type of the subresource; a type without `stored.<version>` gets the broad selection.
- `cedar_string` escapes `"`, `\`, `\n`, `\r`, `\t` and uses `\u{..}` for control characters and DEL. Cedar has no interpolation, and any parse failure gives `NoAnswer`. It is untested (finding 4).

**4. Test quality.** `lean_read_vectors` has vacuity guards (63 vectors; all three decisions appear; the oracle changes the answer). The solver tests assert Allow with a working solver and then assert the degraded answer for each failure mode, so they fail if the solver always answers `NoAnswer` (mutation (a): 4 failures). The webhook tests use doubles and do not exercise the solver.

**5. e2e (`e2e/cases/cedar/reads.json`, `gen_cedar_cases.py:850-985`).** Every expected decision is right by the Lean/KEP semantics.
- `tier In [a]` gives Allow; none or `In [a,b]` gives NoOpinion.
- `restricted In (yes,no)` gives Deny; `NotIn yes`, `DoesNotExist` and `In [no]` give Allow.
- All-namespaces: `list` with namespace "" and no selector gives Deny; `metadata.namespace NotIn kube-system` gives Allow; a known namespace is decided by partial evaluation.
- `metadata.name In [web]` gives Allow; `In [web,db]` gives NoOpinion; `get` is decided on the known name.
- The opt-in SelfSAR gets no `conditionalDecision`.
- The NoOpinion falls through to RBAC; Deny is not overridden by RBAC.
- Only caveat: the `rsar(...)` steps with `"handled":"conditional"` are SAR-level expectations of the webhook, not of the API server, and are consistent with the code.

## MUTATIONS

Each run: `cargo test -p kca-core -p kca-symcc -p kca-webhook --no-fail-fast -- --test-threads=1`, one mutation at a time, reverted afterwards.

| # | Mutation | Result |
|---|----------|--------|
| a | all `QueryAnswer::NoAnswer` to `Holds` in crates/symcc/src/lib.rs | KILLED: `a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed`, `a_read_with_only_permits_open_is_no_opinion_when_the_solver_fails_never_allowed`, `a_selection_that_cannot_be_built_gives_no_answer`, `a_timeout_leaves_no_stale_verdict_for_the_next_read` |
| b | swap `Ok(true)` and `Ok(false)` | KILLED: 13 solver tests, e.g. `subset_holds_every_selected_object_is_allowed`, `subset_fails_by_one_object_is_no_opinion` |
| c | forbid query answers `Holds` | KILLED: `a_forbid_that_errors_on_a_selected_object_denies`, `a_forbid_that_may_apply_to_a_selected_object_denies_the_read`, `a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed`, `a_selector_that_excludes_the_forbid_removes_the_overlap`, `namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open` |
| d | namespace absent instead of unknown for a read with namespace "" | **SURVIVED** (equivalent at Cedar rev 99a88d5: `plan_read` is still `Open`, forbids=1; finding 3) |
| e | `read_decision` gives NoOpinion instead of Deny when forbid is not `Holds` | KILLED: 8 tests, incl. `reads_agree_with_lean`, `the_answers_of_the_solver_decide_what_partial_evaluation_left_open`, `without_a_solver_a_read_that_needs_one_is_never_allowed` |
| f | `selection_policy` drops label requirements | KILLED: 8 tests, incl. `label_selector_semantics_follow_go`, `selectors_reach_the_selection_policy_and_the_raw_selector_does_not`, `subset_holds_every_selected_object_is_allowed` |
| g | label `NotIn` treated as `In` | KILLED, one test only: `a_selector_that_excludes_the_forbid_removes_the_overlap` |
| g2 | field `NotIn` treated as `In` (extra) | KILLED, one test only: `namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open` |
| h | do not discard a solver after a timeout | KILLED: `a_timeout_leaves_no_stale_verdict_for_the_next_read` |
| i | service returns a conditional status for an opt-in read (service.rs `!aware &&` plus the `is_read` shortcut in `conditions_aware_authorize` removed) | KILLED: `a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open`, `reads_agree_with_lean` |
| i0 | service.rs change only | KILLED: `a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open` |
| j | `plan_read` takes only the refined map's permit conditions | **SURVIVED, equivalent**: `partially_evaluate` keeps all allow conditions in the deny-open branch; in the allow branch it drops only true/false ones, and a true one decides Allow before a map exists. So the refined map's permits equal the non-false permits. |
| k | remove the timeout around `acquire` | KILLED only by a hang: the `Exhausted` case in `a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed` never returns (I killed the process after about 3 min); no assertion fails |

## Test counts

`cargo test --workspace -- --test-threads=1` on the unmutated copy: 188 passed, 0 failed, 1 ignored (kca-schema).

Per binary: kca-core unit 39, differential 1, fail_closed 16, kubernetes_builder 6, kubernetes_builder_absent_attributes 3, kubernetes_builder_details 19, kubernetes_builder_name_and_schema 2, kubernetes_principal_version_verbs 7, kubernetes_shapes 5, lean_read_vectors 1, lean_vectors 3; kca-schema 7 (+1 ignored); kca-symcc solver 14; kca-webhook unit 1, mapping 5, reads 6, service 18, tls 5; spike exhaustive 1, r10 2, r13 2, r9 3, risks 11, schema 2, shapes 9.

Of these, the read-specific tests are `lean_read_vectors` (1, 63 vectors), `solver` (14) and webhook `reads` (6).

ACTIONABLE: 5

## Summary

1. No Allow path without a solver `Holds`; errors, timeouts, no solver, a missing selection, a non-compiling policy and panics all give NoAnswer, Deny or NoOpinion.
2. The Rust read path mirrors Lean `readOfIssued` arm by arm, and the policies asked about are the same ones `OracleSound` talks about.
3. `selection_policy` is never narrower than the Go semantics; dropped requirements only broaden it.
4. Major: the slot semaphore wait has no timeout, and a plain solver error holds a slot for 60 s, so 4 slow reads can block open reads (fail-closed, but a denial of service).
5. Minor: the documented timeout is one query, while the real worst case is about 4× that, plus an uncached schema compile per read.
6. Minor: the "unknown, not absent" namespace rationale is not observable at the pinned Cedar; mutation (d) survives.
7. Minor: `selection_policy` has no direct unit tests (escapes, version "*", empty values, known name or namespace, subresource, Go `Matches` semantics).
8. Minor: an erroring permit residual makes the whole permit query NoAnswer (over-conservative).
9. Mutations: 11 of 13 killed (k only by a hang); survivors are d (equivalent) and j (equivalent).
10. e2e cases are all semantically correct. 188 tests pass, 0 failed.
