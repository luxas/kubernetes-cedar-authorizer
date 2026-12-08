import K8sAuthz.BridgeUnion
import K8sAuthz.BridgeUnionTheorems

/-!
# `K8sAuthz.Examples.BridgeUnionExamples`: the mirror's union against the specification's, on instances

A mirror union of three members. The first always answers NoOpinion. The middle one issues a
`ConditionsMap` with one Allow condition and evaluates every map it is given to Allow. The last is
unconditional: a Deny. The union's `ConditionsAwareAuthorize` is therefore a conditional union
(Allow or Deny), its `Authorize` is Deny (a caller that does not ask for conditions never sees the
map), and its `EvaluateConditions` on its own decision is Allow.

A second union has this union as its middle member (nesting), with the first member and an
unconditional Allow as the others.

`IsDNS1123Subdomain` is opaque in the mirror, so the DNS-1123 test of the member names is a
hypothesis of the instances that need it. The mirror leaves `Attributes` and `ConditionsData`
opaque, so a request and data are variables of the statements. The instances say nothing if
`Attributes` is empty or the DNS-1123 hypotheses are false; neither can be ruled out inside Lean,
since both are opaque in the mirror (FU-24).
-/

namespace K8sAuthz.Examples

open K8sAuthz K8sAuthz.Bridge

/-- A mirror member that always answers NoOpinion, lifted as Go's `AuthorizerFunc`
(`interfaces.go:133-145`): it evaluates every decision to Deny, with the error
`ErrorConditionEvaluationNotSupported`. -/
def alwaysNoOpinionMember : _root_.union.Authorizer where
  Authorize _ := (.NoOpinion, "", none)
  ConditionsAwareAuthorize _ := .noOpinion "" none
  EvaluateConditions _ _ := (.Deny, "", some "condition evaluation not supported")

/-- A mirror member that issues a map with one Allow condition and evaluates a map as if all its
conditions were true (Deny, then NoOpinion, then Allow conditions decide); any other decision fails
closed. -/
def conditionalMember : _root_.union.Authorizer where
  Authorize _ := (.NoOpinion, "", none)
  ConditionsAwareAuthorize _ := .conditionsMap oneAllowCondition
  EvaluateConditions x _ :=
    match x with
    | .conditionsMap m =>
      ((if !m.denyConditions.isEmpty then .Deny
        else if !m.noOpinionConditions.isEmpty then .NoOpinion
        else if !m.allowConditions.isEmpty then .Allow else .NoOpinion), "", none)
    | x => (x.FailureDecision, "", none)

/-- A mirror member that denies everything, unconditionally. -/
def denyEverythingMember : _root_.union.Authorizer where
  Authorize _ := (.Deny, "", none)
  ConditionsAwareAuthorize _ := .deny "" none
  EvaluateConditions _ _ := (.Deny, "", none)

/-- The three members of the first union. -/
def unionOfThreeMembers : List _root_.union.NamedAuthorizer :=
  [⟨"authz-first", alwaysNoOpinionMember⟩, ⟨"authz-conditional", conditionalMember⟩,
    ⟨"authz-last", denyEverythingMember⟩]

/-- The handler `union.New unionOfThreeMembers` returns. -/
def unionOfThreeMembersHandler : _root_.union.unionAuthzHandler :=
  { chain := unionOfThreeMembers
    nameToAuthorizer := unionOfThreeMembers.map (fun member => (member.AuthorizerName, member.Authorizer)) }

theorem unionOfThreeMembers_new : _root_.union.New unionOfThreeMembers = .ok unionOfThreeMembersHandler := rfl

theorem alwaysNoOpinionMember_evaluatesByTranslation : EvaluatesByTranslation alwaysNoOpinionMember :=
  fun _ _ _ _ => rfl

theorem denyEverythingMember_evaluatesByTranslation : EvaluatesByTranslation denyEverythingMember :=
  fun _ _ _ _ => rfl

/-- What the conditional member means by every condition: true. -/
def everyConditionTrue : K8sAuthz.Condition authorizer.ConditionsData → K8sAuthz.BooleanOrError := fun _ => .true

