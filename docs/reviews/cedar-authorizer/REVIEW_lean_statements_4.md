# Blind review, round 4: lean/CedarK8s at 6135c89 (placeholder action, out of scope, unbuildable data)

Method: scratch worktree of `3-lean-cedar` at 6135c89, Lean v4.36.0. Read `K8sAuthz/Spec/Authorizer.lean`, `CedarK8s/Spec/Authorizer.lean`, `CedarK8s/Adapter.lean`, the diff of HEAD, Cedar's `TPE/Residual.lean`. Did not read the other files in this directory.

## Verdict

Sound and honest. The three changes do what the docstrings say, no earlier statement was weakened, and no unnamed hypothesis was added. Baseline checks pass. All mutants except two (both harmless, below) are killed. NO ACTIONABLE FINDINGS.

## Baseline (item 6)

* `cd lean && lake build`: "Build completed successfully (518 jobs)".
* `scripts/check.sh`: "== summary (PASS)"; "sorry: 0"; "axiom reports: 175"; "1752 declarations ... 37 statements, 0 violations"; "cedar statements: 22, audited: 22 ... evaluated checks (#guard): 88".
* `lake env lean scripts/Axioms.lean`: 175 reports: 123 x [propext, Classical.choice, Quot.sound], 10 x [propext, Quot.sound], 33 x [propext]; no `sorryAx`, no `ofReduceBool`/`trustCompiler`.

## Answers

### (1) Change A, the placeholder action

* **Sound.** Residual.evaluate reads `req` only in the `.var` case (`Cedar/TPE/Residual.lean:179-184`, `.var .action => req.action`). Every other case passes `req` to subterms, and `apply₁/apply₂/hasAttr/getAttr/call/Set.make` take no request. So the action is read in exactly one place.
* **`mentionsAction` is complete** (`CedarK8s/Adapter.lean:106-120`). It has one clause for each of the 14 constructors of `Residual` (val, var, ite, and, or, unaryApp, binaryApp, getAttr, hasAttr, extHasAttr, set, record, call, error). It recurses into every child, including ite's condition, record values and call/set arguments. `.var v _ => v == .action` is the only true leaf.
* **`evaluate_withAction` is a real proof** (`Adapter.lean:129-161`). It is `fun_induction` on `Residual.evaluate`, with explicit `mapM₁/mapM₂` congruence for set, record and call. It is not an axiom, and the Axioms.lean report for it is within the three standard axioms. M2, M3, M11 and M12 break this proof (table), so it is not vacuous.
* **Decoded residuals that read the action break nothing.** The gate is on the *original* residual: `encodeResidualPolicy` (`Spec/Authorizer.lean:~140`) is `none` if the original mentions the action. `SameResidualPolicy` (`:~85`) requires equal `evaluationOutcome` on every request and entities, and so also on the placeholder request. For an encodable policy, the decoded residual therefore has, under the placeholder, the outcome the original has under every action. `conditionOutcome_independent_of_action` (`Proofs/Residuals.lean:76`) states this.
* **Practical note.** `PartialRequest.action` is a concrete `EntityUID`, so Cedar's TPE substitutes it and residuals do not contain `.var .action`. The gate is defense in depth and the proof does not need that fact.
* **`Consistent` is satisfiable on data that lacks the verb.** It uses `withAction concreteInput.1 partialInput.1.action` (`Spec/Authorizer.lean:~115-123`), so Cedar's validity check sees the real action. `Examples/EndToEnd.lean:183` runs `isValidAndConsistent` with a request that has the placeholder action and `domain_inhabited` holds. The earlier version compared actions and could not hold.
* **`full` is what Kubernetes semantics demand.** `fullDecision` (`:~228`) is Deny if some forbid is true or errors, else Allow if some permit is true, else NoOpinion. It is evaluated with the real verb. An erroring permit never allows. It is not `Cedar.isAuthorized`. `FullNotMorePermissiveThanIsAuthorized` and `FullEqIsAuthorizedWithoutErroringForbid` relate the two. M17 (drop `isError` from the forbid test) breaks `Proofs/Relation.lean:50`.

### (2) Change B, `toPartial = none`

