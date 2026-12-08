# Part 2 audit: the Lean packages on `2-lean-union-proofs`

Auditor: independent, report only. Worktree `/local/home/luxask/code/wt/kca-2-union-proofs`, HEAD `7fd512f`
(`BridgeUnion.lean` did not exist; ignored). Go: `impl-conditional-authz-review` at `f6cd4fef63d`.
Paths below are relative to the worktree; `Spec/` = `lean/K8sAuthz/Spec/`, `mirror/` = `lean/mirror/`.

What I ran (scratch copy `$KIROCREW_SCRATCH/audit/lean`, nothing in the worktree touched):
`lake build K8sAuthz` (ok), `lake env lean scripts/Axioms.lean` (80 axiom reports, all within
`propext/Classical.choice/Quot.sound`; summary line `1049 declarations in 22 modules ... 37 statements, 0 violations`),
a `sorry` scan (none outside comments), and experiment `exp/E1.lean` (see 3.1).

## One-page summary

1. **What is proved.** The generic core is complete and sound: decision data, the reference evaluation and partial
   evaluation of maps and decisions, the contract `Sound`/`Lawful` with `guard`, the n-member union
   (`union_sound`, `union_lawful`, `union_evaluateConditions_clamped`), per-invocation enforcement
   (`enforcement_forward/exact`, union versions) and non-vacuity instances. No `sorry`, standard axioms only, 37 statements tied to proofs.
2. **What the headline means.** `served A a d = true → full a d = allow` (`Spec/Enforcement.lean:26`) is a statement about two-phase
   versus one-phase agreement, relative to a `full` that nothing in `Spec/` pins to a policy semantics. Experiment E1:
   every structurally good authorizer is `Sound (fun _ _ => allow)`. The content of "served only if the full decision is Allow" arrives
   only when a leaf (Cedar, RBAC, a webhook) is proved `Sound`/`Lawful` against its own independent `full`. No leaf instance exists:
   `CedarK8s/` is a 20-line adapter, there is no theorem for the legacy lift (RBAC/Node/ABAC), none for the webhook.
3. **Biggest holes for the claim, in order.** (a) leaf instances (legacy lift, Cedar, webhook); (b) the request path is not connected:
   filter, classifier, unclassified/read requests, gate, enforcer-present (P-68), evaluator-is-issuer (P-72) exist only on the mirror
   or as unused `def`s in `Spec/Hypotheses.lean`; (c) nothing links the mirror's union/webhook/enforcer/filter to `Spec` (only decisions,
   map evaluation, partial evaluation are bridged); (d) today's Go partial evaluation (GO-1) differs from the reference and "stricter, never laxer" is proved nowhere.
4. **Structure.** Sound. Three things will hurt the next stage: `lawful_of_plain` ignores `Domain` (FU-9/FU-19, blocks Cedar),
   the spec-only `interpretation` field in `Authorizer` (makes the bridge target not the Go interface), and `Lawful` for a webhook
   needs an erasure parameter and a notion of "remote call succeeded" that `Domain a d` cannot express.
5. **Planned theorems.** All of A-1..A-9 and UPDATE_PLAN stages 1-5 exist and say what is planned. Missing or weaker: C-1..C-9 (all),
   FU-8/`webhook_lawful`, union/webhook/enforcer/filter bridges, request-level A-4 theorem, `LawfulOfPlain` with `Domain`, "derive mirror
   end-to-end theorems from `Lawful`" (PLAN stage 2), P-25/P-28/P-31 at decision level on `Spec` (cited in `docs/properties.md` A-3).

## 1. Is all the core KEP machinery specified?

Legend: **Spec** = in `lean/K8sAuthz/Spec`; **mirror** = only in the hand-written Go model; **no** = not in Lean.

