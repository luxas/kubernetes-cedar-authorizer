# Brief G: every reference function against the Go code

Read `/local/home/luxask/code/wt/kca-review/followon/PART1_COMMON.md` first; it is part of this brief.

Central question: **for every input the Go code can receive, does each Lean reference function
return the decision the Go function returns?** The spec models decisions (and, for a conditions
map, the number of reported errors), not reason or error text.

Pairs, Lean under `lean/K8sAuthz/Spec/`, Go as named in the Lean doc comments (verify the cited
file and line too):

- `Decision.lean`: `Decision`, `DecisionSet` and its operations, `ConditionEvaluationResult`,
  `BooleanOrError`, `firstNonNoOpinion`.
- `ConditionsMap.lean`: `Condition`, `ConditionsMap`, `possibleDecisions`, `failureDecision`,
  `wellFormed`, `evaluate`, `evaluateErrorCount`.
- `ConditionsAwareDecision.lean`: the decision type, `namesAreValid`, `isUnconditional`,
  `ofConditionsMap`, `possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision`,
  `foldDown`, `wellFormed`, `good`, `addUntilUnconditionalAllowOrDeny`, `buildUnion`.
- `Evaluate.lean`: `ConditionsMap.partiallyEvaluateWithErrorCount`, `partiallyEvaluate`,
  `errorCountAfterPartialEvaluation`, `effectiveResult`, `ConditionsAwareDecision.partiallyEvaluate`
  and `partiallyEvaluateChildren`.
- `Authorizer.lean`: `Authorizer` (the Go interface), `guard`.
- `Union.lean`: `findAuthorizer`, `unionAuthorize`, `unionConditionsAwareAuthorize`,
  `evaluateChild`, `unionEvaluateConditions`, `union`.
- `Enforcement.lean`: `served` against the authorization filter and the conditions enforcer.

Method: read both sides line by line; for every branch, early return and failure path of the Go
function name the Lean branch that covers it, or say that none does. Hand-evaluate concrete
inputs at the edges: empty lists; a single element; nested unions; a union with one child; a
child that contains an unconditional Allow or Deny in first, middle and last position; errors in
each effect together with unevaluatable conditions; a condition with its own evaluate function;
unknown and duplicate member names; non-union input to the union's `EvaluateConditions`. Where
you suspect a difference, settle it: either a Go test under an overlay (`go test -overlay`, never
write into the checkout; `docs/reviews/lean-spec-update/reproducer-partial-evaluation/run.sh`
shows how) or a Lean `#eval`/`decide` in a scratch file, preferably both.

One difference is intended and documented: the Allow effect of partial evaluation (the plan calls
it GO-1). Confirm that it is the only difference of that function, and that the bridge theorem
`Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable` together with
`Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap` describes exactly where Go and the
spec differ: compare the definition `Bridge.AllowErrorWithUnevaluatable` with the Go code.

Also list Go behaviour in these packages that changes a decision and has no counterpart in the
spec at all.

Write the report to `/local/home/luxask/code/wt/kca-review/followon/part1-round1-go.md`, with a
table "Lean function, Go function (file:line), verdict EQUIVALENT or DIFFERENT, differing input".
