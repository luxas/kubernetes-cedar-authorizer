import K8sAuthz.Spec.ConditionsMap

/-!
# `K8sAuthz.Spec.ConditionsAwareDecision`: the decision an authorizer returns

Go: `pkg/authorization/authorizer/conditions.go` (`ConditionsAwareDecision`),
`conditionsunion.go` (`ConditionsAwareDecisionUnion`, the builder).

A decision is unconditional, a `ConditionsMap`, or a union: a list of sub-decisions, each with the
name of the authorizer that issued it, in the order the authorizers are consulted.
-/

namespace K8sAuthz

/-- Go `ConditionsAwareDecision` (`conditions.go:60-68`). -/
inductive ConditionsAwareDecision (ConditionsData : Type) where
  /-- Allow, Deny or NoOpinion (`conditions.go:71-99`). -/
  | unconditional (decision : Decision)
  /-- a map of conditions (`conditionsmap.go:176-184`) -/
  | conditionsMap (conditionsMap : ConditionsMap ConditionsData)
  /-- named sub-decisions, in order (`conditionsunion.go:176-184`) -/
  | union (inner : List (String × ConditionsAwareDecision ConditionsData))

/-- What the Go builder checks about the authorizer names of a union (`conditionsunion.go`, `Add`):
none is empty and no two are equal. The DNS-1123 format check is not modelled. -/
def namesAreValid : List String → Bool
  | [] => true
  | name :: rest => name != "" && !rest.contains name && namesAreValid rest

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

/-- Go `IsUnconditional` (`conditions.go:154`). -/
def isUnconditional : ConditionsAwareDecision ConditionsData → Bool
  | .unconditional _ => true
  | _ => false

/-- Go `ConditionsAwareDecisionConditionsMap` (`conditionsmap.go:138`), the shape of its result:
a map without Deny and without Allow conditions is an unconditional NoOpinion. -/
def ofConditionsMap (m : ConditionsMap ConditionsData) : ConditionsAwareDecision ConditionsData :=
  if m.wellFormed then .conditionsMap m else .unconditional .noOpinion

mutual
/-- Go `PossibleDecisions` (`conditions.go:204-217`, union: `conditionsunion.go:116-129`). A union
can give what its children can give, and NoOpinion only if no child contains an unconditional
Allow or Deny. -/
def possibleDecisions : ConditionsAwareDecision ConditionsData → DecisionSet
  | .unconditional decision => DecisionSet.singleton decision
  | .conditionsMap m => m.possibleDecisions
  | .union inner =>
    ⟨(childrenPossibleDecisions inner).allow, (childrenPossibleDecisions inner).deny,
      !childrenContainUnconditionalAllowOrDeny inner⟩
/-- The union of the children's possible decisions (Go `subDecisionsPossibleDecisions`). -/
def childrenPossibleDecisions : List (String × ConditionsAwareDecision ConditionsData) → DecisionSet
  | [] => DecisionSet.empty
  | (_, child) :: rest => (possibleDecisions child).union (childrenPossibleDecisions rest)
/-- Go `ContainsUnconditionalAllowOrDeny` (`conditions.go:233`). -/
def containsUnconditionalAllowOrDeny : ConditionsAwareDecision ConditionsData → Bool
  | .unconditional decision => decision != .noOpinion
  | .conditionsMap _ => false
  | .union inner => childrenContainUnconditionalAllowOrDeny inner
def childrenContainUnconditionalAllowOrDeny : List (String × ConditionsAwareDecision ConditionsData) → Bool
  | [] => false
  | (_, child) :: rest => containsUnconditionalAllowOrDeny child || childrenContainUnconditionalAllowOrDeny rest
end

/-- Go `FailureDecision` (`conditions.go:224`): what a conditional decision becomes when it
cannot be evaluated. Deny if Deny is possible, otherwise NoOpinion. -/
def failureDecision (x : ConditionsAwareDecision ConditionsData) : Decision :=
  if x.possibleDecisions.deny then .deny else .noOpinion

/-- What a caller that does not understand conditions gets: the decision itself if it is
unconditional, otherwise the failure decision. -/
def foldDown : ConditionsAwareDecision ConditionsData → Decision
  | .unconditional decision => decision
  | x => x.failureDecision

mutual
/-- Part of the shape the Go constructors guarantee: a map is not NoOpinion-only, the names of a
union are valid, and every child is well-formed. The Go builder guarantees more, which is not
required here: a union it returns has at least two possible decisions and no child after one that
contains an unconditional Allow or Deny. So a well-formed (or `good`) decision need not be one Go
can build; the statements hold for all of them. -/
def wellFormed : ConditionsAwareDecision ConditionsData → Bool
  | .unconditional _ => true
  | .conditionsMap m => m.wellFormed
  | .union inner => namesAreValid (inner.map (·.1)) && childrenWellFormed inner
