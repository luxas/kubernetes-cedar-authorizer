import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz

open Verso.Genre
open Verso.Genre.Manual
open Informal

set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true

#doc (Manual) "Layer 2: chain, enforcement, negative results (Spec/Chain, ChainN, Enforcement, Negative, Examples)" =>

Sources: `lean/K8sAuthz/Spec/Chain.lean`, `ChainN.lean`, `Enforcement.lean`, `Negative.lean`, `Examples.lean`. PLAN section 3.1 theorems A-1, A-4, A-6, A-8, A-9.

:::group "g_chain"
The two-member union authorizer `chain2` and the A-1 theorem.
:::

:::group "g_chainn"
Nested n-member chain `chainN` (not the flat Go union).
:::

:::group "g_enf"
Enforcement per admission invocation (A-4), unaware consumers (A-6).
:::

:::group "g_neg"
Negative theorems: statements that look right and are false.
:::

:::group "g_ex"
Compiled instances showing the predicates are not vacuous (A-8).
:::

:::definition "namesok" (lean := "K8sAuthz.namesOk") (parent := "g_chain") (tags := "definition, hypothesis-of-chain, P-34, P-42, P-46")
Member names are non-empty and distinct. This is the `NamesOk` hypothesis of `chain_lawful`; DNS-1123 is not modelled in the Lean test, only emptiness and distinctness.
:::

:::definition "chain_build" (lean := "K8sAuthz.build") (parent := "g_chain") (tags := "definition, P-33, P-36")
The union builder: fail closed to `FailureDecision` on invalid names, collapse to an unconditional decision when exactly one outcome remains, otherwise keep the union.
:::

:::definition "chain_leaf" (lean := "K8sAuthz.leaf") (parent := "g_chain") (tags := "definition, P-44")
One step of the evaluation walk: unconditional children return as is; a conditional child is routed by name and clamped into its own `PossibleDecisions`.
:::

:::definition "chain_evall" (lean := "K8sAuthz.evalL") (parent := "g_chain") (tags := "definition, P-44")
The evaluation walk over a union list (Go `union.go` evaluation loop).
:::

:::definition "chain_route" (lean := "K8sAuthz.route") (parent := "g_chain") (tags := "definition, P-44")
Route a child to the member with its name; an unknown name fails closed.
:::

:::definition "chain2" (lean := "K8sAuthz.chain2") (parent := "g_chain") (tags := "definition, A-1, P-41")
The two-member union authorizer. Uses {uses "chain_build"}[], {uses "chain_evall"}[], {uses "authorizer"}[].
:::

:::definition "chainfull" (lean := "K8sAuthz.chainFull") (parent := "g_chain") (tags := "definition, A-1")
Reference semantics of a chain: the first non-NoOpinion of the members' references.
:::

:::theorem "fold_allow" (lean := "K8sAuthz.fold_allow") (parent := "g_chain") (tags := "proved")
If the fold-down is Allow the decision is the unconditional Allow.
:::

:::theorem "fold_deny" (lean := "K8sAuthz.fold_deny") (parent := "g_chain") (tags := "proved")
If the fold-down is Deny, Deny is a possible decision.
:::

:::theorem "fold_noop" (lean := "K8sAuthz.fold_noOp") (parent := "g_chain") (tags := "proved")
For a `good` decision whose fold-down is NoOpinion, Deny is not a possible decision and it contains no unconditional Allow or Deny.
:::

:::theorem "wf_build" (lean := "K8sAuthz.wf_build") (parent := "g_chain") (tags := "proved, P-4")
`build` keeps well-formedness.
:::

:::theorem "good_build" (lean := "K8sAuthz.good_build") (parent := "g_chain") (tags := "proved, P-44")
`build true` of a well-formed non-unconditional decision is `good`.
:::

:::theorem "sem_build" (lean := "K8sAuthz.sem_build") (parent := "g_chain") (tags := "proved, P-37")
`build true` does not change the reference semantics.
:::

:::theorem "chain_folddown" (lean := "K8sAuthz.chain_foldDown") (parent := "g_chain") (tags := "proved, A-1, P-41, P-10")
The fold-down of a chain is the first non-NoOpinion fold-down of its members (members `good`, names ok).
:::

