import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz

open Verso.Genre
open Verso.Genre.Manual
open Informal

-- Dependencies between nodes are inferred from the real Lean terms (statement type and proof
-- body), not hand-written.
set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true


#doc (Manual) "Layer 1: decisions, conditions, evaluation and the authorizer contract (Spec/Decision, ConditionsMap, ConditionsAwareDecision, Evaluate, Authorizer)" =>

Sources: `lean/K8sAuthz/Spec/Decision.lean`, `ConditionsMap.lean`, `ConditionsAwareDecision.lean`, `Evaluate.lean` and `Authorizer.lean`; proofs in `lean/K8sAuthz/Proofs/`. PLAN section 3.1.

The spec owns concrete data: a `Condition` is a record (id, type, condition text, description and an optional own evaluate function), a `ConditionsMap` is three lists of conditions, and a `ConditionsAwareDecision` is an unconditional decision, a conditions map, or a union as a list of named children. What a condition means is given per authorizer, by its `interpretation`.

Every statement is a `Prop` next to the definitions it is about, under `Spec/`; its proof is a theorem under `Proofs/`, and `Proofs/Audit.lean` ties the two together. A node tagged `statement` names both: the statement first, then its proof.

Status tags: `proved` (Lean theorem, no `sorry`), `definition`, `hypothesis` (a `Prop` the reader must discharge), `negative` (a theorem showing that an obvious-looking statement is false), `not-mechanised` (stated in PLAN or the KEP, no Lean declaration).

:::group "group_decision"
Decisions, sets of decisions and the result of evaluating one condition.
:::

:::group "group_conditions_map"
Conditions, the conditions map and what a map means under an interpretation.
:::

:::group "group_conditions_aware_decision"
`ConditionsAwareDecision`, its derived facts and the union builder.
:::

:::group "group_evaluate"
Partial evaluation of a map and of a decision. The Allow rule is the fixed one (finding GO-1); today's Go differs.
:::

:::group "group_authorizer"
The authorizer record and the predicates `Sound`, `Lawful`, `Guarded` and `PartialEvaluationSafe`.
:::

:::definition "decision" (lean := "K8sAuthz.Decision") (parent := "group_decision") (tags := "definition, plan-3.1")
Go `authorizer.Decision`.
:::

:::definition "decision_rank" (lean := "K8sAuthz.Decision.rank") (parent := "group_decision") (tags := "definition")
Order `Deny < NoOpinion < Allow`: how permissive a decision is.
:::

:::definition "first_non_no_opinion" (lean := "K8sAuthz.firstNonNoOpinion") (parent := "group_decision") (tags := "definition, plan-3.1, P-30")
The first of two decisions that is not `NoOpinion`: how a union combines its members.
:::

:::definition "decision_set" (lean := "K8sAuthz.DecisionSet") (parent := "group_decision") (tags := "definition, plan-3.1, P-37")
A set of decisions, the type of Go `PossibleDecisions()` (`sets.Set[Decision]`).
:::

:::definition "decision_set_has" (lean := "K8sAuthz.DecisionSet.has") (parent := "group_decision") (tags := "definition")
Membership of a decision in a set.
:::

:::definition "decision_set_singleton" (lean := "K8sAuthz.DecisionSet.singleton") (parent := "group_decision") (tags := "definition")
The set with one decision.
:::

:::definition "decision_set_union" (lean := "K8sAuthz.DecisionSet.union") (parent := "group_decision") (tags := "definition")
Union of two sets of decisions.
:::

:::definition "decision_set_empty" (lean := "K8sAuthz.DecisionSet.empty") (parent := "group_decision") (tags := "definition")
The empty set of decisions.
:::

:::definition "decision_set_the_only" (lean := "K8sAuthz.DecisionSet.theOnly") (parent := "group_decision") (tags := "definition")
The single member of a one-element set.
:::

:::definition "condition_evaluation_result" (lean := "K8sAuthz.ConditionEvaluationResult") (parent := "group_decision") (tags := "definition, plan-3.1, P-19")
Go `ConditionEvaluationResult` (`evaluate.go:38-45`), four variants: the condition evaluated to true or to false, evaluating it failed, or it cannot be evaluated here.
:::

:::definition "condition_evaluation_result_is_true" (lean := "K8sAuthz.ConditionEvaluationResult.isTrue") (parent := "group_decision") (tags := "definition")
The result is `true`.
:::

