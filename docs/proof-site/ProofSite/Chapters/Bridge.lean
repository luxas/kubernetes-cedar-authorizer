import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
import authorizer.evaluate_properties

open Verso.Genre
open Verso.Genre.Manual
open Informal

set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

#doc (Manual) "Layer 3: bridge from the spec to the mirror (Bridge, BridgePeval)" =>

Sources: `lean/K8sAuthz/Bridge.lean` and `BridgePartialEvaluation.lean`. `Bridge` instantiates the spec core with `ConditionsMap := authorizer.ConditionsMap` and translates the mirror's `ConditionsAwareDecision` into the spec's `ConditionsAwareDecision`. Reason and error strings are dropped, names are kept (see the hypotheses chapter, node gap_error_text). The bridge does **not** show that the mirror's union, webhook or enforcer equal the spec's (node gap_mirror_equiv).

:::group "group_bridge"
Translation `toConditionsAwareDecision` and the facts that carry mirror properties to the spec.
:::

:::group "group_partially_evaluate_conditions_aware_decision"
A-3: the mirror's partial evaluator is a refinement step sequence.
:::

:::definition "bridge_conditions_map" (lean := "authorizer.ConditionsMap") (parent := "group_bridge") (tags := "definition, bridge")
The condition-map type of the mirror, used as the spec's `ConditionsMap`.
:::

:::definition "bridge_to_decision" (lean := "K8sAuthz.Bridge.toDecision") (parent := "group_bridge") (tags := "definition, bridge")
Mirror `Decision` to spec `Decision`.
:::

:::definition "bridge_to_decision_set" (lean := "K8sAuthz.Bridge.toDecisionSet") (parent := "group_bridge") (tags := "definition, bridge")
Mirror `DecisionSet` to spec `DecisionSet`.
:::

:::definition "bridge_to_conditions_aware_decision" (lean := "K8sAuthz.Bridge.toConditionsAwareDecision") (parent := "group_bridge") (tags := "definition, bridge")
Mirror `ConditionsAwareDecision` to spec `ConditionsAwareDecision`: reasons and errors dropped, union names kept. Uses {uses "conditions_aware_decision"}[].
:::

:::definition "bridge_to_conditions_aware_decision_list" (lean := "K8sAuthz.Bridge.toConditionsAwareDecisionList") (parent := "group_bridge") (tags := "definition, bridge")
Mirror union members to the spec's cons-list.
:::

:::theorem "bridge_possible_decisions_contains_unconditional_allow_or_deny" (lean := "K8sAuthz.Bridge.info_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, S1, P-37, P-4")
The spec's `possibleDecisions` and `containsUnconditionalAllowOrDeny` are the mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny`, for every decision.
:::

:::theorem "bridge_failure_decision" (lean := "K8sAuthz.Bridge.failureDecision_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-6")
The spec's `failureDecision` is the mirror's `FailureDecision`.
:::

:::theorem "bridge_is_unconditional" (lean := "K8sAuthz.Bridge.isUnconditional_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, P-4")
The spec's `isUnconditional` is the mirror's `IsUnconditional`.
:::

:::theorem "bridge_well_formed" (lean := "K8sAuthz.Bridge.wellFormed_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, S1, P-4")
Mirror `WF` gives the spec's `wellFormed`.
:::

:::theorem "bridge_good" (lean := "K8sAuthz.Bridge.good_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, S1, P-6, P-44")
Mirror `WF` gives the spec's `good` (uses P-6: `failureDecision ∈ PossibleDecisions` for wellFormed non-Allow decisions).
:::

:::definition "bridge_maporacle" (lean := "K8sAuthz.Bridge.mapOracle") (parent := "group_bridge") (tags := "definition, bridge")
The oracle on condition maps induced by an oracle on conditions.
:::

:::theorem "bridge_reference_semantics" (lean := "K8sAuthz.Bridge.referenceSemantics_toConditionsAwareDecision") (parent := "group_bridge") (tags := "bridged, L3, P-37, P-28")
The spec's reference fold `referenceSemantics` is the mirror's `refSem` for a total oracle.
:::

:::theorem "bridge_partially_evaluate_conditions_map_internal" (lean := "K8sAuthz.Bridge.partiallyEvaluateConditionsMapInternal_refines") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "bridged, A-3, P-25, P-27")
A-3 for a map: the mirror's `partiallyEvaluateConditionsMapInternal` is one `resolve` or `shrink` step of the spec.
:::

:::theorem "bridge_partially_evaluate_conditions_aware_decision" (lean := "K8sAuthz.Bridge.partiallyEvaluateConditionsAwareDecision_is_refinement") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "bridged, A-3, P-25, P-27, P-28, P-31, P-37")
**A-3.** For a wellFormed decision `d`, a total oracle `o` and a partial oracle `p ⊑ o` that returns no errors, the mirror's `partiallyEvaluateConditionsAwareDecision d p` is a refinement of `d` in the spec's sense. The no-error and wellFormed premises cannot be dropped (mirror counterexamples {uses "m_authorizer_p_27_counterexample"}[], {uses "m_authorizer_p_25_needs_wf"}[]). Uses {uses "refines_reference_semantics"}[].
:::

:::theorem "bridge_head_lift" (lean := "K8sAuthz.Bridge.head_lift") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "proved, bridge")
A step sequence on a union head lifts to the whole union.
:::

:::theorem "bridge_tail_lift" (lean := "K8sAuthz.Bridge.tail_lift") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "proved, bridge")
A step sequence on a union tail lifts to the whole union.
:::

:::theorem "bridge_prefix_lift" (lean := "K8sAuthz.Bridge.prefix_lift") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "proved, bridge")
A step sequence lifts through a prefix of already-evaluated union members.
:::

:::theorem "bridge_loop_steps" (lean := "K8sAuthz.Bridge.loop_steps") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "proved, A-3")
The mirror's union evaluation loop is a sequence of spec steps.
:::

:::theorem "bridge_truncate_steps" (lean := "K8sAuthz.Bridge.truncate_steps") (parent := "group_partially_evaluate_conditions_aware_decision") (tags := "proved, A-3")
Truncating a union after the first unconditional Allow or Deny is a sequence of steps.
:::

