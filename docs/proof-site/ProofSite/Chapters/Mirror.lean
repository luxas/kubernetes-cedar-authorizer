import Verso
import VersoManual
import VersoBlueprint
import authorizer.evaluate_properties
import authorizer.conditions_properties
import authorizer.conditionsunion_properties
import authorizer.evaluate_internal_properties
import union.union_properties
import webhook.webhook_properties
import conditionsenforcer.conditionsenforcer_properties
import encoding.encoding_properties
import cel.authorization_conditions_properties
import filters.featuregate

open Verso.Genre
open Verso.Genre.Manual
open Informal

set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

#doc (Manual) "Layer 4: the mirror (lean/mirror)" =>

`lean/mirror` is a vendored, hand-written Lean model of the Go code in the Kubernetes review branch
(`impl-conditional-authz-review`, commit `2ee49d340c9`; see `lean/mirror/UPSTREAM`, `STATUS.md`,
`ADAPTATIONS.md`). Its theorems are named after the KEP properties they prove (`P_n_...`).
Only the headline ones are nodes here; `facts.html` lists the coverage (which of the mirror's theorems
have a node) and the axioms each uses.

Two named assumptions live in the mirror: `P_68_enforcer_runs` and `P_25_hyp` are `Prop`s taken as
explicit hypotheses, and `cel.oAuthor` and `P_76_O3_builtin_agrees_with_author` are the mirror's
only two `axiom`s (nothing proved depends on them).

:::group "g_m_authorizer"
`lean/mirror/authorizer`: decisions, conditions maps, the evaluate/partial-evaluate functions (Go `staging/.../authorizer`).
:::

:::group "g_m_union"
`lean/mirror/union`: the union authorizer handler.
:::

:::group "g_m_webhook"
`lean/mirror/webhook`: the webhook authorizer and SubjectAccessReview handling.
:::

:::group "g_m_enforcer"
`lean/mirror/conditionsenforcer`: the conditions-aware filter, the admission enforcer and the end-to-end pipeline.
:::

:::group "g_m_encoding"
`lean/mirror/encoding`: the wire encoding of `ConditionsAwareDecision` (round trips).
:::

:::group "g_m_cel"
`lean/mirror/cel`: the CEL condition evaluator model.
:::

:::group "g_m_filters"
`lean/mirror/filters`: the feature-gate wiring.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_4_not_all_trees" (lean := "authorizer.ConditionsAwareDecision.P_4_not_all_trees") (parent := "g_m_authorizer") (tags := "negative, mirror, P-4")
P-4 negative for arbitrary trees: the empty union (never emitted, `ToDecision` folds it to `noOpinion`) is conditional with `|PD| = 1`.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_4_unconditional_iff_singleton" (lean := "authorizer.ConditionsAwareDecision.P_4_unconditional_iff_singleton") (parent := "g_m_authorizer") (tags := "proved, mirror, P-4")
P-4 Unconditional ⟺ singleton PD, for WF decisions.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_6_failuredecision_allow" (lean := "authorizer.ConditionsAwareDecision.P_6_failureDecision_allow") (parent := "g_m_authorizer") (tags := "proved, mirror, P-6")
P-6 `FD(allow) = N ∉ PD(allow)`.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_6_failuredecision_mem_wf" (lean := "authorizer.ConditionsAwareDecision.P_6_failureDecision_mem_WF") (parent := "g_m_authorizer") (tags := "proved, mirror, P-6")
P-6 FD ∈ PD for every WF decision other than `allow`.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_6_failuredecision_mem_of" (lean := "authorizer.ConditionsAwareDecision.P_6_failureDecision_mem_of") (parent := "g_m_authorizer") (tags := "proved, mirror, P-6")
P-6 FD ∈ PD for a non-allow decision, under the hypothesis `2 ≤ |PD| ∨ IsConditionsMap ∨ IsUnconditional` (which every WF decision satisfies).
:::

:::theorem "m_authorizer_conditionsawaredecision_p_6_failuredecision_ne_allow" (lean := "authorizer.ConditionsAwareDecision.P_6_failureDecision_ne_allow") (parent := "g_m_authorizer") (tags := "proved, mirror, P-6")
P-6 FailureDecision is never Allow. All trees.
:::

:::theorem "m_authorizer_conditionsawaredecision_p_6_not_all_trees" (lean := "authorizer.ConditionsAwareDecision.P_6_not_all_trees") (parent := "g_m_authorizer") (tags := "negative, mirror, P-6")
P-6 negative for arbitrary trees: the (non-WF, `|PD| = 1`) union `(("a", allow))` is not `allow`, yet `FD = N ∉ PD = (A)`.
:::

:::theorem "m_authorizer_conditionsawaredecisionunion_p_34_allow_with_empty_name_becomes_noopinion" (lean := "authorizer.ConditionsAwareDecisionUnion.P_34_allow_with_empty_name_becomes_noOpinion") (parent := "g_m_authorizer") (tags := "proved, mirror, P-34")
P-34 note (`properties.md` P-34/P-42): a bad name on an `allow` child turns the whole decision into `noOpinion` + error, because `PD_B = (A)` gives `FD_B = N`.
:::