/-- The specification's conditional member: it issues the translated map, interprets every condition
as true, and evaluates a map by the fold under that interpretation. -/
def conditionalSpecification : K8sAuthz.Authorizer mirrorWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .conditionsMap (toConditionsMap oneAllowCondition)
  evaluateConditions x _ :=
    match x with
    | .conditionsMap m => m.evaluate everyConditionTrue
    | x => x.failureDecision
  interpretation _ := some everyConditionTrue

theorem any_everyConditionTrue (conditions : List authorizer.Condition) :
    (conditions.map toCondition).any
      (fun c => (everyConditionTrue c).isTrue || (everyConditionTrue c).isError) = !conditions.isEmpty := by
  cases conditions <;> rfl

theorem conditionalMember_corresponds : Corresponds conditionalMember conditionalSpecification := by
  refine ⟨fun _ => rfl, fun _ => rfl, fun x d => ?_⟩
  cases x with
  | conditionsMap m =>
    obtain ⟨deny, noOpinion, allow⟩ := m
    simp only [conditionalSpecification, conditionalMember, toConditionsAwareDecision, toConditionsMap,
      K8sAuthz.ConditionsMap.evaluate, any_everyConditionTrue]
    cases deny <;> cases noOpinion <;> cases allow <;> rfl
  | deny r e => exact (failureDecision_toConditionsAwareDecision (.deny r e))
  | allow r e => exact (failureDecision_toConditionsAwareDecision (.allow r e))
  | noOpinion r e => exact (failureDecision_toConditionsAwareDecision (.noOpinion r e))
  | union l => exact (failureDecision_toConditionsAwareDecision (.union l))

/-- The specification's members, with what each is judged against. The two unconditional members
are `unaware`: Go's `AuthorizerFunc`. -/
def unionOfThreeUnionMembers : List (UnionMember mirrorWorld) :=
  [⟨"authz-first", unaware (fun _ => .noOpinion), fun _ _ => True, fun _ _ => .noOpinion,
      plainRefinements (unaware (fun _ => .noOpinion))⟩,
    ⟨"authz-conditional", conditionalSpecification, fun _ _ => True, fun _ _ => .allow,
      plainRefinements conditionalSpecification⟩,
    ⟨"authz-last", unaware (fun _ => .deny), fun _ _ => True, fun _ _ => .deny,
      plainRefinements (unaware (fun _ => .deny))⟩]

/-- The specification's named authorizers the three correspond to. -/
def threeSpecificationMembers : List (K8sAuthz.NamedAuthorizer mirrorWorld) :=
  unionOfThreeUnionMembers.map (·.namedAuthorizer)

theorem unionOfThreeMembers_namedCorresponds : NamedCorresponds unionOfThreeMembers threeSpecificationMembers :=
  .cons rfl ⟨fun _ => rfl, fun _ => rfl, fun _ _ => rfl⟩
    (.cons rfl conditionalMember_corresponds
      (.cons rfl ⟨fun _ => rfl, fun _ => rfl, fun _ _ => rfl⟩ .nil))

