import K8sAuthz.BridgeUnion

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
opaque, so a request and data are variables of the statements.
-/

namespace K8sAuthz.Examples

open K8sAuthz K8sAuthz.Bridge

/-- A mirror member that always answers NoOpinion. -/
def alwaysNoOpinionMember : _root_.union.Authorizer where
  Authorize _ := (.NoOpinion, "", none)
  ConditionsAwareAuthorize _ := .noOpinion "" none
  EvaluateConditions _ _ := (.NoOpinion, "", none)

/-- A mirror member that issues a map with one Allow condition and evaluates any map to Allow. -/
def conditionalMember : _root_.union.Authorizer where
  Authorize _ := (.NoOpinion, "", none)
  ConditionsAwareAuthorize _ := .conditionsMap oneAllowCondition
  EvaluateConditions _ _ := (.Allow, "", none)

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

theorem conditionalMember_evaluatesByTranslation : EvaluatesByTranslation conditionalMember :=
  fun _ _ _ _ => rfl

theorem denyEverythingMember_evaluatesByTranslation : EvaluatesByTranslation denyEverythingMember :=
  fun _ _ _ _ => rfl

/-- The specification's members the three correspond to. -/
noncomputable def threeSpecificationMembers : List (K8sAuthz.NamedAuthorizer mirrorWorld) :=
  [⟨"authz-first", translate alwaysNoOpinionMember⟩, ⟨"authz-conditional", translate conditionalMember⟩,
    ⟨"authz-last", translate denyEverythingMember⟩]

theorem unionOfThreeMembers_namedCorresponds : NamedCorresponds unionOfThreeMembers threeSpecificationMembers :=
  .cons rfl (corresponds_translate alwaysNoOpinionMember_evaluatesByTranslation)
    (.cons rfl (corresponds_translate conditionalMember_evaluatesByTranslation)
      (.cons rfl (corresponds_translate denyEverythingMember_evaluatesByTranslation) .nil))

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

end K8sAuthz.Examples