:::theorem "m_authorizer_conditionsawaredecisionunion_p_34_errs_fail_closed" (lean := "authorizer.ConditionsAwareDecisionUnion.P_34_errs_fail_closed") (parent := "g_m_authorizer") (tags := "proved, mirror, P-34")
P-34 Name validation fails the whole union closed. `B.errs ≠ () ⇒ toDecision(B) = FromParts(FD_B, "failed closed", agg errs)`. All builders.
:::

:::theorem "m_authorizer_conditionsawaredecisionunion_p_34_errs_unconditional" (lean := "authorizer.ConditionsAwareDecisionUnion.P_34_errs_unconditional") (parent := "g_m_authorizer") (tags := "proved, mirror, P-34")
P-34 with errors, `ToDecision` is unconditional, and never Allow. All builders.
:::

:::theorem "m_authorizer_conditionsawaredecisionunion_p_4_todecision_unconditional_iff" (lean := "authorizer.ConditionsAwareDecisionUnion.P_4_ToDecision_unconditional_iff") (parent := "g_m_authorizer") (tags := "proved, mirror, P-4")
P-4 (ToDecision) for a reachable builder, `IsUnconditional ⟺ |PD| = 1`.
:::

:::theorem "m_authorizer_conditionsawaredecisionunion_p_4_mkmap_unconditional_iff" (lean := "authorizer.ConditionsAwareDecisionUnion.P_4_mkMap_unconditional_iff") (parent := "g_m_authorizer") (tags := "proved, mirror, P-4")
P-4 (map constructor) `IsUnconditional ⟺ |PD| = 1` for every `mkMap` output.
:::

:::theorem "m_authorizer_p_20_chain_earlier_allow_wins" (lean := "authorizer.P_20_chain_earlier_allow_wins") (parent := "g_m_authorizer") (tags := "negative, mirror, P-20")
P-20 (chain form) "a true Deny dominates every Allow" is NOT a property of the chain: an earlier Allow wins over a later Deny (by design, `kep.md:861-869`).
:::

:::theorem "m_authorizer_p_20_chain_first_non_n" (lean := "authorizer.P_20_chain_first_non_N") (parent := "g_m_authorizer") (tags := "proved, mirror, P-20")
P-20 (chain form) In `seq(l)`, if `[|cᵢ|] ≠ N` and every earlier child is `N`, the result is `[|cᵢ|]` (`union.go:152-155,170-172`).
:::

:::theorem "m_authorizer_p_20_true_deny_dominates" (lean := "authorizer.P_20_true_deny_dominates") (parent := "g_m_authorizer") (tags := "proved, mirror, P-20")
P-20 (map form) A true Deny dominates. `(∃c ∈ D. o(c) = T) ⇒ pmap(m,o) = deny(_, nil)`, regardless of N, A and of the other Deny results (including earlier errors, `evaluate.go:204-210`). Holds for ANY oracle (partial or total) and every map.
:::

:::theorem "m_authorizer_p_25_map" (lean := "authorizer.P_25_map") (parent := "g_m_authorizer") (tags := "proved, mirror, P-25")
P-25 (map form) Monotone refinement. `PD(pmap(m,p)) ⊆ PD(map m)` for ANY oracle and EVERY map: Deny only from the Deny branch, Allow only from the Allow branch, refined maps are sub-lists, NoOpinion always possible (`evaluate.go:134-191`).
:::

:::theorem "m_authorizer_p_25_monotone" (lean := "authorizer.P_25_monotone") (parent := "g_m_authorizer") (tags := "proved, mirror, P-25")
P-25 Monotone refinement: partial evaluation never grows PD. `∀ WF d, ∀p. PD(peval(d,p)) ⊆ PD(d)` — no consistency or no-error premise. WF is needed only for the union names (re-`Add` must not record name errors; see `P_25_needs_WF`).
:::

:::theorem "m_authorizer_p_25_needs_wf" (lean := "authorizer.P_25_needs_WF") (parent := "g_m_authorizer") (tags := "negative, mirror, P-25")
P-25 does NOT hold without well-formedness. The (non-WF) union `(("", allow))` is re-`Add`ed under the invalid empty name; the builder records an error and fails closed to `FD_B = N` (`PD_B = (A)`), so `PD(peval) = (N) ⊄ (A) = PD(d)`.
:::

:::theorem "m_authorizer_p_26_failuredecision_drops" (lean := "authorizer.P_26_failureDecision_drops") (parent := "g_m_authorizer") (tags := "proved, mirror, P-26")
P-26 FailureDecision can only drop, from Deny to NoOpinion (`N < D`): for WF `d`, `FD(peval(d,p)) = D ⇒ FD(d) = D`. Corollary of P-25 and P-5.
:::

:::theorem "m_authorizer_p_26_failuredecision_le" (lean := "authorizer.P_26_failureDecision_le") (parent := "g_m_authorizer") (tags := "proved, mirror, P-26")
P-26 contrapositive form: an original NoOpinion failure decision stays NoOpinion.
:::

