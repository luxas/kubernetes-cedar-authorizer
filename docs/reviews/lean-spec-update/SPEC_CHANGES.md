# Changes to `lean/K8sAuthz/Spec` on `2-lean-union-proofs`

Every statement or definition under `lean/K8sAuthz/Spec` that differs from `2-lean-interface` at
`e4778d8`, with its old and new form. Written for work that builds on the spec (the Cedar
authorizer on `3-lean-cedar`). Doc-comment-only changes are listed at the end without the text.

## 1. `Sound` has a new clause (commit `10d4800`)

File `Spec/Authorizer.lean`. Reason: user decision F-11; three blind reviews.

Old: eight clauses `issuedGood`, `issued`, `refinementsGood`, `interpretationNone`,
`authorizeNotMorePermissive`, `allowSoundUnconditional`, `allowSoundEvaluate`, `denyFaithful`.

New: the same eight, and after `interpretationNone`:

```lean
  /-- A condition of a `ConditionsMap` the authorizer issues that has its own evaluate function
  answers what the authorizer means, wherever it answers. -/
  selfEvaluationAgrees : SelfEvaluationAgrees A
```

`SelfEvaluationAgrees A` is unchanged:
`∀ a d m evaluateConditionFn, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
A.interpretation d = some evaluateConditionFn → ∀ c ∈ m.all,
AgreesOn (fun c => c.selfEvaluate d) evaluateConditionFn c`.

What a user of `Sound` has to do: an anonymous-constructor proof of `Sound` needs one more
component, in fifth position. For an authorizer whose conditions have `evaluate := none` it is
`selfEvaluationAgrees_of_evaluate_none A h` (`Proofs/Authorizer.lean`), where
`h : ∀ a m, A.conditionsAwareAuthorize a = .conditionsMap m → ∀ c ∈ m.all, c.evaluate = none`.
For an authorizer with `interpretation _ := none` it is
`fun _ _ _ _ _ _ h => (by cases h)`.

## 2. `LawfulOfPlain` has a new premise (commit `10d4800`)

File `Spec/Authorizer.lean`.

Old premises, in order: `Domain`, `full`, `A`; decisions good; `authorize` is the folded-down
decision; no union issued; `interpretationNone`; unconditional decision is `full`; a map means
`full`; `evaluateConditions` folds a map.

New: the same, with `SelfEvaluationAgrees A →` inserted after the `interpretationNone` premise
(the fifth hypothesis). `lawful_of_plain` takes it in that position.

## 3. Moved, unchanged (commit `10d4800`)

`AgreesWithInterpretation` and `SelfEvaluationAgrees` now stand above `Sound` in
`Spec/Authorizer.lean`, because `Sound` uses the second.

## Added

Nothing below changes an existing statement or definition.

| Name | File | What |
|---|---|---|
| `effectiveConditionEvaluationResult` | `Spec/Evaluate.lean` | definition: Go `evalCond` with a `MaybeEvaluateConditionFunc`, the condition's own evaluate function first. Go's partial evaluation with data is `partiallyEvaluate (effectiveConditionEvaluationResult f data)`. Conformance finding SD-1 (commit `e8e0864`). |
| `EffectiveResultIsEffectiveConditionEvaluationResult` | `Spec/Evaluate.lean` | statement: `effectiveResult` is the same function for a fallback that always answers |
| `EffectiveConditionEvaluationResultAgreesWithInterpretation` | `Spec/Authorizer.lean` | statement: if the conditions' own functions and `f` agree with the interpretation, so does what Go applies |

### Recipes with a domain, the unaware authorizer, request-level enforcement

- `SoundOfPlain` (`Spec/Authorizer.lean`, proof `sound_of_plain`): recipe for `Sound` of an authorizer
  that defines its own conditions, from inequalities only, no `Domain`.
- `LawfulOfPlainOn` (`Spec/Authorizer.lean`, proof `lawful_of_plain_on`): the same plus exactness on
  `Domain`; `lawful_of_plain` is now proved from it (its statement `LawfulOfPlain` is unchanged).
- `unaware` (`Spec/Authorizer.lean`): the authorizer that does not understand conditions, lifted as Go `AuthorizerFunc` (`interfaces.go:133-145`) does; `evaluateConditions` is Deny for every input.
- `LawfulOfUnaware` (`Spec/Authorizer.lean`, proof `lawful_of_unaware`): `unaware authorize` is `Lawful`
  for the decision it makes, on every request.
- `servedWith` (`Spec/Enforcement.lean`): whether a write is admitted when one authorizer issued the
  decision and another evaluates it.
- `ServedWithSelf` (`Spec/Enforcement.lean`, proof `servedWith_self`): `servedWith A A = served A`.
- `ServedWithNeedsAllowPossible` (`Spec/Enforcement.lean`, proof `servedWith_needs_allow_possible`):
  whatever the evaluator, a served request has Allow possible in the issued decision.
- `RequestEnforcementForward` (`Spec/Hypotheses.lean`, proof `request_enforcement_forward`): a `Sound`
  issuer, `ConsistencyEstablished`, `EvaluatorIsIssuer`: a served request is allowed.
