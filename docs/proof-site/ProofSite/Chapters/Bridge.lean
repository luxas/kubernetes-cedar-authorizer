import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
import authorizer.evaluate_properties
-- earlier chapters are imported so that dependencies on their nodes are inferred too
import ProofSite.Chapters.Interface

open Verso.Genre
open Verso.Genre.Manual
open Informal

-- Dependencies between nodes are inferred from the real Lean terms (statement type and proof
-- body), not hand-written.
set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true


#doc (Manual) "Layer 3: bridge from the spec to the mirror (Bridge, BridgePartialEvaluation)" =>

Sources: `lean/K8sAuthz/Bridge.lean` and `BridgePartialEvaluation.lean`. The bridge translates the mirror's types (the Lean model of the Go code) to the spec's and proves that the mirror's functions translate to the spec's reference functions. Reason and error text are dropped, names are kept (see the hypotheses chapter, node `gap_error_text`). The theorems are equalities of results. Partial evaluation of a well-formed map is equal exactly when the map is not in one case (node `bridge_allow_error_with_unevaluatable`): the Allow conditions are reached, none is true, one errors and another is unevaluatable. There the mirror follows today's Go and differs (finding GO-1, node `bridge_partially_evaluate_diverges_of_allow_error_with_unevaluatable`). For a decision the equality is proved under a sufficient condition. Outside that case the mirror reports an error exactly when the spec counts one. The bridge does not show that the mirror's union handler, webhook or enforcer equal the spec's (node `gap_mirror_equiv`).

:::group "group_bridge"
Translations and the facts that carry mirror properties to the spec.
:::

:::group "group_bridge_partial_evaluation"
A-3 over the mirror: its partial evaluation translates to the spec's, except in the case of finding GO-1.
:::

:::definition "bridge_conditions_map" (lean := "authorizer.ConditionsMap") (parent := "group_bridge") (tags := "definition, bridge, mirror")
The conditions map of the mirror (the Lean model of the Go code), which `toConditionsMap` translates to the spec's `ConditionsMap`.
:::

:::definition "bridge_to_decision" (lean := "K8sAuthz.Bridge.toDecision") (parent := "group_bridge") (tags := "definition")
Mirror `Decision` to spec `Decision`.
:::

:::definition "bridge_to_decision_set" (lean := "K8sAuthz.Bridge.toDecisionSet") (parent := "group_bridge") (tags := "definition")
Mirror `DecisionSet` to spec `DecisionSet`.
:::

:::definition "bridge_to_condition" (lean := "K8sAuthz.Bridge.toCondition") (parent := "group_bridge") (tags := "definition")
A mirror condition as a specification condition: the four strings are copied and the condition has no evaluate function of its own.
:::

:::definition "bridge_from_condition" (lean := "K8sAuthz.Bridge.fromCondition") (parent := "group_bridge") (tags := "definition")
The four strings of a specification condition as a mirror condition.
:::

:::definition "bridge_to_conditions_map" (lean := "K8sAuthz.Bridge.toConditionsMap") (parent := "group_bridge") (tags := "definition")
Mirror `ConditionsMap` to the spec's `ConditionsMap` over the mirror's conditions data.
:::

:::definition "bridge_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.toConditionsAwareDecision") (parent := "group_bridge") (tags := "definition")
Mirror `ConditionsAwareDecision` to the spec's: reason and error text dropped, union names kept.
:::

:::definition "bridge_to_conditions_aware_decision_children" (lean := "K8sAuthz.Bridge.toConditionsAwareDecisionChildren") (parent := "group_bridge") (tags := "definition")
The translation applied to the named children of a union.
:::

:::definition "bridge_to_condition_evaluation_result" (lean := "K8sAuthz.Bridge.toConditionEvaluationResult") (parent := "group_bridge") (tags := "definition")
Mirror `ConditionEvaluationResult` to the spec's.
:::

:::definition "bridge_to_maybe_evaluate_condition_func" (lean := "K8sAuthz.Bridge.toMaybeEvaluateConditionFunc") (parent := "group_bridge") (tags := "definition")
The function the specification's partial evaluation takes, from the mirror's oracle.
:::

:::definition "bridge_to_evaluate_condition_func" (lean := "K8sAuthz.Bridge.toEvaluateConditionFunc") (parent := "group_bridge") (tags := "definition")
The function the specification's full evaluation takes, from a total mirror oracle.
:::

:::theorem "bridge_possible_decisions_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.possibleDecisions_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-4, P-37")
T1. The specification's `possibleDecisions` and `containsUnconditionalAllowOrDeny` of the translation are the mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny`, for every decision.
:::

:::theorem "bridge_failure_decision_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.failureDecision_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-6")
T2. The failure decision of the translation is the translation of the mirror's failure decision.
:::

:::theorem "bridge_is_unconditional_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.isUnconditional_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-4")
T2. The translation is unconditional exactly when the mirror's decision is.
:::

