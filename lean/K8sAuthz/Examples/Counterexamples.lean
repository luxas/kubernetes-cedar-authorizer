import K8sAuthz.Examples.NonVacuity

/-!
# `K8sAuthz.Examples.Counterexamples`: why each hypothesis is there

Negative theorems. Each shows that a statement of `K8sAuthz/Spec` becomes false when one of its
hypotheses is dropped.
-/

namespace K8sAuthz.Examples

open K8sAuthz ConditionsAwareDecision

/-- **`good` asks for more than `wellFormed`.** A union of an unconditional Allow alone is
well-formed, but only Allow is possible and its failure decision is NoOpinion. No clamp could put
an evaluation of it inside its possible decisions and fail closed at once; the builder never
returns it. -/
theorem good_needs_more_than_wellFormed :
    ∃ x : ConditionsAwareDecision Unit, x.wellFormed = true ∧ x.isUnconditional = false ∧
      x.possibleDecisions.has x.failureDecision = false :=
  ⟨.union [("p", .unconditional .allow)], by decide, by decide, by decide⟩

/-- An authorizer over `toyWorld` that returns the same answers for every request. -/
def constantAuthorizer (authorize : Decision) (decision : ConditionsAwareDecision Bool) : Authorizer toyWorld where
  authorize _ := authorize
  conditionsAwareAuthorize _ := decision
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none

/-- **A union needs valid names.** With an empty member name the builder fails closed, so the
union's `authorize`, which does not look at names, and its folded-down decision disagree. -/
theorem union_needs_valid_names :
    namesAreValid ["", "b"] = false ∧
    (union [⟨"", constantAuthorizer .allow (.unconditional .allow)⟩,
            ⟨"b", constantAuthorizer .noOpinion (.unconditional .noOpinion)⟩]).authorize none ≠
      ((union [⟨"", constantAuthorizer .allow (.unconditional .allow)⟩,
               ⟨"b", constantAuthorizer .noOpinion (.unconditional .noOpinion)⟩]).conditionsAwareAuthorize
        none).foldDown := by
  decide

/-- **A union needs good members.** A member whose decision is well-formed but not good (a union
of an unconditional Allow alone) makes the union's `authorize`, which consults the next member,
disagree with its folded-down decision, which stops at this member. -/
theorem union_needs_good_members :
    (ConditionsAwareDecision.union [("p", .unconditional .allow)] : ConditionsAwareDecision Bool).wellFormed
      = true ∧
    (union [⟨"a", constantAuthorizer .noOpinion (.union [("p", .unconditional .allow)])⟩,
            ⟨"b", constantAuthorizer .deny (.unconditional .deny)⟩]).authorize none ≠
      ((union [⟨"a", constantAuthorizer .noOpinion (.union [("p", .unconditional .allow)])⟩,
               ⟨"b", constantAuthorizer .deny (.unconditional .deny)⟩]).conditionsAwareAuthorize
        none).foldDown := by
  decide

/-- **Exactness is only demanded on conditional refinements.** The union, like every guarded
authorizer, fails closed on an unconditional input: evaluating an unconditional Allow gives
NoOpinion. So `Lawful.exactEvaluate` cannot include unconditional refinements; those are covered
by `Lawful.exactUnconditional`. -/
theorem union_evaluateConditions_unconditional_is_failureDecision :
    (unionOfMembers twoMembers).evaluateConditions (.unconditional .allow) true = .noOpinion ∧
    (guard toyAuthorizer).evaluateConditions (.unconditional .allow) true = .noOpinion := by
  decide

/-- A function that reads every condition as "the data bit is set". It agrees with `setAuthorizer`
and disagrees with `unsetAuthorizer`. -/
def readAsSet (d : Bool) (_ : Condition Bool) : ConditionEvaluationResult :=
  if d then .true else .false

/-- **A function applied across authorizers must agree with every member.** `readAsSet` agrees
with one member of `differingMembers` only. Partially evaluating the union's decision with it,
when the data bit is not set, gives an unconditional NoOpinion, while the union's `full` is Allow.
So the function is not safe for the union. -/
theorem partialEvaluation_needs_agreement_with_every_member :
    ¬ PartialEvaluationSafe readAsSet (unionRefinements differingMembers) (unionOfMembers differingMembers) := by
  intro h
  have hx := h none false (Or.inl rfl)
  have he : ((unionOfMembers differingMembers).conditionsAwareAuthorize none).partiallyEvaluate (readAsSet false)
      = .unconditional .noOpinion := rfl
  rw [he] at hx
  have := differingMembers_lawful.exactUnconditional none false (Or.inl rfl) ⟨trivial, trivial, trivial⟩ _ hx
  revert this
  decide

end K8sAuthz.Examples