- `RequestEnforcementExact` (`Spec/Hypotheses.lean`, proof `request_enforcement_exact`): the same for
  a `Lawful` issuer in `Domain`, as an equality.
- `CommittedEnforcementForward` (`Spec/Hypotheses.lean`, proof `committed_enforcement_forward`): with
  `CommittedIsValidated`, `full` on the data of the committed object is Allow.
- Counterexample `request_enforcement_forward_needs_evaluatorIsIssuer` (`Examples/Counterexamples.lean`).

### Partial evaluation of a decision (`Spec/Evaluate.lean`)

- `ConditionsMap.PartiallyEvaluatePossibleDecisions`: the possible decisions of a partially evaluated map are the map's; no premise.
- `ConditionsMap.PartiallyEvaluateGood`: partial evaluation of a map returns a good decision; no premise.
- `ConditionsMap.PartiallyEvaluateIdempotent`: partial evaluation of a map is idempotent; no premise.
- `ConditionsAwareDecision.PartiallyEvaluatePossibleDecisions` (P-25): the possible decisions never grow; premise `wellFormed`.
- `ConditionsAwareDecision.PartiallyEvaluateGood`: a well-formed decision stays good; premise `wellFormed`.
- `ConditionsAwareDecision.PartiallyEvaluateIdempotent` (P-31): idempotent; no premise.
- `ConditionsAwareDecision.PartiallyEvaluateBooleanOrError` (P-28): a total function leaves an unconditional decision; no premise.

Proofs: `Proofs/Evaluate.lean` (maps), `Proofs/EvaluateDecision.lean` (decisions, new file, imported by `Proofs/Audit.lean`).

## Doc comments only

`ConditionsMap.wellFormed` (`Spec/ConditionsMap.lean`), `ConditionsAwareDecision.wellFormed` and
`buildUnion` (`Spec/ConditionsAwareDecision.lean`), `SelfEvaluationAgrees`, `LawfulOfPlain`,
`PartialEvaluationSafe` (`Spec/Authorizer.lean`), `ConditionsMap.partiallyEvaluateWithErrorCount`,
`ConditionsAwareDecision.partiallyEvaluate` (`Spec/Evaluate.lean`).

## Added (part 5 fix round, answering the blind reviews)

Doc comments changed: `EvaluatorIsIssuer` (the theorems use only its second conjunct),
`RequestEnforcementForward` and `CommittedEnforcementForward` (they restate `EnforcementForward`, not
the Go request path), `ConditionsAwareDecision.PartiallyEvaluateBooleanOrError` (first half of P-28 only).

- `ConditionsMap.PartiallyEvaluateResidual` (`Spec/Evaluate.lean`, proof `partiallyEvaluate_residual`): the residual map.
- `ConditionsMap.PartiallyEvaluateKeepsErrorCountInAllowEffect` (`Spec/Evaluate.lean`, proof `partiallyEvaluate_keeps_errorCount_in_allowEffect`): F-9 error count.
- `ConditionsMap.PartiallyEvaluateBooleanOrErrorErrorCount` (`Spec/Evaluate.lean`, proof `partiallyEvaluate_booleanOrError_errorCount`): total function, `evaluateErrorCount`.
- `ConditionsAwareDecision.BuildUnionOfInvalidNames` (`Spec/ConditionsAwareDecision.lean`, proof `buildUnion_of_invalidNames`).
- `UnawareEvaluateConditions` (`Spec/Authorizer.lean`, proof `unaware_evaluateConditions`).
- `ServedWithUnconditional`, `ServedWithDependsOnEvaluateConditionsOnly` (`Spec/Enforcement.lean`, proofs `servedWith_of_unconditional`, `servedWith_of_evaluateConditions`).
- Counterexamples (`Examples/Counterexamples.lean`): `request_enforcement_forward_needs_same_evaluateConditions`,
  `request_enforcement_forward_needs_consistency`, `committed_enforcement_forward_needs_validated`,
  `request_enforcement_exact_needs_domain`, `sound_of_plain_needs_selfEvaluationAgrees` (with `liarAuthorizer`).
- Instances (`Examples/NonVacuity.lean`): `request_enforcement_forward_toy`, `request_enforcement_exact_toy`,
  `committed_enforcement_forward_toy`, `request_enforcement_exact_remote` (a `full` that can be Deny, a `Domain`
  that is not everything), `sound_of_plain_remote`, `servedWith_self`, `servedWith_needs_allow_possible`,
  decision-level `partiallyEvaluate_good`, `effectiveResult_eq_effectiveConditionEvaluationResult`.
- Examples from the second review (`Examples/NonVacuity.lean`): unions with an unconditional Deny or Allow member first
  (`denyFirstMembers_lawful`, `allowFirstMembers_lawful`); the order of `Decision.rank`
  (`lostDenyAuthorizer_not_sound`, `tooPermissiveAuthorizer_not_sound`, `stricterAuthorizer_authorizeNotMorePermissive`);
  `unclampedAuthorizer`; concrete partial evaluation of maps (`exampleResult`, `exampleIssuer`).

