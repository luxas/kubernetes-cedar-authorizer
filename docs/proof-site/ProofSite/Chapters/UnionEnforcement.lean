import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz
-- earlier chapters are imported so that dependencies on their nodes are inferred too
import ProofSite.Chapters.Interface

open Verso.Genre
open Verso.Genre.Manual
open Informal

-- Dependencies between nodes are inferred from the real Lean terms (statement type and proof
-- body), not hand-written.
set_option verso.blueprint.autoDeps true
set_option verso.docstring.allowMissing true


#doc (Manual) "Layer 2: union, enforcement, examples and counterexamples (Spec/Union, Enforcement, Examples)" =>

Sources: `lean/K8sAuthz/Spec/Union.lean`, `Spec/Enforcement.lean`, `lean/K8sAuthz/Examples/NonVacuity.lean` and `Examples/Counterexamples.lean`; proofs in `lean/K8sAuthz/Proofs/Union.lean` and `Proofs/Enforcement.lean`. PLAN section 3.1 theorems A-1, A-4, A-6, A-8, A-9.

The union authorizer is a list of named members. It proves `Sound` and `Lawful` itself, from the same predicates of its members and valid names; its refinements are composed from the members' refinements. Nothing under `Spec/` imports the examples.

:::group "group_union"
The union authorizer over any number of named members, and what it inherits from them.
:::

:::group "group_enforcement"
Admission enforcement: the request is served exactly when the full decision is Allow.
:::

:::group "group_examples"
Non-vacuity: lawful authorizers and unions of two, three, nested, forwarding and differing members over a toy world.
:::

:::group "group_counterexamples"
Counterexamples: what breaks when a premise is dropped.
:::

:::definition "named_authorizer" (lean := "K8sAuthz.NamedAuthorizer") (parent := "group_union") (tags := "definition")
Go `union.NamedAuthorizer` (`union.go:48-54`). The name belongs to the union, not to the authorizer.
:::

:::definition "find_authorizer" (lean := "K8sAuthz.findAuthorizer") (parent := "group_union") (tags := "definition")
Go `nameToAuthorizer[authorizerName]` (`union.go:187-190`).
:::

:::definition "union_authorize" (lean := "K8sAuthz.unionAuthorize") (parent := "group_union") (tags := "definition")
Go `unionAuthzHandler.Authorize` (`union.go:77-99`): the first member that is not NoOpinion.
:::

:::theorem "first_non_no_opinion_not_more_permissive" (lean := "K8sAuthz.FirstNonNoOpinionNotMorePermissive, K8sAuthz.firstNonNoOpinion_notMorePermissive") (parent := "group_union") (tags := "proved, statement, A-1, P-10, P-49, P-84")
If each member is no more permissive than its `full` and keeps its Deny, so is the first non-NoOpinion of the members against the first non-NoOpinion of the `full`s.
:::

:::theorem "first_non_no_opinion_allow_sound" (lean := "K8sAuthz.FirstNonNoOpinionAllowSound, K8sAuthz.firstNonNoOpinion_allowSound") (parent := "group_union") (tags := "proved, statement, A-9, P-20, P-K1")
The first non-NoOpinion of the member results is Allow only if that of the `full`s is, when each member allows only what its `full` allows and the first member keeps a Deny of its `full`.
:::

:::theorem "fail_closed_to_no_opinion_is_fail_open" (lean := "K8sAuthz.FailClosedToNoOpinionIsFailOpen, K8sAuthz.fail_closed_to_noOpinion_is_fail_open") (parent := "group_union") (tags := "negative, statement, A-9, P-K1")
A member that fails closed to NoOpinion where its `full` is Deny makes the union fail open: there are member results that allow only what their `full`s allow, whose union is Allow while the union of the `full`s is not. This is why `Sound` demands that a Deny is kept. The statement is about the four decisions only; `Examples.union_needs_denyFaithful` is the same with two members.
:::

:::definition "union_conditions_aware_authorize" (lean := "K8sAuthz.unionConditionsAwareAuthorize") (parent := "group_union") (tags := "definition")
The children Go `unionAuthzHandler.ConditionsAwareAuthorize` adds (`union.go:103-126`): each member's decision under its name, stopping after the first that contains an unconditional Allow or Deny.
:::

:::definition "evaluate_child" (lean := "K8sAuthz.evaluateChild") (parent := "group_union") (tags := "definition")
What one child contributes in Go `unionAuthzHandler.EvaluateConditions` (`union.go:144-170`): an unconditional child is its decision; a conditional child is evaluated by the member with its name, clamped into the child's possible decisions; an unknown name fails closed.
:::