* **Not an escape hatch for the theorems.** `Consistent` is `False` when either builder call is `none` (`:~121`), so `Sound` and `Lawful` quantify over fewer requests. They do not become vacuous for in-scope ones. `domain_inhabited` plus the `#guard` checks show `Consistent` and `Domain` are inhabited.
* **What is claimed for an out-of-scope request:** only `conditionsAwareAuthorize = .unconditional .noOpinion` (`OutOfScopeIsNoOpinion`, `:~345`: "and nothing else: no conditions, no Deny"). Nothing is claimed about `full`, soundness or exactness. The `EntityBuilder` docstring says "no opinion, and the theorems say nothing about the request (`Consistent` is false)".
* **Where the authorizer says NoOpinion and a policy might deny:** this can only happen on requests with `toPartial = none`. For them, an unscoped `forbid (principal, action, resource);` is never evaluated and does not deny; another authorizer in the union (RBAC) may allow. This is covered by the named hypothesis `ConsistencyEstablished` (`K8sAuthz/Spec/Hypotheses.lean:19`), which `CedarEnforcementForward/Exact` take explicitly and which ranges over classified write requests only. If the builder returns `none` on a real write, that hypothesis is false, and the Rust conformance corpus is what has to establish it.

### (3) Change C, `toConcrete = none`

Fail closed in every case.
* `conditionOutcome` is `.error` whenever `toConcrete d = none`, whatever the condition (`:~178`).
* Under `ConditionsMap.evaluate`, a Deny condition that errors denies and an Allow condition that errors never allows.
* `UnbuildableDataFailsClosed` states `evaluateConditions x d = x.failureDecision` for every `x`. A non-map `x` also gets `failureDecision` (`:216`). The `#guard`s at `EndToEnd.lean:~375` show Deny for a map with a Deny condition and NoOpinion for an Allow-only map, never Allow.
* M8 (`none` gives `.false`) is killed at `Proofs/Statements.lean:76`; M15 (non-map evaluates to Allow) at `Proofs/Authorizer.lean:123`.

### (4) Earlier statements

Nothing weakened. In the HEAD diff of `Spec/Authorizer.lean`:
* `CedarAuthorizerSound`, `CedarAuthorizerLawful`, `CedarAuthorizerGuarded`, `CedarPartialEvaluationExact/AllowSound` and the union statements are textually unchanged.
* `Domain` gained the conjunct `toPartial a = some partialInput`, so it is stronger (a restriction of the domain, as it should be), and `encode` became `encodeResidualPolicy`.
* `ErroringForbidIsDenyAtAuthorization` and `PartialEvaluationFailureIsDeny` gained the premise `toPartial a = some partialInput`, which replaces the old unconditional projection. Their conclusions (`.unconditional .deny`) are unchanged.
* Hypotheses: `CodecRoundTrip` and `ConsistencyEstablished` are named; the new builder fields are covered by `Consistent`. The new fact "an encodable residual does not read the action" is a definition (`encodeResidualPolicy`), not an assumption. No unnamed hypothesis.

### (5) Counterexample hunt on Consistent requests

None found.
* Allow comes only from an unconditional Allow (some permit `satisfied`, no forbid not-`false`) or from a map evaluating to Allow. A `satisfied` residual is `true` on the concrete request by `outcome_of_satisfied` and Cedar's equivalence theorem, which is applied to the request with the real action (`Consistent` uses `withAction`).
* An open permit that reads the action (impossible in practice) is unencodable, so its condition errors and it never allows; `full` may be Allow but the authorizer is stricter (allowed by `Sound`; excluded from `Domain`).
* A Deny of `full` comes from a true or erroring forbid. A true or erroring forbid residual makes an unconditional Deny at authorization (`ErroringForbidIsDenyAtAuthorization`). An open forbid becomes a Deny condition: its `error` and `true` outcomes both deny; an unencodable forbid errors, so it denies.
* Cedar `Result.toOption` equality preserves true, false and error, which are the three outcomes `evaluationOutcome` distinguishes; a non-Boolean value maps to `false` in both `full` and the residual.

## Mutation table (item 7)

P = `lake build CedarK8s.Proofs.Audit`, E = `lake build CedarK8s.Examples.EndToEnd`. Each mutation was a single hunk and was reverted with `git checkout -- .`. M2, M3, M11 and M12 break `Adapter.lean` itself (the `evaluate_withAction` proof), so E fails at the same place and says nothing more about the guards.