:::definition "condition_evaluation_result_is_error" (lean := "K8sAuthz.ConditionEvaluationResult.isError") (parent := "group_decision") (tags := "definition")
The result is `error`.
:::

:::definition "condition_evaluation_result_is_unevaluatable" (lean := "K8sAuthz.ConditionEvaluationResult.isUnevaluatable") (parent := "group_decision") (tags := "definition")
The result is `unevaluatable`.
:::

:::definition "boolean_or_error" (lean := "K8sAuthz.BooleanOrError") (parent := "group_decision") (tags := "definition, plan-3.1, P-19")
What Go `EvaluateConditionFunc` (`interfaces.go:299`) returns, `(bool, error)`: three variants. It cannot answer "unevaluatable".
:::

:::definition "boolean_or_error_is_true" (lean := "K8sAuthz.BooleanOrError.isTrue") (parent := "group_decision") (tags := "definition")
The result is `true`.
:::

:::definition "boolean_or_error_is_error" (lean := "K8sAuthz.BooleanOrError.isError") (parent := "group_decision") (tags := "definition")
The result is `error`.
:::

:::definition "boolean_or_error_to_condition_evaluation_result" (lean := "K8sAuthz.BooleanOrError.toConditionEvaluationResult") (parent := "group_decision") (tags := "definition")
Go `ConditionEvaluationResultBoolean` and `ConditionEvaluationResultError` (`evaluate.go:48-67`).
:::

:::definition "condition" (lean := "K8sAuthz.Condition") (parent := "group_conditions_map") (tags := "definition, plan-3.1")
Go `Condition` (`interfaces.go:262-296`) as data. `evaluate` is Go `Condition.Evaluate`: a condition can carry a function for ready evaluation; `none` when it cannot evaluate itself, for example after it was serialized.
:::

:::definition "condition_self_evaluate" (lean := "K8sAuthz.Condition.selfEvaluate") (parent := "group_conditions_map") (tags := "definition")
Go `GenericCondition.Evaluate` (`conditionsmap.go:249`): unevaluatable without a function.
:::

:::definition "conditions_map" (lean := "K8sAuthz.ConditionsMap") (parent := "group_conditions_map") (tags := "definition, plan-3.1")
Go `ConditionsMap` (`conditionsmap.go:34-47`).
:::

:::definition "conditions_map_all" (lean := "K8sAuthz.ConditionsMap.all") (parent := "group_conditions_map") (tags := "definition")
All conditions, in evaluation order.
:::

:::definition "conditions_map_possible_decisions" (lean := "K8sAuthz.ConditionsMap.possibleDecisions") (parent := "group_conditions_map") (tags := "definition, plan-3.1, P-37")
Go `ConditionsMap.PossibleDecisions` (`conditionsmap.go:103-112`): NoOpinion always, Allow if there is an Allow condition, Deny if there is a Deny condition.
:::

:::definition "conditions_map_failure_decision" (lean := "K8sAuthz.ConditionsMap.failureDecision") (parent := "group_conditions_map") (tags := "definition, plan-3.1, P-6")
Go `ConditionsMap.FailureDecision` (`conditionsmap.go:50-56`).
:::

:::definition "conditions_map_well_formed" (lean := "K8sAuthz.ConditionsMap.wellFormed") (parent := "group_conditions_map") (tags := "definition, plan-3.1, P-4")
What the Go constructor `ConditionsAwareDecisionConditionsMap` guarantees about the shape of a map it returns: it is not NoOpinion-only (`conditionsmap.go:170-175`). Limits and validation of the conditions are not modelled.
:::

:::definition "conditions_map_evaluate" (lean := "K8sAuthz.ConditionsMap.evaluate") (parent := "group_conditions_map") (tags := "definition, plan-3.1, P-19, P-28")
The meaning of a map under what its issuer says about each condition. Go `ConditionsMap.Evaluate` (`evaluate.go:102`), the decision: Deny > NoOpinion > Allow, and within one effect true > error > false. A Deny condition that is true or fails to evaluate denies; otherwise a NoOpinion condition that is true or fails gives NoOpinion; otherwise a true Allow condition allows; otherwise NoOpinion.
:::

