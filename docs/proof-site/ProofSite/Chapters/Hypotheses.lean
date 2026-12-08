import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
import conditionsenforcer.conditionsenforcer_properties
import webhook.webhook_properties
import cel.authorization_conditions_properties
import authorizer.evaluate_properties
import union.union_properties

open Verso.Genre
open Verso.Genre.Manual
open Informal

set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

#doc (Manual) "Hypotheses and known gaps" =>

Everything on this page is an assumption or a hole. A `hypothesis` node is a Lean `Prop` (or theorem argument) the reader must discharge, outside Lean. A `not-mechanised` node has no Lean declaration at all. Nodes with a Lean declaration but a non-trivial caveat say so in the text. Source: `lean/K8sAuthz/Spec/Hypotheses.lean`, `docs/properties.md` ("Unfinished"), PLAN sections 3.1 to 3.3.

:::group "group_hypothesis"
Named hypotheses of the interface theorems.
:::

:::group "group_gap"
Known gaps: stated in PLAN or the KEP but not proved in Lean, or proved only in weaker form.
:::

:::definition "hypothesis_consistency" (lean := "K8sAuthz.ConsistencyEstablished") (parent := "group_hypothesis") (tags := "hypothesis, A-5, P-K9, P-65")
**A-5.** Decoding the admission request and recomputing the attributes yields a `Consistent` pair, for every request class the conformance corpus covers. A Go-side conformance property; stage 3 exit criterion. If `Consistent` were empty on real requests, A-4 would be vacuous ({uses "lawful_of_empty_consistent"}[]).
:::

:::definition "hypothesis_status" (lean := "K8sAuthz.StatusAgreement") (parent := "group_hypothesis") (tags := "hypothesis, A-7, P-47, P-69")
**A-7.** The filter and the enforcer map `(decision, hasError)` to an HTTP status with one function. Mirror-level: the mirror filter and enforcer already prove P-66 and P-69, but not that the two status maps are equal.
:::

:::definition "hypothesis_l6" (lean := "K8sAuthz.EvalSnapshotIndependent") (parent := "group_hypothesis") (tags := "hypothesis, L6, P-72, P-K3")
**L6 (purity).** `evaluateConditions` reads nothing but `(x, d)`; stated as stability over store snapshots. An implementation obligation reviewed in Rust, not a property of Lean functions (which are all pure).
:::

:::definition "hypothesis_evaluator_issuer" (lean := "K8sAuthz.EvaluatorIsIssuer") (parent := "group_hypothesis") (tags := "hypothesis, A-4, P-72")
The authorizer that evaluates a decision is the one that issued it. False on the unmodified Go code after a reload (mirror `P_72_evaluator_may_differ`, {uses "m_conditionsenforcer_p_72_evaluator_may_differ"}[]); built into the statements of A-4 by using one `A`.
:::

:::definition "hypothesis_committed" (lean := "K8sAuthz.CommittedIsValidated") (parent := "group_hypothesis") (tags := "hypothesis, A-4")
Request level: the data used in the last admission invocation describes the object that is stored.
:::

:::definition "hypothesis_failpolicy" (lean := "K8sAuthz.FailClosedIsDeny") (parent := "group_hypothesis") (tags := "hypothesis, A-9, P-K1")
A member that fails closed must map a reference Deny to Deny (the Cedar webhook needs `failurePolicy: Deny`). Equivalent to clause S4.
:::

:::theorem "failclosed_of_sound" (lean := "K8sAuthz.failClosedIsDeny_of_sound") (parent := "group_hypothesis") (tags := "proved, A-9")
`Sound` implies {uses "hypothesis_failpolicy"}[]: `S4` is exactly this hypothesis.
:::

:::definition "hypothesis_names_valid" (lean := "K8sAuthz.namesAreValid") (parent := "group_hypothesis") (tags := "hypothesis, A-1, P-34, P-42, P-46")
Hypothesis of `chain_lawful`: member names non-empty and distinct. DNS-1123 validity is part of the real condition (mirror `P_42_New_accepts_non_DNS1123`, {uses "m_union_p_42_new_accepts_non_dns1123"}[]); `union.New` does not check it.
:::