/-- Every member of the first union is `Lawful`: the unconditional ones by `lawful_of_unaware`, the
conditional one by `lawful_of_plain`. The conditional member needs a request, because the mirror's
`Attributes` is opaque: without one, "it issues a map" is not provable and its interpretation could
not be required. -/
theorem unionOfThreeMembers_lawful (request : _root_.union.Attributes) :
    ∀ member ∈ unionOfThreeUnionMembers,
      Lawful member.Domain member.full member.refinements member.authorizer := by
  intro member hmember
  simp only [unionOfThreeUnionMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl
  · exact lawful_of_unaware _
  · refine lawful_of_plain (W := mirrorWorld) (fun _ _ => True) (fun _ _ => .allow) conditionalSpecification
      (fun _ => rfl) (fun _ => rfl) (fun _ _ h => by cases h) (fun hne => absurd rfl (hne request _))
      ?_ (fun _ _ _ _ h => by cases h) ?_ ?_
    · intro a d m fn _ hm _ c hc
      cases hm
      left
      simp only [K8sAuthz.ConditionsMap.all, toConditionsMap, oneAllowCondition, List.map_nil, List.nil_append,
        List.map_cons, List.mem_singleton] at hc
      subst hc
      rfl
    · intro a d m _ hm
      cases hm
      exact ⟨everyConditionTrue, rfl, rfl⟩
    · intro d fn m h
      cases h
      rfl
  · exact lawful_of_unaware _

/-- The decision the first union issues, as the mirror writes it. -/
def unionOfThreeMembersDecision : authorizer.ConditionsAwareDecision :=
  .union [("authz-first", .noOpinion "" none), ("authz-conditional", .conditionsMap oneAllowCondition),
    ("authz-last", .deny "" none)]

/-- `Authorize` of the first union: the specification's union and the mirror agree, and the decision is
Deny, because the middle member is conditional and the last denies. -/
theorem unionOfThreeMembers_authorize (a : _root_.union.Attributes) :
    toDecision (unionOfThreeMembersHandler.Authorize a).1 = (K8sAuthz.union threeSpecificationMembers).authorize a ∧
    (unionOfThreeMembersHandler.Authorize a).1 = .Deny :=
  ⟨authorize_toDecision unionOfThreeMembersHandler unionOfThreeMembers_namedCorresponds a, rfl⟩

/-- `ConditionsAwareAuthorize` of the first union (the names are DNS-1123 subdomains, a hypothesis):
the specification's union and the mirror agree, and the decision is the conditional union of the
three children. -/
theorem unionOfThreeMembers_conditionsAwareAuthorize
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true) (a : _root_.union.Attributes) :
    toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) =
      (K8sAuthz.union threeSpecificationMembers).conditionsAwareAuthorize a ∧
    (K8sAuthz.union threeSpecificationMembers).conditionsAwareAuthorize a =
      toConditionsAwareDecision unionOfThreeMembersDecision ∧
    (toConditionsAwareDecision unionOfThreeMembersDecision).isUnconditional = false ∧
    (toConditionsAwareDecision unionOfThreeMembersDecision).possibleDecisions = ⟨true, true, false⟩ := by
  refine ⟨conditionsAwareAuthorize_toConditionsAwareDecision_of_dns1123 unionOfThreeMembersHandler
    unionOfThreeMembers_namedCorresponds ?_ a, rfl, rfl, rfl⟩
  intro member hmember
  simp only [unionOfThreeMembersHandler, unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl <;> assumption

/-- The decision of `ConditionsAwareAuthorize` is a union, so the map is not evaluated yet. -/
theorem unionOfThreeMembers_conditionsAwareAuthorize_decision
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true) (a : _root_.union.Attributes) :
    toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) =
      toConditionsAwareDecision unionOfThreeMembersDecision :=
  (unionOfThreeMembers_conditionsAwareAuthorize hfirst hconditional hlast a).1.trans
    (unionOfThreeMembers_conditionsAwareAuthorize hfirst hconditional hlast a).2.1

/-- `EvaluateConditions` of the first union on its own decision: the specification's union and the
mirror agree, and the decision is Allow (the middle member evaluates its map to Allow, which is a
possible decision of the map). -/
theorem unionOfThreeMembers_evaluateConditions (data : authorizer.ConditionsData) :
    toDecision (unionOfThreeMembersHandler.EvaluateConditions unionOfThreeMembersDecision data).1 =
      (K8sAuthz.union threeSpecificationMembers).evaluateConditions
        (toConditionsAwareDecision unionOfThreeMembersDecision) data ∧
    (unionOfThreeMembersHandler.EvaluateConditions unionOfThreeMembersDecision data).1 = .Allow :=
  ⟨evaluateConditions_toDecision unionOfThreeMembersHandler
    (routes_of_new unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds) unionOfThreeMembersDecision data, rfl⟩

/-- The first union corresponds to the specification's union of its members. -/
theorem unionOfThreeMembers_corresponds
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true) :
    Corresponds unionOfThreeMembersHandler.toAuthorizer (K8sAuthz.union threeSpecificationMembers) := by
  refine corresponds_toAuthorizer unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds ?_
  intro member hmember
  simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl <;> assumption