def childrenWellFormed : List (String × ConditionsAwareDecision ConditionsData) → Bool
  | [] => true
  | (_, child) :: rest => wellFormed child && childrenWellFormed rest
end

/-- Well-formed, and for a conditional decision the failure decision is one of the possible
decisions. A union of an unconditional Allow alone is well-formed but not good: only Allow is
possible, and its failure decision is NoOpinion. The builder never returns it. -/
def good (x : ConditionsAwareDecision ConditionsData) : Bool :=
  x.wellFormed && (x.isUnconditional || x.possibleDecisions.has x.failureDecision)

/-- Go `ConditionsAwareDecisionUnion.Add` applied to a list of children (`conditionsunion.go`):
children after the first one that contains an unconditional Allow or Deny are not added. -/
def addUntilUnconditionalAllowOrDeny :
    List (String × ConditionsAwareDecision ConditionsData) → List (String × ConditionsAwareDecision ConditionsData)
  | [] => []
  | (name, child) :: rest =>
    if child.containsUnconditionalAllowOrDeny then [(name, child)]
    else (name, child) :: addUntilUnconditionalAllowOrDeny rest

/-- Go `ConditionsAwareDecisionUnion.ToDecision` (`conditionsunion.go`) for the children that
were added (stopping after a child that contains an unconditional Allow or Deny is `Add`,
modelled separately as `addUntilUnconditionalAllowOrDeny`): invalid names fail closed; a union with a single possible decision is that
unconditional decision; otherwise it is the union. -/
def buildUnion (inner : List (String × ConditionsAwareDecision ConditionsData)) :
    ConditionsAwareDecision ConditionsData :=
  if !namesAreValid (inner.map (·.1)) then .unconditional (union inner).failureDecision
  else match (union inner).possibleDecisions.theOnly with
    | some decision => .unconditional decision
    | none => .union inner

/-- The failure decision is never Allow. Proof: `ConditionsAwareDecision.failureDecision_ne_allow`. -/
abbrev FailureDecisionNeAllow : Prop :=
  ∀ {ConditionsData : Type} (x : ConditionsAwareDecision ConditionsData), x.failureDecision ≠ .allow

/-- A decision that contains an unconditional Allow or Deny cannot give NoOpinion, and can give
Allow or Deny. Proof: `ConditionsAwareDecision.possibleDecisions_of_containsUnconditionalAllowOrDeny`. -/
abbrev PossibleDecisionsOfContainsUnconditionalAllowOrDeny : Prop :=
  ∀ {ConditionsData : Type} (x : ConditionsAwareDecision ConditionsData),
    x.containsUnconditionalAllowOrDeny = true →
    x.possibleDecisions.noOpinion = false ∧ (x.possibleDecisions.allow || x.possibleDecisions.deny) = true

/-- **Invalid names fail closed**: the builder returns the failure decision of the union as an
unconditional decision. Proof: `ConditionsAwareDecision.buildUnion_of_invalidNames`. -/
abbrev BuildUnionOfInvalidNames : Prop :=
  ∀ {ConditionsData : Type} (inner : List (String × ConditionsAwareDecision ConditionsData)),
    namesAreValid (inner.map (·.1)) = false → buildUnion inner = .unconditional (union inner).failureDecision

/-- The builder returns a good decision when the names are valid and every child is well-formed.
Proof: `ConditionsAwareDecision.good_buildUnion`. -/
abbrev GoodBuildUnion : Prop :=
  ∀ {ConditionsData : Type} (inner : List (String × ConditionsAwareDecision ConditionsData)),
    namesAreValid (inner.map (·.1)) = true → childrenWellFormed inner = true → (buildUnion inner).good = true

/-- What a caller that does not understand conditions gets from a built union: Deny if Deny is
possible, otherwise NoOpinion if NoOpinion is possible, otherwise Allow.
Proof: `ConditionsAwareDecision.foldDown_buildUnion`. -/
abbrev FoldDownBuildUnion : Prop :=
  ∀ {ConditionsData : Type} (inner : List (String × ConditionsAwareDecision ConditionsData)),
    namesAreValid (inner.map (·.1)) = true →
    (buildUnion inner).foldDown =
      if (union inner).possibleDecisions.deny then .deny
      else if (union inner).possibleDecisions.noOpinion then .noOpinion else .allow

end ConditionsAwareDecision

end K8sAuthz