:::theorem "bridge_well_formed_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.wellFormed_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-4")
Mirror `WF` gives the spec's `wellFormed`.
:::

:::theorem "bridge_good_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.good_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-6, P-44")
T3. A well-formed mirror decision translates to a `good` specification decision.
:::

:::theorem "bridge_evaluate_to_conditions_map" (lean := "K8sAuthz.Bridge.evaluate_toConditionsMap") (parent := "group_bridge") (tags := "bridged, P-19, P-28, P-37")
T4. For a total oracle, the decision of the mirror's evaluation of a whole map is the specification's `ConditionsMap.evaluate`.
:::

:::definition "bridge_allow_error_with_unevaluatable" (lean := "K8sAuthz.Bridge.AllowErrorWithUnevaluatable") (parent := "group_bridge_partial_evaluation") (tags := "definition")
The one case in which today's Go and the specification differ (finding GO-1): no Deny or NoOpinion condition is true, errored or unevaluatable, so the Allow conditions are reached; none of them is true; one errors; and one is unevaluatable.
:::

:::theorem "bridge_partially_evaluate_conditions_map_internal_to_conditions_map" (lean := "K8sAuthz.Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3, P-25, P-27")
T5. For a well-formed map and any oracle outside the case `AllowErrorWithUnevaluatable`, the translation of the mirror's `partiallyEvaluateConditionsMapInternal` is the specification's `ConditionsMap.partiallyEvaluate`. Errors of Deny and NoOpinion conditions are covered: both sides decide at once. Inside that case the two differ (`partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`).
:::

:::theorem "bridge_partially_evaluate_diverges_of_allow_error_with_unevaluatable" (lean := "K8sAuthz.Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable") (parent := "group_bridge_partial_evaluation") (tags := "negative, GO-1")
In the case `AllowErrorWithUnevaluatable` the mirror and the specification differ: the mirror decides an unconditional NoOpinion, the specification keeps a conditions map. With T5 this makes the case exact for a well-formed map.
:::

:::theorem "bridge_partially_evaluate_diverges_with_errors" (lean := "K8sAuthz.Bridge.partiallyEvaluate_diverges_with_errors") (parent := "group_bridge_partial_evaluation") (tags := "negative, GO-1")
T7. The recorded divergence from Go (finding GO-1). Take two valid Allow conditions with distinct IDs, `a1` errored and `a2` unevaluatable. The mirror, as Go, decides an unconditional NoOpinion, because the error wins over the unevaluatable condition. The specification keeps a conditions map, since `a2` may still be true. The validity of the two conditions is a hypothesis because the mirror's `IsDomainPrefixedKey` is opaque.
:::

:::theorem "bridge_error_partially_evaluate_conditions_map_internal" (lean := "K8sAuthz.Bridge.error_partiallyEvaluateConditionsMapInternal") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3")
T8. For a well-formed map, the mirror reports an error next to the result of `partiallyEvaluateConditionsMapInternal` exactly when the specification's `ConditionsMap.partiallyEvaluateWithErrorCount` counts at least one, with the same exception as T5. The mirror has no error count: it joins the messages into one optional string (`utilerrors.NewAggregate`), so only the presence of an error is compared.
:::

:::theorem "bridge_partially_evaluate_union_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.partiallyEvaluate_union_toConditionsAwareDecision") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3")
The mirror's rebuilt union, translated, is the specification's `buildUnion` of the evaluated children. The mirror's names are valid and distinct, and the children satisfy the equation.
:::

:::definition "bridge_no_allow_error_with_unevaluatable" (lean := "K8sAuthz.Bridge.NoAllowErrorWithUnevaluatable") (parent := "group_bridge_partial_evaluation") (tags := "definition")
No conditions map inside the decision is in the case `AllowErrorWithUnevaluatable` under `p`. Sufficient for the decision-level equality, not necessary: it also constrains the children of a union that partial evaluation never reaches.
:::

:::theorem "bridge_no_allow_error_with_unevaluatable_of_no_error" (lean := "K8sAuthz.Bridge.noAllowErrorWithUnevaluatable_of_noError") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3")
An oracle that returns no error satisfies `NoAllowErrorWithUnevaluatable` on every decision.
:::

:::theorem "bridge_partially_evaluate_conditions_aware_decision_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3, P-25, P-27, P-28, P-31")
T6. For a well-formed decision, the translation of the mirror's `PartiallyEvaluateConditionsAwareDecision` is the specification's `ConditionsAwareDecision.partiallyEvaluate`, for every oracle under which no map inside the decision is in the case `AllowErrorWithUnevaluatable`.
:::

:::theorem "bridge_partially_evaluate_conditions_aware_decision_to_conditions_aware_decision_of_no_error" (lean := "K8sAuthz.Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision_of_noError") (parent := "group_bridge_partial_evaluation") (tags := "bridged, A-3")
T6 for an oracle that returns no error.
:::
