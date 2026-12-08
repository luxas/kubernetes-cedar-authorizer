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

#doc (Manual) "Layer 1: the interface (Spec/Core, Spec/Authorizer)" =>

Source: `lean/K8sAuthz/Spec/Core.lean` and `lean/K8sAuthz/Spec/Authorizer.lean`. PLAN section 3.1.
Everything here is proved once over an abstract condition-map type `M`; the bridge layer instantiates
`M` with the mirror's `ConditionsMap`.

Status tags: `proved` (Lean theorem, no `sorry`), `definition`, `hypothesis` (a `Prop` the reader
must discharge), `negative` (a theorem showing that an obvious-looking statement is false),
`not-mechanised` (stated in PLAN or the KEP, no Lean declaration).

:::group "g_core"
The toy model of `ConditionsAwareDecision` and its reference semantics.
:::

:::group "g_authorizer"
The authorizer record and the three predicates `Sound`, `Lawful`, `Guarded`.
:::

:::definition "dec" (lean := "K8sAuthz.Dec") (parent := "g_core") (tags := "definition, plan-3.1")
A decision: `allow`, `deny` or `noOp` (NoOpinion).
:::

:::definition "ds" (lean := "K8sAuthz.DS") (parent := "g_core") (tags := "definition, plan-3.1")
A `DecisionSet` as three flags (allow, deny, noOpinion). Used for `PossibleDecisions`.
:::

:::definition "cad" (lean := "K8sAuthz.CAD") (parent := "g_core") (tags := "definition, plan-3.1")
`ConditionsAwareDecision` over a condition-map type `M`: an unconditional decision, a conditions map
(with flags for "has Deny condition" and "has Allow condition"), or a union as a cons-list of named
children. Uses {uses "dec"}[].
:::

:::definition "pd" (lean := "K8sAuthz.pd") (parent := "g_core") (tags := "definition, plan-3.1, P-37")
`PossibleDecisions` of a decision: the set of outcomes any resolution of the conditions can yield.
:::

:::definition "fd" (lean := "K8sAuthz.FD") (parent := "g_core") (tags := "definition, plan-3.1")
`FailureDecision`: `Deny` if a Deny is possible, otherwise `NoOpinion`. Never `Allow`.
:::

:::definition "folddown" (lean := "K8sAuthz.foldDown") (parent := "g_core") (tags := "definition, plan-3.1, P-41")
`FoldDown`: the legacy, unconditional view of a decision: itself if unconditional, else `FailureDecision`.
:::

:::definition "wf" (lean := "K8sAuthz.wf") (parent := "g_core") (tags := "definition, plan-3.1, P-4, P-6")
Builder invariants: a map has at least one of Deny or Allow conditions, a union is a proper list
of well-formed children.
:::

:::definition "good" (lean := "K8sAuthz.good") (parent := "g_core") (tags := "definition, plan-3.1, P-44")
`wf`, and for a conditional decision `FailureDecision ∈ PossibleDecisions`. Strictly stronger
than `wf`: see {uses "g1_needs_good"}[].
:::

:::definition "sem" (lean := "K8sAuthz.sem") (parent := "g_core") (tags := "definition, plan-3.1, P-37, P-28")
Reference semantics `⟦x⟧_o` of a decision under a total oracle on conditions maps: Deny beats
NoOpinion beats Allow inside a map, first non-NoOpinion in a union.
:::

:::theorem "has_one" (lean := "K8sAuthz.has_one") (parent := "g_core") (tags := "proved, plan-3.1")
Membership in a singleton decision set.
:::

:::theorem "cua_sem" (lean := "K8sAuthz.cua_sem") (parent := "g_core") (tags := "proved, plan-3.1")
A well-formed decision that contains an unconditional Allow or Deny never evaluates to NoOpinion.
:::

:::theorem "pd_list" (lean := "K8sAuthz.pd_list") (parent := "g_core") (tags := "proved, plan-3.1")
Shape of `PossibleDecisions` of a union list.
:::