:::theorem "chain_l1" (lean := "K8sAuthz.chain_L1") (parent := "g_chain") (tags := "proved, A-1, S1, P-44")
The chain's decision is `good` when its members' decisions are.
:::

:::theorem "chain_l3" (lean := "K8sAuthz.chain_L3") (parent := "g_chain") (tags := "proved, A-1, L3, P-37")
Agreement: `chainFull = sem (caa chain)` given agreement of both members.
:::

:::theorem "chain_sem" (lean := "K8sAuthz.chain_sem") (parent := "g_chain") (tags := "proved, A-1, P-37")
The reference semantics of a chain decision is the `firstNo` of the members' reference semantics.
:::

:::theorem "chain_refine_shape" (lean := "K8sAuthz.chain_refine_shape") (parent := "g_chain") (tags := "proved, A-1, P-27")
Shape lemma: what a refinement of a chain decision can look like.
:::

:::theorem "chain_l4" (lean := "K8sAuthz.chain_L4") (parent := "g_chain") (tags := "proved, A-1, L4, P-27")
Refinement clause for a chain of lawful members: evaluating any conditional refinement gives `chainFull`.
:::

:::theorem "chain_sound" (lean := "K8sAuthz.chain_sound") (parent := "g_chain") (tags := "proved, A-1, S1, S2, S3, S4, P-44, P-84")
A chain of `Sound` members with valid names is `Sound` for `chainFull`.
:::

:::theorem "chain_lawful" (lean := "K8sAuthz.chain_lawful") (parent := "g_chain") (tags := "proved, A-1, L2, L3, L4, P-30, P-33, P-38, P-41, P-44, P-45, P-46")
**A-1.** A two-member chain of `Lawful` members with valid names is `Lawful`, on the domain `DA ∧ DB`, with `full` the first non-NoOpinion. Uses {uses "chain_sound"}[], {uses "chain_l3"}[], {uses "chain_l4"}[], {uses "chain_folddown"}[]. Known limit: the domain is the conjunction, not the weaker `DA ∧ (fullA = NoOpinion → DB)` (see {uses "gap_domain"}[]).
:::

:::theorem "chain_sound_deny_faithful" (lean := "K8sAuthz.chain_sound_of_deny_faithful") (parent := "g_chain") (tags := "proved, A-9, P-20, P-K1")
A-9, decision level: if each member is Allow-sound and Deny-faithful, the first-non-NoOpinion fold is Allow-sound.
:::

:::theorem "chain_deny_deny_faithful" (lean := "K8sAuthz.chain_deny_of_deny_faithful") (parent := "g_chain") (tags := "proved, A-9, P-20, P-K1")
A-9, Deny direction: a reference Deny is visible in the fold of Deny-faithful members.
:::

:::theorem "first_no_s2" (lean := "K8sAuthz.firstNo_S2") (parent := "g_chain") (tags := "proved, S2, P-84, P-10, P-49")
The one-sided fold-down clause S2 is preserved by `firstNo`.
:::

:::definition "nilauth" (lean := "K8sAuthz.nilAuth") (parent := "g_chainn") (tags := "definition")
The empty chain: always NoOpinion.
:::

:::theorem "nilauth_lawful" (lean := "K8sAuthz.nilAuth_lawful") (parent := "g_chainn") (tags := "proved, A-1")
The empty chain is `Lawful` for the always-NoOpinion reference.
:::

:::definition "member" (lean := "K8sAuthz.Member") (parent := "g_chainn") (tags := "definition")
A chain member bundled with its domain, reference semantics and `Lawful` proof.
:::

:::definition "chainn" (lean := "K8sAuthz.chainN") (parent := "g_chainn") (tags := "definition, A-1")
Nested chain: `chain2 m (chainN rest)`. The inner chain always has the fixed name "chain".
:::

:::definition "domn" (lean := "K8sAuthz.domN") (parent := "g_chainn") (tags := "definition")
The conjunction of the members' domains.
:::

:::definition "fulln" (lean := "K8sAuthz.fullN") (parent := "g_chainn") (tags := "definition")
The first non-NoOpinion over the members' reference semantics.
:::