:::theorem "m_authorizer_p_27_confluence" (lean := "authorizer.P_27_confluence") (parent := "g_m_authorizer") (tags := "proved, mirror, P-27")
P-27 Confluence: partial-then-full equals full — with an exact precondition. `∀ WF d, p ⊑ o, total o. (∀c. p(c) ∉ E) ⇒ [|peval(d,p)|]ₒ = [|d|]ₒ`. The no-error premise cannot be dropped (`P_27_counterexample`).
:::

:::theorem "m_authorizer_p_27_counterexample" (lean := "authorizer.P_27_counterexample") (parent := "g_m_authorizer") (tags := "negative, mirror, P-27")
P-27 counterexample without the no-error premise (`properties.md` P-27, verified against `evaluate.go:173-187`).
:::

:::theorem "m_authorizer_p_27_error_component_counterexample" (lean := "authorizer.P_27_error_component_counterexample") (parent := "g_m_authorizer") (tags := "negative, mirror, P-27")
P-27 error-component counterexample (Deny phase): `D = (d1, d2)`, `p(d1) = E`, `p(d2) = U`, `o(d2) = T`: partial gives `deny(err)`, full gives `deny(nil)` — same decision, different error, which the enforcer turns into 500 vs 403 (`conditionsenforcer.go:126-141`).
:::

:::theorem "m_authorizer_p_27_map" (lean := "authorizer.P_27_map") (parent := "g_m_authorizer") (tags := "proved, mirror, P-27")
P-27 (map form) Confluence. For a WF map, `p ⊑ o`, `o` total and `p` error-free: `[|pmap(m,p)|]ₒ = [|map m|]ₒ`. WF is used to know that the refined sub-maps are re-constructed unchanged by `ConditionsAwareDecisionConditionsMap` (`evaluate.go:148,167,186`).
:::

:::theorem "m_authorizer_p_27_needs_no_error_premise" (lean := "authorizer.P_27_needs_no_error_premise") (parent := "g_m_authorizer") (tags := "negative, mirror, P-27")
P-27 the no-error premise is necessary (WF form): as soon as two valid conditions with distinct IDs exist, confluence fails for some WF map.
:::

:::theorem "m_authorizer_p_28_map" (lean := "authorizer.P_28_map") (parent := "g_m_authorizer") (tags := "proved, mirror, P-28")
P-28 (map form) Partial evaluation with a total oracle is full evaluation. `∀ total o. uncond(pmap(m,o)) ∧ dec(pmap(m,o)) = [|map m|]ₒ`. All maps.
:::

:::theorem "m_authorizer_p_28_needs_wf" (lean := "authorizer.P_28_needs_WF") (parent := "g_m_authorizer") (tags := "negative, mirror, P-28")
P-28 does NOT hold without well-formedness (the catalogue states it for all `d`): the non-WF union `(("", allow))` partially evaluates, under any total oracle, to a fail-closed NoOpinion (name error, `FD_B = N`), while `[|d|]ₒ = A`.
:::

