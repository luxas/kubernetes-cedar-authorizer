# Follow-ups for later

Things to remember that are not settled by the plan. Source entries are in `REVIEW_FEEDBACK.md`.

## Proof risks not probed yet (user, F-7: "Remember these as followups for later in a document.")

| # | Item | Where it bites | What is known |
|---|---|---|---|
| FU-1 | Refinement inversion for an n-member union. | n/a | Closed. Not needed: the union's refinements are defined child by child, and `union_sound` and `union_lawful` are proved forward for any number of members (`Proofs/Union.lean`). |
| FU-2 | Preservation of `wellFormed` by `StepList`. | n/a | Closed. There is no `Step` relation in the implemented spec. That every refinement is good is the clause `Sound.refinementsGood`, proved for the union in `union_sound`. |
| FU-3 | The interpretation changes per member inside `Refines`. | n/a | Closed. There is no decision-level `Refines` and no union interpretation. |
| FU-4 | Refinement of partial evaluation with a sound cross-authorizer function. | n/a | Closed. Map level: `ConditionsMap.partiallyEvaluate_refines` (no premise about errors). Authorizer level: `plain_partialEvaluationSafe`, `union_partialEvaluationSafe`. Go evidence: `reproducer-partial-evaluation/`. |
| FU-5 | Serialization erases a condition's evaluate function (Go doc on `Condition.Evaluate`, interfaces.go:286-291). For that to be harmless, an authorizer's interpretation must depend only on the serializable fields: `interpretation d p c = interpretation d p { c with evaluate := none }`. | Webhook and encoding follow-up; could be a clause next to S1b | Not planned in the current series. Raised to the user in F-11. |
| FU-6 | A non-union authorizer can return a union decision: the wire type has `Union` (`lean/mirror/encoding/encoding.lean`), so a webhook in front of a remote union does. | Webhook follow-up | Resolved in design (user, F-15): such a webhook is within `Lawful`, with the `full` and refinements of the remote authorizer it forwards to. Proved for a failure-free, serialization-free webhook in `probes/RefinementsAsParameterProbe.lean`. |
| FU-7 | `unionRefinements` for the real n-member union, and the reference partial evaluator landing in it. | n/a | Closed. `unionRefinements` covers truncation and the collapse to unconditional; `union_lawful` and `union_partialEvaluationSafe` are proved against it. |
| FU-8 | `webhook_lawful` with failures and serialization: `Sound` everywhere, `Lawful` where the remote call succeeds, given a `Lawful` remote authorizer. Needs the remote's refinements to be closed under erasing evaluate functions (FU-5). | Webhook follow-up | Statement sketched in plan section 2.8; not probed beyond the failure-free case. |

## Go findings to carry upstream

| # | Item | Evidence | State |
|---|---|---|---|
| GO-1 | `partiallyEvaluateConditionsMapInternal` decides NoOpinion on an errored Allow condition while other Allow conditions are still unevaluated (`evaluate.go:182-187`), so partial evaluation is not a refinement: an Allow can become NoOpinion, or Deny inside a union. | `reproducer-partial-evaluation/run.sh` (fails on `f6cd4fef63d`, passes with `evaluate_fix.patch`) | Not reported upstream, not fixed. Fix decided by the user (F-9): in the Allow phase, treat conditions that evaluated to an error as unevaluated; they stay in the residual map and are evaluated again later, which keeps the error output. `evaluate_fix.patch` implements this. |
| GO-1a | Update the pinned Go test that encodes the wrong behaviour: `TestConditionsMapPartiallyEvaluate/noopinion:_single_allow_error_fail_closed/with_false_deny_and_nop` (`evaluate_internal_test.go:386-395`). With the fix it returns `ConditionsMap(allows=2)`. | Package test run with the fix overlay: this is the only failing sub-case in `authorizer` and `union` | To do with GO-1. |
| GO-1b | Add a Go test for the error-retention case: Allow conditions errored plus unevaluatable, the unevaluatable one later false; the final NoOpinion must carry the same error as full evaluation. | `TestRefinementAllowErrorIsStillReported` in the reproducer is a ready model | To do with GO-1. |
| GO-1c | After the Go fix: re-vendor `lean/mirror`; the premises `¬ Bridge.AllowErrorWithUnevaluatable m p` (map level) and `Bridge.NoAllowErrorWithUnevaluatable p d` (decision level) of the bridge theorems go away; delete the definition and the two divergence theorems `Bridge.partiallyEvaluate_diverges_with_errors` and `Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`. | | Waits on GO-1. |
| GO-2 | Deny and NoOpinion phases decide on an error while a condition of the same effect is unevaluated. Same decision as full evaluation, but the error next to it can differ. | Reproducer: 7,396 Deny and 524 NoOpinion cases of 79,507 with the fix | Closed by the user (F-10): accepted, deciding early is more important. No Go change. Recorded in Lean as `ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount` next to `ConditionsMap.PartiallyEvaluateDecidesEarly` (plan decision 18). A Go test documenting the behaviour could accompany GO-1. |
| GO-3 | Future option (user, F-9): "consider carrying errors as-is on a ConditionsMap", so errored conditions need not be evaluated again. | | Idea only. |