:::definition "conditions_map_evaluate_error_count" (lean := "K8sAuthz.ConditionsMap.evaluateErrorCount") (parent := "group_conditions_map") (tags := "definition")
The number of errors `ConditionsMap.Evaluate` reports next to its decision: the errors of the effect that decided, and none when that effect had a true condition (`evaluate.go:134-191`).
:::

:::definition "conditions_map_refines" (lean := "K8sAuthz.ConditionsMap.Refines") (parent := "group_conditions_map") (tags := "definition, plan-3.1, P-25, P-27, P-28")
`refined` is a correct partial evaluation of `m` under `evaluateConditionFn`: no condition was added, it is still a well-formed map, and it means the same.
:::

:::theorem "conditions_map_evaluate_mem_possible_decisions" (lean := "K8sAuthz.ConditionsMap.EvaluateMemPossibleDecisions, K8sAuthz.ConditionsMap.evaluate_mem_possibleDecisions") (parent := "group_conditions_map") (tags := "proved, statement, P-37")
The meaning of a map is one of its possible decisions.
:::

:::theorem "conditions_map_refines_refl" (lean := "K8sAuthz.ConditionsMap.RefinesRefl, K8sAuthz.ConditionsMap.refines_refl") (parent := "group_conditions_map") (tags := "proved, statement")
A map is a refinement of itself, if it is well-formed.
:::

:::definition "conditions_aware_decision" (lean := "K8sAuthz.ConditionsAwareDecision") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1")
Go `ConditionsAwareDecision` (`conditions.go:60-68`).
:::

:::definition "names_are_valid" (lean := "K8sAuthz.namesAreValid") (parent := "group_conditions_aware_decision") (tags := "definition, hypothesis-of-union, P-34, P-42, P-46")
What the Go builder checks about the authorizer names of a union (`conditionsunion.go`, `Add`): none is empty and no two are equal. The DNS-1123 format check is not modelled.
:::

:::definition "conditions_aware_decision_is_unconditional" (lean := "K8sAuthz.ConditionsAwareDecision.isUnconditional") (parent := "group_conditions_aware_decision") (tags := "definition")
Go `IsUnconditional` (`conditions.go:154`).
:::

:::definition "conditions_aware_decision_of_conditions_map" (lean := "K8sAuthz.ConditionsAwareDecision.ofConditionsMap") (parent := "group_conditions_aware_decision") (tags := "definition")
Go `ConditionsAwareDecisionConditionsMap` (`conditionsmap.go:138`), the shape of its result: a map without Deny and without Allow conditions is an unconditional NoOpinion.
:::

:::definition "conditions_aware_decision_possible_decisions" (lean := "K8sAuthz.ConditionsAwareDecision.possibleDecisions") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-37")
Go `PossibleDecisions` (`conditions.go:204-217`, union: `conditionsunion.go:116-129`). A union can give what its children can give, and NoOpinion only if no child contains an unconditional Allow or Deny.
:::

:::definition "conditions_aware_decision_children_possible_decisions" (lean := "K8sAuthz.ConditionsAwareDecision.childrenPossibleDecisions") (parent := "group_conditions_aware_decision") (tags := "definition")
The union of the children's possible decisions (Go `subDecisionsPossibleDecisions`).
:::

:::definition "conditions_aware_decision_contains_unconditional_allow_or_deny" (lean := "K8sAuthz.ConditionsAwareDecision.containsUnconditionalAllowOrDeny") (parent := "group_conditions_aware_decision") (tags := "definition")
Go `ContainsUnconditionalAllowOrDeny` (`conditions.go:233`).
:::

:::definition "conditions_aware_decision_children_contain_unconditional_allow_or_deny" (lean := "K8sAuthz.ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny") (parent := "group_conditions_aware_decision") (tags := "definition")
Some child of a union contains an unconditional Allow or Deny (the list half of the mutual definition).
:::

:::definition "conditions_aware_decision_failure_decision" (lean := "K8sAuthz.ConditionsAwareDecision.failureDecision") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-6")
Go `FailureDecision` (`conditions.go:224`): what a conditional decision becomes when it cannot be evaluated. Deny if Deny is possible, otherwise NoOpinion.
:::

:::definition "conditions_aware_decision_fold_down" (lean := "K8sAuthz.ConditionsAwareDecision.foldDown") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-41")
What a caller that does not understand conditions gets: the decision itself if it is unconditional, otherwise the failure decision.
:::