:::definition "namesokn" (lean := "K8sAuthz.NamesOkN") (parent := "g_chainn") (tags := "definition, hypothesis-of-chain, P-34, P-42, P-46")
Member names are non-empty and differ from the inner chain's fixed name. Weaker than the real union condition: distinctness across all members is not part of it ({uses "gap_flat_union"}[]).
:::

:::theorem "chainn_name" (lean := "K8sAuthz.chainN_name") (parent := "g_chainn") (tags := "proved")
Every chain is named "chain".
:::

:::theorem "names_ok_chainn" (lean := "K8sAuthz.namesOk_chainN") (parent := "g_chainn") (tags := "proved")
Valid member names make `namesOk m (chainN rest)` hold.
:::

:::theorem "chainn_lawful" (lean := "K8sAuthz.chainN_lawful") (parent := "g_chainn") (tags := "proved, A-1, P-30, P-33, P-38")
**A-1 for n members**, by induction: a nested chain of lawful members with `NamesOkN` is `Lawful` for `fullN` on `domN`. Uses {uses "chain_lawful"}[], {uses "nilauth_lawful"}[].
:::

:::definition "served" (lean := "K8sAuthz.served") (parent := "g_enf") (tags := "definition, A-4, P-66, P-68")
The filter followed by the enforcer for a classified write: refused unless Allow is possible; an unconditional Allow is admitted; a conditional decision is evaluated through the guard.
:::

:::theorem "enforcement_forward" (lean := "K8sAuthz.enforcement_forward") (parent := "g_enf") (tags := "proved, A-4, P-66, P-68, P-72")
**A-4, forward direction**, from `Sound` alone: whatever the enforcer admits is allowed by the reference semantics.
:::

:::theorem "enforcement_exact" (lean := "K8sAuthz.enforcement_exact") (parent := "g_enf") (tags := "proved, A-4, P-66, P-67, P-68, P-69, P-72")
**A-4**: for a `Lawful` authorizer, one consistent `(a, d)` in the domain, `served = (full = Allow)`, per admission invocation. Hypotheses are listed in {uses "hyp_evaluator_issuer"}[], {uses "hyp_committed"}[], {uses "hyp_consistency"}[].
:::

:::theorem "chain_enforcement_exact" (lean := "K8sAuthz.chain_enforcement_exact") (parent := "g_enf") (tags := "proved, A-4")
A-4 for a two-member chain of `Lawful` members.
:::

:::theorem "chain_enforcement_forward" (lean := "K8sAuthz.chain_enforcement_forward") (parent := "g_enf") (tags := "proved, A-4")
A-4 forward direction for a chain of `Sound` members.
:::

:::theorem "unaware_fail_closed" (lean := "K8sAuthz.unaware_fail_closed") (parent := "g_enf") (tags := "proved, A-6, P-49, P-84, P-10")
**A-6**: a consumer that did not ask for conditions and receives `Allow` was given an unconditional Allow. A conditional decision never turns into an Allow.
:::

:::theorem "unaware_allow_is_full" (lean := "K8sAuthz.unaware_allow_is_full") (parent := "g_enf") (tags := "proved, A-6, P-49")
With `Consistent`, an `Allow` to an unaware consumer implies `full = Allow`.
:::

:::theorem "plan_lawful_guarded_clash" (lean := "K8sAuthz.plan_lawful_guarded_clash") (parent := "g_neg") (tags := "negative, review-A, P-44")
The first draft's `LawfulPlan` and `GuardedPlan` together force `full = Deny` on every consistent input with an unconditional decision, so they contradict each other as soon as some such input has a non-Deny `full`.
:::

:::theorem "a0_not_both" (lean := "K8sAuthz.A0_not_both") (parent := "g_neg") (tags := "negative, review-A")
Concrete witness for the clash: the always-NoOpinion authorizer is not both `LawfulPlan` and `GuardedPlan`, so the draft's A-8 (i) was false.
:::

:::theorem "l4_literal_false" (lean := "K8sAuthz.L4_literal_false") (parent := "g_neg") (tags := "negative, L4, P-27")
L4 with "any oracle agreeing at the root" is false for a truthful evaluator. The refinement relation is what makes L4 true.
:::

:::theorem "chain_needs_valid_names" (lean := "K8sAuthz.chain_needs_valid_names") (parent := "g_neg") (tags := "negative, A-1, P-34, P-42")
An empty (or invalid) member name makes the builder fail closed, so `Authorize` (which ignores names) and the fold-down of `caa` disagree: `NamesOk` cannot be dropped from {uses "chain_lawful"}[].
:::