## Design points to revisit

- Name validity in the spec is non-empty and distinct. Go's decision builder also requires a DNS-1123 subdomain (`conditionsunion.go`, `Add`), while `union.New` checks only empty and duplicate names (`PLAN.md` Go change 6). Not modelled.
- Map validation and limits (128 conditions, byte sizes, unique IDs; `conditionsmap.go:116-220`) are not modelled.
- The proof-site generator on `viz-proofs` derives node ids from theorem names; statement and proof pairs (plan section 2.1) need a generator update.

## Added after the blind review (2026-12-08)

| # | Item | State |
|---|---|---|
| FU-9 | `LawfulOfPlain` asks for exactness on every consistent request and ignores its `Domain` argument. A recipe with premises restricted to `Domain` (plus the fail-closed premises outside it) is needed for an authorizer that is exact only on a domain, such as the Cedar instantiation (C-1). `Examples.failsClosedAuthorizer_lawful` proves such an instance by hand. | To do with stage 3. Blind review B, m-4. |
| FU-10 | The webhook theorem (FU-8) must take the remote authorizer's `refinements` and its `PartialEvaluationSafe`, not a set chosen by the caller: `Lawful` is downward closed in `refinements` (`lawful_of_issued_only`). | To do with FU-8. Blind review B, M-1. |
| FU-11 | Bridge the number of reported errors. The mirror has no error count: it joins the error messages into one optional string, so only the presence of an error is bridged (`Bridge.error_partiallyEvaluateConditionsMapInternal`). Needs a mirror that keeps the list. | Waits on a mirror change (or golean output). Blind review B, M-2. |
| FU-12 | Bridge a condition's own evaluate function: `Bridge.toCondition` sets `evaluate := none`, and the mirror's condition has no such field. Go's order "condition first, function second" is modelled only in the spec (`effectiveResult`). | Waits on a mirror change. Blind reviews A MINOR-3 and B m-7. |
| FU-13 | Go `Decision` is an `int`. For an out-of-range value `union.Authorize` continues like NoOpinion while `ConditionsAwareDecisionFromParts` gives Deny. Not constructible in the spec. Could be stated as an assumption on authorizers in the Go doc comment. | Idea. Blind review A, MINOR-2. |
| FU-14 | The source-text layout step of `scripts/check.sh` can be dodged by spelling (blind reviews B m-6, C M-1, M-2, m-5). Closed for imports, proofs under `Spec/`, axioms, `native_decide` and unproved statements by the audit of the compiled environment at the end of `lean/scripts/Axioms.lean`. Still not counted as a statement by either: a `def` of type `... → Prop` (the form the predicates and hypotheses use on purpose). | Accepted limit, documented in the script. |
| FU-15 | Limits of the partial-evaluation statements, by design: (1) `PartialEvaluationSafe` covers one round, the partial evaluation of the issued decision; a second partial evaluation of what is left is in the refinements only if the set is closed under it, which no statement says. (2) Partial evaluation and the later evaluation use the same `ConditionsData`. (3) That a concrete function (Go's built-in CEL evaluator, an enforcer) agrees with an authorizer's interpretation, `AgreesWithInterpretation`, is a hypothesis. (4) `PartialEvaluationSafe` is derived only for `plainRefinements` and for unions of safe members; for any other set it is a separate obligation. | Recorded. Blind review C, Q2. |
| FU-16 | No example of an authorizer that is `Sound` but not `Lawful` where `full` can be Deny: `failsClosedAuthorizer` uses `toyFull`, which never denies, so its `denyFaithful` clause holds trivially. The clause is exercised by the `Lawful` examples (`strictAuthorizer`) and by `union_needs_denyFaithful`. | To do. Blind review C, m-6. |
| FU-17 | `Bridge.NoAllowErrorWithUnevaluatable` is sufficient, not necessary: it constrains every child of a union, also those partial evaluation never reaches. An exact condition would follow the evaluated prefix. | Idea. Blind review C, m-1. |

## Added in the follow-on task (2026-12-08, branch `2-lean-union-proofs`)

| # | Item | State |
|---|---|---|
| FU-18 | A proof can still sit under `Spec/` inside data: a subtype value or a structure field default that carries a proof. Neither the source-text step nor the environment audit of `scripts/check.sh` reports it. | Accepted limit. Follow-on review P, m-1. |
| FU-19 | `LawfulOfPlain` asks `evaluateConditions` to fold every map under the interpretation, for every datum, not only the refinements of an issued map on consistent data. To be weakened together with FU-9. | To do with FU-9. Follow-on review P, m-7. |
| FU-20 | Gaps found by the conformance review (`followon/part3-conformance.md`), in scope and not specified: the zero value of a decision is Deny (`kep.md:510`); a built decision is unconditional exactly when its possible decisions are a singleton (`kep.md:529`); evaluating any decision tree with a total function gives one of its possible decisions (`kep.md:1262`; stated for maps and for the union's clamp only); authorizer-specific duties (`kep.md:3560`, `:3579`, `:3620`: conditional only if unconditional is impossible, Allow conditions only if a path to Allow exists, able to evaluate what it authored). | To do. |

### From the conformance review (2026-12-08): Go code and KEP text

| # | Item | Evidence | State |
|---|---|---|---|
| GO-4 | `union.Authorize` treats a `Decision` outside the three constants as NoOpinion (`union.go:91-96`, no `default`), while `ConditionsAwareDecisionFromParts` turns it into Deny. Fail-open direction for `Authorize`. Same subject as FU-13. | Conformance GD-2, witness W1: members `Decision(7)` then Allow give `Authorize` = Allow and `ConditionsAwareAuthorize` = Deny | Not reported upstream. Fix: a `default:` returning Deny. |
| GO-5 | `ConditionsMap.Evaluate` with a nil `evaluateConditionFn` panics for a condition without its own function (`evaluate.go:104-110`); the doc comment says "if set". | Conformance GD-3, witness W3 | Not reported upstream. |
| GO-6 | The width and depth of a union decision are unbounded, the KEP says bounded (`kep.md:1476`, alpha note `:1478`). | Conformance GD-4 | Known in the KEP. |
| GO-7 | The enforcer evaluates with the stored reloadable authorizer, not the issuing chain, so after a reload the evaluator can differ from the issuer. The spec assumes equality (`EvaluatorIsIssuer`). | Conformance GD-5; mirror `P_72_evaluator_may_differ` | Known in the KEP. |
| KEP-1 | "PossibleDecisions ... can evaluate to, for some request data" (`kep.md:526-528`): the value is a syntactic superset, in Go and in the spec. | Conformance KD-1 | Text change. |
| KEP-2 | Property 4 (`kep.md:1278-1280`, `Authorize` agrees with the folded-down decision) has no premise on names; with a name that is not a DNS-1123 subdomain `union.New` succeeds and the two differ. | Conformance KD-2, witness W2; `Bridge.conditionsAwareAuthorize_needs_dns1123` | Text change, or Go change 6 of `PLAN.md`. |
| KEP-3 | Silent on what a conditions-aware authorizer returns from `EvaluateConditions` for a decision it did not issue or an unconditional one; Go's union and the spec return the failure decision. | Conformance KD-3 | Text change. |
| KEP-4 | "this function panics if any condition is nil" (`kep.md:1042`): it does not for a nil in the NoOpinion list, nor on the zero-condition and over-128 paths. | Conformance KD-4, witness W4 | Text change. |
| FU-21 | The union bridge compares decisions only. Reason and error text are not translated; whether an error is reported is pinned on the mirror alone for the fail-closed paths (`Bridge.evaluateConditions_nonUnion_reportsError`, `_unknownName_reportsError`, `evaluateAndClamp_reportsError`) and for `Authorize` (`Bridge.authorize_reportsError`). Not pinned: the error of an unconditional child returned by `EvaluateConditions`, and reason text. | Accepted limit. Follow-on review U, M-2. |
| FU-22 | The DNS-1123 premise of `Bridge.conditionsAwareAuthorize_toConditionsAwareDecision` is sufficient, not necessary: when a name fails the check, mirror and spec still agree whenever the fail-closed decision is the spec's result. The theorems that use it take it for every member name, also those after the first child that contains an unconditional Allow or Deny. | Idea. Follow-on review U, m-2. |
| FU-23 | `Bridge.mirrorWorld` has `Consistent := fun _ _ => True`, so the restated Go-port theorems ask for `Lawful`/`Sound` members on every pair of attributes and data. A bridge for the webhook or the enforcer needs a real `Consistent`. | To do with the webhook and enforcer bridges. Follow-on review U, m-5. |
| FU-24 | The instances in `Examples/BridgeUnionExamples.lean` are conditional on an inhabited `union.Attributes` and on DNS-1123 facts about the names; both are opaque in the mirror. To discharge: give the mirror an inhabited `Attributes`, or make the mirror's union generic in it. | Idea. Follow-on review U, m-4. |