:::definition "conditions_aware_decision_well_formed" (lean := "K8sAuthz.ConditionsAwareDecision.wellFormed") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-4, P-6")
The shape the Go constructors guarantee: a map is not NoOpinion-only, the names of a union are valid, and every child is well-formed.
:::

:::definition "conditions_aware_decision_children_well_formed" (lean := "K8sAuthz.ConditionsAwareDecision.childrenWellFormed") (parent := "group_conditions_aware_decision") (tags := "definition")
Every child of a union is well-formed (the list half of the mutual definition).
:::

:::definition "conditions_aware_decision_good" (lean := "K8sAuthz.ConditionsAwareDecision.good") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-44")
Well-formed, and for a conditional decision the failure decision is one of the possible decisions. A union of an unconditional Allow alone is well-formed but not good: only Allow is possible, and its failure decision is NoOpinion. The builder never returns it.
:::

:::definition "conditions_aware_decision_add_until_unconditional_allow_or_deny" (lean := "K8sAuthz.ConditionsAwareDecision.addUntilUnconditionalAllowOrDeny") (parent := "group_conditions_aware_decision") (tags := "definition")
Go `ConditionsAwareDecisionUnion.Add` applied to a list of children (`conditionsunion.go`): children after the first one that contains an unconditional Allow or Deny are not added.
:::

:::definition "conditions_aware_decision_build_union" (lean := "K8sAuthz.ConditionsAwareDecision.buildUnion") (parent := "group_conditions_aware_decision") (tags := "definition, plan-3.1, P-33, P-36")
Go `ConditionsAwareDecisionUnion.ToDecision` (`conditionsunion.go`) for the children that were added: invalid names fail closed; a union with a single possible decision is that unconditional decision; otherwise it is the union.
:::

:::theorem "conditions_aware_decision_failure_decision_ne_allow" (lean := "K8sAuthz.ConditionsAwareDecision.FailureDecisionNeAllow, K8sAuthz.ConditionsAwareDecision.failureDecision_ne_allow") (parent := "group_conditions_aware_decision") (tags := "proved, statement")
The failure decision is never Allow.
:::

:::theorem "conditions_aware_decision_possible_decisions_of_contains_unconditional_allow_or_deny" (lean := "K8sAuthz.ConditionsAwareDecision.PossibleDecisionsOfContainsUnconditionalAllowOrDeny, K8sAuthz.ConditionsAwareDecision.possibleDecisions_of_containsUnconditionalAllowOrDeny") (parent := "group_conditions_aware_decision") (tags := "proved, statement")
A decision that contains an unconditional Allow or Deny cannot give NoOpinion, and can give Allow or Deny.
:::

:::theorem "conditions_aware_decision_good_build_union" (lean := "K8sAuthz.ConditionsAwareDecision.GoodBuildUnion, K8sAuthz.ConditionsAwareDecision.good_buildUnion") (parent := "group_conditions_aware_decision") (tags := "proved, statement, P-44")
The builder returns a good decision when the names are valid and every child is well-formed.
:::

:::theorem "conditions_aware_decision_fold_down_build_union" (lean := "K8sAuthz.ConditionsAwareDecision.FoldDownBuildUnion, K8sAuthz.ConditionsAwareDecision.foldDown_buildUnion") (parent := "group_conditions_aware_decision") (tags := "proved, statement, P-41")
What a caller that does not understand conditions gets from a built union: Deny if Deny is possible, otherwise NoOpinion if NoOpinion is possible, otherwise Allow.
:::

:::definition "conditions_map_partially_evaluate_with_error_count" (lean := "K8sAuthz.ConditionsMap.partiallyEvaluateWithErrorCount") (parent := "group_evaluate") (tags := "definition")
Go `partiallyEvaluateConditionsMapInternal` (`evaluate.go:121`): the decision, and the number of errors reported next to an unconditional result. Deny > NoOpinion > Allow. For Deny and NoOpinion conditions: true > error > unevaluatable > false, so an error decides at once. For Allow conditions: true > unevaluatable > error > false. A map is returned when the deciding effect still has unevaluatable conditions: it keeps those (and, for Allow, the errored ones) and the lists of the later effects.
:::