:::theorem "sem_mem" (lean := "K8sAuthz.sem_mem") (parent := "g_core") (tags := "proved, plan-3.1, P-37")
For a well-formed decision, `sem t x ∈ PossibleDecisions x`: the possible-decisions set is sound.
:::

:::theorem "thm_only_has" (lean := "K8sAuthz.theOnly_has") (parent := "g_core") (tags := "proved, plan-3.1")
If a decision set has exactly one element, every member equals it.
:::

:::definition "step" (lean := "K8sAuthz.Step") (parent := "g_core") (tags := "definition, plan-3.1, P-25, P-27")
One agreeing partial-evaluation step under oracle `o`: a condition map replaced by its (clamped)
result, or a union collapsed when one outcome remains.
:::

:::definition "steps" (lean := "K8sAuthz.Steps") (parent := "g_core") (tags := "definition, plan-3.1")
Reflexive-transitive closure of {uses "step"}[].
:::

:::definition "refines" (lean := "K8sAuthz.Refines") (parent := "g_core") (tags := "definition, plan-3.1, P-25, P-27, P-28")
`Refines o x y`: `x` is obtained from `y` by agreeing partial evaluation. This is the Lean notion
of "what a caller may pass back to `EvaluateConditions`".
:::

:::theorem "steps_trans" (lean := "K8sAuthz.Steps.trans") (parent := "g_core") (tags := "proved, plan-3.1")
Transitivity of {uses "steps"}[].
:::

:::theorem "refinement_closed" (lean := "K8sAuthz.refinement_closed") (parent := "g_core") (tags := "proved, A-3, P-31")
A-3, closure part: a refinement of a refinement is a refinement.
:::

:::theorem "step_sem" (lean := "K8sAuthz.step_sem") (parent := "g_core") (tags := "proved, A-3, P-27")
A single agreeing step preserves `wf` and `sem`.
:::

:::theorem "refines_sem" (lean := "K8sAuthz.refines_sem") (parent := "g_core") (tags := "proved, A-3, P-25, P-27, P-28")
A-3 (confluence): `Refines o x y` and `wf y` give `wf x` and `⟦x⟧_o = ⟦y⟧_o`. Partial evaluation
never changes the reference decision.
:::

:::theorem "good_fd" (lean := "K8sAuthz.good_FD") (parent := "g_core") (tags := "proved, plan-3.1, P-44")
For a conditional `good` decision, `FailureDecision ∈ PossibleDecisions`.
:::

:::theorem "fd_ne_allow" (lean := "K8sAuthz.FD_ne_allow") (parent := "g_core") (tags := "proved, plan-3.1")
`FailureDecision` is never `Allow`: failing closed cannot admit a request.
:::

:::theorem "good_wf" (lean := "K8sAuthz.good_wf") (parent := "g_core") (tags := "proved, plan-3.1")
`good` implies `wf`.
:::

:::definition "world" (lean := "K8sAuthz.World") (parent := "g_authorizer") (tags := "definition, plan-3.1, P-K9")
A world: authorization-time attributes, admission-time data, a `Consistent` relation (data
describes the same request the attributes were derived from; attributes may know less), and the
instance's own `truth` for condition maps.
:::

:::definition "authorizer" (lean := "K8sAuthz.Authorizer") (parent := "g_authorizer") (tags := "definition, plan-3.1")
An authorizer is a record of functions with no embedded laws: name, `authorize`, `caa`
(`ConditionsAwareAuthorize`) and `eval` (`EvaluateConditions`). Laws are separate predicates, so
faulty authorizers stay expressible. Uses {uses "world"}[], {uses "cad"}[].
:::

:::definition "sound" (lean := "K8sAuthz.Sound") (parent := "g_authorizer") (tags := "definition, plan-3.1, S1, S2, S3, S4, P-44, P-84, P-20")
`Sound full A`: clauses S1 (`good`), S2 (never more permissive than the fold-down; Deny preserved),
S3 (Allow of the decision or of an evaluated refinement implies `full = Allow`), S4 (Deny-faithful).
Holds even when a remote authorizer fails.
:::

