import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
import Cedar.Thm.TPE
import CedarK8s

open Verso.Genre
open Verso.Genre.Manual
open Informal

set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

#doc (Manual) "Layer 5: dependency on Cedar (CedarK8s, Cedar.Thm.TPE)" =>

Sources: `lean/CedarK8s/Adapter.lean` (the only file importing `Cedar.TPE` and `Cedar.Thm.TPE`) and the pinned cedar-spec checkout (`7d6298b`, cedar-spec PR 1015 head, `tpe-lean-model`). PLAN section 3.2 and 3.3. The Cedar instantiation of the interface (C-1 to C-9) is stage 3 and has no Lean statement yet, so those nodes are `not-mechanised`.

:::group "group_cedar_adapter"
What exists in `CedarK8s` today.
:::

:::group "group_cedar_theorem"
Cedar theorems the plan relies on (proved upstream in cedar-spec).
:::

:::group "group_cedar_plan"
PLAN 3.2 theorems C-1 to C-9: specified, not mechanised.
:::

:::definition "c_tpe_isauthorized" (lean := "CedarK8s.Adapter.tpeIsAuthorized") (parent := "group_cedar_adapter") (tags := "definition, adapter")
Cedar's partial (type-aware) authorizer `Cedar.TPE.isAuthorized`, re-exported so a change in the pinned Cedar API touches one file.
:::

:::definition "c_reauthorize" (lean := "CedarK8s.Adapter.reauthorize") (parent := "group_cedar_adapter") (tags := "definition, adapter")
Cedar's `TPE.Response.reauthorize`: re-authorize a residual response against concrete data. The plan's `evaluateConditions` is this function.
:::

:::theorem "c_reauthorize_sound" (lean := "Cedar.Thm.reauthorize_is_sound") (parent := "group_cedar_theorem") (tags := "proved, upstream, C-3, C-9")
Cedar (upstream): if the request and entities are valid and consistent with the partial request and entities and `TPE.isAuthorized` succeeds, then reauthorizing the response with the concrete request gives exactly `Spec.isAuthorized`. Axioms: propext, Classical.choice, Quot.sound. The Cedar instantiation takes `Consistent` to be Cedar's own consistency relation, so this applies without a bridge lemma.
:::

:::theorem "c_partial_eval_sound" (lean := "Cedar.Thm.partial_evaluate_is_sound") (parent := "group_cedar_theorem") (tags := "proved, upstream")
Cedar (upstream): evaluating a residual from partial evaluation of a well-typed expression equals evaluating the original, given consistent request and entities. The engine of {uses "c_reauthorize_sound"}[].
:::

:::theorem "c_satisfied_forbids" (lean := "Cedar.Thm.partial_authorize_satisfied_forbids_is_sound") (parent := "group_cedar_theorem") (tags := "proved, upstream")
Cedar (upstream): satisfied forbid residuals of a partial authorization are sound.
:::

:::theorem "c_satisfied_permits" (lean := "Cedar.Thm.partial_authorize_satisfied_permits_is_sound") (parent := "group_cedar_theorem") (tags := "proved, upstream")
Cedar (upstream): satisfied permit residuals of a partial authorization are sound.
:::

:::theorem "c_error_policies" (lean := "Cedar.Thm.partial_authorize_error_policies_is_sound") (parent := "group_cedar_theorem") (tags := "proved, upstream")
Cedar (upstream): erroring residual policies are sound (they are skipped).
:::

:::definition "c1_lawful" (parent := "group_cedar_plan") (tags := "not-mechanised, C-1, L2, L3, L4, S1, S2, S3, S4")
**C-1** `cedarAuthorizer_lawful`: the Cedar authorizer is `Lawful` on `Domain = Fits ∧ NoErrorNodes ∧ BuilderOk`, and unconditionally `Sound`, `Guarded` and Deny-faithful. Would instantiate {uses "lawful"}[] with {uses "c_reauthorize_sound"}[].
:::

:::definition "c2_unconditional_exact" (parent := "group_cedar_plan") (tags := "not-mechanised, C-2, P-37")
**C-2** `unconditional_exact`: an unconditional result of `conditionsAwareAuthorize` equals `full a d` for every consistent `d`, and a conditional result keeps every undecided forbid.
:::

:::definition "c3_map_agrees" (parent := "group_cedar_plan") (tags := "not-mechanised, C-3, P-28")
**C-3** `map_agrees_with_fold`: Cedar's `reauthorize` on a map's residuals equals the K8s D > N > A fold.
:::

:::definition "c4_invalid_data" (parent := "group_cedar_plan") (tags := "not-mechanised, C-4, G1")
**C-4** `invalid_data_fails_closed`: if the entity builder rejects the data, the result is `FailureDecision`, never Allow.
:::

:::definition "c5_encode_decode" (parent := "group_cedar_plan") (tags := "not-mechanised, C-5, P-56")
**C-5** `encode_decode`: structured round trip of the residual encoding (byte-level print and parse is a Rust obligation).
:::

:::definition "c6_limits" (parent := "group_cedar_plan") (tags := "not-mechanised, C-6")
**C-6** `limits_fail_closed`: if the 128-condition or 10240-byte limits are exceeded the result is `FailureDecision`-shaped.
:::

:::definition "c7_name_unknown" (parent := "group_cedar_plan") (tags := "not-mechanised, C-7")
**C-7** `request_name_unknown_on_create`: a policy mentioning `resource.name` residualizes on create and is decided on update and delete. Tests plus an instance of C-1.
:::

:::definition "c8_store_independent" (parent := "group_cedar_plan") (tags := "not-mechanised, C-8, L6, P-72")
**C-8** `store_independent`: `evaluateConditions` depends on nothing but the decision and the data (self-contained residuals), so a policy reload cannot change the result. Discharges {uses "hypothesis_l6"}[].
:::

:::definition "c9_plain_eq" (parent := "group_cedar_plan") (tags := "not-mechanised, C-9")
**C-9** `plain_authorizer_eq_reauthorize`: a plain Cedar `Authorizer` over the decoded policies equals `Response.reauthorize`. A differential test (stage 5), not a Lean theorem.
:::