| Mechanism | Spec | Mirror | Notes |
|---|---|---|---|
| `Decision`, `DecisionSet`, order | `Spec/Decision.lean:15,29` (rank, `firstNonNoOpinion`) | `mirror/authorizer/interfaces.lean` | Go `int` out of range: no (`FOLLOWUPS.md` FU-13). Zero value Deny (P-1): mirror only |
| `ConditionEvaluationResult` (4 variants), `EvaluateConditionFunc` (3 variants) | `Spec/Decision.lean:64,85` | `interfaces.lean`, `evaluate.lean` | |
| `Condition`, `ConditionsMap` | `Spec/ConditionsMap.lean:20,37` | `authorizer/conditionsmap.lean` | Map validation and limits (128, bytes, unique/prefixed IDs, P-13..P-17): mirror only. Spec `wellFormed` (`ConditionsMap.lean:61`) is only "not NoOpinion-only" |
| `ConditionsAwareDecision`, PD, FD, fold-down, builder | `Spec/ConditionsAwareDecision.lean:16-113` | `conditions.lean`, `conditionsunion.lean` | DNS-1123 check of names: not modelled in Spec (`namesAreValid` :26 is non-empty and distinct). Go `Add` fails closed on a non-DNS name, Spec accepts it. `E3`: `namesAreValid ["A_","b"] = true` |
| Map evaluation (Deny>NoOpinion>Allow) and error count | `ConditionsMap.lean:69`, `evaluateErrorCount` | `authorizer/evaluate.lean` | Bridged: `Bridge.evaluate_toConditionsMap` (total oracle) |
| Partial evaluation, map and decision | `Spec/Evaluate.lean:31,90` | `evaluate.lean` | Reference differs from Go in the Allow phase (GO-1, `Evaluate.lean:1-17`); bridged outside `AllowErrorWithUnevaluatable` |
| Authorizer interface, three methods | `Spec/Authorizer.lean:45` (record with a fourth, spec-only field `interpretation`) | `mirror/union/union.lean` `Authorizer`, `webhook`, `filters` (each declares its own copy) | Context, reason, error text dropped in Spec; `Authorize` returns a bare `Decision` |
| Lifting law for unaware authorizers (P-10/P-11/P-83/P-84) | statements `UnawareFailClosed`, `UnawareAllowIsFull` (`Enforcement.lean:58,65`); **no lift constructor or lemma** for RBAC/Node/ABAC | `fromParts`, `LegacyLifted` | Real chains are mostly such leaves |
| Union authorizer | `Spec/Union.lean:99` (`authorize`, CAA with truncation, `evaluateConditions` with name routing and clamp) | `mirror/union/union.lean` | `union.New` checks, reasons/errors (P-39, P-47), laziness/short circuit (P-24, P-29, P-43, P-45): mirror only or no. Rule resolvers: no |
| Built-in CEL evaluator | no (only the hypothesis shape `AgreesWithInterpretation`, `Authorizer.lean:61`) | `mirror/cel/authorization_conditions.lean`; axiom `P_76_O3_builtin_agrees_with_author` | `staging/.../pkg/authorization/cel` (matchConditions compile/matcher) is in neither |
| Webhook, SAR | no (only `Examples.forwarding_lawful`, a definitional wrapper `NonVacuity.lean:357-367`) | `mirror/webhook/webhook.lean` (Authorize, CAA, failure policy, validation) | |
| Webhook, AuthorizationConditionsReview | no | `webhook.lean` (`acr` oracle, UID check, `tryEvaluateUsingBuiltins`) | |
| Encoding of decisions (wire round trip) | no | `mirror/encoding/` (P-56..P-58) | needed for the webhook theorem (FU-5, FU-8) |
| Authorization filter | partly: first two branches of `served` (`Enforcement.lean:19-22`) | `mirror/filters/authorization.lean`, `Config.Filter` | Classifier, unclassified requests, legacy `WithAuthorization`, 500 on error: mirror only |
| Conditions enforcer | `served` third branch with `guard`; `enforcement_*` | `mirror/conditionsenforcer/` (`ValidateWith`, `evaluateWithReturnGuard`) | HTTP codes (P-70), 500 vs 403, `Handles`: mirror only |
| Feature gates, version skew | no | `mirror/filters/featuregate.lean`, P-80, P-82; P-81 and P-60/P-61 in comments/webhook | |
| Audit annotations, metrics | no | omitted (`conditionsenforcer.lean` header) | P-73 audit decision equals outcome: no |
| Error and reason reporting | only the count of errors of a map (`evaluateErrorCount`) | strings in the mirror | P-39, P-47, P-K2 |
| Reload / evaluator = issuer (`pkg/kubeapiserver/authorizer/reload.go`) | `EvaluatorIsIssuer` as an unused `Prop` (`Hypotheses.lean:36`); built into `served` | `P_72_evaluator_may_differ`, `OutcomeReloaded` | |
| SAR/ACR registry REST handlers (`pkg/registry/authorization`) | no | no | P-48, P-53..P-55, P-59..P-63 listed out of model in `mirror/STATUS.md` |

KEP properties (`kubernetes/review/properties.md`) without any Lean statement, from `mirror/STATUS.md` and my grep: P-2, P-7, P-8, P-12 (free),
P-10/11/83/84 (axioms in catalogue; spec has `unaware_*` only), P-16, P-17, P-40, P-24, P-29, P-43, P-39, P-48, P-53..P-55, P-59..P-63, P-67, P-71, P-73, P-85, P-K2..P-K8.

