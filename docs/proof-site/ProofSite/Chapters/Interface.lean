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
Everything here is proved once over an abstract condition-map type `ConditionsMap`; the bridge layer instantiates
`ConditionsMap` with the mirror's `ConditionsMap`.

Status tags: `proved` (Lean theorem, no `sorry`), `definition`, `hypothesis` (a `Prop` the reader
must discharge), `negative` (a theorem showing that an obvious-looking statement is false),
`not-mechanised` (stated in PLAN or the KEP, no Lean declaration).

:::group "group_core"
The toy model of `ConditionsAwareDecision` and its reference semantics.
:::

:::group "group_authorizer"
The authorizer record and the three predicates `Sound`, `Lawful`, `Guarded`.
:::

:::definition "decision" (lean := "K8sAuthz.Decision") (parent := "group_core") (tags := "definition, plan-3.1")
A decision: `allow`, `deny` or `noOpinion` (NoOpinion).
:::

:::definition "decision_set" (lean := "K8sAuthz.DecisionSet") (parent := "group_core") (tags := "definition, plan-3.1")
A `DecisionSet` as three flags (allow, deny, noOpinion). Used for `PossibleDecisions`.
:::

:::definition "conditions_aware_decision" (lean := "K8sAuthz.ConditionsAwareDecision") (parent := "group_core") (tags := "definition, plan-3.1")
`ConditionsAwareDecision` over a condition-map type `ConditionsMap`: an unconditional decision, a conditions map
(with flags for "has Deny condition" and "has Allow condition"), or a union as a cons-list of named
children. Uses {uses "decision"}[].
:::

:::definition "possible_decisions" (lean := "K8sAuthz.possibleDecisions") (parent := "group_core") (tags := "definition, plan-3.1, P-37")
`PossibleDecisions` of a decision: the set of outcomes any resolution of the conditions can yield.
:::

:::definition "failure_decision" (lean := "K8sAuthz.failureDecision") (parent := "group_core") (tags := "definition, plan-3.1")
`FailureDecision`: `Deny` if a Deny is possible, otherwise `NoOpinion`. Never `Allow`.
:::

:::definition "fold_down" (lean := "K8sAuthz.foldDown") (parent := "group_core") (tags := "definition, plan-3.1, P-41")
`FoldDown`: the legacy, unconditional view of a decision: itself if unconditional, else `FailureDecision`.
:::

:::definition "well_formed" (lean := "K8sAuthz.wellFormed") (parent := "group_core") (tags := "definition, plan-3.1, P-4, P-6")
Builder invariants: a map has at least one of Deny or Allow conditions, a union is a proper list
of well-formed children.
:::

:::definition "good" (lean := "K8sAuthz.good") (parent := "group_core") (tags := "definition, plan-3.1, P-44")
`wellFormed`, and for a conditional decision `FailureDecision ∈ PossibleDecisions`. Strictly stronger
than `wellFormed`: see {uses "g1_needs_good"}[].
:::

:::definition "reference_semantics" (lean := "K8sAuthz.referenceSemantics") (parent := "group_core") (tags := "definition, plan-3.1, P-37, P-28")
Reference semantics `⟦x⟧_o` of a decision under a total oracle on conditions maps: Deny beats
NoOpinion beats Allow inside a map, first non-NoOpinion in a union.
:::

:::theorem "has_one" (lean := "K8sAuthz.has_singleton") (parent := "group_core") (tags := "proved, plan-3.1")
Membership in a singleton decision set.
:::

:::theorem "contains_unconditional_allow_or_deny_reference_semantics" (lean := "K8sAuthz.containsUnconditionalAllowOrDeny_referenceSemantics") (parent := "group_core") (tags := "proved, plan-3.1")
A well-formed decision that contains an unconditional Allow or Deny never evaluates to NoOpinion.
:::

:::theorem "possible_decisions_list" (lean := "K8sAuthz.possibleDecisions_list") (parent := "group_core") (tags := "proved, plan-3.1")
Shape of `PossibleDecisions` of a union list.
:::

