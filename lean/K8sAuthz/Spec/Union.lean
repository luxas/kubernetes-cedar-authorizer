import K8sAuthz.Spec.Authorizer

/-!
# `K8sAuthz.Spec.Union`: the union authorizer

Go: `pkg/authorization/union/union.go`.

A union consults its members in order and returns the first decision that is not NoOpinion. It
has no interpretation of its own: each child of the decision it issues was issued by one of its
members, and means what that member says. The union therefore proves `Sound` and `Lawful` for
itself from its members' `Sound` and `Lawful`. Its `full`, `Domain` and refinements are composed
from the members'.
-/

namespace K8sAuthz

variable {W : World}

/-- Go `union.NamedAuthorizer` (`union.go:48-54`). The name belongs to the union, not to the
authorizer. -/
structure NamedAuthorizer (W : World) where
  authorizerName : String
  authorizer : Authorizer W

/-- Go `nameToAuthorizer[authorizerName]` (`union.go:187-190`). -/
def findAuthorizer : List (NamedAuthorizer W) → String → Option (Authorizer W)
  | [], _ => none
  | member :: rest, name =>
    if member.authorizerName = name then some member.authorizer else findAuthorizer rest name

/-- Go `unionAuthzHandler.Authorize` (`union.go:77-99`): the first member that is not NoOpinion. -/
def unionAuthorize : List (NamedAuthorizer W) → W.Attributes → Decision
  | [], _ => .noOpinion
  | member :: rest, a => firstNonNoOpinion (member.authorizer.authorize a) (unionAuthorize rest a)

/-- If each member is no more permissive than its `full` and keeps its Deny, so is the first
non-NoOpinion of the members against the first non-NoOpinion of the `full`s.
Proof: `firstNonNoOpinion_notMorePermissive`. -/
abbrev FirstNonNoOpinionNotMorePermissive : Prop :=
  ∀ (resultA resultB fullA fullB : Decision),
    (resultA.rank ≤ fullA.rank ∧ (fullA = .deny → resultA = .deny)) →
    (resultB.rank ≤ fullB.rank ∧ (fullB = .deny → resultB = .deny)) →
    (firstNonNoOpinion resultA resultB).rank ≤ (firstNonNoOpinion fullA fullB).rank ∧
    (firstNonNoOpinion fullA fullB = .deny → firstNonNoOpinion resultA resultB = .deny)

/-- The first non-NoOpinion of the member results is Allow only if that of the `full`s is, when
each member allows only what its `full` allows and the first member keeps a Deny of its `full`.
Proof: `firstNonNoOpinion_allowSound`. -/
abbrev FirstNonNoOpinionAllowSound : Prop :=
  ∀ (resultA resultB fullA fullB : Decision),
    (resultA = .allow → fullA = .allow) → (resultB = .allow → fullB = .allow) →
    (fullA = .deny → resultA = .deny) →
    firstNonNoOpinion resultA resultB = .allow → firstNonNoOpinion fullA fullB = .allow

/-- A member that fails closed to NoOpinion where its `full` is Deny makes the union fail open:
there are member results that allow only what their `full`s allow, whose union is Allow while the
union of the `full`s is not. This is why `Sound` demands that a Deny is kept. The statement is
about the four decisions only; `Examples.union_needs_denyFaithful` is the same with two members.
Proof: `fail_closed_to_noOpinion_is_fail_open`. -/
abbrev FailClosedToNoOpinionIsFailOpen : Prop :=
  ∃ resultA resultB fullA fullB : Decision,
    (resultA = .allow → fullA = .allow) ∧ (resultB = .allow → fullB = .allow) ∧
    firstNonNoOpinion resultA resultB = .allow ∧ firstNonNoOpinion fullA fullB ≠ .allow

