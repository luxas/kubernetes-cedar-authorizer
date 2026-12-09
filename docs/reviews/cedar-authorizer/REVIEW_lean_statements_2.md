# Blind review (round 2): CedarK8s statements

Reviewed commit c6dd661 (`3-lean-cedar`) in a copy. Only code was read.

## Verdict
The development meets the stated requirements. The proved claims are correct as stated. No statement is vacuous or trivially true for an unrelated reason. I found no counterexample (see 4). One low-severity finding concerns how realistic the `decode_encode` hypothesis is.

## Build evidence (7)
- `cd lean && lake build`: "Build completed successfully (518 jobs)".
- `lake env lean scripts/Axioms.lean`: 167 reports.
  - Every CedarK8s headline theorem is in {propext, Classical.choice, Quot.sound}.
  - Last line of the audit: "environment audit: 1588 declarations of K8sAuthz and CedarK8s, 9 modules under K8sAuthz.Spec, 37 statements, 0 violations".
- `scripts/check.sh`: PASS, `sorry: 0`, CedarK8s statements 17 of 17 audited, 35 `#guard`, 39 Rust tests passed.
- grep over `lean/CedarK8s`, `lean/K8sAuthz` and `lean/scripts` for `native_decide|sorry|axiom|unsafe|implemented_by|opaque|ofReduceBool|extern|partial def`: only comment text, plus `scripts/Axioms.lean:150` (the audit that detects `opaqueInfo`). No code hit.

## 1. Is `fullDecision` what Kubernetes demands?
Yes. `CedarK8s/Spec/Authorizer.lean:233-238`:
- Deny if some forbid is true or errors.
- Else Allow if some permit is true.
- Else NoOpinion.
- An erroring permit never allows.

The result matches the fold of `ConditionsMap.evaluate` (`K8sAuthz/Spec/ConditionsMap.lean:68-72`) and KEP lines 1270-1273 and 1493-1506.

`policyOutcome` maps `.ok` of anything other than `true` to `false`. That is harmless: `Policy.toExpr` is a chain of `&&`, and `&&` yields a bool or an error.

Relation to Cedar:
- `FullNotMorePermissiveThanIsAuthorized` and `FullEqIsAuthorizedWithoutErroringForbid` are proved in `Proofs/Relation.lean:44-117`.
- They use `allowed_iff_explicitly_permitted_and_not_denied` and `explicitly_forbidden_iff_satisfying_forbid`.

The guard `cedarOn ⟨"default",2,true⟩ = .allow` against `fullOn … = .deny` shows the two differ exactly where claimed (`EndToEnd.lean:218-224`).

## 2. `Domain`, `Consistent`, `EndToEnd`
`Domain` (`Spec/Authorizer.lean:243-249`) requires three things:
- Cedar's partial evaluation (TPE) succeeds.
- Every residual that is not false is either exactly `error` or encodable.
- The map fits the limit.

It is not vacuous. `domain_inhabited` is a kernel proof (`NonVacuity.lean:388`). `inDomain` holds on 5 requests of the real schema and fails for limit 1.

It is not too narrow, and the exclusions are exactly where the authorizer deliberately fails closed:
- a residual that cannot be encoded;
- a map over the limit;
- TPE failure, for example a policy that does not typecheck in the request's environment.

`domain_inhabited` uses the toy configuration with an empty policy list and a default schema. `Consistent` is not shown there, and it probably does not hold (not checked). So no single kernel-checked witness combines `Consistent` and `Domain`. The `EndToEnd` guards supply that combination on the real 3-policy schema: `consistent a d` and `inDomain a` hold for the same attributes, and `domain_of_inDomain` / `consistent_iff` tie the Bool checks to the Props. Cedar's TPE is defined by well-founded recursion, which the kernel cannot unfold, so this cannot be improved without `native_decide`. The `EndToEnd` header states this honestly (lines 5-16).

Would the guards fail if the authorizer were wrong? I mutated copies and rebuilt `CedarK8s.Examples.EndToEnd`:

| Mutation | Result |
|---|---|
| `fullDecision` skips an erroring forbid | build fails |
| `staticResult` maps an error to unevaluatable | build fails |
| `evaluationOutcome` maps error to false | build fails |
| the limit is ignored | build fails |
| `ConditionsMap.evaluate` input maps error to false | build fails |
| TPE failure gives NoOpinion instead of Deny | build passes |

