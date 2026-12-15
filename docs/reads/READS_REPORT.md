# READS_REPORT: read requests (get, list, watch, selectors) for the Cedar authorizer

Branch `7-reads`, draft PR [#14](https://github.com/luxas/kubernetes-cedar-authorizer/pull/14) (base `6-kind-e2e` at `3863cbe`).
**Head: `c559c80843825c2ced3357d12179da1a55c21fca`** (23 commits on top of `3863cbe`). Plan: `docs/reads/READS_PLAN.md` (fresh plan review: `READS_PLAN_REVIEW.md`).
Solver pool: used (`cedar-policy-symcc` at rev `99a88d53`, `SolverPool`, cvc5 1.4.1). Rebased twice onto the moving `6-kind-e2e`; none of the three lower branches was pushed or edited.

## 1. What the KEP and rc.0 say a read can receive (file:line)

| Fact | Evidence |
|---|---|
| Only the `AuthorizationConditionsEnforcer` (admission) evaluates conditions; admission does not run for reads | `kep.md:205-216`, table `kep.md:3470-3500` |
| Reads are not classified conditional: `admissionVerbs = {create, update, patch, delete, deletecollection}`; non-resource requests and excluded GroupResources are not either | rc.0 `pkg/controlplane/apiserver/config.go:294,299-326` |
| An unclassified request is authorized with `Authorize` lifted by `ConditionsAwareDecisionFromParts`; it proceeds iff `IsAllow()` | rc.0 `staging/.../endpoints/filters/authorization.go:163-167` |
| The webhook's `Authorize` sends a SubjectAccessReview without `authorizationOptions`; a conditional answer to a client that did not opt in is folded | rc.0 `.../webhook/webhook.go:219-232, 257-270` |
| Conditions on reads are "added later" and are "NOT part of this proposal" | `kep.md:214-216` (footnote `:240-247`), `kep.md:4898-4903` |
| `list`/`watch`/`deletecollection` carry selectors, `get` does not; an exact `metadata.name` field selector sets the request name | rc.0 `.../endpoints/request/requestinfo.go:88,246-249,261` |
| Wire: field requirements `In`/`NotIn` (one value), label `In`/`NotIn`/`Exists`/`DoesNotExist`; unknown operators dropped, partial requirements kept on a parse error, "selectors can only limit access" | rc.0 `webhook.go:558-658`; `api/authorization/v1/types.go:130-190` |
| The review branch and rc.0 agree on every read-relevant function; rc.0 wins and nothing had to be overridden | compared file by file (plan K-11) |

Consequence, and the user's ruling (quoted in the plan, section 0): a read gets **no conditions**, always Allow, Deny or NoOpinion. The decision is the subset check:
Allow iff every object the selectors can match is authorized under `full`, decided with SymCC through the `SolverPool`.
Deny if a forbid may apply to a selected object, **or the forbid query has no answer** (error, timeout, no solver) while a forbid is open
(`Sound.denyFaithful` obliges Deny when some consistent object may be denied; KEP `FailureDecision`, `kep.md:538-541`); NoOpinion when no forbid can apply and the permit query does not hold.
An answer that is missing is never Allow. This costs one thing: a Deny stops the union where a webhook failure in Go falls through (documented in `K8sAuthz/Spec/Reads.lean`).

## 2. Spec changes (Lean, `lean/`)

Interface: for a read `World.ConditionsData` is one object the read may return; `Consistent a d` says the object is one the request can return (selection policy holds); `full a d` is the write-style decision on it. With that, the **existing** `Sound` already says: an unconditional Allow is an Allow of `full` for every consistent object, and a denied object forces Deny. A read is `Sound`, never `Lawful` (`full` varies with the object).

**New statements (21, all `abbrev … : Prop` in `Spec/`, each with a proof in `Proofs/Audit.lean`):**
- `K8sAuthz/Spec/Selectors.lean`: `SelectorsOnlyNarrow`, `ExactMatchIsNamed`, `SelectionOfKeptRequirementsCoversAll` (+ defs of the wire requirements and Go matching, `SelectionCoversSelectors`).
- `K8sAuthz/Spec/Reads.lean`: `ReadServedIsSubset`, `ReadDenyIsVisible`, `ReadServedIsSubsetOfReturned`, `ReadDecisionAllowIff`, `ReadDecisionNoAnswerNeverAllows`, `ReadDecisionDenyOfForbid`, `ReadDecisionNoOpinionIff` (+ `servedRead`, `QueryAnswer`, `readDecision`, the named hypothesis `ReadConsistencyEstablished`).
- `CedarK8s/Spec/Reads.lean`: `WriteIssuedUnchanged`, `ReadIsUnconditional`, `ReadOfUnconditionalIsItself`, `CedarReadNoAnswerNeverAllows`, `CedarReadOpenForbidIsDeny`, `CedarReadNoOpenForbidNeverDenies`, `CedarReadServedIsSubset`, `CedarReadDenyIsVisible`, `CedarReadServedIsSubsetOfReturned`, `CedarUnionReadServedIsSubset`, `OracleSoundOfNoReads`.

**Changed existing definitions and statements:** `EntityBuilder` (fields `isRead`, `selection`, `selectionDefined`), `CedarConfiguration` (`readOracle`, default answers nothing), `cedarWorld.Consistent` (the read conjunct), `conditionsAwareAuthorize` (read branch; write branch byte-for-byte as before, `WriteIssuedUnchanged`), `Domain` (a read is in no domain). New named hypothesis `OracleSound` (stated over `full`): `CedarAuthorizerSound`, `CedarAuthorizerLawful`, `CedarPartialEvaluation{Exact,AllowSound}`, `CedarEnforcement{Forward,Exact}`, `CedarUnion{Sound,Lawful}` now take it (a read-free configuration satisfies it: `oracleSound_of_no_reads`; the silent oracle for a configuration with reads: `oracleSound_of_silent`). Proofs touched: `issued_faithful` (+ new `readDecision_faithful`), `issued_exact`, `refinement_cases`, `conditionsAwareAuthorize_good/_ne_union`, `valid_of_consistent`.

**Counts** (`scripts/check.sh` PASS at the head): 0 `sorry`, standard axioms only, kernel replay 5063 declarations / 0 metaprograms; `K8sAuthz/Spec` statements 71 (+10), Cedar statements 33 (+11), 21 new theorems in the two `Proofs/Reads.lean` plus `readDecision_faithful` and example theorems; `#guard`s 112 (24 new in `CedarK8s/Examples/Reads.lean`, which also proves `consistent_iff` against the real `Consistent`); every selector operator has an example; instances of `ReadConsistencyEstablished` and `SelectionCoversSelectors` in the toy world.
**Trust, named:** `OracleSound` (what a `holds` answer means for every consistent object), `ReadConsistencyEstablished` (the builder represents every returned object; selection covers the selectors; the object converts; the selection does not error on it), and solver trust (cvc5, Cedar's SMT encoder, the Rust port), which is the unsat direction only.

## 3. Rust

`crates/core`: reads in scope (`READ_VERBS`; namespace `""` is unknown, not absent; a read whose action the schema lacks stays out of scope), `selection_policy` (the objects a read can return, from version, name/namespace ties, label and field requirements; a requirement the schema cannot express only broadens it; a type without `stored` is judged on everything of the type), `plan_read` / `finish_read` / `read_decision` mirroring `readOfIssued` / `readDecision`. New crate `crates/symcc` (`SymccOracle` over `SolverPool`: forbid query = `check_always_matches` of `!(selection && any forbid)`; permit query = `check_implies([selection], permits)`; a guard owns each solver and slot; one deadline per answer; schema compiled once; no permit, no Allow). `crates/webhook`: parses version/selectors (`rawSelector` ignored), never a conditional decision for a read, solver via `ReadOracle`, `CEDAR_READ_SOLVER_TIMEOUT_MS` (1-3000). Image: cvc5 (sha256-pinned static build) and Debian 13 runtime (a binary that spawns the solver refers to glibc 2.39 symbols; **this edits `crates/webhook/Dockerfile` of the lower branch, in this branch only**).

**Test counts** (`cargo test --workspace -- --test-threads=1`, CVC5 set): 212 passed, 0 failed, 1 ignored. Read-specific: `lean_read_vectors` 1 (63 Lean-computed vectors, with vacuity guards), `kca-symcc` `selection` 6 (the selection against Go matching on more than 10 000 selector/object pairs), `solver` 29 (real cvc5; subset holds, fails by one object, forbid overlap, selector that excludes the forbid, no selector, namespace "" is all namespaces, name from a field selector, a forbid that errors, a type without `stored`, two forbids, two permits, contradictory selectors, and the failure modes: no solver, solver error, timeout, no free solver, a policy that does not compile, cancellation, stale verdict after a timeout, slot accounting, one deadline), `kca-webhook` `reads` 7.
**Conformance:** the Lean `reads` section (63 vectors, model and silent oracle, `full` and `Consistent` per object) equals the Rust decisions.

## 4. e2e (kind, v1.38.0-rc.0, image `kca-webhook:c559c8084382` built from the head)

8 new cases in `cases/cedar/reads.json` (subset holds, forbid overlap, NoOpinion falls through to RBAC, Deny beats RBAC, all namespaces, name from the field selector, get, opt-in SelfSubjectAccessReview gets no conditions); the harness gained `list`/`watch` steps with selectors. The expected outcomes of every write case are unchanged (`git diff 3863cbe..HEAD` of their JSON and policies is empty). From clean work dirs, three profiles:

```
SUMMARY {"mode": "cedar", "profile": "active", "cases_listed": 107, "cases_run": 68, "cases_passed": 68, "cases_failed": 0, "run_checks": 1, "run_checks_failed": 0, "skipped_listed": 39, "pending_on_webhook_listed": 68, "steps_run": 361, "assertions": 494, "acr_checks_made": 79, "acr_checks_skipped": 0, "cleanup_failures": 0}
SUMMARY {"mode": "cedar", "profile": "gate-off", "cases_listed": 107, "cases_run": 68, "cases_passed": 68, "cases_failed": 0, "run_checks": 1, "run_checks_failed": 0, "skipped_listed": 39, "pending_on_webhook_listed": 68, "steps_run": 361, "assertions": 471, "acr_checks_made": 79, "acr_checks_skipped": 0, "cleanup_failures": 0}
SUMMARY {"mode": "cedar", "profile": "enforcer-off", "cases_listed": 107, "cases_run": 68, "cases_passed": 68, "cases_failed": 0, "run_checks": 1, "run_checks_failed": 0, "skipped_listed": 39, "pending_on_webhook_listed": 68, "steps_run": 361, "assertions": 493, "acr_checks_made": 79, "acr_checks_skipped": 0, "cleanup_failures": 0}
```
(60 existing cases + 8 new = 68 run in each profile; `skipped_listed` 39.) The Lean-side `check.sh` and the harness's `inventory.py check` / `validate.sh` (66 policy files, strict mode) pass.

## 5. Blind reviews (fresh sub-agents; reports in `docs/reads/reviews/`)

| Round | Lean | Rust |
|---|---|---|
| 1 (ba9e6f3) | 7 actionable: `ReadConsistencyEstablished`/`SelectionCoversSelectors` missing; a read with no `selection` made `Consistent` empty (vacuity); docs overclaim; `isRead` vs classifier | 5: unbounded slot wait and 60 s slot hold after any error; wrong latency bound; untested `selection_policy`; erroring permit made the permit query fail; stale namespace rationale |
| 2 (4980506) | 4: operator semantics untested (3 mutants survived), `Consistent`'s selection conjunct untested, hypotheses never instantiated, no Cedar corollary | **1 blocker**: a type without `stored` got an empty selection, so every question was vacuously true (Allow with no permit); 2 major: whole-answer deadline cancelled a query without discarding the solver (stale-verdict risk); survivors (two forbids, absent optional fields, deadline) |
| 3 (22dcae9) | 4 minor, none a defect (design notes, docs) | no blocker/major; 5 minor: cancellation guard, test gaps (two permits, name tie, discard after error), time budget, cvc5 hash |
| 4 (bb13f7b) | not re-run (round 3 changes since were docs only) | no blocker/major; 5 minor |

Every blocker, major and test-gap finding was fixed, each with a test that fails when its fix is reverted (mutation scripts `mut.sh`, `mut2.sh`, `mut3.sh` in the notes directory; every mutation killed except the ones below). **Round 4 Rust findings and what was done:** fixed the guard dropped outside a runtime (panic in `PooledSolver::drop`) and the Allow-with-no-permit for contradictory selectors (`READS_PLAN`: no permit, no Allow); **accepted without change** (reasons in `REVIEW_RUST_4.md`): the namespace-unknown marker is an equivalent mutant at the pinned Cedar rev (the behaviour is pinned by tests, the marker states the meaning), `version_ok` guard likewise, `warm` has no test, four slow queries make solver-needing reads fail closed for a minute (availability, documented, no per-principal limit), compile CPU outside the deadline (`shortcut:` comment). The fixes of round 4 were not re-reviewed by another blind round; they are covered by `check.sh` and the new tests only.

## 6. What was skipped, and why

- **Non-resource requests** (the four legacy `skip-legacy-nonresource-*`): the Rust wire returns no attributes for them and the schema has no URL type; they stay NoOpinion, skipped with a reason. They need a `NonResourceURL` entity and are cheap to add on this design, but were last in the plan and cut.
- **`OracleSound` is a named hypothesis, not derived from Cedar's SymCC theorems.** The route (`verifyAlwaysMatches_is_sound`, `verifyImplies_is_sound`) needs three obligations that are not free: a Lean `Residual → Policy` conversion with its evaluation lemma (Cedar's Lean has none), `wellTypedPolicy` of the converted residual and the selection, and strong well-formedness of the entities (`READS_PLAN.md` 3.2 (i)-(iii)). Not attempted in the time; the statement is exactly what Rust relies on, and `SolverTrust` (cvc5, encoder, Rust port) is not a Lean statement either.
- **No `Lawful` for reads** (an unconditional decision cannot equal an object-dependent `full`); stated, not a gap.
- **Write exactness statements still take `OracleSound`** because `Lawful` contains `Sound`; a read-free configuration satisfies it.
- **Legacy read cases over types the e2e schema lacks** (pods, nodes, secrets with those labels) stay skipped with a new reason; the same shapes are covered by the `cedar-read-*` cases and the solver tests. `skip-k8s-fold-down-get-*` stay skipped: this authorizer returns no conditions for a read, so there is nothing to fold.
- **Solver failure is not an e2e case** (the harness sets webhook env per run, not per case); it is covered with real and failing solvers in `crates/symcc` and `crates/webhook` tests.
- Not checked: a Cedar bump (the namespace marker, the `unless` residual forms), a CRD that preserves unknown fields (the solver quantifies over schema-valid objects only), cluster-scoped types get an "unknown namespace" and may be denied by a namespace forbid (availability, fail closed), solver latency under load (no measurements beyond the tests).
- The `chorus` MCP server failed to start in this session; nothing here needed it.
