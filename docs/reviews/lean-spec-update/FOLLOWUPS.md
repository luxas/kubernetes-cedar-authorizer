# Follow-ups for later

Things to remember that are not settled by the plan. Source entries are in `REVIEW_FEEDBACK.md`.

## Proof risks not probed yet (user, F-7: "Remember these as followups for later in a document.")

| # | Item | Where it bites | What is known |
|---|---|---|---|
| FU-1 | Refinement inversion for an n-member union. | Was stage 3 | Obsolete under the design of plan section 2.5: the union's refinements are defined child by child. Replaced by FU-7. Returns only if stage 1 is done before the contract change and the inversion lemmas must be carried through the list change (plan O-8). |
| FU-2 | Preservation of `wellFormed` by `StepList`. | Stage 1: the `wellFormed` half of `step_referenceSemantics` (`Spec/Core.lean:180`) | Only the semantic half is probed (`probes/NestedUnionProbe.lean`, `step_sem`/`stepList_sem`). |
| FU-3 | The interpretation changes per member inside `Refines`. | Was stage 4 | Obsolete under the design of plan section 2.5: there is no decision-level `Refines` and no union interpretation. |
| FU-4 | Tree-level refinement of partial evaluation with a sound cross-authorizer function. The map level is proved in `probes/FixedPartialEvaluationProbe.lean`. | Stage 4 (tree) | Bounded exhaustive evidence from real Go code in `reproducer-partial-evaluation/`: with the fixed Allow-phase order, 0 violations in 79,507 single-map and 14,400 two-map union cases; never more permissive in any run. No Lean proof yet. |
| FU-5 | Serialization erases a condition's evaluate function (Go doc on `Condition.Evaluate`, interfaces.go:286-291). For that to be harmless, an authorizer's interpretation must depend only on the serializable fields: `interpretation d p c = interpretation d p { c with evaluate := none }`. | Webhook and encoding follow-up; could be a clause next to S1b | Not planned in the current series. Raised to the user in F-11. |
| FU-6 | A non-union authorizer can return a union decision: the wire type has `Union` (`lean/mirror/encoding/encoding.lean`), so a webhook in front of a remote union does. | Webhook follow-up | Resolved in design (user, F-15): such a webhook is within `Lawful`, with the `full` and refinements of the remote authorizer it forwards to. Proved for a failure-free, serialization-free webhook in `probes/RefinementsAsParameterProbe.lean`. |
| FU-7 | Under realization C (plan section 1.3): define `unionRefinements` for the real n-member union (truncation after a child that contains an unconditional Allow or Deny, collapse to unconditional, invalid names), and prove that the tree-level reference partial evaluator lands in it. Replaces FU-1 if C is chosen. | Stages 3 and 4 | Not probed. The probe covers a simplified two-member union only (`probes/RefinementsAsParameterProbe.lean`). |
| FU-8 | `webhook_lawful` with failures and serialization: `Sound` everywhere, `Lawful` where the remote call succeeds, given a `Lawful` remote authorizer. Needs the remote's refinements to be closed under erasing evaluate functions (FU-5). | Webhook follow-up | Statement sketched in plan section 2.8; not probed beyond the failure-free case. |

## Go findings to carry upstream

| # | Item | Evidence | State |
|---|---|---|---|
| GO-1 | `partiallyEvaluateConditionsMapInternal` decides NoOpinion on an errored Allow condition while other Allow conditions are still unevaluated (`evaluate.go:182-187`), so partial evaluation is not a refinement: an Allow can become NoOpinion, or Deny inside a union. | `reproducer-partial-evaluation/run.sh` (fails on `f6cd4fef63d`, passes with `evaluate_fix.patch`) | Not reported upstream, not fixed. Fix decided by the user (F-9): in the Allow phase, treat conditions that evaluated to an error as unevaluated; they stay in the residual map and are evaluated again later, which keeps the error output. `evaluate_fix.patch` implements this. |
| GO-1a | Update the pinned Go test that encodes the wrong behaviour: `TestConditionsMapPartiallyEvaluate/noopinion:_single_allow_error_fail_closed/with_false_deny_and_nop` (`evaluate_internal_test.go:386-395`). With the fix it returns `ConditionsMap(allows=2)`. | Package test run with the fix overlay: this is the only failing sub-case in `authorizer` and `union` | To do with GO-1. |
| GO-1b | Add a Go test for the error-retention case: Allow conditions errored plus unevaluatable, the unevaluatable one later false; the final NoOpinion must carry the same error as full evaluation. | `TestRefinementAllowErrorIsStillReported` in the reproducer is a ready model | To do with GO-1. |
| GO-1c | After the Go fix: re-vendor `lean/mirror`, drop the no-error premise of `Bridge.partiallyEvaluateConditionsAwareDecision_is_refinement`, delete the divergence theorem. | | Waits on GO-1. |
| GO-2 | Deny and NoOpinion phases decide on an error while a condition of the same effect is unevaluated. Same decision as full evaluation, but the error next to it can differ. | Reproducer: 7,396 Deny and 524 NoOpinion cases of 79,507 with the fix | Closed by the user (F-10): accepted, deciding early is more important. No Go change. Recorded in Lean as `ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount` next to `ConditionsMap.PartiallyEvaluateDecidesEarly` (plan decision 18). A Go test documenting the behaviour could accompany GO-1. |
| GO-3 | Future option (user, F-9): "consider carrying errors as-is on a ConditionsMap", so errored conditions need not be evaluated again. | | Idea only. |

## Design points to revisit

- Name validity in the spec is non-empty and distinct. Go's decision builder also requires a DNS-1123 subdomain (`conditionsunion.go`, `Add`), while `union.New` checks only empty and duplicate names (`PLAN.md` Go change 6). Not modelled.
- Map validation and limits (128 conditions, byte sizes, unique IDs; `conditionsmap.go:116-220`) are not modelled.
- The proof-site generator on `viz-proofs` derives node ids from theorem names; statement and proof pairs (plan section 2.1) need a generator update.