:::definition "conditions_map_partially_evaluate" (lean := "K8sAuthz.ConditionsMap.partiallyEvaluate") (parent := "group_evaluate") (tags := "definition, plan-3.1, A-3, P-25, P-27, GO-1")
The decision of `partiallyEvaluateWithErrorCount`.
:::

:::definition "conditions_map_error_count_after_partial_evaluation" (lean := "K8sAuthz.ConditionsMap.errorCountAfterPartialEvaluation") (parent := "group_evaluate") (tags := "definition")
The number of errors reported in the end, when what partial evaluation left is evaluated with `evaluateConditionFn`.
:::

:::definition "agrees_on" (lean := "K8sAuthz.AgreesOn") (parent := "group_evaluate") (tags := "definition")
`maybeEvaluateConditionFunc` agrees with `evaluateConditionFn` on a condition: its answer is unevaluatable, or it is the answer `evaluateConditionFn` gives.
:::

:::definition "effective_result" (lean := "K8sAuthz.effectiveResult") (parent := "group_evaluate") (tags := "definition")
Go `evalCond` (`evaluate.go:122-131`), with an `evaluateConditionFn`: the condition's own evaluate function first, `evaluateConditionFn` only when that is unevaluatable.
:::

:::definition "conditions_aware_decision_partially_evaluate" (lean := "K8sAuthz.ConditionsAwareDecision.partiallyEvaluate") (parent := "group_evaluate") (tags := "definition, plan-3.1, A-3, P-25, P-27")
Go `PartiallyEvaluateConditionsAwareDecision` (`evaluate.go:235-282`): one function for every map of the decision. Maps are evaluated in place. A union is rebuilt child by child: stop after a child that contains an unconditional Allow or Deny; after the first child that stays conditional, the remaining children are added unevaluated.
:::

:::definition "conditions_aware_decision_partially_evaluate_children" (lean := "K8sAuthz.ConditionsAwareDecision.partiallyEvaluateChildren") (parent := "group_evaluate") (tags := "definition")
Partial evaluation of the children of a union, in order: stop at the first child that contains an unconditional Allow or Deny, drop nothing before it, and keep the unevaluated rest once a child stays conditional.
:::

:::theorem "conditions_map_partially_evaluate_refines" (lean := "K8sAuthz.ConditionsMap.PartiallyEvaluateRefines, K8sAuthz.ConditionsMap.partiallyEvaluate_refines") (parent := "group_evaluate") (tags := "proved, statement, A-3, P-25, P-27")
Partial evaluation of a map is a refinement. If the function agrees, wherever it answers, with what the issuer says about the map's conditions, the result is the map's meaning, or a refinement of the map. No premise about errors.
:::

:::theorem "conditions_map_partially_evaluate_decides_early" (lean := "K8sAuthz.ConditionsMap.PartiallyEvaluateDecidesEarly, K8sAuthz.ConditionsMap.partiallyEvaluate_decides_early") (parent := "group_evaluate") (tags := "proved, statement, A-3, P-20")
Partial evaluation decides early. A true or errored Deny condition gives an unconditional Deny at once, whatever is still unevaluatable. So does a true or errored NoOpinion condition once every Deny condition is false, and a true Allow condition once every Deny and NoOpinion condition is false.
:::

:::theorem "conditions_map_partially_evaluate_does_not_preserve_error_count" (lean := "K8sAuthz.ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount, K8sAuthz.ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount") (parent := "group_evaluate") (tags := "negative, statement, A-3")
Partial evaluation does not always preserve the number of reported errors: the price of deciding early. There are a map, a function and what the issuer says, agreeing wherever the function answers, such that both orders give the same decision but a different error count. The witness has NoOpinion conditions `n1, n2`: `n1` fails, `n2` is true but unevaluatable for the function. Full evaluation reports no error (true beats error); partial evaluation decides on the error and reports one.
:::

:::theorem "conditions_map_partially_evaluate_boolean_or_error" (lean := "K8sAuthz.ConditionsMap.PartiallyEvaluateBooleanOrError, K8sAuthz.ConditionsMap.partiallyEvaluate_booleanOrError") (parent := "group_evaluate") (tags := "proved, statement, A-3, P-19")
A three-variant function leaves nothing conditional: with a function that cannot answer unevaluatable (Go `EvaluateConditionFunc`), partial evaluation returns the map's meaning. This is why Go `ConditionsMap.Evaluate` can return a plain `Decision`.
:::