| # | Mutation | P: first failure | E: first failure | Class |
|---|---|---|---|---|
| M1 | encodeResidualPolicy ignores mentionsAction | Proofs/Residuals.lean:37 split failed | EndToEnd.lean:356 (`#guard` unencodable `readsAction`) | killed |
| M2 | mentionsAction false for `.var` | Adapter.lean:131 (evaluate_withAction) | same | killed |
| M3 | mentionsAction ignores `.set` | Adapter.lean:139 | same | killed |
| M4 | Consistent without withAction | Proofs/Issued.lean:44 | EndToEnd.lean:194 | killed |
| M5 | full without withAction | Proofs/Issued.lean:100 | EndToEnd.lean:384 (`fullOn` guard) | killed |
| M6 | toPartial none gives Deny | Proofs/Statements.lean:65 (OutOfScopeIsNoOpinion) | EndToEnd.lean:307 | killed |
| M7 | toPartial none gives Allow | Statements.lean:65 | EndToEnd.lean:307 | killed |
| M8 | conditionOutcome: toConcrete none gives `.false` | Statements.lean:76 (UnbuildableDataFailsClosed) | EndToEnd.lean:380 | killed |
| M9 | full := Allow where builder says none | passes | passes | survives: equivalent (see below) |
| M10 | Domain without the `toPartial a = some` conjunct | Spec/Authorizer.lean:259 does not type-check (`partialInput` untyped) | same | killed (does not elaborate) |
| M10b | Domain: `some partialInput ∨ toPartial a = none` | Proofs/Decision.lean:191 | EndToEnd.lean:218 | killed |
| M11 | withAction returns req unchanged | Adapter.lean:137 | same | killed |
| M12 | mentionsAction ignores 2nd arg of binaryApp | Adapter.lean:131 | same | killed |
| M13 | Consistent `True` where a builder call is none | Proofs/Issued.lean:57 | EndToEnd.lean:195 | killed |
| M14 | partial evaluation error gives NoOpinion not Deny | Proofs/Decision.lean:166 | EndToEnd.lean:299 | killed |
| M15 | evaluateConditions of a non-map gives Allow | Proofs/Authorizer.lean:123 | EndToEnd.lean:374 | killed |
| M17 | fullDecision: erroring forbid no longer denies | Proofs/Relation.lean:50 | EndToEnd.lean:387 | killed |
| M18 | mentionsAction true for `.error` | passes | EndToEnd.lean:346 (`#guard` no residual reads action) | killed by `#guard` only; harmless detail |

M13 is "Consistent holds when either builder call is none". M10b, M12 to M15, M17 and M18 are my own. An early batch of runs was discarded because Lake reused stale results after `git checkout` (same mtime window); all rows above come from a rerun with a pause after each checkout and patch.

Survivors:
* **M9: equivalent.** `full` is read only under `Consistent` (`Sound`, `Lawful` and `PartialEvaluation*` premises) or under `ConsistencyEstablished` (`CedarEnforcement*`), which both force both builder calls to be `some`. The `_, _ => .noOpinion` branch is unreachable in every statement. A sharper form would be to delete the branch (e.g. make `full` total through an `Option`), not worth the churn.
* **M18: harmless detail.** An `.error` residual evaluates to an error whether or not it counts as reading the action; marking it unencodable also gives error. Killed by the `#guard` at `EndToEnd.lean:346` and not by a theorem, which is the right place since nothing depends on it.

## NON-ACTIONABLE notes

* Out of scope: see (2). If the builder returns `none` for a real write, an unscoped forbid will not deny it. This is not a statement defect but depends on `ConsistencyEstablished`, which is a named hypothesis; the Rust corpus must establish it.
* In practice `mentionsAction` is always false for Cedar TPE output, since the action of the `PartialRequest` is concrete. The gate costs nothing and removes a dependence on that fact.
* `evaluationOutcome` maps any non-`true` value to `false`. Policies are type-checked to Boolean, so this is not reachable for validated policies; it is the same in `full` and in the residual, so no divergence.
* The trust gap (object JSON to record, `EntityBuilder`) remains outside Lean, as in earlier rounds.

NO ACTIONABLE FINDINGS