/-- The children Go `unionAuthzHandler.ConditionsAwareAuthorize` adds (`union.go:103-126`): each
member's decision under its name, stopping after the first that contains an unconditional Allow
or Deny. -/
def unionConditionsAwareAuthorize :
    List (NamedAuthorizer W) → W.Attributes → List (String × ConditionsAwareDecision W.ConditionsData)
  | [], _ => []
  | member :: rest, a =>
    if (member.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny then
      [(member.authorizerName, member.authorizer.conditionsAwareAuthorize a)]
    else
      (member.authorizerName, member.authorizer.conditionsAwareAuthorize a) ::
        unionConditionsAwareAuthorize rest a

/-- What one child contributes in Go `unionAuthzHandler.EvaluateConditions` (`union.go:144-170`):
an unconditional child is its decision; a conditional child is evaluated by the member with its
name, clamped into the child's possible decisions; an unknown name fails closed. -/
def evaluateChild (members : List (NamedAuthorizer W)) (d : W.ConditionsData) (name : String) :
    ConditionsAwareDecision W.ConditionsData → Decision
  | .unconditional decision => decision
  | child =>
    match findAuthorizer members name with
    | some A => (guard A).evaluateConditions child d
    | none => child.failureDecision

/-- Go `unionAuthzHandler.EvaluateConditions` on the children of a union decision
(`union.go:144-185`): the first child that does not come out as NoOpinion. -/
def unionEvaluateConditions (members : List (NamedAuthorizer W)) (d : W.ConditionsData) :
    List (String × ConditionsAwareDecision W.ConditionsData) → Decision
  | [] => .noOpinion
  | (name, child) :: rest =>
    firstNonNoOpinion (evaluateChild members d name child) (unionEvaluateConditions members d rest)

/-- Go `union.New` (`union.go:57-73`). A decision that is not a union fails closed
(`union.go:134-136`). The union has no interpretation. -/
def union (members : List (NamedAuthorizer W)) : Authorizer W where
  authorize := unionAuthorize members
  conditionsAwareAuthorize a := ConditionsAwareDecision.buildUnion (unionConditionsAwareAuthorize members a)
  evaluateConditions x d :=
    match x with
    | .union inner => unionEvaluateConditions members d inner
    | x => x.failureDecision
  interpretation _ := none

/-- **The union clamps its members.** Whatever the members answer, the union's evaluation of a
union decision whose children are good is one of that decision's possible decisions. There is no
premise on the members: this is what `guard` in `evaluateChild` is for. For a child that is only
well-formed it can fail (`Examples.good_needs_more_than_wellFormed`).
Proof: `union_evaluateConditions_clamped`. -/
abbrev UnionEvaluateConditionsClamped : Prop :=
  ∀ {W : World} (members : List (NamedAuthorizer W)) (d : W.ConditionsData)
    (inner : List (String × ConditionsAwareDecision W.ConditionsData)),
    (∀ child ∈ inner, child.2.good = true) →
    (ConditionsAwareDecision.union inner).possibleDecisions.has
      ((union members).evaluateConditions (.union inner) d) = true

/-- A member of a union together with the reference objects it is judged against. -/
structure UnionMember (W : World) where
  authorizerName : String
  authorizer : Authorizer W
  Domain : W.Attributes → W.ConditionsData → Prop
  full : W.Attributes → W.ConditionsData → Decision
  refinements : Refinements W

/-- The name and the authorizer of a member, as Go `union.New` takes them. -/
def UnionMember.namedAuthorizer (member : UnionMember W) : NamedAuthorizer W :=
  ⟨member.authorizerName, member.authorizer⟩

/-- The union of the members' authorizers. -/
def unionOfMembers (members : List (UnionMember W)) : Authorizer W :=
  union (members.map (·.namedAuthorizer))

/-- **The meaning of a union**: the first member `full` that is not NoOpinion. -/
def unionFull : List (UnionMember W) → W.Attributes → W.ConditionsData → Decision
  | [], _, _ => .noOpinion
  | member :: rest, a, d => firstNonNoOpinion (member.full a d) (unionFull rest a d)

/-- The union is exact where every member is. -/
def unionDomain : List (UnionMember W) → W.Attributes → W.ConditionsData → Prop
  | [], _, _ => True
  | member :: rest, a, d => member.Domain a d ∧ unionDomain rest a d

/-- A list of children follows the members in order, each child a refinement its own member
accepts, and ends after the first child that contains an unconditional Allow or Deny. -/
def childrenRefine (a : W.Attributes) (d : W.ConditionsData) :
    List (UnionMember W) → List (String × ConditionsAwareDecision W.ConditionsData) → Prop
  | [], inner => inner = []
  | member :: rest, inner =>
    ∃ child, member.refinements a d child ∧
      ((child.containsUnconditionalAllowOrDeny = true ∧ inner = [(member.authorizerName, child)]) ∨
       (child.containsUnconditionalAllowOrDeny = false ∧
        ∃ tail, childrenRefine a d rest tail ∧ inner = (member.authorizerName, child) :: tail))

/-- **The refinements of a union**, composed from the members': what the builder returns for
children that are refinements of the members' decisions. -/
def unionRefinements (members : List (UnionMember W)) : Refinements W :=
  fun a d x => ∃ inner, childrenRefine a d members inner ∧ x = ConditionsAwareDecision.buildUnion inner

/-- **A union of `Sound` members with valid names is `Sound`.** Proof: `union_sound`. -/
abbrev UnionSound : Prop :=
  ∀ {W : World} (members : List (UnionMember W)),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Sound member.full member.refinements member.authorizer) →
    Sound (unionFull members) (unionRefinements members) (unionOfMembers members)