:::definition "world" (lean := "K8sAuthz.World") (parent := "group_authorizer") (tags := "definition, plan-3.1, P-K9")
An instance: what an authorizer sees when it authorizes (`Attributes`), what conditions are evaluated against later (`ConditionsData`), and when the two describe the same request.
:::

:::definition "authorizer" (lean := "K8sAuthz.Authorizer") (parent := "group_authorizer") (tags := "definition, plan-3.1")
Go `authorizer.Authorizer` (`interfaces.go:103-124`), and `interpretation`. `interpretation` is what this authorizer means by a condition of a `ConditionsMap` it issues, with the data applied: Go `evaluateConditionFn EvaluateConditionFunc`. It is `none` for an authorizer that issues no `ConditionsMap` of its own, such as a union. An authorizer has no name: names belong to the union (`union.NamedAuthorizer`).
:::

:::definition "refinements" (lean := "K8sAuthz.Refinements") (parent := "group_authorizer") (tags := "definition")
The refined forms of its own decision, for given attributes and data, that an authorizer has to evaluate correctly.
:::

:::definition "sound" (lean := "K8sAuthz.Sound") (parent := "group_authorizer") (tags := "definition, plan-3.1, P-4, P-6, P-10, P-20, P-44, P-49, P-52, P-84, P-K1")
`Sound full refinements A`: on every consistent request, `A` is never more permissive than `full` and never loses a Deny of `full`. It may be stricter, for example when a remote call fails and it fails closed.
:::

:::definition "lawful" (lean := "K8sAuthz.Lawful") (parent := "group_authorizer") (tags := "definition, plan-3.1, P-4, P-10, P-27, P-37, P-41, P-K9")
`Lawful Domain full refinements A`: `Sound`, and exact on `Domain`.
:::

:::theorem "lawful_of_empty_consistent" (lean := "K8sAuthz.LawfulOfEmptyConsistent, K8sAuthz.lawful_of_empty_consistent") (parent := "group_authorizer") (tags := "proved, statement, A-8, vacuity-guard")
Vacuity guard: if no request is consistent, the semantic clauses hold for every authorizer. So `Consistent` must be shown non-empty on real requests (`K8sAuthz.Spec.Hypotheses`).
:::

:::theorem "lawful_of_issued_only" (lean := "K8sAuthz.LawfulOfIssuedOnly, K8sAuthz.lawful_of_issued_only") (parent := "group_authorizer") (tags := "proved, statement, plan-3.1")
`refinements` is part of the claim. `Lawful` for a set of refinements implies `Lawful` for the issued decision alone, so the predicate says nothing about a refinement that is left out. What it says about a partially evaluated decision depends on `PartialEvaluationSafe` for the same set (`PartialEvaluationExact`).
:::

:::definition "guarded" (lean := "K8sAuthz.Guarded") (parent := "group_authorizer") (tags := "definition, plan-3.1, P-44, P-52, P-66")
`Guarded A`: `evaluateConditions` stays inside the possible decisions of its input and fails closed on an unconditional input.
:::

:::definition "guard" (lean := "K8sAuthz.guard") (parent := "group_authorizer") (tags := "definition, plan-3.1, A-2")
The clamp the union applies to a member's evaluation (`union.go:163-164`): a result outside the possible decisions becomes the failure decision. The enforcer has its own clamp, which returns Deny instead of the failure decision (`conditionsenforcer.go:145-153`); for whether a request is served the two are the same, since neither result is Allow.
:::

:::theorem "guard_guarded" (lean := "K8sAuthz.GuardGuarded, K8sAuthz.guard_guarded") (parent := "group_authorizer") (tags := "proved, statement, A-2, P-44, P-52")
`guard A` is `Guarded`, for every `A`.
:::

:::theorem "guard_inert" (lean := "K8sAuthz.GuardInert, K8sAuthz.guard_inert") (parent := "group_authorizer") (tags := "proved, statement, A-2")
On a refinement of a lawful authorizer, in its domain, the guard changes nothing.
:::

:::theorem "guard_sound" (lean := "K8sAuthz.GuardSound, K8sAuthz.guard_sound") (parent := "group_authorizer") (tags := "proved, statement, A-2, P-44")
The guard preserves `Sound`.
:::