/-! ### The Go port's union theorems on the first union -/

theorem unionOfThreeMembers_unionFull (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    unionFull unionOfThreeUnionMembers a d = .allow := rfl

theorem unionOfThreeMembers_unionDomain (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    unionDomain unionOfThreeUnionMembers a d := ⟨trivial, trivial, trivial, trivial⟩

/-- **P-41 on the instance.** `Authorize` is Deny, and it is the fold-down of the conditional union
the handler issues (a conditional union that can be Allow or Deny folds down to Deny). -/
theorem unionOfThreeMembers_authorize_eq_foldDown
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    toDecision (unionOfThreeMembersHandler.Authorize a).1 =
      (toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).foldDown ∧
    (unionOfThreeMembersHandler.Authorize a).1 = .Deny ∧
    (toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).foldDown = .deny := by
  have hdns : ∀ member ∈ unionOfThreeMembers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true := by
    intro member hmember
    simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
    rcases hmember with rfl | rfl | rfl <;> assumption
  refine ⟨authorize_eq_foldDown_of_lawful unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds hdns
    (unionOfThreeMembers_lawful a) a d (unionOfThreeMembers_unionDomain a d), rfl, ?_⟩
  rw [unionOfThreeMembers_conditionsAwareAuthorize_decision hfirst hconditional hlast a]
  rfl

/-- **P-41, `Sound`-only form, on the instance.** -/
theorem unionOfThreeMembers_authorize_notMorePermissive
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (a : _root_.union.Attributes) :
    (toDecision (unionOfThreeMembersHandler.Authorize a).1).rank ≤
        (toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).foldDown.rank ∧
      ((toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).foldDown = .deny →
        toDecision (unionOfThreeMembersHandler.Authorize a).1 = .deny) := by
  have hdns : ∀ member ∈ unionOfThreeMembers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true := by
    intro member hmember
    simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
    rcases hmember with rfl | rfl | rfl <;> assumption
  exact authorize_notMorePermissive_of_sound unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds hdns
    (fun member hmember => (unionOfThreeMembers_lawful a member hmember).sound) a

/-- **P-44 on the instance.** The handler's evaluation of its own decision is a possible decision of
it. -/
theorem unionOfThreeMembers_evaluateConditions_in_possibleDecisions (data : authorizer.ConditionsData) :
    unionOfThreeMembersDecision.PossibleDecisions.Has
      (unionOfThreeMembersHandler.EvaluateConditions unionOfThreeMembersDecision data).1 = true := by
  refine evaluateConditions_in_possibleDecisions unionOfThreeMembersHandler
    (routes_of_new unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds)
    [("authz-first", .noOpinion "" none), ("authz-conditional", .conditionsMap oneAllowCondition),
      ("authz-last", .deny "" none)] ?_ data
  intro child hchild
  simp only [toConditionsAwareDecisionChildren, List.mem_cons, List.not_mem_nil, or_false] at hchild
  rcases hchild with rfl | rfl | rfl <;> rfl

/-- **End-to-end on the instance.** The handler's decision is conditional and evaluates to Allow, so
the union's `full` is Allow (`allowed_is_full_allow_of_sound`); and, for `Lawful` members in the
domain, the evaluation is `unionFull` (`decision_is_full_of_lawful`). -/
theorem unionOfThreeMembers_allowed_is_full
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    (toConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).isUnconditional = false ∧
    (unionOfThreeMembersHandler.EvaluateConditions (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) d).1 =
      .Allow ∧
    unionFull unionOfThreeUnionMembers a d = .allow ∧
    toDecision (unionOfThreeMembersHandler.EvaluateConditions
      (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) d).1 = unionFull unionOfThreeUnionMembers a d := by
  have hdns : ∀ member ∈ unionOfThreeMembers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true := by
    intro member hmember
    simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
    rcases hmember with rfl | rfl | rfl <;> assumption
  have hdecision := unionOfThreeMembers_conditionsAwareAuthorize_decision hfirst hconditional hlast a
  have hunconditional : (toConditionsAwareDecision
      (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)).isUnconditional = false := by
    rw [hdecision]; rfl
  have hroutes := routes_of_new unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds
  have hevaluate := evaluateConditions_toDecision unionOfThreeMembersHandler hroutes
    (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) d
  rw [hdecision] at hevaluate
  have hallow : (unionOfThreeMembersHandler.EvaluateConditions
      (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) d).1 = .Allow := by
    have : toDecision (unionOfThreeMembersHandler.EvaluateConditions
        (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) d).1 = .allow := hevaluate.trans rfl
    exact toDecision_injective (this.trans rfl)
  have hfull := allowed_is_full_allow_of_sound unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds hdns
    (fun member hmember => (unionOfThreeMembers_lawful a member hmember).sound) a d (Or.inr ⟨hunconditional, hallow⟩)
  have hexact := (decision_is_full_of_lawful unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds hdns
    (unionOfThreeMembers_lawful a) a d (unionOfThreeMembers_unionDomain a d)).2 hunconditional
  exact ⟨hunconditional, hallow, hfull, hexact⟩

/-! ### Nesting -/

/-- A mirror member that allows everything, unconditionally. -/
def allowEverythingMember : _root_.union.Authorizer := allowEverything

/-- The second union: the first union is its middle member. -/
def nestedUnionMembers : List _root_.union.NamedAuthorizer :=
  [⟨"outer-first", alwaysNoOpinionMember⟩, ⟨"outer-nested", unionOfThreeMembersHandler.toAuthorizer⟩,
    ⟨"outer-last", allowEverythingMember⟩]

/-- The handler `union.New nestedUnionMembers` returns. -/
def nestedUnionMembersHandler : _root_.union.unionAuthzHandler :=
  { chain := nestedUnionMembers
    nameToAuthorizer := nestedUnionMembers.map (fun member => (member.AuthorizerName, member.Authorizer)) }

theorem nestedUnionMembers_new : _root_.union.New nestedUnionMembers = .ok nestedUnionMembersHandler := rfl

/-- The specification's members the second union's members correspond to. -/
noncomputable def nestedUnionSpecificationMembers
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true) :
    List (K8sAuthz.NamedAuthorizer mirrorWorld) :=
  [⟨"outer-first", translate alwaysNoOpinionMember⟩,
    ⟨"outer-nested", K8sAuthz.union threeSpecificationMembers⟩,
    ⟨"outer-last", translate allowEverythingMember⟩]

theorem nestedUnionMembers_namedCorresponds
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true) :
    NamedCorresponds nestedUnionMembers (nestedUnionSpecificationMembers hfirst hconditional hlast) :=
  .cons rfl (corresponds_translate alwaysNoOpinionMember_evaluatesByTranslation)
    (.cons rfl (unionOfThreeMembers_corresponds hfirst hconditional hlast)
      (.cons rfl (corresponds_translate allowEverything_evaluatesByTranslation) .nil))