## 2. What is left to specify, ordered by importance for "served only if full = Allow"

| # | Item | Why it matters | State |
|---|---|---|---|
| 1 | Leaf instances: legacy lift (RBAC/Node/ABAC/any unaware), then Cedar (C-1..C-6), then webhook | Without a leaf `Sound` proof against an independent `full`, E1 shows the headline is vacuous | none exists. Legacy lift is a few lines from `lawful_of_plain` |
| 2 | Request-level theorem A-4 | `ConsistencyEstablished`, `StatusAgreement`, `EvaluatorIsIssuer`, `CommittedIsValidated`, `EvaluateConditionsSnapshotIndependent` (`Hypotheses.lean:19-47`) are never used as a premise (grep over `K8sAuthz`, `CedarK8s`, `scripts`: no hit outside `Hypotheses.lean`). The theorems take `Consistent a d` per pair | `enforcement_forward` quantifies over `d`; nothing says the enforcer's `d` is the one `ConsistencyEstablished` talks about |
| 3 | Unclassified requests and reads | `served` needs `d`; reads have none. `unaware_allow_is_full` needs a consistent `d` (`Enforcement.lean:65`). The claim "unclassified request served only if `authorize = Allow`" has no spec statement (P-64, P-69, P-71 mirror only) | missing |
| 4 | Bridge mirror union/webhook/enforcer/filter to Spec (`WORK_LOG.md` open items) | The Go-level claim rests on `mirror end_to_end_safety`, which says "admitted → unconditional Allow or `z.EvaluateConditions = Allow`" for an arbitrary `z`, with no `full` | not started; `BridgeUnion.lean` is someone else's WIP |
| 5 | Today's Go partial evaluation (GO-1) | Spec reference is the fixed rule. For today's Go in the case `AllowErrorWithUnevaluatable` only the divergence is proved. `interface.md` Change 7 says "stricter, never laxer"; no Lean theorem states it (grep) | Either fix Go (GO-1) or prove the mirror result is no more permissive than the reference |
| 6 | Webhook: failures, erasure of `evaluate` (FU-5), `Domain` for "remote call ok", failure policy Deny (`FailClosedIsDeny`) | Webhook is the real source of conditional decisions | statement sketched only |
| 7 | DNS-1123 in `buildUnion`/`namesAreValid` | Spec union is not faithful to Go for non-DNS names accepted by `union.New` (P-42). Safe config validates, third parties not | documented, not modelled |
| 8 | CEL evaluator agreeing with the author (axiom O3 / `AgreesWithInterpretation`) | The only place a built-in evaluator can lose Deny or add Allow. Hypothesis only | mirror axiom, no Spec link |
| 9 | Error/reason reporting, audit | Not safety-relevant for Allow, relevant for 403 vs 500 (`StatusAgreement` hypothesis) | out of scope |
| 10 | Map validation and limits | Needed for Cedar `Fits`; Spec reuses `Domain` as parameter | not modelled |

## 3. Is the setup and structure logical?

Overall yes: the split Spec (data, reference functions, statements) / Proofs / Examples / Bridge is clean and mechanically enforced
(`Axioms.lean:111-177` environment audit, 0 violations; `Audit.lean` one `example` per statement). Findings, most important first.

### 3.1 Findings