:::definition "union_evaluate_conditions" (lean := "K8sAuthz.unionEvaluateConditions") (parent := "group_union") (tags := "definition")
Go `unionAuthzHandler.EvaluateConditions` on the children of a union decision (`union.go:144-185`): the first child that does not come out as NoOpinion.
:::

:::definition "union" (lean := "K8sAuthz.union") (parent := "group_union") (tags := "definition, plan-3.1, A-1")
Go `union.New` (`union.go:57-73`). A decision that is not a union fails closed (`union.go:134-136`). The union has no interpretation.
:::

:::theorem "union_evaluate_conditions_clamped" (lean := "K8sAuthz.UnionEvaluateConditionsClamped, K8sAuthz.union_evaluateConditions_clamped") (parent := "group_union") (tags := "proved, statement, A-2, P-44, P-52")
The union clamps its members. Whatever the members answer, the union's evaluation of a union decision whose children are good is one of that decision's possible decisions. There is no premise on the members: this is what `guard` in `evaluateChild` is for. For a child that is only well-formed it can fail (`Examples.good_needs_more_than_wellFormed`).
:::

:::definition "union_member" (lean := "K8sAuthz.UnionMember") (parent := "group_union") (tags := "definition")
A member of a union together with the reference objects it is judged against.
:::

:::definition "union_member_named_authorizer" (lean := "K8sAuthz.UnionMember.namedAuthorizer") (parent := "group_union") (tags := "definition")
The name and the authorizer of a member, as Go `union.New` takes them.
:::

:::definition "union_of_members" (lean := "K8sAuthz.unionOfMembers") (parent := "group_union") (tags := "definition, plan-3.1, A-1")
The union of the members' authorizers.
:::

:::definition "union_full" (lean := "K8sAuthz.unionFull") (parent := "group_union") (tags := "definition")
The meaning of a union: the first member `full` that is not NoOpinion.
:::

:::definition "union_domain" (lean := "K8sAuthz.unionDomain") (parent := "group_union") (tags := "definition")
The union is exact where every member is.
:::

:::definition "children_refine" (lean := "K8sAuthz.childrenRefine") (parent := "group_union") (tags := "definition")
A list of children follows the members in order, each child a refinement its own member accepts, and ends after the first child that contains an unconditional Allow or Deny.
:::

:::definition "union_refinements" (lean := "K8sAuthz.unionRefinements") (parent := "group_union") (tags := "definition")
The refinements of a union, composed from the members': what the builder returns for children that are refinements of the members' decisions.
:::

:::theorem "union_sound" (lean := "K8sAuthz.UnionSound, K8sAuthz.union_sound") (parent := "group_union") (tags := "proved, statement, A-1, P-10, P-20, P-44, P-84")
A union of `Sound` members with valid names is `Sound`.
:::

:::theorem "union_lawful" (lean := "K8sAuthz.UnionLawful, K8sAuthz.union_lawful") (parent := "group_union") (tags := "proved, statement, A-1, P-30, P-33, P-38, P-41, P-44, P-45, P-46")
A union of `Lawful` members with valid names is `Lawful`, for the first member `full` that is not NoOpinion, where every member is in its domain.
:::

:::theorem "union_partial_evaluation_safe" (lean := "K8sAuthz.UnionPartialEvaluationSafe, K8sAuthz.union_partialEvaluationSafe") (parent := "group_union") (tags := "proved, statement, A-3, P-25, P-27")
A function that is safe for every member is safe for the union. With `PlainPartialEvaluationSafe` this is the statement for a function applied across authorizers: it has to agree with each member's own interpretation.
:::

:::theorem "union_of_plain_partial_evaluation_safe" (lean := "K8sAuthz.UnionOfPlainPartialEvaluationSafe, K8sAuthz.unionOfPlain_partialEvaluationSafe") (parent := "group_union") (tags := "proved, statement, A-3, P-25, P-27")
A function applied across authorizers has to agree with each member's interpretation. For members that define their own conditions and are judged with the refinements their interpretation gives, a function that agrees with every member's interpretation is safe for the union.
:::

:::definition "served" (lean := "K8sAuthz.served") (parent := "group_enforcement") (tags := "definition, A-4, P-66, P-68")
Whether a write with attributes `a` and data `d` is admitted.
:::

:::theorem "enforcement_forward" (lean := "K8sAuthz.EnforcementForward, K8sAuthz.enforcement_forward") (parent := "group_enforcement") (tags := "proved, statement, A-4, P-66, P-68, P-72")
Whatever is admitted is allowed, for a `Sound` authorizer: also where it fails closed.
:::