/-- The decision the second union issues: its middle child is the first union's decision. -/
def nestedUnionMembersDecision : authorizer.ConditionsAwareDecision :=
  .union [("outer-first", .noOpinion "" none), ("outer-nested", unionOfThreeMembersDecision)]

/-- The nested union, for the three kinds of request. `Authorize` is Deny (the inner union's Deny),
`ConditionsAwareAuthorize` is the union of the first member's NoOpinion and the inner union's
decision, and `EvaluateConditions` of that decision is Allow, reached through two routing tables. -/
theorem nestedUnionMembers_corresponds
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (houterFirst : authorizer.IsDNS1123Subdomain "outer-first" = true)
    (houterNested : authorizer.IsDNS1123Subdomain "outer-nested" = true)
    (houterLast : authorizer.IsDNS1123Subdomain "outer-last" = true) :
    Corresponds nestedUnionMembersHandler.toAuthorizer
      (K8sAuthz.union (nestedUnionSpecificationMembers hfirst hconditional hlast)) := by
  refine corresponds_toAuthorizer nestedUnionMembers_new (nestedUnionMembers_namedCorresponds hfirst hconditional hlast) ?_
  intro member hmember
  simp only [nestedUnionMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl <;> assumption

theorem nestedUnionMembers_decisions
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (houterFirst : authorizer.IsDNS1123Subdomain "outer-first" = true)
    (houterNested : authorizer.IsDNS1123Subdomain "outer-nested" = true)
    (houterLast : authorizer.IsDNS1123Subdomain "outer-last" = true)
    (a : _root_.union.Attributes) (data : authorizer.ConditionsData) :
    (nestedUnionMembersHandler.Authorize a).1 = .Deny ∧
    (K8sAuthz.union (nestedUnionSpecificationMembers hfirst hconditional hlast)).authorize a = .deny ∧
    toConditionsAwareDecision (nestedUnionMembersHandler.ConditionsAwareAuthorize a) =
      toConditionsAwareDecision nestedUnionMembersDecision ∧
    (nestedUnionMembersHandler.EvaluateConditions nestedUnionMembersDecision data).1 = .Allow ∧
    (K8sAuthz.union (nestedUnionSpecificationMembers hfirst hconditional hlast)).evaluateConditions
      (toConditionsAwareDecision nestedUnionMembersDecision) data = .allow := by
  have h := nestedUnionMembers_corresponds hfirst hconditional hlast houterFirst houterNested houterLast
  have hauthorize : (nestedUnionMembersHandler.Authorize a).1 = .Deny := rfl
  have hevaluate : (nestedUnionMembersHandler.EvaluateConditions nestedUnionMembersDecision data).1 = .Allow := rfl
  refine ⟨hauthorize, ?_, ?_, hevaluate, ?_⟩
  · have := h.authorize a
    rw [this]; exact congrArg toDecision hauthorize
  · have := h.conditionsAwareAuthorize a
    exact this.symm.trans rfl
  · have := h.evaluateConditions nestedUnionMembersDecision data
    rw [this]; exact congrArg toDecision hevaluate


/-! ### P-27 and P-25 on the instance

With an oracle that answers nothing (every condition unevaluatable), the partially evaluated
decision of the three-member union stays conditional, and the restated P-27 and P-25 apply to it. -/

/-- An oracle that answers unevaluatable on every condition. -/
def unevaluatableOracle : authorizer.MaybeEvaluateConditionFunc := fun _ => .unevaluatable

theorem unevaluatableOracle_noError : ∀ c, (unevaluatableOracle c).IsError = false := fun _ => rfl

/-- The map of the conditional member is well formed for the mirror, given that its condition ID is
a domain-prefixed key (an opaque predicate of the mirror). -/
theorem oneAllowCondition_wellFormed (hkey : authorizer.IsDomainPrefixedKey "example.com/allow" = true) :
    authorizer.ConditionsMap.WF oneAllowCondition := by
  unfold authorizer.ConditionsMap.WF
  refine ⟨by decide, by decide, Or.inr (by simp [oneAllowCondition]), by simp [oneAllowCondition, authorizer.ConditionsMap.all], ?_⟩
  intro x hx
  simp [oneAllowCondition, authorizer.ConditionsMap.all] at hx
  subst hx
  simp [authorizer.Condition.valid, hkey]


theorem unionOfThreeMembers_wellFormed (hkey : authorizer.IsDomainPrefixedKey "example.com/allow" = true) :
    ∀ member ∈ unionOfThreeMembers, ∀ a,
      authorizer.ConditionsAwareDecision.WF (member.Authorizer.ConditionsAwareAuthorize a) := by
  intro member hmember a
  simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl
  · exact .noOpinion _ _
  · exact .conditionsMap _ (oneAllowCondition_wellFormed hkey)
  · exact .deny _ _

theorem unaware_partialEvaluationSafe (f : _root_.union.Attributes → K8sAuthz.Decision) :
    PartialEvaluationSafe (W := mirrorWorld) (fun _ => toMaybeEvaluateConditionFunc unevaluatableOracle)
      (plainRefinements (unaware f)) (unaware f) :=
  plain_partialEvaluationSafe (W := mirrorWorld) (unaware f) (fun _ => toMaybeEvaluateConditionFunc unevaluatableOracle) (fun _ _ h => by cases h) (fun _ _ _ _ h => by cases h)
    (fun _ _ _ _ _ _ hi _ _ => by cases hi)

theorem conditionalSpecification_partialEvaluationSafe :
    PartialEvaluationSafe (W := mirrorWorld) (fun _ => toMaybeEvaluateConditionFunc unevaluatableOracle)
      (plainRefinements conditionalSpecification) conditionalSpecification := by
  refine plain_partialEvaluationSafe (W := mirrorWorld) conditionalSpecification (fun _ => toMaybeEvaluateConditionFunc unevaluatableOracle) (fun _ _ h => by cases h)
    (fun a d m _ h => by cases h; exact ⟨everyConditionTrue, rfl⟩) ?_
  intro a d m fn _ hm _ c hc
  left
  rfl

theorem unionOfThreeUnionMembers_partialEvaluationSafe :
    ∀ member ∈ unionOfThreeUnionMembers,
      PartialEvaluationSafe (fun _ => toMaybeEvaluateConditionFunc unevaluatableOracle) member.refinements member.authorizer := by
  intro member hmember
  simp only [unionOfThreeUnionMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
  rcases hmember with rfl | rfl | rfl
  · exact unaware_partialEvaluationSafe _
  · exact conditionalSpecification_partialEvaluationSafe
  · exact unaware_partialEvaluationSafe _

/-- **P-27 on the instance** (`partiallyEvaluate_is_full_of_lawful`): every premise discharged. -/
theorem unionOfThreeMembers_partiallyEvaluate_is_full
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (hkey : authorizer.IsDomainPrefixedKey "example.com/allow" = true)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    (∀ decision,
      toConditionsAwareDecision
          (authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) unevaluatableOracle) =
        .unconditional decision → decision = unionFull unionOfThreeUnionMembers a d) ∧
    ((authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) unevaluatableOracle).IsUnconditional
        = false →
      toDecision (unionOfThreeMembersHandler.EvaluateConditions
        (authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) unevaluatableOracle) d).1 =
        unionFull unionOfThreeUnionMembers a d) := by
  have hdns : ∀ member ∈ unionOfThreeMembers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true := by
    intro member hmember
    simp only [unionOfThreeMembers, List.mem_cons, List.not_mem_nil, or_false] at hmember
    rcases hmember with rfl | rfl | rfl <;> assumption
  exact partiallyEvaluate_is_full_of_lawful unionOfThreeMembers_new unionOfThreeMembers_namedCorresponds hdns
    (unionOfThreeMembers_lawful a) (unionOfThreeMembers_wellFormed hkey) unevaluatableOracle unionOfThreeUnionMembers_partialEvaluationSafe a d
    (noAllowErrorWithUnevaluatable_of_noError unevaluatableOracle_noError _) (unionOfThreeMembers_unionDomain a d)