| # | Finding | Evidence | Suggestion and cost |
|---|---|---|---|
| S1 | `full` is unconstrained. `Sound full refinements A` holds for `full := allow` for any `A` that is good, folds down correctly and has no interpretation | E1 `sound_of_full_allow` compiles (axioms: standard) | State in `Spec/Authorizer.lean` doc and `docs/properties.md` that `Sound` is meaningful only with an independently defined `full`; for `Lawful`, `full` is pinned to the authorizer's own behaviour on `Domain` (`exactEvaluate`), so the content of `enforcement_exact` is phase agreement. Add a leaf theorem per authorizer kind. Cost: docs, 1 h; leaf theorems are item 2.1 |
| S2 | `LawfulOfPlain` ignores `Domain` and demands exactness everywhere (`Authorizer.lean:256-271`, conclusion for arbitrary `Domain`), and `evaluateConditions (.conditionsMap m) d = m.evaluate f` for every `m` and `d` (:269) | `FOLLOWUPS.md` FU-9, FU-19; example `failsClosedAuthorizer_lawful` is hand proved (`NonVacuity.lean:521`) | Blocks Cedar. Add `lawful_of_plain_on` with premises under `Domain a d`, plus a `sound_of_plain` recipe (fail-closed outside, Deny kept: `denyFaithful`). Cost: M (a day), mostly `Proofs/Authorizer.lean:93-175` |
| S3 | `interpretation` is a spec-only field of `Authorizer` (`Authorizer.lean:49`). A Go authorizer has three methods; a bridge target must invent the fourth. Union sets `fun _ => none` (`Union.lean:106`); a webhook must copy the remote's | `Examples.forwarding` copies it (`NonVacuity.lean:357`) | Make `Authorizer` the three methods, pass `interpretation` as a parameter to `plainRefinements`, `LawfulOfPlain`, `SelfEvaluationAgrees`; drop `Sound.interpretationNone` and `Sound.selfEvaluationAgrees` into the recipe. Cost: M-L (touches `Spec/Authorizer`, `Spec/Union`, ~600 lines of `Examples`, `Proofs/Authorizer`, `Proofs/Union`). Do it before the bridge of `toAuthorizer` |
| S4 | Mirror decisions carry reasons and errors; `toConditionsAwareDecision` drops them. A bridge of `evaluateConditions` needs a section `Spec decision -> mirror decision` | `Bridge.lean:49` | Either require "reason-insensitive" for the mirror authorizer (`ReasonInsensitive z : EvaluateConditions x = EvaluateConditions (erase x)`) as a hypothesis, or define the spec authorizer's `evaluateConditions x d` as `z.EvaluateConditions (fromSpec x) d` and prove equality only on images of `toConditionsAwareDecision`. Cost: S-M |
| S5 | `Hypotheses.lean` holds named `Prop`s that no theorem consumes; only `failClosedIsDeny_of_sound` is proved (and it is a consequence, not a hypothesis). `docs/properties.md` lists A-5, A-7 as "hypothesis" | grep shows no use | Add `request_enforcement_forward` taking `ConsistencyEstablished` and `EvaluatorIsIssuer`, so the hypotheses are premises of a headline theorem. Cost: S. Otherwise move the file to docs |
| S6 | `Guarded` (structure, `Authorizer.lean:153`) is produced by `guard_guarded` and consumed nowhere (grep). `served` uses `guard` directly | | Keep as documentation or delete. Cost: XS |
| S7 | Domain of a union is the conjunction of all members' domains, also never-consulted ones (`unionDomain`, `Union.lean:142`; `properties.md` "Not bridged") | one Cedar member outside `Domain` voids exactness of the whole union although an earlier member decided | Make the union domain prefix-dependent: members up to and including the first with a non-NoOpinion `full`. Cost: M (changes `union_lawful`, `childrenRefine` proofs, `Proofs/Union.lean:364-700`). Needed once a union with Cedar plus RBAC is the target |
| S8 | `Refinements` is a predicate on `ConditionsAwareDecision` whose `Condition` carries a function field. Webhook serialization erases it; refinements must be closed under erasure (FU-5) | `Spec/ConditionsMap.lean:20-26` | Define `erase : ConditionsAwareDecision → ConditionsAwareDecision` in `Spec/ConditionsAwareDecision.lean` early; webhook `conditionsAwareAuthorize := erase ∘ remote`, `evaluateConditions x d := remote.evaluateConditions (erase x) d`, refinements `fun x => remote.refinements (erase x)`. Cost: M, together with FU-8 |
| S9 | `Domain a d` is a pure predicate; "the remote call succeeded" is environment state. A webhook can only be `Lawful` if failures are modelled as part of a deterministic remote function, then `Lawful` says nothing about transient failures, `Sound` does | `UPDATE_PLAN.md` 2.8 | State the webhook theorem as `Sound` unconditionally plus `Lawful` on `Domain` where `Domain` includes "the recorded remote answer is a success". Cost: part of FU-8 |
| S10 | `served` merges filter and enforcer and uses the guard "failure decision" where the enforcer returns Deny (`Authorizer.lean:161-164` explains) | | Fine. Say in `Enforcement.lean` that 403/500 and the classifier are outside; connect to `Outcome` via bridge (follow-up 3) |
| S11 | `K8sAuthz.lean` imports `Examples.Counterexamples` but not `NonVacuity`; both build through the Lake glob | `lean/K8sAuthz.lean`, `lakefile.toml` | Cosmetic |
| S12 | Statement strength is checked only as "the theorem has this type" (`Audit.lean`, `Axioms.lean:111-177`). A weak `abbrev` passes | e.g. `UnionEvaluateConditionsClamped` is only as strong as its text | Keep human review; mutation harness `docs/reviews/lean-spec-update/mutations/` exists |
| S13 | Duplicated `Authorizer`/`Attributes` in the mirror (`union.lean`, `filters`, `webhook` each declare their own) | `mirror/union/union.lean` header | A bridge of a whole pipeline needs one type; vendored mirror is "verbatim", so the bridge needs per-package `toAuthorizer` functions |