:::definition "hypothesis_enforcer_runs" (lean := "conditionsenforcer.P_68_enforcer_runs") (parent := "group_hypothesis") (tags := "hypothesis, mirror, P-68")
**P-68.** A request classified conditional cannot complete without the enforcer. A `Prop` taken as a hypothesis by `served_safety_classified`, because it is false on HEAD (aggregated APIs, unsafe corrupt-object delete).
:::

:::definition "hypothesis_p25" (lean := "webhook.P_25_hyp") (parent := "group_hypothesis") (tags := "hypothesis, mirror, P-25")
Per-instance hypothesis for the webhook's P-26 statement. The general P-25 is proved for well-formed decisions ({uses "m_authorizer_p_25_monotone"}[]).
:::

:::definition "axiom_oauthor" (lean := "cel.oAuthor") (parent := "group_hypothesis") (tags := "axiom, mirror, P-76")
The authoring authorizer's oracle: unobservable. One of the mirror's two `axiom`s; nothing proved depends on it.
:::

:::definition "axiom_o3" (lean := "cel.P_76_O3_builtin_agrees_with_author") (parent := "group_hypothesis") (tags := "axiom, mirror, P-76")
Axiom O3 of the property catalogue: whenever the built-in CEL evaluator answers true or false it agrees with the authoring authorizer. Status in the mirror: unknown on HEAD.
:::

:::definition "gap_flat_union" (parent := "group_gap") (tags := "not-mechanised, A-1, P-34, P-42")
**Flat n-member union.** `chainOfMembers` nests two-member unions with a fixed inner name, so distinctness of member names across all members is not part of `MemberNamesAreValid`. The Go union is flat. Not proved: a flat chain is lawful.
:::

:::definition "gap_domain" (parent := "group_gap") (tags := "not-mechanised, A-1")
**Chain domain.** The chain domain is the conjunction `domainA ∧ domainB`. The weaker `domainA ∧ (full_A = NoOpinion → domainB)` is not proved.
:::

:::definition "gap_mirror_equiv" (parent := "group_gap") (tags := "not-mechanised, A-3, P-41, P-49, P-66")
**Mirror not equated to the spec.** The mirror's `unionAuthzHandler`, webhook authorizer and enforcer are not shown equal to the spec's `chainOfTwo`, a webhook `Authorizer` instance, or `served`. The bridge covers decisions (`toConditionsAwareDecision`, `possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision`, `isUnconditional`, `wellFormed`, `good`, `referenceSemantics`) and the partial evaluator (A-3) only.
:::

:::definition "gap_error_text" (parent := "group_gap") (tags := "not-mechanised, A-7")
**Error nil-ness and reason text** (review A, M3) are projected away by `toConditionsAwareDecision` and the spec; A-7 is a hypothesis.
:::

:::definition "gap_cedar" (parent := "group_gap") (tags := "not-mechanised, C-1, C-2, C-3, C-4, C-5, C-6, C-8")
**Cedar instantiation (stage 3).** `cedarAuthorizer_lawful` (C-1) and its corollaries C-2 to C-8 are specified in PLAN 3.2 but not yet in Lean. `CedarK8s` contains only the adapter. See the Cedar chapter.
:::

:::definition "gap_objtorecord" (parent := "group_gap") (tags := "not-mechanised, PLAN-3.3")
**Trusted gap** (PLAN 3.3): the conversion of object JSON to a Cedar record is a hypothesis in Lean (`objToRecord`), differential-tested against Rust, not proved.
:::

:::definition "gap_go_conformance" (parent := "group_gap") (tags := "not-mechanised, A-5, A-9")
**Go-side obligations**: the Go code is not Lean. A-5 (consistency), L6 (purity) and `failurePolicy: Deny` are checked by the conformance corpus (stage 4), Rust review and deployment configuration respectively.
:::