/-- The partially evaluated decision is conditional, so the second half of P-27 is the one that applies. -/
theorem unionOfThreeMembers_partiallyEvaluate_stays_conditional
    (hfirst : authorizer.IsDNS1123Subdomain "authz-first" = true)
    (hconditional : authorizer.IsDNS1123Subdomain "authz-conditional" = true)
    (hlast : authorizer.IsDNS1123Subdomain "authz-last" = true)
    (hkey : authorizer.IsDomainPrefixedKey "example.com/allow" = true)
    (a : _root_.union.Attributes) :
    (authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) unevaluatableOracle).IsUnconditional = false := by
  have hdec := unionOfThreeMembers_conditionsAwareAuthorize_decision hfirst hconditional hlast a
  have hwf : authorizer.ConditionsAwareDecision.WF (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) :=
    wellFormed_conditionsAwareAuthorize unionOfThreeMembersHandler (unionOfThreeMembers_wellFormed hkey) a
  have hb := partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision hwf
    (noAllowErrorWithUnevaluatable_of_noError unevaluatableOracle_noError _)
  rw [hdec] at hb
  have := isUnconditional_toConditionsAwareDecision
    (authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a) unevaluatableOracle)
  rw [hb] at this
  rw [← this]
  decide


/-- **P-25 on the instance** (`possibleDecisions_partiallyEvaluate`). -/
theorem unionOfThreeMembers_possibleDecisions_partiallyEvaluate
    (hkey : authorizer.IsDomainPrefixedKey "example.com/allow" = true) (a : _root_.union.Attributes)
    (decision : authorizer.Decision)
    (h : (authorizer.PartiallyEvaluateConditionsAwareDecision (unionOfThreeMembersHandler.ConditionsAwareAuthorize a)
      unevaluatableOracle).PossibleDecisions.Has decision = true) :
    (unionOfThreeMembersHandler.ConditionsAwareAuthorize a).PossibleDecisions.Has decision = true :=
  possibleDecisions_partiallyEvaluate
    (wellFormed_conditionsAwareAuthorize unionOfThreeMembersHandler (unionOfThreeMembers_wellFormed hkey) a)
    (noAllowErrorWithUnevaluatable_of_noError unevaluatableOracle_noError _) decision h