### 3.2 What is well placed
`World`/`Consistent` as the only world parameters; `refinements` as a parameter (the union composes it, `unionRefinements` `Union.lean:159`);
`Sound` vs `Lawful` split (fail-closed outside `Domain`); hypotheses as premises of statements instead of axioms; `guard` placed in `served`
and in `evaluateChild` (`Union.lean:81-87`, mutation 4 recorded); `LawfulOfIssuedOnly` documents that `refinements` is part of the claim.

### 3.3 Specific risks for the next stage
- **Cedar `Lawful`.** Needs S2, S7 (union with RBAC members), `Domain` as `Fits ∧ NoErrorNodes ∧ BuilderOk`, an `interpretation` that maps Cedar errors to `false`
  (PLAN C-3, D-2) and decoding failure to `error` or `false` (choose one; a Deny-list condition that errors gives Deny under `ConditionsMap.evaluate`, `ConditionsMap.lean:69-75`,
  while Cedar skips erroring forbids). `Refines` (sublists, `wellFormed`, same `evaluate`, `ConditionsMap.lean:91`) already admits what apiserver partial evaluation does to opaque conditions.
- **Webhook from a lawful remote.** Needs S3 or S8 first; `authorizeFoldDown` (`Authorizer.lean:116`) forces the remote's two answers to agree, which two independent SAR calls may not;
  `forwarding_lawful` is true by `rfl` and proves nothing about that.

## 4. Planned theorems: done and missing

`✓` = exists, checked in `Audit.lean` and in the axiom audit, says what the plan says. "weaker" = exists with a narrower statement.

### 4.1 PLAN.md 3.1 (A-1..A-9) and 3.2 (C-1..C-9)

| ID | Lean name | State |
|---|---|---|
| A-1 | `union_sound`, `union_lawful` (`Proofs/Union.lean:591,650`) | ✓ any length, names valid. Domain conservative (S7) |
| A-2 | `guard_guarded`, `guard_inert`, `guard_sound`, `guard_lawful`, `union_evaluateConditions_clamped` | ✓ |
| A-3 | `ConditionsMap.partiallyEvaluate_refines/_decides_early/_does_not_preserve_errorCount/_booleanOrError`, `plain_partialEvaluationSafe`, `union_partialEvaluationSafe`, `unionOfPlain_partialEvaluationSafe`, `partialEvaluation_exact` | ✓ for maps and authorizers. `properties.md` also cites P-28, P-31: decision-level P-28 and P-31 (idempotence), and P-25 (PD never grows) have **no Spec statement** (grep `idempot`: none); only mirror P_25_monotone, P_28_total_is_full, P_31_idempotent |
| A-4 | `enforcement_exact/forward`, `union_enforcement_exact/forward` | ✓ per `(a,d)`. Request-level form missing (S5); P-67/68/72 as `Prop`s only |
| A-5 | `ConsistencyEstablished` | hypothesis, unused |
| A-6 | `unaware_fail_closed`, `unaware_allow_is_full` | ✓ (needs a `d`, see 2.3) |
| A-7 | `StatusAgreement` | hypothesis, unused |
| A-8 | `Examples/NonVacuity.lean` (20 theorems; `toyWorld_consistent_nontrivial` :25) | ✓ |
| A-9 | `firstNonNoOpinion_allowSound`, `_notMorePermissive`, `fail_closed_to_noOpinion_is_fail_open` | ✓ |
| C-1..C-9 | none | **missing** (`lean/CedarK8s/Adapter.lean` only, 20 lines) |
| PLAN stage 2 "re-derive mirror end-to-end theorems from `Lawful`, record which become corollaries" | none | **missing** (only a list of Go-specific P-numbers in `properties.md`) |
| PLAN stage 2 exit "blind review: is `Lawful` too strong for the webhook / too weak for A-4" | `reviews/blind-review-*.md` partly | no webhook instance to test against |

### 4.2 UPDATE_PLAN.md