:::theorem "reference_semantics_mem" (lean := "K8sAuthz.referenceSemantics_mem") (parent := "group_core") (tags := "proved, plan-3.1, P-37")
For a well-formed decision, `referenceSemantics t x ∈ PossibleDecisions x`: the possible-decisions set is sound.
:::

:::theorem "theorem_only_has" (lean := "K8sAuthz.theOnly_has") (parent := "group_core") (tags := "proved, plan-3.1")
If a decision set has exactly one element, every member equals it.
:::

:::definition "step" (lean := "K8sAuthz.Step") (parent := "group_core") (tags := "definition, plan-3.1, P-25, P-27")
One agreeing partial-evaluation step under oracle `o`: a condition map replaced by its (clamped)
result, or a union collapsed when one outcome remains.
:::

:::definition "steps" (lean := "K8sAuthz.Steps") (parent := "group_core") (tags := "definition, plan-3.1")
Reflexive-transitive closure of {uses "step"}[].
:::

:::definition "refines" (lean := "K8sAuthz.Refines") (parent := "group_core") (tags := "definition, plan-3.1, P-25, P-27, P-28")
`Refines o x y`: `x` is obtained from `y` by agreeing partial evaluation. This is the Lean notion
of "what a caller may pass back to `EvaluateConditions`".
:::

:::theorem "steps_trans" (lean := "K8sAuthz.Steps.trans") (parent := "group_core") (tags := "proved, plan-3.1")
Transitivity of {uses "steps"}[].
:::

:::theorem "refinement_closed" (lean := "K8sAuthz.refinement_closed") (parent := "group_core") (tags := "proved, A-3, P-31")
A-3, closure part: a refinement of a refinement is a refinement.
:::

:::theorem "step_reference_semantics" (lean := "K8sAuthz.step_referenceSemantics") (parent := "group_core") (tags := "proved, A-3, P-27")
A single agreeing step preserves `wellFormed` and `referenceSemantics`.
:::

:::theorem "refines_reference_semantics" (lean := "K8sAuthz.refines_referenceSemantics") (parent := "group_core") (tags := "proved, A-3, P-25, P-27, P-28")
A-3 (confluence): `Refines o x y` and `wellFormed y` give `wellFormed x` and `⟦x⟧_o = ⟦y⟧_o`. Partial evaluation
never changes the reference decision.
:::

:::theorem "good_failure_decision" (lean := "K8sAuthz.good_failureDecision") (parent := "group_core") (tags := "proved, plan-3.1, P-44")
For a conditional `good` decision, `FailureDecision ∈ PossibleDecisions`.
:::

:::theorem "failure_decision_ne_allow" (lean := "K8sAuthz.failureDecision_ne_allow") (parent := "group_core") (tags := "proved, plan-3.1")
`FailureDecision` is never `Allow`: failing closed cannot admit a request.
:::

:::theorem "good_well_formed" (lean := "K8sAuthz.good_wellFormed") (parent := "group_core") (tags := "proved, plan-3.1")
`good` implies `wellFormed`.
:::

:::definition "world" (lean := "K8sAuthz.World") (parent := "group_authorizer") (tags := "definition, plan-3.1, P-K9")
A world: authorization-time attributes, admission-time data, a `Consistent` relation (data
describes the same request the attributes were derived from; attributes may know less), and the
instance's own `truth` for condition maps.
:::

:::definition "authorizer" (lean := "K8sAuthz.Authorizer") (parent := "group_authorizer") (tags := "definition, plan-3.1")
An authorizer is a record of functions with no embedded laws: name, `authorize`, `conditionsAwareAuthorize`
(`ConditionsAwareAuthorize`) and `evaluateConditions` (`EvaluateConditions`). Laws are separate predicates, so
faulty authorizers stay expressible. Uses {uses "world"}[], {uses "conditions_aware_decision"}[].
:::

:::definition "sound" (lean := "K8sAuthz.Sound") (parent := "group_authorizer") (tags := "definition, plan-3.1, S1, S2, S3, S4, P-44, P-84, P-20")
`Sound full A`: clauses S1 (`good`), S2 (never more permissive than the fold-down; Deny preserved),
S3 (Allow of the decision or of an evaluated refinement implies `full = Allow`), S4 (Deny-faithful).
Holds even when a remote authorizer fails.
:::