:::definition "lawful" (lean := "K8sAuthz.Lawful") (parent := "g_authorizer") (tags := "definition, plan-3.1, L2, L3, L4, P-37, P-41, P-27")
`Lawful Dom full A`: `Sound` plus, on `Dom ∧ Consistent`, L2 (`authorize = FoldDown caa`),
L3 (`full = ⟦caa⟧_truth`), L4 (evaluating any conditional refinement gives `full`).
:::

:::definition "guarded" (lean := "K8sAuthz.Guarded") (parent := "g_authorizer") (tags := "definition, plan-3.1, G1, G2, P-44, P-52, P-66")
`Guarded A`: for all inputs, whether consistent or not, the evaluation result lies in
`PossibleDecisions` (G1) and an Allow implies Allow was possible (G2).
:::

:::definition "guard" (lean := "K8sAuthz.guard") (parent := "g_authorizer") (tags := "definition, plan-3.1, A-2")
The union and webhook clamp: replace an out-of-range evaluation result by `FailureDecision`.
:::

:::theorem "guard_guarded" (lean := "K8sAuthz.guard_guarded") (parent := "g_authorizer") (tags := "proved, A-2, P-44, P-52")
A-2: `Guarded (guard A)` for every authorizer `A`, lawful or not.
:::

:::theorem "guard_inert" (lean := "K8sAuthz.guard_inert") (parent := "g_authorizer") (tags := "proved, A-2")
On a `Lawful` authorizer the guard never changes `eval` on consistent input.
:::

:::theorem "guard_sound" (lean := "K8sAuthz.guard_sound") (parent := "g_authorizer") (tags := "proved, A-2, P-44")
`guard A` is `Sound` when `A` is.
:::

:::theorem "guard_lawful" (lean := "K8sAuthz.guard_lawful") (parent := "g_authorizer") (tags := "proved, A-2")
`guard A` is `Lawful` when `A` is. The proof needs L3, since only `PD x ⊆ PD (caa a)` is known for a refinement.
:::

:::theorem "natural_l4" (lean := "K8sAuthz.natural_L4") (parent := "g_authorizer") (tags := "proved, plan-3.1, L4")
L4 follows from S1 (`good`) and L3 when `eval` is the natural evaluator, `sem` of its input under the authorizer's own truth.
:::

:::theorem "lawful_of_natural" (lean := "K8sAuthz.lawful_of_natural") (parent := "g_authorizer") (tags := "proved, plan-3.1")
Recipe for instances (the shape the Cedar instantiation will take): `authorize` is the fold-down, decisions are `good`, `eval` is the natural evaluator and `full` agrees with `sem` (L3) on consistent pairs, then the authorizer is `Lawful`. Uses {uses "natural_l4"}[].
:::

:::theorem "lawful_of_empty_consistent" (lean := "K8sAuthz.lawful_of_empty_consistent") (parent := "g_authorizer") (tags := "proved, A-8, vacuity-guard")
Vacuity guard: with an empty `Consistent` every `Lawful` clause holds trivially, so a world's
`Consistent` must be shown non-empty ({uses "w2_consistent_nontrivial"}[]).
:::

:::theorem "lawful_rename" (lean := "K8sAuthz.Lawful.rename") (parent := "g_authorizer") (tags := "proved, plan-3.1")
The name plays no role in `Lawful`; it matters only for `NamesOk` in a chain.
:::

:::theorem "w2_consistent_nontrivial" (lean := "K8sAuthz.W2_consistent_nontrivial") (parent := "g_authorizer") (tags := "proved, A-8")
The toy world `W2` has a `Consistent` that is neither empty nor total.
:::

:::theorem "g1_needs_good" (lean := "K8sAuthz.G1_needs_good") (parent := "g_authorizer") (tags := "negative, G1, P-44")
Negative: G1 "for every well-formed `x`" is false; a WF union with `PD = {Allow}` has `FD = NoOpinion ∉ PD`.
:::