| Statement or stage | Lean name | State |
|---|---|---|
| 2.4 six map statements | `evaluate_mem_possibleDecisions`, `partiallyEvaluate_refines` (merges IsRefinement), `_decides_early`, `_does_not_preserve_errorCount`, `_booleanOrError`, `refines_refl` | ✓ |
| 2.5 `Sound`/`Lawful` clauses | `Authorizer.lean:78,111` (+ `issuedGood`, `selfEvaluationAgrees` added) | ✓ |
| 2.5 `PartialEvaluationSafe` | `Authorizer.lean:196` | ✓ |
| 2.6 `LawfulOfPlain` | `lawful_of_plain` | weaker than needed: no `Domain` use (S2) |
| 2.6 `ConditionsMapMeansFold`, `EffectiveResultIsInterpretation`, `PlainPartialEvaluationSafe` | `conditionsMap_means_fold`, `effectiveResult_eq_interpretation`, `plain_partialEvaluationSafe` | ✓ |
| 2.6 `SelfEvaluationSafe` as a Spec statement | none; instances `toyAuthorizer_selfEvaluationSafe`, `threeMembers_selfEvaluationSafe` | derivable (`SelfEvaluationAgrees` is `AgreesWithInterpretation` for `selfEvaluate`, `Authorizer.lean:72`); no named statement |
| 2.7 union statements | `union_sound`, `union_lawful`, `union_partialEvaluationSafe`, `unionOfPlain_partialEvaluationSafe`, `union_evaluateConditions_clamped` | ✓ |
| 2.8 webhook | `forwarding_lawful` (`rfl`) | design check only, as planned; real theorem missing (FU-8, FU-10) |
| 2.9 enforcement | see A-4/A-6 | ✓ |
| Stage 5 bridge: possibleDecisions, good, map evaluation (total oracle), map and decision partial evaluation | `Bridge.possibleDecisions_toConditionsAwareDecision`, `good_toConditionsAwareDecision`, `evaluate_toConditionsMap`, `partiallyEvaluateConditionsMapInternal_toConditionsMap`, `partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision(_of_noError)` | ✓; decision level under a sufficient condition (FU-17) |
| Stage 6 docs, restack `viz-proofs`, proof site | docs present; restack not checkable here | not verified |
| 6 verification: six mutation checks | `mutations/` (`Witness4-6`, `mutate*.py`, `environment-audit.sh`) | recorded; not re-run by me |

### 4.3 `docs/properties.md` rows

All "proved" rows name existing declarations (I checked every name in the contract, map, A-n, negative tables against `Axioms.lean`/`Audit.lean`/`Examples`).
Rows that claim more than the Spec states: A-1 cites P-30, P-33, P-45, P-46 (P-45 is a laziness property; Spec's `unionEvaluateConditions` is a pure
`firstNonNoOpinion` fold, so P-45 is definitional at best; P-30 is helper `partiallyEvaluateChildren_names`, not a statement); A-3 cites P-28, P-31 (see above);
A-4 cites P-67, P-69 (no Spec statement; mirror `P_69_unclassified_unconditional`).
Doc staleness: `mirror/STATUS.md` says Lean 4.35.0 and 23 modules (21 exist, known, `ADAPTATIONS.md`); `mirror/README.md:5` says v4.35.0.

### 4.4 `WORK_LOG.md` open items and `FOLLOWUPS.md`

| Item | State |
|---|---|
| GO-1, GO-1a, GO-1b, GO-1c (fix Go, tests, re-vendor mirror) | open; Lean carries `AllowErrorWithUnevaluatable` and two divergence theorems |
| GO-2 | closed (counterexample theorem) |
| GO-3 | idea |
| Bridge mirror union handler | open (item 3 in 6) |
| Bridge webhook and prove `webhook_lawful` from lawful remote | open (FU-8, FU-10, FU-5, FU-6) |
| Bridge enforcer and filter to `Spec/Enforcement` | open |
| golean output replacing the mirror | open |
| Walkthrough pieces 3-11 | open |
| FU-1..FU-4, FU-6 (resolved in design), FU-7 | closed or resolved; FU-6 and FU-8 only for failure-free webhook in a probe, not in the repo |
| FU-5 erasure closure | open |
| FU-9 `LawfulOfPlain` with `Domain`; FU-19 weaker evaluate premise | open (S2) |
| FU-11 error count in mirror; FU-12 `Condition.evaluate` in mirror; FU-13 `Decision` int; FU-15 limits of partial-evaluation statements; FU-16 `Sound`-not-`Lawful` example with Deny; FU-17 exact decision-level bridge premise; FU-18 proof inside data under `Spec/` | open, recorded |
| FU-14 layout check dodges | closed except defs of type `... → Prop` |
| "Design points": DNS-1123, map limits, proof-site generator | open |

## 5. Theorems about the Go port (the mirror)

Spec status: **S** = same fact stated on Spec; **B** = follows from a Spec theorem through a proved bridge equality; **M** = mirror only.
Mirror counts: 347 `theorem`s, 2 axioms (`oAuthor`, `P_76_O3_builtin_agrees_with_author`, `mirror/cel/authorization_conditions_properties.lean:107,116`), `opaque ServedOutcome`.