:::definition "lawful" (lean := "K8sAuthz.Lawful") (parent := "group_authorizer") (tags := "definition, plan-3.1, L2, L3, L4, P-37, P-41, P-27")
`Lawful Domain full A`: `Sound` plus, on `Domain ∧ Consistent`, L2 (`authorize = FoldDown conditionsAwareAuthorize`),
L3 (`full = ⟦conditionsAwareAuthorize⟧_truth`), L4 (evaluating any conditional refinement gives `full`).
:::

:::definition "guarded" (lean := "K8sAuthz.Guarded") (parent := "group_authorizer") (tags := "definition, plan-3.1, G1, G2, P-44, P-52, P-66")
`Guarded A`: for all inputs, whether consistent or not, the evaluation result lies in
`PossibleDecisions` (G1) and an Allow implies Allow was possible (G2).
:::

:::definition "guard" (lean := "K8sAuthz.guard") (parent := "group_authorizer") (tags := "definition, plan-3.1, A-2")
The union and webhook clamp: replace an out-of-range evaluation result by `FailureDecision`.
:::

:::theorem "guard_guarded" (lean := "K8sAuthz.guard_guarded") (parent := "group_authorizer") (tags := "proved, A-2, P-44, P-52")
A-2: `Guarded (guard A)` for every authorizer `A`, lawful or not.
:::

:::theorem "guard_inert" (lean := "K8sAuthz.guard_inert") (parent := "group_authorizer") (tags := "proved, A-2")
On a `Lawful` authorizer the guard never changes `evaluateConditions` on consistent input.
:::

:::theorem "guard_sound" (lean := "K8sAuthz.guard_sound") (parent := "group_authorizer") (tags := "proved, A-2, P-44")
`guard A` is `Sound` when `A` is.
:::

:::theorem "guard_lawful" (lean := "K8sAuthz.guard_lawful") (parent := "group_authorizer") (tags := "proved, A-2")
`guard A` is `Lawful` when `A` is. The proof needs L3, since only `PossibleDecisions x ⊆ PossibleDecisions (conditionsAwareAuthorize a)` is known for a refinement.
:::

:::theorem "natural_l4" (lean := "K8sAuthz.natural_L4") (parent := "group_authorizer") (tags := "proved, plan-3.1, L4")
L4 follows from S1 (`good`) and L3 when `evaluateConditions` is the natural evaluator, `referenceSemantics` of its input under the authorizer's own truth.
:::

:::theorem "lawful_of_natural" (lean := "K8sAuthz.lawful_of_natural") (parent := "group_authorizer") (tags := "proved, plan-3.1")
Recipe for instances (the shape the Cedar instantiation will take): `authorize` is the fold-down, decisions are `good`, `evaluateConditions` is the natural evaluator and `full` agrees with `referenceSemantics` (L3) on consistent pairs, then the authorizer is `Lawful`. Uses {uses "natural_l4"}[].
:::

:::theorem "lawful_of_empty_consistent" (lean := "K8sAuthz.lawful_of_empty_consistent") (parent := "group_authorizer") (tags := "proved, A-8, vacuity-guard")
Vacuity guard: with an empty `Consistent` every `Lawful` clause holds trivially, so a world's
`Consistent` must be shown non-empty ({uses "toy_world_consistent_nontrivial"}[]).
:::

:::theorem "lawful_rename" (lean := "K8sAuthz.Lawful.rename") (parent := "group_authorizer") (tags := "proved, plan-3.1")
The name plays no role in `Lawful`; it matters only for `NamesAreValid` in a chain.
:::

:::theorem "toy_world_consistent_nontrivial" (lean := "K8sAuthz.toyWorld_consistent_nontrivial") (parent := "group_authorizer") (tags := "proved, A-8")
The toy world `toyWorld` has a `Consistent` that is neither empty nor total.
:::

:::theorem "g1_needs_good" (lean := "K8sAuthz.G1_needs_good") (parent := "group_authorizer") (tags := "negative, G1, P-44")
Negative: G1 "for every well-formed `x`" is false; a wellFormed union with `PossibleDecisions = {Allow}` has `failureDecision = NoOpinion ∉ PossibleDecisions`.
:::