:::theorem "enforcement_exact" (lean := "K8sAuthz.EnforcementExact, K8sAuthz.enforcement_exact") (parent := "group_enforcement") (tags := "proved, statement, A-4, P-66, P-67, P-68, P-69, P-72")
A write is admitted exactly when it is allowed, for a `Lawful` authorizer in its domain, per admission invocation. Further hypotheses of the request-level statement are in `K8sAuthz.Spec.Hypotheses`.
:::

:::theorem "union_enforcement_forward" (lean := "K8sAuthz.UnionEnforcementForward, K8sAuthz.union_enforcement_forward") (parent := "group_enforcement") (tags := "proved, statement, A-4")
`EnforcementForward` for a union of `Sound` members.
:::

:::theorem "union_enforcement_exact" (lean := "K8sAuthz.UnionEnforcementExact, K8sAuthz.union_enforcement_exact") (parent := "group_enforcement") (tags := "proved, statement, A-4")
`EnforcementExact` for a union of `Lawful` members.
:::

:::theorem "unaware_fail_closed" (lean := "K8sAuthz.UnawareFailClosed, K8sAuthz.unaware_fail_closed") (parent := "group_enforcement") (tags := "proved, statement, A-6, P-10, P-49, P-84")
A caller that does not ask for conditions never turns a conditional decision into an Allow: if `authorize` says Allow, the decision is an unconditional Allow.
:::

:::theorem "unaware_allow_is_full" (lean := "K8sAuthz.UnawareAllowIsFull, K8sAuthz.unaware_allow_is_full") (parent := "group_enforcement") (tags := "proved, statement, A-6, P-49")
An Allow given to a caller that does not ask for conditions is an Allow of `full`.
:::

:::definition "examples_toy_world" (lean := "K8sAuthz.Examples.toyWorld") (parent := "group_examples") (tags := "definition")
Attributes `none` (the authorizer does not know the data yet) or `some b`; data `b : Bool`.
:::

:::theorem "examples_toy_world_consistent_nontrivial" (lean := "K8sAuthz.Examples.toyWorld_consistent_nontrivial") (parent := "group_examples") (tags := "proved")
`Consistent` is neither empty nor total, and the attributes know less than the data.
:::

:::definition "examples_data_is_true" (lean := "K8sAuthz.Examples.dataIsTrue") (parent := "group_examples") (tags := "definition")
"The data bit is set", with its own evaluate function.
:::

:::definition "examples_toy_authorizer" (lean := "K8sAuthz.Examples.toyAuthorizer") (parent := "group_examples") (tags := "definition")
Allows when the data bit is set. Without the data it returns one Allow condition.
:::

