# Properties: contract clauses, Lean statements, KEP properties

Written by hand; counts and axioms are in `docs/status.md` (written by `scripts/check.sh`). KEP
property numbers are from `kubernetes/review/properties.md` (review branch
`impl-conditional-authz-review`).

Layout. `lean/K8sAuthz/Spec/` holds the data types, the reference functions and every statement, as
a `Prop` next to the definitions it is about. `lean/K8sAuthz/Proofs/` holds the proofs, one file
per spec file, and `Proofs/Audit.lean` ties each statement to its proof. `lean/K8sAuthz/Examples/`
holds instances and counterexamples. `lean/K8sAuthz/Bridge.lean` and `BridgePartialEvaluation.lean`
relate the spec to the Go mirror (`lean/mirror`). A statement is named in UpperCamelCase, its proof
in the usual theorem style; the tables give the proof name.

Status values: **proved** (Lean theorem, no `sorry`, standard axioms only), **bridged** (proved
over the mirror's types), **hypothesis** (a named `Prop`, or an argument of a theorem), **out of
scope** (not a Lean statement, or deferred).

## Contract clauses (`Spec/Authorizer.lean`)

| Clause | Statement | KEP property | Status |
|---|---|---|---|
| `Sound.issuedGood`, `issued`, `refinementsGood` | the issued decision is `good` and is one of the refinements; every refinement is `good` | P-6, P-44, P-4 | union: `union_sound`; mirror: `Bridge.good_toConditionsAwareDecision` |
| `Sound.interpretationNone` | an authorizer that never issues a `ConditionsMap` has no interpretation | n/a | by construction for the union |
| `Sound.selfEvaluationAgrees` | a condition the authorizer issues that has its own evaluate function answers what the authorizer means, wherever it answers (user decision F-11) | n/a | trivial for a union (no interpretation) and for conditions without an evaluate function (`selfEvaluationAgrees_of_evaluate_none`) |
| `Sound.authorizeNotMorePermissive` | `authorize` is no more permissive than the folded-down decision, and a Deny is preserved | P-84, P-10, P-49 | union: `union_sound` |
| `Sound.allowSoundUnconditional`, `allowSoundEvaluate` | an unconditional Allow, or a refinement that evaluates to Allow, is an Allow of `full` | P-44, P-52 | union: `union_sound` |
| `Sound.denyFaithful` | a Deny of `full` shows in every refinement | P-20, P-K1 | union: `union_sound` |
| `Lawful.authorizeFoldDown` | `authorize` is the folded-down decision | P-41, P-10 | union: `union_lawful` |
| `Lawful.fullPossible` | `full` is a possible decision of every refinement | P-37, P-4 | union: `union_lawful` |
| `Lawful.exactUnconditional`, `exactEvaluate` | an unconditional refinement is `full`; a conditional one evaluates to `full` | P-27, P-K9 | union: `union_lawful` |
| `Guarded` | the clamp: results stay inside the possible decisions; unconditional input fails closed | P-44, P-52, P-66 | `guard_guarded` |
| `Domain` | where the authorizer is exact (limits, builder, error nodes) | C-1 (stage 3) | parameter; the union's is the conjunction of the members' |
| `refinements` | part of the claim: `Lawful` for a set implies `Lawful` for the issued decision alone, so nothing is said about a decision outside the set | n/a | `lawful_of_issued_only`; what is said about a partially evaluated decision is `partialEvaluation_exact` |
| names | member names non-empty and distinct (`namesAreValid`); the DNS-1123 format check is not modelled | P-34, P-42, P-46 | hypothesis of `union_sound`, `union_lawful` |

## What a condition and a map mean (`Spec/ConditionsMap.lean`, `Spec/Evaluate.lean`, `Spec/Authorizer.lean`)

| Proof | Says | KEP property |
|---|---|---|
| `ConditionsMap.evaluate_mem_possibleDecisions` | the meaning of a map is one of its possible decisions | P-37 |
| `conditionsMap_means_fold` | for a lawful authorizer that defines its own conditions, `full` on a map decision is the Deny > NoOpinion > Allow fold under its interpretation | P-19, P-28 |
| `lawful_of_plain` | recipe: such an authorizer is `Lawful` with the refinements its interpretation gives | n/a |
| `sound_of_plain` | recipe with no domain: such an authorizer is `Sound` with the refinements its interpretation gives, from inequalities only (exact on a domain, fail closed elsewhere) | n/a |
| `lawful_of_plain_on` | recipe with a domain: the premises of `sound_of_plain` plus exactness on `Domain` give `Lawful Domain`; `lawful_of_plain` is a special case | n/a |
| `lawful_of_unaware` | an authorizer that does not understand conditions (`unaware`, Go `ConditionsAwareDecisionFromParts`) is `Lawful` for its own decision | n/a |
| `unaware_evaluateConditions` | an authorizer lifted by `unaware` evaluates every decision to Deny (Go `AuthorizerFunc`) | n/a |
| `effectiveResult_eq_interpretation` | a condition's own evaluate function, if it agrees with the issuer, cannot change an outcome | n/a |
| `effectiveConditionEvaluationResult_agreesWithInterpretation` | Go's partial evaluation asks the condition's own evaluate function first (`effectiveConditionEvaluationResult`); if the conditions' own functions and the function passed agree with the issuer, so does what Go applies, so the partial evaluation statements cover Go's call | P-26 |
| `ConditionsMap.partiallyEvaluate_refines` | partial evaluation of a map with a function that agrees with the issuer gives the map's meaning or a refinement of the map; no premise about errors | P-25, P-27 |
| `ConditionsMap.partiallyEvaluate_decides_early` | a true or errored Deny condition decides at once; likewise NoOpinion, and a true Allow condition | P-20 |
| `ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount` | counterexample: deciding early can change the number of reported errors | n/a |
| `ConditionsMap.partiallyEvaluate_booleanOrError` | a three-variant function leaves nothing conditional | P-19 |
| `ConditionsMap.partiallyEvaluate_possibleDecisions` | every possible decision of the partially evaluated map is a possible decision of the map; no premise | P-25 |
| `ConditionsMap.partiallyEvaluate_good` | partial evaluation of a map returns a good decision; no premise | P-25 |
| `ConditionsMap.partiallyEvaluate_idempotent` | partial evaluation of a map twice with the same function is partial evaluation once; no premise | P-31 |
| `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions` | for a well-formed decision, every possible decision of its partial evaluation is a possible decision of the decision; `Examples/Counterexamples.lean`: `partiallyEvaluate_possibleDecisions_needs_valid_names`, `partiallyEvaluate_possibleDecisions_needs_wellFormed_children` | P-25 |
| `ConditionsAwareDecision.partiallyEvaluate_good` | partial evaluation keeps a well-formed decision good; `partiallyEvaluate_good_needs_wellFormed` shows the premise is needed (an ill-formed child added unevaluated) | P-25, P-26 |
| `ConditionsAwareDecision.partiallyEvaluate_idempotent` | partial evaluation of a decision twice with the same function is partial evaluation once; no premise (an invalid union fails closed to an unconditional decision, a fixed point) | P-31 |
| `ConditionsAwareDecision.partiallyEvaluate_booleanOrError` | with a three-variant function the partial evaluation of any decision is unconditional; no premise. This is the first half of P-28. The second half (the result equals full evaluation) is stated for maps (`ConditionsMap.partiallyEvaluate_booleanOrError`) and for authorizers (`partialEvaluation_exact`), not for a bare decision tree: the spec has no tree-level reference semantics on purpose | P-28 (first half) |
| `ConditionsMap.partiallyEvaluate_residual` | what partial evaluation leaves of a map is exactly the open conditions of the deciding effect (filters of the Deny, NoOpinion, Allow lists) | P-27 |
| `ConditionsMap.partiallyEvaluate_keeps_errorCount_in_allowEffect` | for an agreeing function with every Deny and NoOpinion condition false, partial evaluation then evaluation reports the errors of full evaluation (F-9) | P-27 |
| `ConditionsMap.partiallyEvaluate_booleanOrError_errorCount` | with a three-variant function the error count of partial evaluation is `evaluateErrorCount` | P-28 |
| `ConditionsAwareDecision.buildUnion_of_invalidNames` | a union with an invalid name fails closed to its failure decision | n/a |
| `plain_partialEvaluationSafe`, `union_partialEvaluationSafe`, `unionOfPlain_partialEvaluationSafe` | a function applied across authorizers is safe if it agrees with each member's interpretation (the last one is the single statement for a union of members that define their own conditions) | P-25, P-27 |
| `partialEvaluation_exact` | `Lawful` plus a safe function, in the domain: what partial evaluation leaves is `full` if unconditional, and otherwise the authorizer evaluates it to `full` | P-25, P-27 |
| `partialEvaluation_allowSound` | `Sound` plus a safe function, on every consistent request: what partial evaluation leaves allows only if `full` allows | P-25, P-44 |

The reference `ConditionsMap.partiallyEvaluate` differs from today's Go in the Allow effect
(finding GO-1, `docs/reviews/lean-spec-update/FOLLOWUPS.md`).

## Theorems on top (PLAN A-n)

| ID | Proofs | KEP property | Status |
|---|---|---|---|
| A-1 | `union_sound`, `union_lawful` (any number of members, flat), `firstNonNoOpinion_notMorePermissive` | P-30, P-33, P-38, P-41, P-44, P-45, P-46 | proved |
| A-2 | `guard_guarded`, `guard_inert`, `guard_sound`, `guard_lawful`; `union_evaluateConditions_clamped` (whatever its members answer, the union's evaluation of a union decision with good children is one of its possible decisions) | P-44, P-52, P-66 | proved |
| A-3 | the partial evaluation rows above; mirror: `Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap`, `Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision` | P-25, P-27, P-28, P-31 | proved; bridged: a well-formed map translates exactly when it is not in the case `Bridge.AllowErrorWithUnevaluatable`; a decision under a sufficient condition (no map inside it is in that case) |
| A-4 | `enforcement_exact`, `enforcement_forward`, `union_enforcement_exact`, `union_enforcement_forward` | P-66, P-68, P-72, P-67, P-69 | proved per admission invocation. Hypotheses: `Consistent a d`, `Domain a d` (premises of the theorems); the enforcer runs (built into `served`; the mirror names it `P_68_enforcer_runs`); evaluator is issuer and committed is validated (`EvaluatorIsIssuer`, `CommittedIsValidated` in `Spec/Hypotheses.lean`) |
| A-4' | `request_enforcement_forward`, `request_enforcement_exact`, `committed_enforcement_forward`, `servedWith_self`, `servedWith_needs_allow_possible` | P-66, P-68 | request level: `servedWith issuer evaluator` with `ConsistencyEstablished`, `EvaluatorIsIssuer` and (committed) `CommittedIsValidated` as premises; `request_enforcement_forward_needs_evaluatorIsIssuer` shows the evaluator premise cannot be dropped |
| A-4'' | `servedWith_of_unconditional`, `servedWith_of_evaluateConditions` | P-66 | `servedWith` reads the issuer's decision, and depends on the evaluator only through `evaluateConditions` |
| A-5 | `ConsistencyEstablished` | P-K9, P-65 | hypothesis (Go conformance corpus) |
| A-6 | `unaware_fail_closed`, `unaware_allow_is_full` | P-49, P-84, P-10 | proved |
| A-7 | `StatusAgreement` | P-47, P-69 | hypothesis |
| A-8 | `Examples/NonVacuity.lean`: `toyAuthorizer_lawful`, `strictAuthorizer_lawful`, `twoMembers_lawful`, `threeMembers_lawful`, `nestedMembers_lawful`, `forwardingMembers_lawful`, `differingMembers_lawful`, `failsClosedAuthorizer_lawful` (exact only on a domain), `threeMembers_partialEvaluationExact`, `threeMembers_partialEvaluationAllowSound`, `toyAuthorizer_selfEvaluationSafe`, `threeMembers_selfEvaluationSafe`, `toyWorld_consistent_nontrivial` | n/a | proved (compiled instances) |
| A-9 | `firstNonNoOpinion_allowSound`, `failClosedIsDeny_of_sound`; negative `fail_closed_to_noOpinion_is_fail_open` | P-20, P-K1 | proved |

## Negative theorems (`Examples/Counterexamples.lean`, `Proofs/`)

| Proof | What it shows |
|---|---|
| `good_needs_more_than_wellFormed` | a well-formed union of an unconditional Allow alone has a failure decision outside its possible decisions |
| `union_needs_valid_names` | with an empty member name `authorize` and the folded-down decision disagree |
| `union_needs_good_members` | with a member whose decision is not `good` they disagree too |
| `union_needs_denyFaithful` | two members that each allow only what their `full` allows, the first failing closed to NoOpinion where its `full` is Deny: the union allows what its `full` denies |
| `failsClosedAuthorizer_not_lawful_everywhere` | an authorizer that is `Lawful` on a domain (and so `Sound` everywhere, `failsClosedAuthorizer_lawful`) is not exact outside it |
| `union_evaluateConditions_unconditional_is_failureDecision` | evaluation of an unconditional input fails closed, so exactness is only demanded on conditional refinements |
| `partialEvaluation_needs_agreement_with_every_member` | a function that agrees with one member only is not safe for the union |
| `fail_closed_to_noOpinion_is_fail_open` | a member that fails closed to NoOpinion where `full` is Deny makes the union fail open |
| `ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount` | error counts are not always preserved by partial evaluation |
| `lawful_of_empty_consistent` | with an empty `Consistent` everything holds (vacuity guard) |
| `Bridge.partiallyEvaluate_diverges_with_errors` | the mirror (today's Go) and the reference differ when an Allow condition errors while another is unevaluatable (GO-1) |
| `Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable` | in the case `Bridge.AllowErrorWithUnevaluatable` the mirror and the reference always differ |

## Bridge to the mirror (`lean/K8sAuthz/Bridge.lean`, `BridgePartialEvaluation.lean`)

`toConditionsAwareDecision` translates a mirror decision to the spec's (reason and error text are
dropped, names are kept). Proved over the mirror's types: `possibleDecisions`,
`containsUnconditionalAllowOrDeny`, `failureDecision`, `isUnconditional` and `good` correspond; the
mirror's full evaluation of a map is `ConditionsMap.evaluate`, and it reports an error exactly when
`ConditionsMap.evaluateErrorCount` is not zero (`Bridge.error_evaluate_toConditionsMap`, total oracle); the mirror's partial evaluation of a
map translates to the spec's exactly when the map and the oracle are not in the case
`Bridge.AllowErrorWithUnevaluatable` (finding GO-1): the Allow conditions are reached, none is
true, one errors and another is unevaluatable. Outside it the two are equal
(`Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap`; errors of Deny and NoOpinion
conditions are covered), inside it they differ
(`Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`). For a decision the equality
is proved under a sufficient condition, `Bridge.NoAllowErrorWithUnevaluatable`: no map inside the
decision is in that case. It is not necessary, since it also constrains children of a union that
partial evaluation never reaches. Outside the case the mirror reports an error next to a map's
result exactly when the spec's error count is not zero
(`Bridge.error_partiallyEvaluateConditionsMapInternal`).

### The Go union's theorems, from the specification's (`lean/K8sAuthz/BridgeUnion.lean`, `BridgeUnionTheorems.lean`)

`Bridge.Corresponds` relates a mirror authorizer to a spec authorizer; `Bridge.corresponds_toAuthorizer`
shows that the handler `union.New` returns corresponds to the spec's `union` of corresponding members
(premises: `New` succeeded, DNS-1123 of the names for `ConditionsAwareAuthorize`). The mirror's
union facts then have counterparts derived from the spec's theorems. They are related to the mirror's
theorems, not the same statements; the column "Relation" says how.

| Mirror theorem | Theorem derived from the spec | From | Relation |
|---|---|---|---|
| `P_41_CAA_agrees_with_Authorize` (legacy-lifted members only) | `Bridge.authorize_eq_foldDown_of_lawful` (`Lawful` members, in `unionDomain`); `Bridge.authorize_notMorePermissive_of_sound` (`Sound`, no domain) | `union_lawful`, `union_sound` | different premises; for legacy-lifted members the mirror's is stronger |
| `P_44_EvaluateConditions_in_PD`, `P_44_never_allow_unless_possible` | `Bridge.evaluateConditions_in_possibleDecisions` | `union_evaluateConditions_clamped` | weaker: members that correspond, good children |
| union part of `end_to_end_safety` | `Bridge.allowed_is_full_allow_of_sound`; exact form `Bridge.decision_is_full_of_lawful` | `union_sound`, `union_lawful` | stronger conclusion (`unionFull` is Allow), `Sound`/`Lawful` members as premise |
| `P_27_confluence` (fixed rule's domain) | `Bridge.partiallyEvaluate_is_full_of_lawful` (with `Bridge.wellFormed_conditionsAwareAuthorize`) | `union_partialEvaluationSafe`, `partialEvaluation_exact` | different: the union's `full`, not the reference semantics |
| `P_25_monotone` | `Bridge.possibleDecisions_partiallyEvaluate` | `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions` |

The premises are those of the bridge: `New` succeeded, members correspond, DNS-1123 names where
`ConditionsAwareAuthorize` is used, mirror `wellFormed` and `NoAllowErrorWithUnevaluatable` for partial
evaluation. Instances, for all five: `Examples/BridgeUnionExamples.lean`. The bridge covers decisions;
whether an error is reported is pinned on the mirror for the fail-closed paths and for `Authorize`
(`Bridge.*_reportsError`, FU-21).

Go-specific properties stay in the mirror: P-34/P-42 (name validation), P-47 (error propagation),
P-49/P-52 (webhook shape), P-53 (UID correlation), P-67..P-72 (enforcer and filter composition),
P-61, P-80, P-81 (feature gate, version skew), the whole of J (CEL evaluator).

## Not bridged, not modelled

- The mirror's `unionAuthzHandler`, webhook authorizer and enforcer are not shown equal to the
  spec's `union`, a forwarding authorizer, or `served` (`docs/reviews/lean-spec-update/WORK_LOG.md`).
- Reason and error text are not modelled, except the number of errors a map evaluation reports.
  The mirror has no error count (it joins the messages into one optional string), so only the
  presence of an error is bridged.
- A translated condition has no evaluate function of its own, so Go's "condition first, function
  second" (`effectiveResult`) is not bridged. Go's nil-function panic is outside the model.
- Go's `Decision` is an `int`; a value outside the three constants is not modelled.
- Partial evaluation is covered for one round, with the data it is later evaluated against:
  `PartialEvaluationSafe` speaks of the partial evaluation of the issued decision under the same
  `ConditionsData`. A second partial evaluation of what is left, or evaluation against other data,
  is outside the statements. That a concrete Go function agrees with an authorizer's
  interpretation (`AgreesWithInterpretation`) is a hypothesis (FU-15).
- The domain of a union is the conjunction of its members' domains, also of members that are
  never consulted. One member outside its domain voids the exactness of the union.
- `LawfulOfPlain` asks for exactness on every consistent request, and for `evaluateConditions` to
  fold every map under the interpretation (not only the refinements of an issued one), so it
  cannot yet describe an authorizer that is exact only on a domain or that fails closed on some
  maps (needed for the Cedar instantiation, FU-9).
- `wellFormed` and `good` accept decisions the Go builder never returns (an empty union, a union
  with one possible decision, children after an unconditional Allow or Deny). The statements
  hold for all of them.
- Map validation and limits, and the DNS-1123 format of authorizer names, are not modelled.
- The Cedar instantiation (C-1..C-9) is stage 3.

## The Cedar authorizer (`lean/CedarK8s`, stage 3)

Definitions and statements: `lean/CedarK8s/Spec/Authorizer.lean`. Proofs: `lean/CedarK8s/Proofs/` (one line per
statement in `Proofs/Audit.lean`). Examples: `lean/CedarK8s/Examples/`. Plan and reviews:
`docs/reviews/cedar-authorizer/`. Kubernetes semantics (PLAN.md D-15): a `forbid` that is satisfied or errors
denies; an erroring `permit` never allows.

| Statement | Says | Rests on |
|---|---|---|
| `CedarAuthorizerSound` | `Sound full (plainRefinements A) A` on every consistent request, also where the authorizer fails closed | Cedar `evaluatePolicies_residuals_equiv` (each residual evaluates like its policy, the error outcome included); `ConditionsMap.partiallyEvaluate_refines` |
| `CedarAuthorizerLawful` | `Lawful Domain full (plainRefinements A) A`: exact where Cedar's partial evaluation succeeds, every residual that is neither `false` nor `error` is encodable, and the conditions fit the limit | the same |
| `CedarAuthorizerGuarded` | `Guarded A`, no wrapper needed | `ConditionsMap.evaluate_mem_possibleDecisions` |
| `StaticConditionResultAgrees` | what Cedar's partial evaluation decided agrees with the interpretation wherever it answers | residual `true`/`false`/`error` evaluate to that |
| `CedarSelfEvaluationAgrees` | no issued condition carries an evaluate function | `ConditionOfCarriesPolicy` |
| `CedarPartialEvaluationSafe`, `CedarPartialEvaluationExact`, `CedarPartialEvaluationAllowSound` | the spec's partial-evaluation clauses for the function the authorizer uses | `plain_partialEvaluationSafe`, `partialEvaluation_exact`, `partialEvaluation_allowSound` |
| `FullNotMorePermissiveThanIsAuthorized`, `FullEqIsAuthorizedWithoutErroringForbid` | `full` against Cedar's `isAuthorized`: never more permissive; the same Allow and the same forbid-Deny when no `forbid` errors | Cedar `allowed_iff_explicitly_permitted_and_not_denied`, `explicitly_forbidden_iff_satisfying_forbid` |
| `ErroringForbidIsDenyAtAuthorization`, `ErroringDenyConditionIsDenyAtEvaluation`, `PartialEvaluationFailureIsDeny` | fail closed in each phase | `ConditionsMap.partiallyEvaluate_decides_early`, `ConditionsMap.evaluate` |
| `CedarEnforcementForward`, `CedarEnforcementExact` | what the API server admits is what the policies allow, given `ConsistencyEstablished` | `enforcement_forward`, `enforcement_exact` |
| `ConditionOutcomeIndependentOfAction` | a condition means the same under every action: the data carries a placeholder action (D-18) | `Adapter.evaluate_withAction`; an encodable residual policy does not read the action |
| `OutOfScopeIsNoOpinion`, `UnbuildableDataFailsClosed` | what the authorizer does where the entity builder answers `none` (D-19) | by definition; `ConditionsMap.evaluate` |
| `CedarUnionMemberIs`, `CedarUnionSound`, `CedarUnionLawful` | a union with a Cedar member | `union_sound`, `union_lawful` |
| `ConditionOfCarriesPolicy` | condition id, description, type, no evaluate function | by definition |

Named hypotheses: `CodecRoundTrip` (the text form of a residual policy decodes to a policy that means the same),
`K8sAuthz.ConsistencyEstablished` for the `EntityBuilder` (the trusted gap of PLAN.md 3.3). Not modelled: unique
condition ids and the per-condition byte limit (load-time checks; the byte limit is `encode = none`).