:::theorem "m_authorizer_p_28_total_is_full" (lean := "authorizer.P_28_total_is_full") (parent := "g_m_authorizer") (tags := "proved, mirror, P-28")
P-28 Partial evaluation with a total oracle is full evaluation. `∀ WF d, total o. uncond(peval(d,o)) ∧ dec(peval(d,o)) = [|d|]ₒ`. (Unconditionality holds for every tree, P-19; the decision equation needs WF union names — without them the builder fails closed, e.g.
:::

:::theorem "m_authorizer_p_37_refsem_mem_pd" (lean := "authorizer.P_37_refSem_mem_PD") (parent := "g_m_authorizer") (tags := "proved, mirror, P-37")
P-37 Soundness of PD for every decision. `∀ total o. [|d|]ₒ ∈ PD(d)`.
:::

:::theorem "m_authorizer_peval_wf" (lean := "authorizer.peval_WF") (parent := "g_m_authorizer") (tags := "proved, mirror")
Partial evaluation maps WF decisions to WF decisions (map results go through the smart constructor, unions through the builder).
:::

:::theorem "m_cel_p_74_compile_error" (lean := "cel.P_74_compile_error") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (c). "`E` for compile … error".
:::

:::theorem "m_cel_p_74_cost_exceeded" (lean := "cel.P_74_cost_exceeded") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (e). "`E` for … runtime error (incl. cost exceeded)": exhausting the per-condition budget is an error even when CEL produced a value.
:::

:::theorem "m_cel_p_74_empty_expression_unevaluatable" (lean := "cel.P_74_empty_expression_unevaluatable") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (b). "`p_cel(c) = U` for … empty expression".
:::

:::theorem "m_cel_p_74_non_cel_type_unevaluatable" (lean := "cel.P_74_non_cel_type_unevaluatable") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (a). "`p_cel(c) = U` for … non-CEL type".
:::

:::theorem "m_cel_p_74_runtime_error" (lean := "cel.P_74_runtime_error") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (d). "`E` for … runtime error".
:::

:::theorem "m_cel_p_74_true_iff" (lean := "cel.P_74_true_iff") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74, full characterisation of `true_`: "`T ⟺ result == true`".
:::

:::theorem "m_cel_p_74_value" (lean := "cel.P_74_value") (parent := "g_m_cel") (tags := "proved, mirror, P-74")
P-74 (f). "else `T ⟺ result == true`" (and `F` otherwise).
:::

:::theorem "m_cel_p_75_value_is_bool" (lean := "cel.P_75_value_is_bool") (parent := "g_m_cel") (tags := "proved, mirror, P-75")
P-75. "A successful evaluation returns a CEL bool": in the model the success case of the oracle carries a `Bool` (compilation's `IsExactType(bool)` check, `compile.go:189-205`), so `result == true` is a total test and a value outcome is always `T` or `F`.
:::

:::definition "m_cel_p_76_o3_builtin_agrees_with_author" (lean := "cel.P_76_O3_builtin_agrees_with_author") (parent := "g_m_cel") (tags := "axiom, mirror, P-76")
P-76, Axiom O3. "`∀c. p_cel(c) ∈ (T,F) ⇒ p_cel(c) = o_author(c)`". Status: unknown / not established — this is an ASSUMPTION, not a fact about the code.
:::

:::theorem "m_cel_p_77_authorizer_answer_unconditional" (lean := "cel.P_77_authorizer_answer_unconditional") (parent := "g_m_cel") (tags := "proved, mirror, P-77")
P-77 (shape). "CEL `authorizer` checks … never yield a conditional decision": the `authorizer` variable is an `UnconditionalAuthorizer`, whose answer is a three-valued `Decision`; there is no conditional answer to return.
:::

:::theorem "m_cel_p_77_authorizer_variable" (lean := "cel.P_77_authorizer_variable") (parent := "g_m_cel") (tags := "proved, mirror, P-77")
P-77 (wiring). The `authorizer` variable is the caching wrapper around `Authorize` of the API server's authorizer (`:101-104`), and it is declared iff that authorizer is non-nil (`:114`).
:::

:::theorem "m_cel_p_77_conditions_aware_authorize_unused" (lean := "cel.P_77_conditions_aware_authorize_unused") (parent := "g_m_cel") (tags := "proved, mirror, P-77")
P-77 (no conditional path). `ConditionsAwareAuthorize` of the API server's authorizer is never consulted: two authorizers with the same `Authorize` yield the same evaluator, hence the same answer for every condition.
:::

:::theorem "m_cel_p_78_cost_per_condition_witness" (lean := "cel.P_78_cost_per_condition_witness") (parent := "g_m_cel") (tags := "negative, mirror, P-78")
P-78. "Cost is bounded per condition, not per request" — the per-request bound does NOT hold: a map of 128 conditions, each individually within the budget (each evaluates to `F`, none errors), costs `128 × budget` in total.
:::

:::theorem "m_cel_p_78_not_per_request_bound" (lean := "cel.P_78_not_per_request_bound") (parent := "g_m_cel") (tags := "negative, mirror, P-78")
P-78, negative form. -- status: does NOT hold. "Total cost of one map ≤ the per-condition budget" fails: counterexample `budget = 1`, `costlyMap` (128 conditions, total cost 128).
:::

:::theorem "m_cel_p_79_builder_failure_skips_partial_evaluation" (lean := "cel.P_79_builder_failure_skips_partial_evaluation") (parent := "g_m_cel") (tags := "proved, mirror, P-79")
P-79, composed with the builder: missing informer factory or client ⇒ the webhook path sees the decision unchanged.
:::

:::theorem "m_cel_p_79_builder_requires_informer_and_client" (lean := "cel.P_79_builder_requires_informer_and_client") (parent := "g_m_cel") (tags := "proved, mirror, P-79")
P-79 (builder). Nil informer factory or nil client ⇒ no builder (`:54-59`, `reload.go:209-211`).
:::

:::theorem "m_cel_p_79_evaluator_none_iff" (lean := "cel.P_79_evaluator_none_iff") (parent := "g_m_cel") (tags := "proved, mirror, P-79")
P-79 (evaluator). "`EvaluatorForData` error (nil data, data not `*VersionedAttributes`, namespace lookup, activation)": exactly these four make the `Option` view `none`.
:::

:::theorem "m_cel_p_79_no_evaluator_skips_partial_evaluation" (lean := "cel.P_79_no_evaluator_skips_partial_evaluation") (parent := "g_m_cel") (tags := "proved, mirror, P-79")
P-79. "`EvaluatorForData` error … ⇒ `peval` skipped, full decision sent to ACR": no evaluator ⇒ `tryEvaluateUsingBuiltins` returns the decision unchanged.
:::

:::theorem "m_conditionsenforcer_p_64_filter_next_iff" (lean := "conditionsenforcer.P_64_filter_next_iff") (parent := "g_m_enforcer") (tags := "proved, mirror, P-64")
P-64 The filter lets a request proceed iff it can still become allowed: `next` is called iff `allow d ∨ A ∈ PD(d)` (fresh request context).
:::

:::theorem "m_conditionsenforcer_p_64_legacy_next_iff" (lean := "conditionsenforcer.P_64_legacy_next_iff") (parent := "g_m_enforcer") (tags := "proved, mirror, P-64")
P-64 (otherwise branch): `¬allow d ∧ A ∉ PD(d)` ⇒ 500 if `err(d) ≠ nil`, else 403. (The HTTP-code half is `P_70_filter_codes`.) Legacy filter: `next` iff `Authorize = Allow`.
:::

:::theorem "m_conditionsenforcer_p_65_conditionsaware_one_tuple" (lean := "conditionsenforcer.P_65_conditionsAware_one_tuple") (parent := "g_m_enforcer") (tags := "proved, mirror, P-65")
P-65 (conditions-aware filter, which exists only with the gate on): a request that proceeds carries exactly the tuple `(z, d)`, and attaching again fails.
:::

:::theorem "m_conditionsenforcer_p_65_legacy_one_tuple" (lean := "conditionsenforcer.P_65_legacy_one_tuple") (parent := "g_m_enforcer") (tags := "proved, mirror, P-65")
P-65 (legacy filter, gate on): an Allow attaches `(AuthorizerFunc(Authorize), allow)` (`authorization.go:71,101-110`), and attaching again fails.
:::

:::theorem "m_conditionsenforcer_p_65_legacy_tuple_is_allow" (lean := "conditionsenforcer.P_65_legacy_tuple_is_allow") (parent := "g_m_enforcer") (tags := "proved, mirror, P-65")
P-65 (consequence of `P_65_legacy_one_tuple`): the legacy-attached tuple is an unconditional Allow, so `AuthorizerFunc.EvaluateConditions` is unreachable from the enforcer (`conditionsenforcer.go:97`).
:::

:::theorem "m_conditionsenforcer_p_65_one_tuple" (lean := "conditionsenforcer.P_65_one_tuple") (parent := "g_m_enforcer") (tags := "proved, mirror, P-65")
P-65 (pipeline form): gate on, fresh context, whichever filter is installed — a request that proceeds carries exactly one tuple, and a second attach fails.
:::

:::theorem "m_conditionsenforcer_p_65_second_attach_fails" (lean := "conditionsenforcer.P_65_second_attach_fails") (parent := "g_m_enforcer") (tags := "proved, mirror, P-65")
P-65 Exactly one (authorizer, decision) tuple in the context; a second attach fails.
:::

:::theorem "m_conditionsenforcer_p_66_handles_constant" (lean := "conditionsenforcer.P_66_handles_constant") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
P-66 `Handles(op)` is constant in the operation (all ops incl. CONNECT).
:::

:::theorem "m_conditionsenforcer_p_66_missing_tuple" (lean := "conditionsenforcer.P_66_missing_tuple") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
P-66 Missing tuple ⇒ error (gate on).
:::

:::theorem "m_conditionsenforcer_p_66_return_guard" (lean := "conditionsenforcer.P_66_return_guard") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
P-66 Return guard: `r ∉ PD(d) ⇒ (Deny, err)`. Together: the guarded result is in `PD(d)`, or it is `Deny` carrying an error (terminal 500 via P-70).
:::

:::theorem "m_conditionsenforcer_p_66_validate_admitted" (lean := "conditionsenforcer.P_66_validate_admitted") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
P-66 Enforcer acceptance implies an Allow: gate on ∧ `Validate = nil` ⇒ `allow d ∨ (r = A ∧ A ∈ PD(d))` where `r = z.EvaluateConditions(d, x)` and `(z, d)` is the context tuple.
:::

:::definition "m_conditionsenforcer_p_68_enforcer_runs" (lean := "conditionsenforcer.P_68_enforcer_runs") (parent := "g_m_enforcer") (tags := "hypothesis, mirror, P-68")
P-68 A request classified conditional cannot complete without the enforcer: with the conditions-aware filter installed and `classifier(a) = true`, the served outcome is the modelled filter → enforcer `Outcome`.
:::

:::theorem "m_conditionsenforcer_p_69_unclassified_unconditional" (lean := "conditionsenforcer.P_69_unclassified_unconditional") (parent := "g_m_enforcer") (tags := "proved, mirror, P-69")
P-69 Unclassified requests never carry a conditional decision: `¬classifier(a) ⇒ d = FromParts(z.Authorize(a))` ⇒ `uncond d`.
:::

:::theorem "m_conditionsenforcer_p_70_enforcer_codes" (lean := "conditionsenforcer.P_70_enforcer_codes") (parent := "g_m_enforcer") (tags := "proved, mirror, P-70")
P-70 HTTP code, enforcer: for a conditional decision with `A ∈ PD(d)` that reaches evaluation, a guarded result `r ≠ A` maps `e ≠ nil ↦ 500`, `e = nil ↦ 403`; `r = A` admits regardless of `e` ("Allow ignores e").
:::

:::theorem "m_conditionsenforcer_p_70_filter_codes" (lean := "conditionsenforcer.P_70_filter_codes") (parent := "g_m_enforcer") (tags := "proved, mirror, P-70")
P-70 HTTP code of a final non-Allow, conditions-aware filter (fresh context): `¬allow d ∧ A ∉ PD(d)`: `err ≠ nil ↦ 500`, `err = nil ↦ 403`.
:::

:::theorem "m_conditionsenforcer_p_70_legacy_codes" (lean := "conditionsenforcer.P_70_legacy_codes") (parent := "g_m_enforcer") (tags := "proved, mirror, P-70")
P-70 HTTP code, legacy filter: `Authorize ≠ Allow`: `err ≠ nil ↦ 500`, else 403.
:::

:::theorem "m_conditionsenforcer_p_72_clamp_survives_reload" (lean := "conditionsenforcer.P_72_clamp_survives_reload") (parent := "g_m_enforcer") (tags := "proved, mirror, P-72")
P-72 (surviving guarantee): whatever authorizer evaluates (`ev` arbitrary, e.g.
:::

:::theorem "m_conditionsenforcer_p_72_evaluator_may_differ" (lean := "conditionsenforcer.P_72_evaluator_may_differ") (parent := "g_m_enforcer") (tags := "negative, mirror, P-72")
P-72 The evaluating authorizer is the authoring authorizer. -- status: does NOT hold. The context stores the reloadable wrapper, whose `EvaluateConditions` loads the current chain independently of the one that authored `d` (`pkg/kubeapiserver/authorizer/reload.go:93-99`).
:::

:::theorem "m_conditionsenforcer_p_72_guard_in_pd" (lean := "conditionsenforcer.P_72_guard_in_PD") (parent := "g_m_enforcer") (tags := "proved, mirror, P-72")
P-72 (clamp, per evaluation): for any evaluating authorizer, the guarded result lies in `PD(d)` or is the fail-closed `(Deny, err)`.
:::

:::theorem "m_conditionsenforcer_p_80a_gate_off_legacy" (lean := "conditionsenforcer.P_80a_gate_off_legacy") (parent := "g_m_enforcer") (tags := "proved, mirror, P-80")
P-80(a) Gate off ⇒ legacy filter installed (and it never attaches a tuple).
:::

:::theorem "m_conditionsenforcer_p_80b_gate_off_enforcer" (lean := "conditionsenforcer.P_80b_gate_off_enforcer") (parent := "g_m_enforcer") (tags := "proved, mirror, P-80")
P-80(b) Gate off ⇒ enforcer `Handles = false` and `Validate` is a no-op.
:::

:::theorem "m_conditionsenforcer_end_to_end_safety" (lean := "conditionsenforcer.end_to_end_safety") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
End-to-end safety.
:::

:::theorem "m_conditionsenforcer_served_safety_classified" (lean := "conditionsenforcer.served_safety_classified") (parent := "g_m_enforcer") (tags := "proved, mirror, P-66")
End-to-end safety for served classified requests; depends on the (false on HEAD) hypothesis `P_68_enforcer_runs`.
:::

:::theorem "m_featuregate_p_80_gate_off" (lean := "featuregate.P_80_gate_off") (parent := "g_m_filters") (tags := "proved, mirror, P-80")
P-80. "Gate off ⇒ no conditional decision is produced, advertised or evaluated in production": with `gateOn = false` all eight switches are off by definition, for any wiring.
:::

:::theorem "m_union_p_41_caa_agrees_with_authorize" (lean := "union.P_41_CAA_agrees_with_Authorize") (parent := "g_m_union") (tags := "proved, mirror, P-41")
P-41 "With only unconditional leaves, `CAA` agrees with legacy `Authorize` on the decision — not on reason or error. Formal: let `zᵢ.CAA = FromParts ∘ zᵢ.Authorize` (P-10) and all names DNS-1123 and distinct.
:::

:::theorem "m_union_p_42_new_accepts_non_dns1123" (lean := "union.P_42_New_accepts_non_DNS1123") (parent := "g_m_union") (tags := "negative, mirror, P-42")
P-42 "`union.New` accepts names that make every conditions-aware request fail. `union.New` succeeds iff names are non-empty and distinct; `add` additionally needs DNS-1123. So ∃ chain accepted by `New` such that ∀a.
:::

:::theorem "m_union_p_44_evaluateconditions_in_pd" (lean := "union.P_44_EvaluateConditions_in_PD") (parent := "g_m_union") (tags := "proved, mirror, P-44")
P-44 `EvaluateConditions` is clamped into PD and never fails open. "∀ WF union u, ∀ sub-authorizers (arbitrary, possibly adversarial). dec(EvaluateConditions(u,x)) ∈ PD(u)". The handler `h` is arbitrary: its chain and routing table may hold any functions.
:::

:::theorem "m_union_p_44_needs_child_wf" (lean := "union.P_44_needs_child_WF") (parent := "g_m_union") (tags := "negative, mirror, P-44")
P-44 counterpart: the `ChildWF` hypothesis is needed. A union whose only child is the non-WF union `(("y", allow))` (PD = (Allow), FD = NoOpinion): with that child's authorizer missing, the clamp fallback is `NoOpinion ∉ PD(u) = (Allow)`.
:::

:::theorem "m_union_p_44_never_allow_unless_possible" (lean := "union.P_44_never_allow_unless_possible") (parent := "g_m_union") (tags := "proved, mirror, P-44")
P-44 corollary (fail-closed): a non-union input yields `FailureDecision`, never Allow; a union input yields Allow only if Allow is possible.
:::

:::theorem "m_union_p_45_evaluateconditions_short_circuit" (lean := "union.P_45_EvaluateConditions_short_circuit") (parent := "g_m_union") (tags := "proved, mirror, P-45")
P-45 "children after the first `(A,D)` result are not passed to their authorizer." Stated extensionally: once a child yields Allow/Deny after a NoOpinion prefix, the loop's result is exactly that child's result, whatever the remaining children `post` are (so their sub-authorizers, reached only via `evalChild`, cannot influence it).
:::

:::theorem "m_union_p_46_new_lookup" (lean := "union.P_46_New_lookup") (parent := "g_m_union") (tags := "proved, mirror, P-46")
P-46 for a handler built by `New`: `nameToAuthorizer(n)` is the authorizer of the chain entry named `n`.
:::

:::theorem "m_union_p_46_nested_delegated_whole" (lean := "union.P_46_nested_delegated_whole") (parent := "g_m_union") (tags := "proved, mirror, P-46")
P-46 "nested unions are delegated whole": a union child is handed, unchanged, to the named authorizer (then clamped).
:::

:::theorem "m_union_p_46_routing_by_name" (lean := "union.P_46_routing_by_name") (parent := "g_m_union") (tags := "proved, mirror, P-46")
P-46 "for child `(n, c)`, the evaluator is `nameToAuthorizer(n)` of *this* union instance": the per-child result depends on the routing table only through `lookup … n`.
:::

:::theorem "m_union_p_47_noopinion_errors_propagate" (lean := "union.P_47_NoOpinion_errors_propagate") (parent := "g_m_union") (tags := "proved, mirror, P-47")
P-47 "if `EvaluateConditions` returns N and some N child carried an error, the returned error is non-nil (`union.go:176-185`)."
:::

:::theorem "m_v1_p_56_roundtrip" (lean := "v1.P_56_roundtrip") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 Encode-decode round trip for every WF CAD. "`∀ WF d. dec(enc(d), fc) ≅ d`". In the model `≅` is equality (conditions keep `(id, expr, type, desc)`; the lost `EvaluateFunc` is not modelled), under `RoundTripWF`, i.e.
:::

:::theorem "m_v1_p_56_roundtrip_allow" (lean := "v1.P_56_roundtrip_allow") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (Allow).
:::

:::theorem "m_v1_p_56_roundtrip_deny" (lean := "v1.P_56_roundtrip_deny") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (Deny) "`dec(enc(d), fc) ≅ d`" with the stated loss: `dec(enc(deny r e)) = deny r (normErr e)`.
:::

:::theorem "m_v1_p_56_roundtrip_empty_error_lost" (lean := "v1.P_56_roundtrip_empty_error_lost") (parent := "g_m_encoding") (tags := "negative, mirror, P-56")
P-56, the exception ("a non-nil error whose `Error()` is `""` decodes to nil"): the round trip is NOT the identity on `deny r (some "")` (likewise allow/noOpinion). -- status: does NOT hold for this input (documented loss).
:::

:::theorem "m_v1_p_56_roundtrip_list" (lean := "v1.P_56_roundtrip_list") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
List part of `P_56_roundtrip`.
:::

:::theorem "m_v1_p_56_roundtrip_map" (lean := "v1.P_56_roundtrip_map") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (map) "map — `mkMap` re-validates the same lists (WF ⇒ accepted, P-13)": `m.WF ⇒ dec(enc(conditionsMap m)) = conditionsMap m` (for every `fc`).
:::

:::theorem "m_v1_p_56_roundtrip_noopinion" (lean := "v1.P_56_roundtrip_noOpinion") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (NoOpinion).
:::

:::theorem "m_v1_p_56_roundtrip_unconditional_exact" (lean := "v1.P_56_roundtrip_unconditional_exact") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (unconditional, exact): when the error is not `some ""`, the round trip is the identity.
:::

:::theorem "m_v1_p_56_roundtrip_union" (lean := "v1.P_56_roundtrip_union") (parent := "g_m_encoding") (tags := "proved, mirror, P-56")
P-56 (union) "union — re-`add` of valid distinct names in the same order (no cua before the last child, P-36), then `toDecision` sees the same PD (≥2) and does not fold." Hypotheses mirror `WFUnion` / P-36: non-empty, names non-empty, distinct and DNS-1123, no `cua` child before the last, `|PD| ≥ 2`, and every child round-trips (the induction hypothesis).
:::

:::theorem "m_v1_p_57_map_all_empty" (lean := "v1.P_57_map_all_empty") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "`type=ConditionsMap` with all-empty lists": decodes to `noOpinion "no conditions" err`, re-encoded as `type=NoOpinion`. -- status: does NOT hold (round trip `enc ∘ dec = id`)
:::

:::theorem "m_v1_p_57_map_cross_list_duplicate" (lean := "v1.P_57_map_cross_list_duplicate") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "cross-list duplicate IDs": the same condition in `denyConditions` and `allowConditions` decodes to a fail-closed `deny` (either the ID is invalid or it is a duplicate), re-encoded as `type=Deny`.
:::

:::theorem "m_v1_p_57_map_nil" (lean := "v1.P_57_map_nil") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "`type=ConditionsMap` with nil map": decodes like the all-empty map. -- status: does NOT hold
:::

:::theorem "m_v1_p_57_map_noopinion_only" (lean := "v1.P_57_map_noOpinion_only") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "`type=ConditionsMap` with NoOpinion-only lists": decodes to `noOpinion "only NoOpinion conditions …" nil` (without validation), re-encoded as `type=NoOpinion`. -- status: does NOT hold
:::

:::theorem "m_v1_p_57_unconditional_nil_member" (lean := "v1.P_57_unconditional_nil_member") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "unconditional type with nil member pointer": re-encoded with a non-nil empty member. -- status: does NOT hold
:::

:::theorem "m_v1_p_57_union_empty" (lean := "v1.P_57_union_empty") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "`type=Union` with empty list": decodes to the folded `noOpinion "" nil`, re-encoded as `type=NoOpinion`. -- status: does NOT hold
:::

:::theorem "m_v1_p_57_unknown_type" (lean := "v1.P_57_unknown_type") (parent := "g_m_encoding") (tags := "negative, mirror, P-57")
P-57 class "unknown `type`": whatever `fc` returns is re-encoded with one of the five known types. -- status: does NOT hold
:::

:::definition "m_webhook_p_25_hyp" (lean := "webhook.P_25_hyp") (parent := "g_m_webhook") (tags := "hypothesis, mirror, P-25")
P-25 (hypothesis) "partial evaluation never grows PD", for one decision and oracle. Proved (for WF decisions) by the wave-2 evaluate properties.
:::

:::theorem "m_webhook_p_26_failure_decision_drops" (lean := "webhook.P_26_failure_decision_drops") (parent := "g_m_webhook") (tags := "proved, mirror, P-26")
P-26 "FailureDecision can only drop, from Deny to NoOpinion": `FD(peval(d,p_b)) ≤ FD(d)` for the decision the webhook refines in-process, under `P_25_hyp` for the builtin oracle.
:::

:::theorem "m_webhook_p_49_caa_no_reviewer" (lean := "webhook.P_49_caa_no_reviewer") (parent := "g_m_webhook") (tags := "proved, mirror, P-49")
P-49 (CAA path without reviewer) "cd ≠ nil fails CombinedValidateSubjectAccessReviewCreate ⇒ failPol(err) ∈ (deny, noOp)" (the `both` case is caught first, `webhook.go:322-324`).
:::

:::theorem "m_webhook_p_49_legacy_allowed_and_conditional_not_allow" (lean := "webhook.P_49_legacy_allowed_and_conditional_not_allow") (parent := "g_m_webhook") (tags := "negative, mirror, P-49")
P-49 (legacy path) "in particular allowed = true ∧ cd ≠ nil ⇒ ¬A" (for every match and transport outcome, given a well-formed failure policy).
:::

:::theorem "m_webhook_p_49_legacy_conditional_not_allow" (lean := "webhook.P_49_legacy_conditional_not_allow") (parent := "g_m_webhook") (tags := "negative, mirror, P-49")
P-49 (legacy path) "An unrequested conditional answer never becomes Allow."
:::

:::theorem "m_webhook_p_49_legacy_shape" (lean := "webhook.P_49_legacy_shape") (parent := "g_m_webhook") (tags := "proved, mirror, P-49")
P-49 (legacy path) "status.conditionalDecision ≠ nil ⇒ Authorize ∈ (`(D, _, nil)` if denied, `(FD(dec cd), _, err≠nil)` otherwise)" — the precise shape (the `both` case is `(D, _, err)`).
:::

:::theorem "m_webhook_p_52_allow_only_if_possible_and_said" (lean := "webhook.P_52_allow_only_if_possible_and_said") (parent := "g_m_webhook") (tags := "proved, mirror, P-52")
P-52 "never A unless A ∈ PD(d') and the webhook said A".
:::

:::theorem "m_webhook_p_52_possible_or_failure" (lean := "webhook.P_52_possible_or_failure") (parent := "g_m_webhook") (tags := "proved, mirror, P-52")
P-52 "`webhookEvaluateConditions` returns a possible decision or the failure decision": result ∈ `PD(d')` and is the webhook's own answer, or `= (FD d', "failed closed", err≠nil)`.
:::

:::theorem "m_webhook_p_69_legacy_unrequested_conditional_errors" (lean := "webhook.P_69_legacy_unrequested_conditional_errors") (parent := "g_m_webhook") (tags := "proved, mirror, P-69")
P-69 / P-K5 / shipped.md §3.1 (documented divergence from the KEP): on the legacy `Authorize` path, an unrequested conditional answer that is not an explicit deny fails closed WITH a non-nil error (`webhook.go:264-267`), so the filter answers 500, not 403 (P-70).
:::

