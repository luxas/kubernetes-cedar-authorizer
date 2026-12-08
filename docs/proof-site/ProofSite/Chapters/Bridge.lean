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

Sources: `lean/K8sAuthz/Bridge.lean` and `BridgePeval.lean`. `Bridge` instantiates the spec core with `M := authorizer.ConditionsMap` and translates the mirror's `ConditionsAwareDecision` into the spec's `CAD`. Reason and error strings are dropped, names are kept (see the hypotheses chapter, node gap_error_text). The bridge does **not** show that the mirror's union, webhook or enforcer equal the spec's (node gap_mirror_equiv).

:::group "g_bridge"
Translation `toCAD` and the facts that carry mirror properties to the spec.
:::

:::group "g_peval"
A-3: the mirror's partial evaluator is a refinement step sequence.
:::

:::definition "br_cm" (lean := "K8sAuthz.Bridge.CM") (parent := "g_bridge") (tags := "definition, bridge")
The condition-map type of the mirror, used as the spec's `M`.
:::

:::definition "br_todec" (lean := "K8sAuthz.Bridge.toDec") (parent := "g_bridge") (tags := "definition, bridge")
Mirror `Decision` to spec `Dec`.
:::

:::definition "br_tods" (lean := "K8sAuthz.Bridge.toDS") (parent := "g_bridge") (tags := "definition, bridge")
Mirror `DecisionSet` to spec `DS`.
:::

:::definition "br_tocad" (lean := "K8sAuthz.Bridge.toCAD") (parent := "g_bridge") (tags := "definition, bridge")
Mirror `ConditionsAwareDecision` to spec `CAD`: reasons and errors dropped, union names kept. Uses {uses "cad"}[].
:::

:::definition "br_tocadlist" (lean := "K8sAuthz.Bridge.toCADList") (parent := "g_bridge") (tags := "definition, bridge")
Mirror union members to the spec's cons-list.
:::

:::theorem "br_pd_cua" (lean := "K8sAuthz.Bridge.pd_cua_toCAD") (parent := "g_bridge") (tags := "bridged, S1, P-37, P-4")
The spec's `pd` and `cua` are the mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny`, for every decision.
:::

:::theorem "br_fd" (lean := "K8sAuthz.Bridge.FD_toCAD") (parent := "g_bridge") (tags := "bridged, P-6")
The spec's `FD` is the mirror's `FailureDecision`.
:::

:::theorem "br_isun" (lean := "K8sAuthz.Bridge.isUn_toCAD") (parent := "g_bridge") (tags := "bridged, P-4")
The spec's `isUn` is the mirror's `IsUnconditional`.
:::

:::theorem "br_wf" (lean := "K8sAuthz.Bridge.wf_toCAD") (parent := "g_bridge") (tags := "bridged, S1, P-4")
Mirror `WF` gives the spec's `wf`.
:::

:::theorem "br_good" (lean := "K8sAuthz.Bridge.good_toCAD") (parent := "g_bridge") (tags := "bridged, S1, P-6, P-44")
Mirror `WF` gives the spec's `good` (uses P-6: `FD ∈ PD` for WF non-Allow decisions).
:::

:::definition "br_maporacle" (lean := "K8sAuthz.Bridge.mapOracle") (parent := "g_bridge") (tags := "definition, bridge")
The oracle on condition maps induced by an oracle on conditions.
:::

:::theorem "br_sem" (lean := "K8sAuthz.Bridge.sem_toCAD") (parent := "g_bridge") (tags := "bridged, L3, P-37, P-28")
The spec's reference fold `sem` is the mirror's `refSem` for a total oracle.
:::

:::theorem "br_pmap" (lean := "K8sAuthz.Bridge.pmap_refines") (parent := "g_peval") (tags := "bridged, A-3, P-25, P-27")
A-3 for a map: the mirror's `pmap` is one `resolve` or `shrink` step of the spec.
:::

:::theorem "br_peval" (lean := "K8sAuthz.Bridge.peval_is_refinement") (parent := "g_peval") (tags := "bridged, A-3, P-25, P-27, P-28, P-31, P-37")
**A-3.** For a WF decision `d`, a total oracle `o` and a partial oracle `p ⊑ o` that returns no errors, the mirror's `peval d p` is a refinement of `d` in the spec's sense. The no-error and WF premises cannot be dropped (mirror counterexamples {uses "m_authorizer_p_27_counterexample"}[], {uses "m_authorizer_p_25_needs_wf"}[]). Uses {uses "refines_sem"}[].
:::

:::theorem "br_head_lift" (lean := "K8sAuthz.Bridge.head_lift") (parent := "g_peval") (tags := "proved, bridge")
A step sequence on a union head lifts to the whole union.
:::

:::theorem "br_tail_lift" (lean := "K8sAuthz.Bridge.tail_lift") (parent := "g_peval") (tags := "proved, bridge")
A step sequence on a union tail lifts to the whole union.
:::

:::theorem "br_prefix_lift" (lean := "K8sAuthz.Bridge.prefix_lift") (parent := "g_peval") (tags := "proved, bridge")
A step sequence lifts through a prefix of already-evaluated union members.
:::

:::theorem "br_loop_steps" (lean := "K8sAuthz.Bridge.loop_steps") (parent := "g_peval") (tags := "proved, A-3")
The mirror's union evaluation loop is a sequence of spec steps.
:::

:::theorem "br_trunc_steps" (lean := "K8sAuthz.Bridge.trunc_steps") (parent := "g_peval") (tags := "proved, A-3")
Truncating a union after the first unconditional Allow or Deny is a sequence of steps.
:::