:::theorem "examples_toy_authorizer_lawful" (lean := "K8sAuthz.Examples.toyAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
The toy authorizer, which issues one self-evaluating Allow condition, is `Lawful`.
:::

:::theorem "examples_toy_authorizer_self_evaluation_agrees" (lean := "K8sAuthz.Examples.toyAuthorizer_selfEvaluationAgrees") (parent := "group_examples") (tags := "proved")
The condition's own evaluate function agrees with the authorizer's interpretation.
:::

:::theorem "examples_toy_authorizer_self_evaluation_safe" (lean := "K8sAuthz.Examples.toyAuthorizer_selfEvaluationSafe") (parent := "group_examples") (tags := "proved")
So evaluating the conditions that can evaluate themselves is safe for it.
:::

:::theorem "examples_toy_authorizer_enforcement" (lean := "K8sAuthz.Examples.toyAuthorizer_enforcement") (parent := "group_examples") (tags := "proved")
For the toy authorizer the request is served exactly when its full decision is Allow.
:::

:::definition "examples_strict_interpretation" (lean := "K8sAuthz.Examples.strictInterpretation") (parent := "group_examples") (tags := "definition")
What the strict authorizer means by its conditions.
:::

:::definition "examples_strict_authorizer" (lean := "K8sAuthz.Examples.strictAuthorizer") (parent := "group_examples") (tags := "definition")
Denies when the data bit is not set. Otherwise its NoOpinion condition errors, which gives NoOpinion and shadows its Allow condition.
:::

:::theorem "examples_strict_authorizer_lawful" (lean := "K8sAuthz.Examples.strictAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
The strict authorizer, whose map has Deny, NoOpinion and Allow conditions and a NoOpinion condition that errors, is `Lawful`.
:::

:::theorem "examples_no_opinion_authorizer_lawful" (lean := "K8sAuthz.Examples.noOpinionAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
The authorizer that always answers NoOpinion is `Lawful`.
:::

:::definition "examples_two_members" (lean := "K8sAuthz.Examples.twoMembers") (parent := "group_examples") (tags := "definition")
Two members.
:::

:::theorem "examples_two_members_lawful" (lean := "K8sAuthz.Examples.twoMembers_lawful") (parent := "group_examples") (tags := "proved")
A union of two lawful members is `Lawful`, by `union_lawful`.
:::

:::theorem "examples_two_members_enforcement" (lean := "K8sAuthz.Examples.twoMembers_enforcement") (parent := "group_examples") (tags := "proved")
For the union of two members the request is served exactly when the union's full decision is Allow.
:::

:::definition "examples_three_members" (lean := "K8sAuthz.Examples.threeMembers") (parent := "group_examples") (tags := "definition")
Three members, the middle one conditional.
:::

:::theorem "examples_three_members_lawful" (lean := "K8sAuthz.Examples.threeMembers_lawful") (parent := "group_examples") (tags := "proved")
A union of three members, the middle one conditional, is `Lawful`.
:::

:::theorem "examples_three_members_self_evaluation_safe" (lean := "K8sAuthz.Examples.threeMembers_selfEvaluationSafe") (parent := "group_examples") (tags := "proved")
Evaluating the conditions that can evaluate themselves is safe for the union: `toy` has such a condition, the other two members have none. Each member defines its own conditions, and the function agrees with each member's interpretation (`unionOfPlain_partialEvaluationSafe`).
:::

:::theorem "examples_three_members_partial_evaluation_exact" (lean := "K8sAuthz.Examples.threeMembers_partialEvaluationExact") (parent := "group_examples") (tags := "proved")
So `Lawful` and the safe function together say what evaluating the partially evaluated decision gives: the union's `full`.
:::

:::theorem "examples_three_members_partial_evaluation_allow_sound" (lean := "K8sAuthz.Examples.threeMembers_partialEvaluationAllowSound") (parent := "group_examples") (tags := "proved")
And on every consistent request, also outside a domain, what partial evaluation leaves allows only if the union's `full` allows.
:::

:::definition "examples_inner_member" (lean := "K8sAuthz.Examples.innerMember") (parent := "group_examples") (tags := "definition")
A union as a member of another union.
:::

:::theorem "examples_nested_members_lawful" (lean := "K8sAuthz.Examples.nestedMembers_lawful") (parent := "group_examples") (tags := "proved")
A union with a union as a member is `Lawful`.
:::

:::theorem "examples_forwarding_lawful" (lean := "K8sAuthz.Examples.forwarding_lawful") (parent := "group_examples") (tags := "proved")
An authorizer that forwards every call to a `Lawful` remote authorizer is `Lawful` with the same domain, full decision and refinements. This is the shape of a webhook in front of a remote authorizer.
:::

:::definition "examples_forwarding_member" (lean := "K8sAuthz.Examples.forwardingMember") (parent := "group_examples") (tags := "definition")
In front of a union it returns union decisions, and it can be a member of a local union.
:::

:::theorem "examples_forwarding_members_lawful" (lean := "K8sAuthz.Examples.forwardingMembers_lawful") (parent := "group_examples") (tags := "proved")
A union with a forwarding member in front of a remote union is `Lawful`.
:::

:::definition "examples_set_authorizer" (lean := "K8sAuthz.Examples.setAuthorizer") (parent := "group_examples") (tags := "definition")
Reads `check` as "the data bit is set".
:::

:::definition "examples_unset_authorizer" (lean := "K8sAuthz.Examples.unsetAuthorizer") (parent := "group_examples") (tags := "definition")
Reads the same `check` as "the data bit is not set".
:::

:::theorem "examples_set_authorizer_lawful" (lean := "K8sAuthz.Examples.setAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
The authorizer that reads its condition as true when the data is set is `Lawful`.
:::

:::theorem "examples_unset_authorizer_lawful" (lean := "K8sAuthz.Examples.unsetAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
The authorizer that reads the same condition as true when the data is unset is `Lawful`.
:::

:::theorem "examples_differing_members_lawful" (lean := "K8sAuthz.Examples.differingMembers_lawful") (parent := "group_examples") (tags := "proved")
A union of two members that interpret the same condition differently is `Lawful`: the interpretation is per authorizer.
:::

:::definition "examples_allow_everything_authorizer" (lean := "K8sAuthz.Examples.allowEverythingAuthorizer") (parent := "group_examples") (tags := "definition")
A member that answers Allow to everything. It is not `Sound` for any sensible `full`.
:::

:::definition "examples_deny_only_child" (lean := "K8sAuthz.Examples.denyOnlyChild") (parent := "group_examples") (tags := "definition")
A child that can only deny or give NoOpinion.
:::

:::definition "examples_fails_closed_authorizer" (lean := "K8sAuthz.Examples.failsClosedAuthorizer") (parent := "group_examples") (tags := "definition")
Like `toyAuthorizer` when it knows the data bit. When it does not, it fails closed with an unconditional NoOpinion instead of returning a condition, as a webhook does when the remote call fails.
:::

:::theorem "examples_fails_closed_authorizer_lawful" (lean := "K8sAuthz.Examples.failsClosedAuthorizer_lawful") (parent := "group_examples") (tags := "proved")
It is `Lawful` for `toyFull` on the requests where it knows the data bit (a domain that is not everything), and therefore `Sound` on every consistent request, also where it fails closed.
:::

:::theorem "examples_fails_closed_authorizer_not_lawful_everywhere" (lean := "K8sAuthz.Examples.failsClosedAuthorizer_not_lawful_everywhere") (parent := "group_examples") (tags := "negative")
It is not exact outside that domain, whatever refinements it is judged with: without the data bit it answers NoOpinion where `toyFull` allows. So `Sound` is the weaker predicate.
:::

:::theorem "examples_good_needs_more_than_well_formed" (lean := "K8sAuthz.Examples.good_needs_more_than_wellFormed") (parent := "group_counterexamples") (tags := "negative")
`good` asks for more than `wellFormed`. A union of an unconditional Allow alone is well-formed, but only Allow is possible and its failure decision is NoOpinion. No clamp could put an evaluation of it inside its possible decisions and fail closed at once; the builder never returns it.
:::

:::definition "examples_constant_authorizer" (lean := "K8sAuthz.Examples.constantAuthorizer") (parent := "group_counterexamples") (tags := "definition")
An authorizer over `toyWorld` that returns the same answers for every request.
:::

:::theorem "examples_union_needs_valid_names" (lean := "K8sAuthz.Examples.union_needs_valid_names") (parent := "group_counterexamples") (tags := "negative")
A union needs valid names. With an empty member name the builder fails closed, so the union's `authorize`, which does not look at names, and its folded-down decision disagree.
:::

:::theorem "examples_union_needs_good_members" (lean := "K8sAuthz.Examples.union_needs_good_members") (parent := "group_counterexamples") (tags := "negative")
A union needs good members. A member whose decision is well-formed but not good (a union of an unconditional Allow alone) makes the union's `authorize`, which consults the next member, disagree with its folded-down decision, which stops at this member.
:::

:::theorem "examples_union_evaluate_conditions_unconditional_is_failure_decision" (lean := "K8sAuthz.Examples.union_evaluateConditions_unconditional_is_failureDecision") (parent := "group_counterexamples") (tags := "negative")
Exactness is only demanded on conditional refinements. The union, like every guarded authorizer, fails closed on an unconditional input: evaluating an unconditional Allow gives NoOpinion. So `Lawful.exactEvaluate` cannot include unconditional refinements; those are covered by `Lawful.exactUnconditional`.
:::

:::definition "examples_read_as_set" (lean := "K8sAuthz.Examples.readAsSet") (parent := "group_counterexamples") (tags := "definition")
A function that reads every condition as "the data bit is set". It agrees with `setAuthorizer` and disagrees with `unsetAuthorizer`.
:::

:::theorem "examples_partial_evaluation_needs_agreement_with_every_member" (lean := "K8sAuthz.Examples.partialEvaluation_needs_agreement_with_every_member") (parent := "group_counterexamples") (tags := "negative")
A function applied across authorizers must agree with every member. `readAsSet` agrees with one member of `differingMembers` only. Partially evaluating the union's decision with it, when the data bit is not set, gives an unconditional NoOpinion, while the union's `full` is Allow. So the function is not safe for the union.
:::

:::theorem "examples_union_needs_deny_faithful" (lean := "K8sAuthz.Examples.union_needs_denyFaithful") (parent := "group_counterexamples") (tags := "negative")
A union needs members that keep a Deny. The first member fails closed to NoOpinion where its `full` is Deny, the second allows. Each member allows only what its `full` allows, yet the union allows a request that the union's `full` denies. This is why `Sound` has `denyFaithful`.
:::
