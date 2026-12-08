# Reproducer: partial evaluation of a ConditionsMap is not a refinement

Go code under test: `k8s.io/apiserver/pkg/authorization/authorizer`, function
`partiallyEvaluateConditionsMapInternal` (`evaluate.go:121`), reached through the exported
`PartiallyEvaluateConditionsAwareDecision`. Checked against the `kubernetes` checkout at
`/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review`, commit `f6cd4fef63d`.

## Property

Let `o` be a total interpretation (every condition is true, false or an error) and `p` a partial
evaluator that is sound with respect to `o`: whenever `p` answers something other than
unevaluatable, it is `o`'s answer. Then

    full(partial(d, p), o) == full(d, o)        (comparing the Decision)

## Run

    ./run.sh          # K8S=/path/to/kubernetes ./run.sh for another checkout

The script compiles `refinement_reproducer_test.go` into the real package with `go test -overlay`,
first against the current `evaluate.go`, then against a copy with `evaluate_fix.patch` applied.
Nothing is written into the Kubernetes checkout; generated files go to `build/`.

## Result (2026-12-08)

| Test | Current code | With the fix |
|---|---|---|
| `TestRefinementCounterexampleConditionsMap` | FAIL: full = Allow, partial then full = NoOpinion | PASS |
| `TestRefinementCounterexampleUnion` | FAIL: full = Allow, partial then full = Deny | PASS |
| `TestRefinementAllowErrorIsStillReported` | PASS | PASS (would fail for a fix that drops the errored condition) |
| `TestRefinementExhaustive` (79,507 cases: every map with up to 2 conditions per effect, every `o`, every sound `p`) | FAIL: 18 violations, all Allow to NoOpinion | PASS: 0 violations |
| `TestRefinementExhaustiveUnion` (14,400 cases: unions of two maps from five shapes) | FAIL: 238 violations, 182 Allow to NoOpinion and 56 Allow to Deny | PASS: 0 violations |

In every run, partial evaluation was never more permissive than full evaluation and never lost a
Deny (0 such cases, with and without the fix). The bug makes the result stricter, not laxer.

## The smallest case

Allow conditions `[a1, a2]`. `o` says `a1` errors and `a2` is true. `p` answers error for `a1` and
unevaluatable for `a2`.

- Full evaluation: `a2` is true and true beats error, so Allow.
- Partial evaluation: the Allow phase sees no true and one error, and returns an unconditional
  NoOpinion (`evaluate.go:182-184`), although `a2` is still unevaluated. The Allow is lost.
- In a union with a second authorizer that denies, the lost Allow lets the Deny win.

## The fix in `evaluate_fix.patch`

In the Allow phase, test for unevaluated conditions before errors, and keep the errored
conditions in the returned ConditionsMap as if they were unevaluated, in their original order.
They are evaluated again later, so their errors are still reported when no remaining condition
is true. If the Allow phase has errors but nothing unevaluatable, it returns NoOpinion with the
errors as before, so a total evaluator still always gets an unconditional decision.

The Deny and NoOpinion phases are unchanged: there an error already gives the same decision a
later true would give.

Effects on the existing Go tests: one sub-case pins the current behaviour and must change,
`TestConditionsMapPartiallyEvaluate/noopinion:_single_allow_error_fail_closed/with_false_deny_and_nop`
(`evaluate_internal_test.go:386-395`: Allow conditions false, unevaluatable, error; it expects
NoOpinion with the error and now gets `ConditionsMap(allows=2)`). All other tests of the
`authorizer` and `union` packages pass with the fix.

## Error output, measured but not asserted

`TestRefinementExhaustive` also counts cases where both orders give the same Decision but a
different error next to it.

| Decision | Current code | With the fix |
|---|---|---|
| Deny | 7,396 | 7,396 |
| NoOpinion | 542 | 524 |
| Allow | 0 | 0 |

The fix removes the 18 differences that come from the Allow phase. The rest come from the Deny
and NoOpinion phases, which the fix does not touch: they decide on an error while a condition of
the same effect is still unevaluated. If that condition is true, full evaluation reports the
decision with no error, and partial then full reports it with the error. Example: NoOpinion
conditions `[n1, n2]`, `n1` errors, `n2` is unevaluatable for `p` and true for `o`.

## Limits

This is bounded exhaustive testing, not a proof. The Lean statement and proof are planned
(`../UPDATE_PLAN.md`, section 1.2; `../FOLLOWUPS.md`).
