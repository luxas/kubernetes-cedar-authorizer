# Blind review A: are the reference functions the Go functions?

You are an independent reviewer. You have seen none of the work. Be sceptical and concrete. Your job is to
find where the Lean reference spec disagrees with the Go code it claims to describe, not to confirm that it
agrees.

## What to review

Lean reference spec (read-only): `/local/home/luxask/code/wt/kca-2-interface/lean/K8sAuthz/Spec/`
(files `Decision.lean`, `ConditionsMap.lean`, `ConditionsAwareDecision.lean`, `Evaluate.lean`, `Authorizer.lean`,
`Union.lean`, `Enforcement.lean`). Branch `2-lean-interface`.

Go source (read-only): `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review`, under
`staging/src/k8s.io/apiserver/pkg/authorization/authorizer/` (`interfaces.go`, `conditionsmap.go`,
`conditions.go`, `conditionsunion.go`, `evaluate.go`) and `staging/src/k8s.io/apiserver/pkg/authorization/union/union.go`.

The spec models the decision only. Reason and error text are deliberately not modelled, except the number of
errors a map evaluation reports. Map validation and limits and the DNS-1123 format of authorizer names are
deliberately not modelled. Do not report those as findings.

One deliberate difference is declared: `ConditionsMap.partiallyEvaluate` in `Spec/Evaluate.lean` uses a fixed
rule in the Allow effect (unevaluatable before error, errored conditions stay in the returned map), where Go's
`partiallyEvaluateConditionsMapInternal` decides NoOpinion on an errored Allow condition first. Check that this
is the ONLY difference of that function, and that the Deny and NoOpinion effects match Go exactly.

## Central question

For each pair below: on every input that Go can construct, does the Lean function return the decision shape
the Go function returns? Compare line by line. Look especially at: order of checks, what happens to the
remaining lists when a map is returned, the empty-list and single-element cases, when a union stops adding
children, what the builder does with one possible decision, what a non-union input or an unknown name does in
the union's `EvaluateConditions`, and the clamp.

| Lean | Go |
|---|---|
| `ConditionsMap.possibleDecisions`, `failureDecision`, `wellFormed` | `conditionsmap.go`: `PossibleDecisions`, `FailureDecision`, `ConditionsAwareDecisionConditionsMap` (shape only) |
| `ConditionsMap.evaluate`, `evaluateErrorCount` | `evaluate.go`: `ConditionsMap.Evaluate` through `partiallyEvaluateConditionsMapInternal` with a total function |
| `ConditionsMap.partiallyEvaluateWithErrorCount`, `partiallyEvaluate` | `evaluate.go`: `partiallyEvaluateConditionsMapInternal`, `conditionsToAppliedErroredUnevaluated` |
| `effectiveResult` | `evaluate.go`: `evalCond` |
| `ConditionsAwareDecision.possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision`, `isUnconditional`, `ofConditionsMap` | `conditions.go`, `conditionsunion.go` |
| `addUntilUnconditionalAllowOrDeny`, `buildUnion`, `namesAreValid` | `conditionsunion.go`: `Add`, `ToDecision` |
| `ConditionsAwareDecision.partiallyEvaluate`, `partiallyEvaluateChildren` | `evaluate.go`: `PartiallyEvaluateConditionsAwareDecision` |
| `unionAuthorize`, `unionConditionsAwareAuthorize`, `evaluateChild`, `unionEvaluateConditions`, `union`, `findAuthorizer` | `union.go`: `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions`, `evaluateConditions`, `New` |
| `guard` (`Spec/Authorizer.lean`) | the clamp in `union.go` `EvaluateConditions` |
| `served` (`Spec/Enforcement.lean`) | read its doc comment; judge only whether the model it states is coherent |

## How to work

- Read only. Do NOT modify anything under `/local/home/luxask/code/wt/kca-2-interface` or
  `/local/home/luxask/code/kubernetes`, and run no git command that changes either repository.
- For a suspected difference, construct a concrete input and work out both results by hand. If you want to
  run Lean, copy `lean/K8sAuthz/Spec`, `Proofs` and `Examples` into a scratch directory under
  `$KIROCREW_SCRATCH` with a `lean-toolchain` file containing `leanprover/lean4:v4.36.0` and a `lakefile.toml`
  with `name = "probe"` and a `[[lean_lib]]` named `K8sAuthz` with `globs = ["K8sAuthz.+"]`; these three
  directories depend on nothing else. Run `export PATH="$HOME/.elan/bin:$PATH"` first.
- Do not fix anything.

## Report

Write your report to `/local/home/luxask/code/wt/kca-review/reviews/blind-review-A.md` and return a short
summary. For each pair in the table: EQUIVALENT, or DIFFERENT with the Go lines, the Lean lines, a concrete
input, and the two results. Then: anything in a doc comment of the spec that misdescribes the Go code;
anything Go does that changes the decision and that the spec has no counterpart for. Rank findings as
BLOCKER (the spec is wrong about a decision), MAJOR, MINOR. If you find nothing, say so plainly and list what
you checked.