The last mutation is not exercised by any guard. That branch is covered only by the theorem `partial_evaluation_failure_is_deny`, which is enough. The unencodable-residual path is likewise covered only by `NonVacuity` kernel proofs, not by `EndToEnd`. Both are non-actionable.

I restored all files and rebuilt the copy successfully.

## 3. Statement-by-statement (all 17 in `CedarK8s/Spec/Authorizer.lean`)
- **ConditionOfCarriesPolicy (l.~280).** Correct. It adds `type = residualPolicyType ↔ encode.isSome`, which the docstring does not mention (cosmetic). It is not trivial: it rests on `conditionOf` unfolding with the `encode` case split.
- **FullNotMorePermissiveThanIsAuthorized.** Correct. Both conjuncts match the docstring.
- **FullEqIsAuthorizedWithoutErroringForbid.** Correct. The hypothesis covers forbids only, and an erroring permit is irrelevant. It is not trivial.
- **CedarAuthorizerSound.** Correct. It quantifies over every configuration. The only hypotheses are `Consistent` (Cedar's checked relation) and the `decode_encode` field.
- **CedarAuthorizerLawful.** Correct. `authorizeFoldDown` is `rfl` because `authorize` is defined as `foldDown`. That is legitimate: Go's `authorize` is the fold-down.
- **CedarAuthorizerGuarded.** Correct.
- **StaticConditionResultAgrees.** Correct. `AgreesOn` permits `unevaluatable`, so the real content is that wherever the static function answers, the answer equals the interpretation. That is proved via `outcome_of_satisfied`, `outcome_of_isFalse` and `outcome_of_hasError`.
- **CedarPartialEvaluationSafe.** Correct.
- **CedarPartialEvaluationExact and CedarPartialEvaluationAllowSound.** Correct, with the right hypotheses. Exact needs `Domain`. AllowSound needs only `Consistent`.
- **ErroringForbidIsDenyAtAuthorization.** Correct, and covers a forbid that is true or errors.
  - It also holds when the map is later over the limit, because an unconditional Deny is not touched by `limitConditions`.
  - It also covers the unencodable case, since decode gives none and so error.
- **ErroringDenyConditionIsDenyAtEvaluation.** Correct but small. It states the evaluation phase of the interpretation for any map, issued or not. The link to issued maps goes through `Sound.denyFaithful`.
- **PartialEvaluationFailureIsDeny.** Correct, and one line (`conditionsAwareAuthorize` unfolds to Deny in the error branch).
- **CedarEnforcementForward and CedarEnforcementExact.** Correct. They take `ConsistencyEstablished` as an explicit named hypothesis, from `K8sAuthz.Spec.Hypotheses`. Exact additionally needs `Domain`.
- **CedarUnionSound and CedarUnionLawful.** Correct. The hypotheses are the other members' own `Sound`/`Lawful` plus valid names.

Hypotheses hidden in structures: only `ResidualCodec.decode_encode`. It is documented as named. `EntityBuilder` has no law. `Consistent` is `isValidAndConsistent = .ok ()`, which is Cedar's own relation.

## 4. Counterexample hunt
I found none. Reasons:
- `Sound` is proved for all consistent `(a, d)`. A decision other than Allow or Deny from `Authorizer.authorize` is excluded by `foldDown`.
- Off `Domain` the authorizer can only get stricter:
  - TPE error gives Deny.
  - An unencodable open forbid gives static error, so Deny.
  - An unencodable permit gives error, so never Allow.
  - Over the limit gives `failureDecision`, which is Deny whenever any forbid is non-false, and a firing forbid is non-false by `not_isFalse_of_fires`.
  - So Allow never exceeds `fullDecision`, and Deny is never lost where `fullDecision` is Deny. Both are proved as `Faithful`.
- A hostile but law-abiding codec:
  - `decode` accepting extra strings only matters for conditions that the authorizer did not issue.
  - A non-injective `conditionId` only affects `id`, which no semantics reads (Go would validate uniqueness; see the non-actionable notes).
  - `decode_encode` forces decode to return exactly the residual that was encoded, including its id and effect.
  - Two policies with one id: the proofs use list `Forall₂`, not id sets, so duplicates are fine, and Cedar's `isAuthorized` is relationally related to `fullDecision` through sets only in the proven lemmas.
- A map the authorizer did not issue: `evaluateConditions` reads only the map and `d`. An unissued map is outside every claim. `served` evaluates only the authorizer's own issued decision.
- `partiallyEvaluate` applied twice: `partiallyEvaluated` is idempotent in the claims, and its safety is proved through `cedarPartialEvaluationSafe`.

## 5. `conditionsAwareAuthorize` and partial evaluation
- `conditionsAwareAuthorize` unfolds to `issueFromResiduals` (`Spec/Authorizer.lean:176-186`). That is `limitConditions (conditionsMapOfResiduals …).partiallyEvaluate (staticConditionResult …)`, with `ConditionsMap.partiallyEvaluate` from `K8sAuthz/Spec/Evaluate.lean:52`.
- Cedar's TPE (`evaluatePolicies`) is called once.
- `staticConditionResult` (data-independent) agrees with `conditionOutcome` wherever it answers: `staticResult_agrees` and `staticConditionResult_agreesOn` in `Proofs/Residuals.lean`. Where it answers `unevaluatable`, the interpretation is free.
- `partiallyEvaluate_refines` gives the either-unconditional-or-refined shape that `partiallyEvaluate_cases` consumes.

## 6. Proofs weakening the claim
Nothing weakens the claim.
- All theorems are about the same `cedarAuthorizer`, `full` and `Domain` that the statements name.
- `cedarAuthorizer` is `noncomputable` only because of the classical `interpretation`. That field is a spec artifact: `authorize`, `conditionsAwareAuthorize` and `evaluateConditions` are computable, and `EndToEnd` runs them.
- The one real trust gap is Cedar's TPE and evaluator versus the Rust `cedar_policy` crate, which is named in `Adapter.lean`.

## ACTIONABLE findings

1. **`decode_encode` demands exact structural equality of the residual.** (Low severity; fix is small.)
   - **Evidence:** `Spec/Authorizer.lean:68-73` has `decode text = some residualPolicy`. The Lean `Residual` carries `CedarType` annotations on every node. The docstring says the real codec is "Cedar JSON policy format in Rust". That format (EST) does not store types and normalises the expression. No Rust encoder or decoder exists in this tree (`crates/core/src` has only `cedar_adapter.rs`), so the law is a design assumption and cannot be checked here.
   - **Why it matters:** if the law cannot hold for the real format, `ResidualCodec` has no realistic instance, and the Sound and Lawful theorems become vacuous in practice for real deployments (the `tableCodec` instances satisfy the law only because the table is built from the very residuals).
   - **Fix:** replace the equality with the semantics the proofs actually use:
     - `decode text = some r'` implies, for `r'` versus `r`, equal `id`, equal `effect`, equal `satisfied`/`isFalse`/`hasError`, and equal `evaluationOutcome (residual.evaluate req es)` for all `req es`;
     - then adapt `decodeCondition_conditionOf_some` to rewrite through that equivalence rather than equality;
     - keep `decode_encode` as a `def` of type `Prop` (for example `CodecRoundTrip`), so it is a named definition, per the "every hypothesis is a named definition" rule.

## NON-ACTIONABLE notes
- `decode_encode` is a structure field and not a `def … : Prop` of its own (see finding 1 for the fix).
- The condition-id uniqueness and format that Go validates are not modelled by the spec (`ConditionsMap.wellFormed` says so). They are covered by the stated load-time injectivity check on `conditionId`.
- `Consistent` is shown satisfiable only by `#guard` on one 3-policy toy schema; for real Kubernetes requests it rests on the named `ConsistencyEstablished`. The Lean cannot discharge it, because it depends on the builder.
- `EndToEnd` has no guard for the unencodable-residual path or for the TPE-failure Deny. Both are proved (`NonVacuity`, `Statements`).
- A policy that fails typechecking in a request's environment causes TPE to fail for that request, so the whole request is denied. This is fail-closed and outside `Domain`.
- The limit is applied after partial evaluation, while `Domain` bounds the map before it. That is conservative, and the proof (`refined_all_length_le`) covers it.
- `cedarAuthorizer.interpretation` is classical and never executed. It exists only so the spec's `plainRefinements` can talk about it.

(Findings are not marked "NO ACTIONABLE FINDINGS" because of the one item above.)