| Mirror headline | Spec counterpart | Status | Restate first? |
|---|---|---|---|
| `P_18_dec_mem_PD`, `P_37_refSem_mem_PD` (`authorizer/evaluate_internal_properties.lean:518`, `evaluate_properties.lean:167`) | `ConditionsMap.evaluate_mem_possibleDecisions` | S for maps; B via `Bridge.evaluate_toConditionsMap`; tree-level P-37: M | no |
| `P_19_*`, `P_28_map`, `P_28_total_is_full` | `partiallyEvaluate_booleanOrError` | S map; B via `Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap`; tree P-28: M | tree level, cheap through `Bridge...DecisionToConditionsAwareDecision` |
| `P_20_*`, `P_21_*`, `P_22_*` (Deny dominates, error mapping) | `partiallyEvaluate_decides_early`, `evaluate` definition | S/B map; P-20 chain (`P_20_chain_first_non_N`): S via `firstNonNoOpinion` | no |
| `P_25_monotone`, `P_26_*`, `P_31_idempotent`, `P_30_names_prefix`, `P_27_confluence` (tree) | `partiallyEvaluate_refines` (map), `partialEvaluation_exact`, `union_partialEvaluationSafe` | P-27: S (authorizer level) and B; P-25, P-26, P-31, P-30: M | **yes**: restate P-25/P-26/P-31 on `ConditionsAwareDecision.partiallyEvaluate`, through `partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision` (premise `NoAllowErrorWithUnevaluatable`). Cost S-M |
| `P_27_counterexample`, `P_27_needs_no_error_premise` (Go bug) | `Bridge.partiallyEvaluate_diverges_*` | B (negative) | no |
| `P_1..P_6`, `P_9`, `P_13..P_15`, `P_35` (decision types) | `possibleDecisions`, `failureDecision`, `good_buildUnion`, `failureDecision_ne_allow` | S for PD/FD; B via `Bridge.good_toConditionsAwareDecision`; mkMap, limits (P-13, P-14, P-15): M | no |
| `P_33_add_noop`, `P_34_*`, `P_36_union_shape`, `P_38_*` (builder) | `buildUnion`, `addUntilUnconditionalAllowOrDeny`, `good_buildUnion`, `foldDown_buildUnion` | S; builder not bridged (mirror `ConditionsAwareDecisionUnion` has caches and `errs`) | no |
| `P_41_CAA_agrees_with_Authorize` | `union_lawful` (`authorizeFoldDown`) | S under valid names; M for the Go `unionAuthzHandler` | **yes**, through union bridge |
| `P_44_EvaluateConditions_in_PD`, `P_44_never_allow_unless_possible` | `union_evaluateConditions_clamped` | S; M for the Go handler | **yes**, through union bridge: `toAuthorizer (New chain) = union (chain.map lift)` on the three methods (see S4) |
| `P_45`, `P_46`, `P_47` | `evaluateChild` routing (`Union.lean:81`); P-45 definitional; P-47 not modelled | partial | P-46 through the union bridge; P-47 needs an error model |
| `P_42_New_accepts_non_DNS1123` | `Examples.union_needs_valid_names` (negative, different cause) | M | with S7 |
| `P_49..P_52` (webhook shape, failure policy, clamp) | none (`FailClosedIsDeny`, `forwarding`) | M | **yes** with the webhook theorem (FU-8): `P_52_possible_or_failure` is the webhook's `Guarded`; `P_51` is the failure policy premise |
| `P_26`, `P_32_*` (webhook builtin, no error from builtin) | `AgreesWithInterpretation` | M | with webhook |
| `P_56..P_58` (encoding round trip, decoder total) | none | M | with webhook (erasure, S8) |
| `P_64_filter_next_iff`, `P_65_one_tuple` | `served` branch 1 | M | via filter bridge |
| `P_66_validate_admitted`, `P_66_return_guard`, `end_to_end_safety`, `served_safety_classified` | `enforcement_forward`, `union_enforcement_forward` | S in different form (the mirror theorem has no `full`); M for the pipeline | **yes, first**: state `Outcome cfg ctx a (.ok data) = .admitted ↔ served (lift cfg.authorizer) a' data = true` for gate on, classifier true, plugin enabled. Then `enforcement_forward` gives the claim for the real filter+enforcer |
| `P_68_enforcer_runs` | `Prop` in mirror; "built into `served`" | hypothesis | keep, make an explicit premise of the request-level theorem (S5) |
| `P_69_*`, `P_70_*` (codes), `P_80*`, `P_82` (gates) | none | M | no (Go-specific, `properties.md` says so) |
| `P_72_evaluator_may_differ`, `P_72_clamp_survives_reload` | `EvaluatorIsIssuer` (unused); `guard` | M (negative) | restate `P_72_clamp_survives_reload` as: for any evaluator, `served`-with-wrong-evaluator never allows what `guard` forbids. Cost S |
| `P_74..P_79` (CEL) | none | M, axiom O3 | with webhook: O3 becomes the premise `AgreesWithInterpretation` |