:::theorem "chain_needs_good_members" (lean := "K8sAuthz.chain_needs_good_members") (parent := "g_neg") (tags := "negative, A-1, P-44")
A member whose decision is a union with an unconditional Allow leaf has `PD = {Allow}` but `FD = NoOpinion`; the chain's `authorize` consults the next member while its `caa` stops there. `good` cannot be dropped.
:::

:::theorem "union_eval_unconditional_is_fd" (lean := "K8sAuthz.union_eval_unconditional_is_FD") (parent := "g_neg") (tags := "negative, L4, P-52")
The shipped union returns `FailureDecision` for unconditional input, so L4 at unconditional input is false. This is why L4 is stated for conditional input only.
:::

:::theorem "fail_open" (lean := "K8sAuthz.fail_closed_to_noOp_is_fail_open") (parent := "g_neg") (tags := "negative, A-9, P-K1")
A member failing closed to NoOpinion where `full = Deny` lets a later member allow: fail-open.
:::

:::theorem "lawful_unconditional" (lean := "K8sAuthz.lawful_of_unconditional") (parent := "g_ex") (tags := "proved, A-8")
An authorizer whose decision is always the unconditional `f a` is `Lawful` for any domain.
:::

:::theorem "a0_lawful" (lean := "K8sAuthz.A0_lawful") (parent := "g_ex") (tags := "proved, A-8")
The always-NoOpinion authorizer `A0` is `Lawful`.
:::

:::theorem "a0_guarded" (lean := "K8sAuthz.A0_guarded") (parent := "g_ex") (tags := "proved, A-8")
`guard A0` is `Guarded`.
:::

:::theorem "a2_lawful" (lean := "K8sAuthz.A2_lawful") (parent := "g_ex") (tags := "proved, A-8")
The conditional toy authorizer `A2` over `Data = Bool` is `Lawful`.
:::

:::theorem "a2_guarded" (lean := "K8sAuthz.A2_guarded") (parent := "g_ex") (tags := "proved, A-8")
`guard A2` is `Guarded`.
:::

:::theorem "a2_guard_lawful" (lean := "K8sAuthz.A2_guard_lawful") (parent := "g_ex") (tags := "proved, A-8")
`guard A2` is `Lawful`.
:::

:::theorem "a2_enforcement" (lean := "K8sAuthz.A2_enforcement") (parent := "g_ex") (tags := "proved, A-8, A-4")
Enforcement for `A2`: `served` equals `full = Allow` on consistent input.
:::

:::theorem "a2b_lawful" (lean := "K8sAuthz.A2b_lawful") (parent := "g_ex") (tags := "proved, A-8")
`A2` renamed to "toy2" is `Lawful`.
:::

:::theorem "names_a2_a2b" (lean := "K8sAuthz.names_A2_A2b") (parent := "g_ex") (tags := "proved, A-8")
The names of `A2` and `A2b` are valid and distinct (by `decide`).
:::

:::theorem "chain_a2_lawful" (lean := "K8sAuthz.chain_A2_lawful") (parent := "g_ex") (tags := "proved, A-8, A-1")
The chain `A2`, `A2b` is `Lawful`.
:::

:::theorem "chain_a2_enforcement" (lean := "K8sAuthz.chain_A2_enforcement") (parent := "g_ex") (tags := "proved, A-8, A-4")
Enforcement for that chain.
:::

:::theorem "a0p_lawful" (lean := "K8sAuthz.A0'_lawful") (parent := "g_ex") (tags := "proved, A-8")
An always-NoOpinion member over `W2` is `Lawful`.
:::

:::theorem "chain_a0p_a2_lawful" (lean := "K8sAuthz.chain_A0'_A2_lawful") (parent := "g_ex") (tags := "proved, A-8, A-1")
A chain of a NoOpinion member and `A2` is `Lawful`.
:::

:::definition "ms2" (lean := "K8sAuthz.ms2") (parent := "g_ex") (tags := "definition, A-8")
A concrete list of members for `chainN`; a compiled `example` in `Examples.lean` shows `chainN ms2` is `Lawful`.
:::

