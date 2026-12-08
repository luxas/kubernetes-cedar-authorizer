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

/-- `Sound` without its last clause, `denyFaithful`. -/
structure SoundExceptDenyFaithful {W : World} (full : W.Attributes → W.ConditionsData → Decision)
    (refinements : Refinements W) (A : Authorizer W) : Prop where
  issuedGood : ∀ a, (A.conditionsAwareAuthorize a).good = true
  issued : ∀ a d, W.Consistent a d → refinements a d (A.conditionsAwareAuthorize a)
  refinementsGood : ∀ a d, W.Consistent a d → ∀ x, refinements a d x → x.good = true
  interpretationNone :
    (∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none
  selfEvaluationAgrees : SelfEvaluationAgrees A
  authorizeNotMorePermissive : ∀ a,
    (A.authorize a).rank ≤ (A.conditionsAwareAuthorize a).foldDown.rank ∧
    ((A.conditionsAwareAuthorize a).foldDown = .deny → A.authorize a = .deny)
  allowSoundUnconditional : ∀ a d, W.Consistent a d →
    refinements a d (.unconditional .allow) → full a d = .allow
  allowSoundEvaluate : ∀ a d, W.Consistent a d → ∀ x, refinements a d x → x.isUnconditional = false →
    A.evaluateConditions x d = .allow → full a d = .allow

/-- An authorizer that always answers one unconditional decision satisfies every clause of `Sound`
but `denyFaithful` for a constant `full`, as soon as it allows only if `full` allows. -/
theorem constantAuthorizer_soundExceptDenyFaithful (decision full : Decision)
    (h : decision = .allow → full = .allow) :
    SoundExceptDenyFaithful (W := toyWorld) (fun _ _ => full) (fun _ _ x => x = .unconditional decision)
      (constantAuthorizer decision (.unconditional decision)) := by
  refine ⟨?_, fun _ _ _ => rfl, ?_, fun _ _ => rfl,
    selfEvaluationAgrees_of_evaluate_none _ (fun a m hissued => (by cases hissued)), ?_, ?_, ?_⟩
  · intro a
    cases decision <;> rfl
  · intro a d _ x hx
    subst hx
    cases decision <;> rfl
  · intro a
    exact ⟨Nat.le_refl _, fun hdeny => hdeny⟩
  · intro a d _ hx
    injection hx with hx
    exact h hx.symm
  · intro a d _ x hx hu
    subst hx
    cases hu

/-- **A union needs members that keep a Deny.** Both members satisfy every clause of `Sound`
except `denyFaithful`: the first fails closed to NoOpinion where its `full` is Deny, the second
allows. The union is not `Sound`: it allows a request that its `full` denies. So `UnionSound` does
not hold without `denyFaithful`. -/
theorem union_needs_denyFaithful :
    ∃ members : List (UnionMember toyWorld),
      namesAreValid (members.map (·.authorizerName)) = true ∧
      (∀ member ∈ members, SoundExceptDenyFaithful member.full member.refinements member.authorizer) ∧
      (unionOfMembers members).conditionsAwareAuthorize none = .unconditional .allow ∧
      unionFull members none true = .deny ∧
      ¬ Sound (unionFull members) (unionRefinements members) (unionOfMembers members) := by
  refine ⟨[⟨"first", constantAuthorizer .noOpinion (.unconditional .noOpinion), fun _ _ => True,
      fun _ _ => .deny, fun _ _ x => x = .unconditional .noOpinion⟩,
    ⟨"second", constantAuthorizer .allow (.unconditional .allow), fun _ _ => True,
      fun _ _ => .allow, fun _ _ x => x = .unconditional .allow⟩], by decide, ?_, rfl, by decide, ?_⟩
  · intro member hmember
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hmember
    rcases hmember with rfl | rfl
    · exact constantAuthorizer_soundExceptDenyFaithful .noOpinion .deny (fun h => by cases h)
    · exact constantAuthorizer_soundExceptDenyFaithful .allow .allow (fun _ => rfl)
  · intro hS
    have hallow := hS.allowSoundUnconditional none true (Or.inl rfl) (hS.issued none true (Or.inl rfl))
    exact absurd hallow (by decide)

/-- **`RequestEnforcementForward` needs `EvaluatorIsIssuer`.** `toyAuthorizer` is `Sound` and
consistency is established, but the decision it issued is evaluated by another authorizer that
answers Allow to everything. The clamp lets it through (Allow is possible), the request is served,
and `toyFull` does not allow it. -/
theorem request_enforcement_forward_needs_evaluatorIsIssuer :
    Sound toyFull (plainRefinements toyAuthorizer) toyAuthorizer ∧
    ConsistencyEstablished toyWorld Unit (fun _ => none) (fun _ => false) ∧
    ¬ EvaluatorIsIssuer toyAuthorizer allowEverythingAuthorizer ∧
    servedWith toyAuthorizer allowEverythingAuthorizer none false = true ∧
    toyFull none false ≠ .allow := by
  refine ⟨toyAuthorizer_lawful.sound, fun _ => Or.inl rfl, ?_, by decide, by decide⟩
  intro h
  have := congrFun h.1 none
  cases this
/-- **The possible decisions of a decision can grow if a union has an invalid name.** The union of
an unconditional Allow under the empty name is not well-formed. Partial evaluation rebuilds it, the
builder fails closed to an unconditional NoOpinion, which the union could not give. So
`ConditionsAwareDecision.PartiallyEvaluatePossibleDecisions` needs `wellFormed`. -/
theorem partiallyEvaluate_possibleDecisions_needs_valid_names :
    ∃ (x : ConditionsAwareDecision Unit) (fn : Condition Unit → ConditionEvaluationResult),
      namesAreValid (match x with | .union inner => inner.map (·.1) | _ => []) = false ∧
      x.wellFormed = false ∧
      (x.partiallyEvaluate fn).possibleDecisions.has .noOpinion = true ∧
      x.possibleDecisions.has .noOpinion = false :=
  ⟨.union [("", .unconditional .allow)], fun _ => .unevaluatable, by decide, by decide, by decide, by decide⟩

/-- **Valid names at the top are not enough.** The outer union has a valid name, but its child
is the union above. Partial evaluation fails the child closed, and the outer union, which could only
give Allow, becomes an unconditional NoOpinion. So the premise is `wellFormed`, which asks for the
names and the shape of every child. -/
theorem partiallyEvaluate_possibleDecisions_needs_wellFormed_children :
    ∃ (x : ConditionsAwareDecision Unit) (fn : Condition Unit → ConditionEvaluationResult),
      namesAreValid ["outer"] = true ∧ x.wellFormed = false ∧
      (x.partiallyEvaluate fn).possibleDecisions.has .noOpinion = true ∧
      x.possibleDecisions.has .noOpinion = false :=
  ⟨.union [("outer", .union [("", .unconditional .allow)])], fun _ => .unevaluatable,
    by decide, by decide, by decide, by decide⟩

/-- **A decision that is not well-formed can leave a decision that is not good.** The second child
of the union is an ill-formed union (empty name). Partial evaluation stops at the first child, which
stays conditional, and adds the second one unevaluated. So
`ConditionsAwareDecision.PartiallyEvaluateGood` needs `wellFormed`. -/
theorem partiallyEvaluate_good_needs_wellFormed :
    ∃ (x : ConditionsAwareDecision Unit) (fn : Condition Unit → ConditionEvaluationResult),
      x.wellFormed = false ∧ (x.partiallyEvaluate fn).good = false :=
  ⟨.union [("first", .conditionsMap ⟨[{ id := "d" }], [], []⟩), ("second", .union [("", .unconditional .allow)])],
    fun _ => .unevaluatable, by decide, by decide⟩

end K8sAuthz.Examples