Bridge equality to use for the pipeline: define `liftAuthorizer : union.Authorizer → K8sAuthz.Authorizer W` (`W := ⟨union.Attributes, authorizer.ConditionsData, Consistent⟩`) with
`authorize := toDecision ∘ (·.1) ∘ z.Authorize`, `conditionsAwareAuthorize := toConditionsAwareDecision ∘ z.ConditionsAwareAuthorize`,
`evaluateConditions x d := toDecision (z.EvaluateConditions (fromSpec x) d).1`; prove (i) `liftAuthorizer (unionAuthzHandler.toAuthorizer h) = K8sAuthz.union (h.chain.map liftNamed)` pointwise
under reason-insensitivity of the members, (ii) `Outcome ... = admitted ↔ served`. Everything needed on the decision side exists (`Bridge.lean:83-240`).

## 6. Follow-ups, ordered

| # | Follow-up | Reason | Size |
|---|---|---|---|
| 1 | `request_enforcement_forward`: premises `ConsistencyEstablished`, `EvaluatorIsIssuer`, `CommittedIsValidated`; conclusion at request level (S5). Plus a statement for unclassified requests with data-less `full` (2.3) | Makes A-4/A-5 a theorem instead of prose; exposes the reads gap | S |
| 2 | Legacy-lift leaf: `lawful_of_unaware (authorize)` for an authorizer with `CAA = unconditional (authorize a)`, `evaluateConditions` fail-closed; then `union` of such leaves reproduces `P_41` | RBAC/Node/ABAC are the common leaves; first non-trivial `Lawful` instance with real `full` | S |
| 3 | `lawful_of_plain_on Domain` and `sound_of_plain` (S2; FU-9, FU-19) | **Required before Cedar `Lawful`** | M |
| 4 | Make `Authorizer` three methods; `interpretation` as parameter (S3) | **Required before a clean bridge and before the webhook**; cheaper now than after Cedar | M-L |
| 5 | Bridge mirror union handler to `K8sAuthz.union` (S4, section 5); WIP by another person | restates P-41, P-44, P-46 on Go | M |
| 6 | Bridge filter + enforcer (`Outcome`) to `served` | gives the real-code claim `admitted → full = Allow` | M |
| 7 | Prefix-dependent union domain (S7) | **Required before Cedar inside a union with RBAC** | M |
| 8 | Statement and proof that today's Go partial evaluation is no more permissive than the reference (GO-1), or fix Go and re-vendor (GO-1c) | closes the only known semantic gap between Spec and Go | S-M (Lean), M (Go) |
| 9 | Cedar `CedarK8s` stage 3: C-1, C-2, C-3, C-4, C-6 (soundness unconditional, completeness on `Fits ∧ NoErrorNodes ∧ BuilderOk`) | the first real `full`; PLAN question "does C-1's `full` equal Cedar's `isAuthorized`" | L |
| 10 | Webhook theorem: `erase`, failure policy Deny, `Sound` always, `Lawful` on success domain (FU-5, FU-8, FU-10, S8, S9); restate P-49..P-52, P-56..P-58 | webhook is where conditions originate | L |
| 11 | DNS-1123 in `buildUnion` as an opaque predicate parameter | faithful P-42; makes `Sound` provable for non-DNS names (fail closed) | M |
| 12 | Decision-level P-25/P-26/P-31 on `Spec` via the existing bridge (section 5) | `properties.md` already cites them | S |
| 13 | FU-16 example (`Sound`, Deny-capable `full`, not `Lawful`), FU-17 exact bridge premise, `Guarded` clean-up (S6), doc fixes (4.3) | hygiene | S each |

Needed before a **Cedar authorizer can be proved `Lawful`**: 3 (`lawful_of_plain_on`/`sound_of_plain`), 7 (if it sits in a union with other members), 4 (not strictly, but the Cedar record would otherwise
carry a fabricated `interpretation`), and Cedar-side `Domain`, `interpretation` (error and decode failure policy, see 3.3), `Consistent` via `RequestAndEntitiesRefine`.
Needed before a **webhook can be proved `Lawful` from a lawful remote**: 4, 10's `erase` and failure policy, and 1 (so the failure policy hypothesis has a place to live).