:::theorem "guard_lawful" (lean := "K8sAuthz.GuardLawful, K8sAuthz.guard_lawful") (parent := "group_authorizer") (tags := "proved, statement, A-2")
The guard preserves `Lawful`.
:::

:::definition "partial_evaluation_safe" (lean := "K8sAuthz.PartialEvaluationSafe") (parent := "group_authorizer") (tags := "definition, plan-3.1, A-3")
Partially evaluating the authorizer's decision with `maybeEvaluateConditionFunc` gives a refinement it accepts, so it is safe to hand the result back to its `evaluateConditions`.
:::

:::theorem "partial_evaluation_exact" (lean := "K8sAuthz.PartialEvaluationExact, K8sAuthz.partialEvaluation_exact") (parent := "group_authorizer") (tags := "proved, statement, A-3, P-25, P-27")
Evaluating a partially evaluated decision gives `full`. For a `Lawful` authorizer and a function that is safe for the same refinements, in the domain: if partial evaluation leaves an unconditional decision it is `full`, and otherwise the authorizer evaluates what is left to `full`.
:::

:::theorem "partial_evaluation_allow_sound" (lean := "K8sAuthz.PartialEvaluationAllowSound, K8sAuthz.partialEvaluation_allowSound") (parent := "group_authorizer") (tags := "proved, statement, A-3, P-25, P-44")
A partially evaluated decision allows only what `full` allows, for a `Sound` authorizer and a function that is safe for the same refinements, on every consistent request.
:::

:::definition "plain_refinements" (lean := "K8sAuthz.plainRefinements") (parent := "group_authorizer") (tags := "definition")
The refinements of an authorizer that defines its own conditions. They come from its interpretation, and only for a `ConditionsMap`: the map's meaning, and every refinement of the map. An unconditional decision has only itself. A union decision has none: its meaning comes from the authorizers that issued its children, not from this authorizer.
:::

:::theorem "lawful_of_plain" (lean := "K8sAuthz.LawfulOfPlain, K8sAuthz.lawful_of_plain") (parent := "group_authorizer") (tags := "proved, statement")
Recipe for an authorizer that defines its own conditions. It is `Lawful`, with the refinements its interpretation gives, if: its decisions are good and never a union; `authorize` is the folded-down decision; an unconditional decision is `full`; a map means `full` under its interpretation; and it evaluates a map by folding it under its interpretation.
:::

:::theorem "conditions_map_means_fold" (lean := "K8sAuthz.ConditionsMapMeansFold, K8sAuthz.conditionsMap_means_fold") (parent := "group_authorizer") (tags := "proved, statement, P-19, P-28")
A `ConditionsMap` means the fold under its issuer's interpretation. For a lawful authorizer that defines its own conditions, `full` on a map decision is `ConditionsMap.evaluate` under the authorizer's interpretation.
:::

:::definition "agrees_with_interpretation" (lean := "K8sAuthz.AgreesWithInterpretation") (parent := "group_authorizer") (tags := "definition")
`maybeEvaluateConditionFunc` agrees with the authorizer's interpretation on the conditions of every `ConditionsMap` the authorizer issues: wherever it answers, it answers what the authorizer means.
:::

:::definition "self_evaluation_agrees" (lean := "K8sAuthz.SelfEvaluationAgrees") (parent := "group_authorizer") (tags := "definition")
The law for a condition's own evaluate function: a condition the authorizer returns may supply one, and if it does, the function matches the authorizer's interpretation.
:::

:::theorem "plain_partial_evaluation_safe" (lean := "K8sAuthz.PlainPartialEvaluationSafe, K8sAuthz.plain_partialEvaluationSafe") (parent := "group_authorizer") (tags := "proved, statement, A-3, P-25, P-27")
Partial evaluation with a function that agrees with the interpretation is safe, for an authorizer that defines its own conditions.
:::

:::theorem "effective_result_eq_interpretation" (lean := "K8sAuthz.EffectiveResultIsInterpretation, K8sAuthz.effectiveResult_eq_interpretation") (parent := "group_authorizer") (tags := "proved, statement")
Self-evaluation cannot change an outcome. If a condition's own evaluate function agrees with what the issuer means, Go's "condition first, function second" evaluation of the condition is what the issuer means.
:::