/-! ### The error component on the instance -/

/-- The Deny member asked to evaluate a map that can only allow answers Deny, which is not a
possible decision of the map: the handler clamps it to the failure decision and reports an error
(`Bridge.evaluateAndClamp_reportsError`). -/
theorem unionOfThreeMembers_clamp_reportsError (data : authorizer.ConditionsData) :
    (unionOfThreeMembersHandler.evaluateAndClamp "authz-last" (.conditionsMap oneAllowCondition) data).1 =
        (authorizer.ConditionsAwareDecision.conditionsMap oneAllowCondition).FailureDecision ∧
      (unionOfThreeMembersHandler.evaluateAndClamp "authz-last" (.conditionsMap oneAllowCondition) data).2.2.isSome =
        true :=
  evaluateAndClamp_reportsError unionOfThreeMembersHandler "authz-last" (.conditionsMap oneAllowCondition) data rfl

/-- A name the handler does not know fails closed with an error. -/
theorem unionOfThreeMembers_unknownName_reportsError (data : authorizer.ConditionsData) :
    (unionOfThreeMembersHandler.evaluateConditions "authz-unknown" (.conditionsMap oneAllowCondition) data).2.2.isSome =
      true :=
  evaluateConditions_unknownName_reportsError unionOfThreeMembersHandler "authz-unknown" _ data rfl

