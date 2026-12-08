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
| `effectiveConditionEvaluationResult` | `Spec/Evaluate.lean` | definition: Go `evalCond` with a `MaybeEvaluateConditionFunc`, the condition's own evaluate function first. Go's partial evaluation with data is `partiallyEvaluate (effectiveConditionEvaluationResult f data)`. Conformance finding SD-1 (commit after `6ee84f9`). |
| `EffectiveResultIsEffectiveConditionEvaluationResult` | `Spec/Evaluate.lean` | statement: `effectiveResult` is the same function for a fallback that always answers |
| `EffectiveConditionEvaluationResultAgreesWithInterpretation` | `Spec/Authorizer.lean` | statement: if the conditions' own functions and `f` agree with the interpretation, so does what Go applies |

## Doc comments only

`ConditionsMap.wellFormed` (`Spec/ConditionsMap.lean`), `ConditionsAwareDecision.wellFormed` and
`buildUnion` (`Spec/ConditionsAwareDecision.lean`), `SelfEvaluationAgrees`, `LawfulOfPlain`,
`PartialEvaluationSafe` (`Spec/Authorizer.lean`), `ConditionsMap.partiallyEvaluateWithErrorCount`,
`ConditionsAwareDecision.partiallyEvaluate` (`Spec/Evaluate.lean`).
