# Blind review A: Lean reference functions vs Go

Reviewer: independent, read-only. Lean: `/local/home/luxask/code/wt/kca-2-interface/lean/K8sAuthz/Spec/`.
Go: `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review` (checked out), package
`staging/src/k8s.io/apiserver/pkg/authorization/{authorizer,union}`, plus the enforcer and the filter for `served`.
Method: line-by-line reading of each pair, hand evaluation of concrete inputs for every edge named in the brief.
Lean was not run (no suspected difference needed a machine check).

## Result

No BLOCKER. No MAJOR. Three MINOR findings, none changes a decision the spec models. All pairs are EQUIVALENT
under the stated scope, and the declared difference in `partiallyEvaluate` is the only difference of that function.

## Pair by pair

| Lean | Go | Verdict |
|---|---|---|
| `ConditionsMap.possibleDecisions`, `failureDecision`, `wellFormed` | `conditionsmap.go:103`, `:50`, `:138` | EQUIVALENT. NoOpinion always, Allow iff allow list non-empty, Deny iff deny list non-empty. `wellFormed` = deny or allow non-empty; Go's zero-count and NoOpinion-only early returns (`:170-175`) both give unconditional NoOpinion, which `ofConditionsMap` reproduces. Limits and validation fail-closed not modelled (declared). |
| `ConditionsMap.evaluate`, `evaluateErrorCount` | `evaluate.go:102` via `partiallyEvaluateConditionsMapInternal` with a total fn | EQUIVALENT. Deny any true-or-error: Deny; else NoOpinion any true-or-error: NoOpinion; else Allow any true: Allow; else NoOpinion. Error counts: 0 when the deciding effect has a true (short-circuit returns `nil` errors), else count of errors in that effect; the final branch counts Allow errors (0 for an empty list). Matches `:134-191`. |
| `partiallyEvaluateWithErrorCount`, `partiallyEvaluate` | `evaluate.go:121-192`, `:197-225` | EQUIVALENT apart from the declared Allow-effect rule. Deny: true, then error (Deny; errored plus unevaluatable still Deny), then unevaluatable returns map `(filtered deny, all noOpinion, all allow)`. NoOpinion: true, then error (NoOpinion), then unevaluatable returns `([], filtered noOpinion, all allow)`, folded to NoOpinion when allow is empty. Allow: true gives Allow. Falling through gives NoOpinion with the Allow error count. Only Allow differs: Go errored (any) gives NoOpinion before looking at unevaluated, Lean unevaluatable gives map `([], [], unevaluatable ++ errored)`. With no errored condition, or no unevaluatable one, both agree. Deny and NoOpinion effects match exactly. |
| `effectiveResult` | `evaluate.go:122-131` (`evalCond`) | EQUIVALENT for the `Evaluate` path (own function first, fall back only when unevaluatable). See MINOR-3 for what it does not cover. |
| `ConditionsAwareDecision.possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision`, `isUnconditional`, `ofConditionsMap` | `conditions.go:154,204,224,233`, `conditionsunion.go:116` | EQUIVALENT. Union: Go is {NoOpinion} union sub-decisions' sets, minus NoOpinion if the memoised flag is set. Lean takes allow/deny from the children and sets noOpinion = no child contains an unconditional Allow/Deny. Same set. The flag is "some child contains", which is the recursion in Lean. Zero-value Deny matches the `default` case. |
| `addUntilUnconditionalAllowOrDeny`, `buildUnion`, `namesAreValid` | `conditionsunion.go` `Add` (`:58`), `ToDecision` (`:135`) | EQUIVALENT. `Add` appends the first child that contains an unconditional Allow/Deny, sets the flag, and drops everything after. Lean keeps that child and stops. Name errors are only recorded for added children, so checking `namesAreValid` on the truncated list is the same check (empty name, duplicate against earlier names). Invalid names: Go `FailureDecision()` of the builder (Deny iff Deny possible over added children) equals `(union inner).failureDecision`. One possible decision: Go `Len()==1` gives unconditional; Lean `theOnly`. Empty list gives {NoOpinion} gives NoOpinion. `[Allow]` or `[map(allow), Allow]` gives {Allow} gives Allow, both. |
| `ConditionsAwareDecision.partiallyEvaluate`, `partiallyEvaluateChildren` | `evaluate.go:235-282` | EQUIVALENT. Order in Go: evaluate child, `Add`, return if it contains an unconditional Allow/Deny, else set tail mode if it is not unconditional. Lean: contains gives `[child]`; unconditional (NoOpinion) gives continue; otherwise child plus `addUntil` of the unevaluated rest (Go's tail `Add`, which also stops after the first containing child and does not evaluate it). Earlier NoOpinion children are kept by the recursion prefix. Non-union leaves returned as is. |
| `unionAuthorize`, `unionConditionsAwareAuthorize`, `evaluateChild`, `unionEvaluateConditions`, `union`, `findAuthorizer` | `union.go:76,104,131,188,56` | EQUIVALENT. `Authorize`: first Allow/Deny. `ConditionsAwareAuthorize`: add each child, stop after the first containing child, build. `EvaluateConditions`: non-union input gives `FailureDecision()` of that input (including an unconditional Allow, which gives NoOpinion). Unconditional child gives its decision. Map/union child gives the member by name, then clamp. Unknown name gives `child.FailureDecision()`; Go then runs the clamp on it, and the failure decision is either in the set or maps to itself, so no change. Lean's non-short-circuit `firstNonNoOpinion` gives the same value as Go's early return. `New` rejects empty and duplicate names, matching the `namesAreValid` hypothesis. |
| `guard` | clamp, `union.go:163-164` | EQUIVALENT for the union (conditional child, out of set gives child's failure decision). The unconditional branch of `guard` has no Go counterpart and is unreachable there. See MINOR-1 for the enforcer. |
| `served` | `authorization.go:202`, `conditionsenforcer.go:92-149` | Coherent. Filter admits iff Allow is possible; enforcer returns nil on unconditional Allow, evaluates map/union through the clamp, admits iff the result is Allow. Deny/NoOpinion/no-Allow-possible never reach the enforcer or error out, so `false`. |

## Findings

### MINOR-1: `guard` doc says the enforcer clamps to the failure decision; the enforcer clamps to Deny
`Spec/Authorizer.lean` doc of `guard`: "a result outside the possible decisions becomes the failure decision", "the union
and the enforcer apply". `conditionsenforcer.go:148-150` (`evaluateWithReturnGuard`) returns `DecisionDeny`, not
`decisionToEvaluate.FailureDecision()`. Input: enforcer sees a map with possible {NoOpinion, Allow} (no Deny) and the
authorizer returns Deny. Go: Deny. Lean `guard`: NoOpinion. `served` is `false` in both, so no theorem about admission
changes. Only the doc is wrong, and any statement that quotes `guard A` as "what the enforcer returns" is off by
Deny vs NoOpinion.

### MINOR-2: Go `Decision` is an `int`, Lean's is closed
`interfaces.go:231` `type Decision int` (Deny = 0). An unconditional authorizer can return an out-of-range value.
`union.Authorize` (`:91-96`) treats it like NoOpinion (no case matches, loop continues), while
`ConditionsAwareDecisionFromParts` (`conditions.go:110-116`) turns it into Deny. So for such an authorizer
`Authorize` could yield NoOpinion/next member while `ConditionsAwareAuthorize` yields Deny. Fail-closed direction
for the conditions-aware path, and not constructible in Lean. Spec could state "well-behaved authorizers" as an
assumption (the `Authorizer` interface docs do not forbid it).

### MINOR-3: `effectiveResult` covers only the total-function case, and a nil `EvaluateConditionFunc` panics
`effectiveResult` takes a `BooleanOrError` fallback. Go's `evalCond` (`evaluate.go:122-130`) takes a
`MaybeEvaluateConditionFunc` that may itself return unevaluatable, or be nil. The spec models that by passing an
already-composed function to `partiallyEvaluate`, which is sound, but the composition "own evaluate, then maybe-fn"
is not stated anywhere. Separately, `ConditionsMap.Evaluate` (`:104-111`) calls the caller's `evaluateConditionFn`
without a nil check, so a nil function with a condition that has no own `Evaluate` panics. Lean has no panic.
Out of the decision-only model.

## Doc comments checked against Go
Line references in `Decision.lean`, `ConditionsMap.lean`, `ConditionsAwareDecision.lean`, `Evaluate.lean`, `Union.lean`
match the Go files at the cited lines (spot-checked: `conditionsmap.go:50,103,138,249`, `conditions.go:60,154,204,224,233`,
`conditionsunion.go:116,135`, `evaluate.go:102,121,235`, `interfaces.go:262,299`). The `Evaluate.lean` header
description of Go's Allow rule (errored checked before unevaluatable) is correct. `PartiallyEvaluateDecidesEarly`
doc matches the formal statement. Only the `guard` doc (MINOR-1) misdescribes Go.

## Go behaviour with no counterpart that changes a decision
Map validation, limits and fail-closed in `ConditionsAwareDecisionConditionsMap` (`:138-190`), DNS-1123 name check:
declared out of scope. Enforcer's `IsDeny`/`IsNoOpinion` internal-error case: only reachable if the filter was
bypassed, equivalent to `served = false`. Nothing else found.