/-- A decision that is not a union fails closed with an error. -/
theorem unionOfThreeMembers_nonUnion_reportsError (data : authorizer.ConditionsData) :
    (unionOfThreeMembersHandler.EvaluateConditions (.conditionsMap oneAllowCondition) data).2.2.isSome = true :=
  evaluateConditions_nonUnion_reportsError unionOfThreeMembersHandler _ rfl data

/-- A union of the NoOpinion member alone. -/
def alwaysNoOpinionUnionHandler : _root_.union.unionAuthzHandler :=
  { chain := [⟨"authz-first", alwaysNoOpinionMember⟩]
    nameToAuthorizer := [("authz-first", alwaysNoOpinionMember)] }

/-- `Authorize` of a union whose members all answer NoOpinion reports an error exactly when one does
(`Bridge.authorize_reportsError`): here the only member reports none. -/
theorem alwaysNoOpinionUnion_authorize_reportsNoError (a : _root_.union.Attributes) :
    (alwaysNoOpinionUnionHandler.Authorize a).2.2.isSome = false := by
  have h := authorize_reportsError alwaysNoOpinionUnionHandler a (by
    intro member hmember
    simp only [alwaysNoOpinionUnionHandler, List.mem_cons, List.mem_nil_iff, or_false] at hmember
    subst hmember
    rfl)
  cases hresult : (alwaysNoOpinionUnionHandler.Authorize a).2.2.isSome
  · rfl
  · obtain ⟨member, hmember, herror⟩ := h.1 hresult
    simp only [alwaysNoOpinionUnionHandler, List.mem_cons, List.mem_nil_iff, or_false] at hmember
    subst hmember
    cases herror

end K8sAuthz.Examples
