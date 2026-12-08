# Plan: prove the `authorizer` package equal to the Lean mirror, function by function

Branch `poc-golean-authorizer-eq`, stacked on `poc-golean` (PR #6). Everything stays under `poc/golean/`.

## Goal

End goal: for (more or less) every function of
`k8s.io/apiserver/pkg/authorization/authorizer`, a Lean theorem saying that the lowered Go code,
run by golean's interpreter, returns the representation of what the mirror's function
(`lean/mirror/authorizer/*.lean`) returns. This branch takes the next step after
`ConditionsAwareDecisionFromParts` and writes down how far the method reaches.

## What is known from the first PoC (PR #6) and from probes for this plan

1. A lowered program becomes a closed Lean term (`go_program`), and the Lean kernel evaluates
   golean's interpreter on it, also with variables in the inputs, as long as the code does not
   branch on a variable.
2. Kernel evaluation cost is dominated by package initialization. The isolated whole `authorizer`
   program has 6 package-level variables (`unicode/utf8` tables and others, pulled in by `fmt`
   verbs) and needs 755 init steps; one theorem about `IsAllow` on it did not finish in 250 s.
   The `FromParts` slice has no package-level variable and needs 142 steps, about 3 s per case.
3. Methods are callable by key (`methodFuncId`), with the receiver as first argument.
4. A result that is a Go map (`sets.Set[Decision]`) is a reference into the heap, and golean's
   driver returns the result values without the final heap.
5. golean's seeded-heap entry accepts only int, bool, struct, array and pointer cells. A
   `ConditionsMap` holds slices of interface values with string fields, so it cannot be passed
   through that entry.
6. Kernel evaluation gets stuck when the code inspects a variable: a comparison of two unknown
   strings, `len` of an unknown string, an unknown slice length.

## Tiers

| tier | inputs | functions | proof | bound |
|---|---|---|---|---|
| 1 | unconditional decisions: every reason, every error (`nil` or `StrErr(m)`) | the three constructors, `FromParts`, `IsAllow`, `IsNoOpinion`, `IsDeny`, `IsConditionsMap`, `IsUnion`, `IsUnconditional`, `Reason`, `Error`, `ContainsUnconditionalAllowOrDeny`, `PossibleDecisions`, `FailureDecision`, `UnconditionalPartsOrError`, `UnconditionalPartsOrFailClosed`, `ConditionsMap()`; `Decision.String` | kernel evaluation | none |
| 2 | `ConditionsMap` decisions, conditions arbitrary | `ConditionsMap.Length`, `.PossibleDecisions`, `.FailureDecision`; the decision methods of tier 1 on a map decision | kernel evaluation over a heap built in Lean | number of conditions per effect at most a small k |
| 3 | functions that inspect strings or call back | `ConditionsAwareDecisionConditionsMap` (validation), union `Add`/`ToDecision`, `Evaluate`, `PartiallyEvaluate*` | not attempted here; differential testing (PR #6) covers them | - |

## Steps

1. `isolate/core.json`: a slice with the tier 1 and tier 2 functions as roots, chosen so that the
   program has no package-level variable. Lower it, turn it into a term.
2. `lean/Repr.lean`: the representation of mirror values as Go values, in one place: `Decision`,
   `String`, `Option Err`, unconditional `ConditionsAwareDecision`, `DecisionSet` read back from
   the final heap. A driver that also returns the final heap, with a lemma that it agrees with
   golean's own driver (so it adds nothing to trust).
3. `lean/CoreEq.lean`: tier 1 theorems, one per function, stated over every mirror decision that
   has a representation.
4. Tier 2: learn golean's heap layout for a slice of `Condition` by running Go code that builds
   one; write the representation of `ConditionsMap` into a heap; prove the tier 2 functions for
   every shape up to the bound.
5. Checks: axioms of every theorem; one mutation per theorem family (Go side and model side) must
   be rejected; sample run against real Go for every function proved (three-way, as in PR #6).
6. Independent review by a fresh agent of the representation functions and theorem statements
   against the Go source (are they what they claim, are they vacuous).
7. REPORT.md: coverage table of the whole package (proved for all inputs / proved up to a bound /
   tested only / not in the mirror), what blocks each remaining function, and a revised estimate.

## Stop conditions

* Tier 1 is the committed scope. Tier 2 is attempted; if the heap representation does not work
  within the session, it is reported with the exact obstacle and left out.
* No theorem is weakened to make it pass. A function whose Go behaviour differs from the mirror
  is reported as a finding, with the input.

## Not doing

* No hand-written Go wrappers around the functions under proof (the Go under proof stays
  upstream text; `drivers/` are only for the runs against real Go).
* No change to `lean/mirror`.
* No program logic for loops; unbounded statements about lists are out of scope here.

## Blind review of this plan (fresh agent, read-only) and what changed

1. Tier 1 bodies do not inspect the reason or the error on unconditional inputs (confirmed by the
   reviewer). The inspecting code is in the conditional branches, which tier 1 does not exercise.
2. `UnconditionalPartsOrFailClosed` and `Decision.String` reach `fmt`; the slice may get
   package-level variables. Disposition: measure; if init cost is too high, those roots go to a
   second slice or start from a precomputed initial heap.
3. The mirror's `Decision` has three values; Go's is an `int`. Theorems say nothing about other
   integers. Disposition: say so on each theorem; keep the Go-only check at 7 from PR #6.
4. Theorems hold up to the error representation (`nil` or `StrErr(m)`). Disposition: said once
   in `Repr.lean` and in the report.
5. Tier 2 functions read only slice lengths. Disposition: the theorem is worded as "every triple
   of lengths up to k, whatever the conditions are".
6. **Model differs from Go on conditional inputs** for `UnconditionalPartsOrError` (error text) and
   `UnconditionalPartsOrFailClosed` (reason text: Go includes the possible outcomes). Disposition:
   reported as findings; for these two, tier 2 states the decision component only. The mirror is
   not changed here.
7. Added to tier 1: `ConditionEvaluationResultBoolean`, `ConditionsEvaluationResultUnevaluatable`,
   `IsTrue`, `IsFalse`, `IsError`, `IsUnevaluatable` (evaluate.lean:35-46), and the three cached
   readers of `ConditionsAwareDecisionUnion` on the empty union. `ConditionEvaluationResultError`
   returns a heap-allocated error for a nil argument; attempted with a read-back of the message.
   `ConditionsAwareDecision.String`, the iterators and `GenericCondition` go to the coverage table.
8. Mutation checks include one that changes only the reason or error pass-through; the set
   read-back refuses keys outside 0..2.