/-- **A union of `Lawful` members with valid names is `Lawful`**, for the first member `full` that
is not NoOpinion, where every member is in its domain. Proof: `union_lawful`. -/
abbrev UnionLawful : Prop :=
  ∀ {W : World} (members : List (UnionMember W)),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Lawful member.Domain member.full member.refinements member.authorizer) →
    Lawful (unionDomain members) (unionFull members) (unionRefinements members) (unionOfMembers members)

/-- **A function that is safe for every member is safe for the union.** With
`PlainPartialEvaluationSafe` this is the statement for a function applied across authorizers: it
has to agree with each member's own interpretation. Proof: `union_partialEvaluationSafe`. -/
abbrev UnionPartialEvaluationSafe : Prop :=
  ∀ {W : World} (members : List (UnionMember W))
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Sound member.full member.refinements member.authorizer) →
    (∀ member ∈ members,
      PartialEvaluationSafe maybeEvaluateConditionFunc member.refinements member.authorizer) →
    PartialEvaluationSafe maybeEvaluateConditionFunc (unionRefinements members) (unionOfMembers members)

/-- **A function applied across authorizers has to agree with each member's interpretation.**
For members that define their own conditions and are judged with the refinements their
interpretation gives, a function that agrees with every member's interpretation is safe for the
union. Proof: `unionOfPlain_partialEvaluationSafe`. -/
abbrev UnionOfPlainPartialEvaluationSafe : Prop :=
  ∀ {W : World} (members : List (UnionMember W))
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Sound member.full member.refinements member.authorizer) →
    (∀ member ∈ members,
      member.refinements = plainRefinements member.authorizer ∧
      (∀ a inner, member.authorizer.conditionsAwareAuthorize a ≠ .union inner) ∧
      (∀ a d m, W.Consistent a d → member.authorizer.conditionsAwareAuthorize a = .conditionsMap m →
        ∃ evaluateConditionFn, member.authorizer.interpretation d = some evaluateConditionFn) ∧
      AgreesWithInterpretation maybeEvaluateConditionFunc member.authorizer) →
    PartialEvaluationSafe maybeEvaluateConditionFunc (unionRefinements members) (unionOfMembers members)

end K8sAuthz
