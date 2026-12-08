import K8sAuthz.Spec.Union
import K8sAuthz.Proofs.Authorizer

/-! # Proofs for `K8sAuthz.Spec.Union` -/

namespace K8sAuthz

open ConditionsAwareDecision

variable {W : World}

/-! ### decision-level facts -/

theorem firstNonNoOpinion_notMorePermissive : FirstNonNoOpinionNotMorePermissive := by
  intro rA rB fA fB ⟨a1, a2⟩ ⟨b1, b2⟩
  revert a1 a2 b1 b2
  cases rA <;> cases rB <;> cases fA <;> cases fB <;> decide

theorem firstNonNoOpinion_allowSound : FirstNonNoOpinionAllowSound := by
  intro rA rB fA fB sA sB dA h
  revert sA sB dA h
  cases rA <;> cases rB <;> cases fA <;> cases fB <;> decide

theorem fail_closed_to_noOpinion_is_fail_open : FailClosedToNoOpinionIsFailOpen :=
  ⟨.noOpinion, .allow, .deny, .allow, by decide, by decide, by decide, by decide⟩

/-! ### names -/

theorem namesAreValid_of_prefix {l₁ l₂ : List String} (h : l₁ <+: l₂) (hv : namesAreValid l₂ = true) :
    namesAreValid l₁ = true := by
  obtain ⟨t, rfl⟩ := h
  induction l₁ with
  | nil => rfl
  | cons n r ih =>
    simp only [List.cons_append, namesAreValid, Bool.and_eq_true, bne_iff_ne, ne_eq, Bool.not_eq_true',
      List.contains_eq_mem, decide_eq_false_iff_not, List.mem_append, not_or] at hv ⊢
    exact ⟨⟨hv.1.1, hv.1.2.1⟩, ih hv.2⟩

theorem findAuthorizer_of_mem (members : List (UnionMember W))
    (hv : namesAreValid (members.map (·.authorizerName)) = true) :
    ∀ member ∈ members,
      findAuthorizer (members.map (·.namedAuthorizer)) member.authorizerName = some member.authorizer := by
  induction members with
  | nil => intro m hm; cases hm
  | cons h t ih =>
    intro m hm
    simp only [List.map_cons, namesAreValid, Bool.and_eq_true, bne_iff_ne, ne_eq, Bool.not_eq_true',
      List.contains_eq_mem, decide_eq_false_iff_not, List.mem_map, not_exists, not_and] at hv
    simp only [List.map_cons, findAuthorizer, UnionMember.namedAuthorizer]
    by_cases e : h.authorizerName = m.authorizerName
    · simp only [e, ite_true]
      rcases List.mem_cons.mp hm with rfl | hm'
      · rfl
      · exact absurd e.symm (hv.1.2 m hm')
    · simp only [e, ite_false]
      rcases List.mem_cons.mp hm with rfl | hm'
      · exact absurd rfl e
      · exact ih hv.2 m hm'

/-! ### what one child of a member contributes -/

theorem evaluateChild_unconditional (members : List (NamedAuthorizer W)) (d : W.ConditionsData) (name : String)
    (decision : Decision) : evaluateChild members d name (.unconditional decision) = decision := rfl

theorem evaluateChild_conditional {members : List (NamedAuthorizer W)} {name : String} {A : Authorizer W}
    (hfind : findAuthorizer members name = some A) (d : W.ConditionsData)
    (child : ConditionsAwareDecision W.ConditionsData) (hu : child.isUnconditional = false) :
    evaluateChild members d name child = (guard A).evaluateConditions child d := by
  cases child with
  | unconditional y => simp [isUnconditional] at hu
  | conditionsMap m => simp [evaluateChild, hfind]
  | union l => simp [evaluateChild, hfind]

/-- Whatever the member answers, a good child comes out as one of its possible decisions. -/
theorem evaluateChild_possible (members : List (NamedAuthorizer W)) (d : W.ConditionsData) (name : String)
    {child : ConditionsAwareDecision W.ConditionsData} (hgood : child.good = true) :
    child.possibleDecisions.has (evaluateChild members d name child) = true := by
  cases hu : child.isUnconditional with
  | true =>
    cases child with
    | unconditional y => simp [evaluateChild, possibleDecisions_unconditional_has]
    | conditionsMap m => simp [isUnconditional] at hu
    | union l => simp [isUnconditional] at hu
  | false =>
    cases hfind : findAuthorizer members name with
    | some A =>
      rw [evaluateChild_conditional hfind d child hu]
      exact (guard_guarded A).conditionalInPossibleDecisions child d hu hgood
    | none =>
      have hvalue : evaluateChild members d name child = child.failureDecision := by
        cases child with
        | unconditional y => simp [isUnconditional] at hu
        | conditionsMap m => simp [evaluateChild, hfind]
        | union l => simp [evaluateChild, hfind]
      rw [hvalue]
      exact good_failureDecision hgood hu

/-- What the union's evaluation of good children can be: Allow or Deny only if a child can give
it, NoOpinion only if no child contains an unconditional Allow or Deny. -/
theorem unionEvaluateConditions_possible (members : List (NamedAuthorizer W)) (d : W.ConditionsData) :
    ∀ inner : List (String × ConditionsAwareDecision W.ConditionsData),
      (∀ child ∈ inner, child.2.good = true) →
      (unionEvaluateConditions members d inner = .allow → (childrenPossibleDecisions inner).allow = true) ∧
      (unionEvaluateConditions members d inner = .deny → (childrenPossibleDecisions inner).deny = true) ∧
      (unionEvaluateConditions members d inner = .noOpinion →
        childrenContainUnconditionalAllowOrDeny inner = false)
  | [], _ => by simp [unionEvaluateConditions, childrenContainUnconditionalAllowOrDeny]
  | (name, child) :: rest, hgood => by
    have hchild := evaluateChild_possible members d name (hgood (name, child) (by simp))
    obtain ⟨ihAllow, ihDeny, ihNoOpinion⟩ :=
      unionEvaluateConditions_possible members d rest (fun c hc => hgood c (by simp [hc]))
    simp only [unionEvaluateConditions, childrenPossibleDecisions, childrenContainUnconditionalAllowOrDeny,
      DecisionSet.union, firstNonNoOpinion]
    cases hv : evaluateChild members d name child with
    | allow =>
      rw [hv] at hchild
      simp only [DecisionSet.has] at hchild
      simp [hchild]
    | deny =>
      rw [hv] at hchild
      simp only [DecisionSet.has] at hchild
      simp [hchild]
    | noOpinion =>
      rw [hv] at hchild
      simp only [DecisionSet.has] at hchild
      have hnot : child.containsUnconditionalAllowOrDeny = false := by
        cases hcontains : child.containsUnconditionalAllowOrDeny with
        | false => rfl
        | true =>
          have hnone := (possibleDecisions_of_containsUnconditionalAllowOrDeny' child hcontains).1
          rw [hnone] at hchild
          cases hchild
      simp only [ite_true]
      exact ⟨fun h => by simp [ihAllow h], fun h => by simp [ihDeny h], fun h => by simp [hnot, ihNoOpinion h]⟩

theorem union_evaluateConditions_clamped : UnionEvaluateConditionsClamped := by
  intro W members d inner hgood
  obtain ⟨hAllow, hDeny, hNoOpinion⟩ := unionEvaluateConditions_possible members d inner hgood
  show (ConditionsAwareDecision.union inner).possibleDecisions.has (unionEvaluateConditions members d inner) = true
  cases h : unionEvaluateConditions members d inner with
  | allow => simp [possibleDecisions, DecisionSet.has, hAllow h]
  | deny => simp [possibleDecisions, DecisionSet.has, hDeny h]
  | noOpinion => simp [possibleDecisions, DecisionSet.has, hNoOpinion h]

section child
variable {members : List (NamedAuthorizer W)} {name : String} {A : Authorizer W}
  {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
  {a : W.Attributes} {d : W.ConditionsData} {child : ConditionsAwareDecision W.ConditionsData}

/-- The value of a child of a `Sound` member is one of the child's possible decisions. -/
theorem child_value_possible (hS : Sound full refinements A) (hfind : findAuthorizer members name = some A)
    (hc : W.Consistent a d) (hr : refinements a d child) :
    child.possibleDecisions.has (evaluateChild members d name child) = true := by
  cases hu : child.isUnconditional with
  | true =>
    cases child with
    | unconditional y => simp [evaluateChild, possibleDecisions_unconditional_has]
    | conditionsMap m => simp [isUnconditional] at hu
    | union l => simp [isUnconditional] at hu
  | false =>
    rw [evaluateChild_conditional hfind d child hu]
    exact (guard_guarded A).conditionalInPossibleDecisions child d hu (hS.refinementsGood a d hc child hr)

/-- A child of a `Sound` member that comes out as Allow is an Allow of the member's `full`. -/
theorem child_value_allow (hS : Sound full refinements A) (hfind : findAuthorizer members name = some A)
    (hc : W.Consistent a d) (hr : refinements a d child)
    (h : evaluateChild members d name child = .allow) : full a d = .allow := by
  cases hu : child.isUnconditional with
  | true =>
    cases child with
    | unconditional y =>
      rw [evaluateChild_unconditional] at h
      subst h
      exact hS.allowSoundUnconditional a d hc hr
    | conditionsMap m => simp [isUnconditional] at hu
    | union l => simp [isUnconditional] at hu
  | false =>
    rw [evaluateChild_conditional hfind d child hu] at h
    exact (guard_sound A hS).allowSoundEvaluate a d hc child hr hu h

/-- A Deny of a `Sound` member's `full` shows in its child: it comes out as Deny, and Deny is one
of the child's possible decisions. -/
theorem child_value_deny (hS : Sound full refinements A) (hfind : findAuthorizer members name = some A)
    (hc : W.Consistent a d) (hr : refinements a d child) (hf : full a d = .deny) :
    evaluateChild members d name child = .deny ∧ child.possibleDecisions.deny = true := by
  obtain ⟨h1, h2, h3⟩ := (guard_sound A hS).denyFaithful a d hc hf child hr
  refine ⟨?_, h1⟩
  cases hu : child.isUnconditional with
  | true =>
    rw [h2 hu]; rfl
  | false =>
    rw [evaluateChild_conditional hfind d child hu]
    exact h3 hu

/-- A child of a `Lawful` member, in its domain, comes out as the member's `full`. -/
theorem child_value_exact {Domain : W.Attributes → W.ConditionsData → Prop}
    (hL : Lawful Domain full refinements A) (hfind : findAuthorizer members name = some A)
    (hc : W.Consistent a d) (hD : Domain a d) (hr : refinements a d child) :
    evaluateChild members d name child = full a d := by
  cases hu : child.isUnconditional with
  | true =>
    cases child with
    | unconditional y =>
      rw [evaluateChild_unconditional]
      exact hL.exactUnconditional a d hc hD y hr
    | conditionsMap m => simp [isUnconditional] at hu
    | union l => simp [isUnconditional] at hu
  | false =>
    rw [evaluateChild_conditional hfind d child hu]
    exact (guard_lawful A hL).exactEvaluate a d hc hD child hr hu
end child

/-! ### the builder -/

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

theorem wellFormed_of_good {x : ConditionsAwareDecision ConditionsData} (h : x.good = true) :
    x.wellFormed = true := by
  simp [good] at h; exact h.1

/-- With valid names, the builder returns the single possible decision, or the union. -/
theorem buildUnion_cases (inner : List (String × ConditionsAwareDecision ConditionsData))
    (hn : namesAreValid (inner.map (·.1)) = true) :
    (∃ y, (union inner).possibleDecisions.theOnly = some y ∧ buildUnion inner = .unconditional y) ∨
    ((union inner).possibleDecisions.theOnly = none ∧ buildUnion inner = .union inner) := by
  unfold buildUnion
  simp only [hn, Bool.not_true, Bool.false_eq_true, ite_false]
  cases h : (union inner).possibleDecisions.theOnly with
  | some y => exact Or.inl ⟨y, rfl, rfl⟩
  | none => exact Or.inr ⟨rfl, rfl⟩

/-- A good decision that contains an unconditional Allow or Deny and cannot give Deny is an
unconditional Allow. -/
theorem unconditional_allow_of_contains_not_deny {x : ConditionsAwareDecision ConditionsData}
    (hg : x.good = true) (hc : x.containsUnconditionalAllowOrDeny = true)
    (hd : x.possibleDecisions.deny = false) : x = .unconditional .allow := by
  have hn := (possibleDecisions_of_containsUnconditionalAllowOrDeny x hc).1
  cases x with
  | unconditional y =>
    cases y <;> simp_all [containsUnconditionalAllowOrDeny, possibleDecisions, DecisionSet.singleton]
  | conditionsMap m => simp [containsUnconditionalAllowOrDeny] at hc
  | union l =>
    have := good_failureDecision hg rfl
    simp [failureDecision, hd, DecisionSet.has, hn] at this

/-- What a caller that does not understand conditions gets from a good decision that contains an
unconditional Allow or Deny. -/
theorem foldDown_of_contains {x : ConditionsAwareDecision ConditionsData} (hg : x.good = true)
    (hc : x.containsUnconditionalAllowOrDeny = true) :
    x.foldDown = if x.possibleDecisions.deny then .deny else .allow := by
  have hn := (possibleDecisions_of_containsUnconditionalAllowOrDeny x hc).1
  cases x with
  | unconditional y =>
    cases y <;> simp_all [containsUnconditionalAllowOrDeny, possibleDecisions, DecisionSet.singleton, foldDown]
  | conditionsMap m => simp [containsUnconditionalAllowOrDeny] at hc
  | union l =>
    have := good_failureDecision hg rfl
    simp only [foldDown, failureDecision] at this ⊢
    cases hd : (union l).possibleDecisions.deny with
    | true => simp
    | false => simp [hd, DecisionSet.has, hn] at this

theorem foldDown_of_not_contains {x : ConditionsAwareDecision ConditionsData}
    (hc : x.containsUnconditionalAllowOrDeny = false) :
    x.foldDown = if x.possibleDecisions.deny then .deny else .noOpinion := by
  cases x with
  | unconditional y =>
    cases y <;> simp_all [containsUnconditionalAllowOrDeny, possibleDecisions, DecisionSet.singleton, foldDown]
  | conditionsMap m => rfl
  | union l => rfl

end ConditionsAwareDecision

/-! ### the children a union issues, and children that follow its members -/

@[simp] theorem UnionMember.namedAuthorizer_authorizerName (member : UnionMember W) :
    member.namedAuthorizer.authorizerName = member.authorizerName := rfl

@[simp] theorem UnionMember.namedAuthorizer_authorizer (member : UnionMember W) :
    member.namedAuthorizer.authorizer = member.authorizer := rfl

theorem unionConditionsAwareAuthorize_names (a : W.Attributes) :
    ∀ members : List (UnionMember W),
      (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a).map (·.1) <+:
        members.map (·.authorizerName)
  | [] => List.nil_prefix
  | m :: rest => by
    simp only [List.map_cons, unionConditionsAwareAuthorize, UnionMember.namedAuthorizer_authorizerName,
      UnionMember.namedAuthorizer_authorizer]
    by_cases hcont : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · simp [hcont]
    · simpa [hcont] using unionConditionsAwareAuthorize_names a rest

theorem unionConditionsAwareAuthorize_wellFormed (a : W.Attributes) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, (m.authorizer.conditionsAwareAuthorize a).good = true) →
      childrenWellFormed (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a) = true
  | [], _ => rfl
  | m :: rest, h => by
    have hm := wellFormed_of_good (h m (by simp))
    simp only [List.map_cons, unionConditionsAwareAuthorize, UnionMember.namedAuthorizer_authorizerName,
      UnionMember.namedAuthorizer_authorizer]
    by_cases hcont : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · simp [hcont, childrenWellFormed, hm]
    · simp [hcont, childrenWellFormed, hm,
        unionConditionsAwareAuthorize_wellFormed a rest (fun x hx => h x (by simp [hx]))]

theorem childrenRefine_names {a : W.Attributes} {d : W.ConditionsData} :
    ∀ (members : List (UnionMember W)) (inner : List (String × ConditionsAwareDecision W.ConditionsData)),
      childrenRefine a d members inner → inner.map (·.1) <+: members.map (·.authorizerName)
  | [], inner, h => by
    simp only [childrenRefine] at h
    subst h
    exact List.nil_prefix
  | m :: rest, inner, h => by
    simp only [childrenRefine] at h
    obtain ⟨child, _, h⟩ := h
    rcases h with ⟨_, rfl⟩ | ⟨_, tail, ht, rfl⟩
    · simp
    · simpa using childrenRefine_names rest tail ht

theorem childrenRefine_wellFormed {a : W.Attributes} {d : W.ConditionsData} (hc : W.Consistent a d) :
    ∀ (members : List (UnionMember W)) (inner : List (String × ConditionsAwareDecision W.ConditionsData)),
      (∀ m ∈ members, Sound m.full m.refinements m.authorizer) →
      childrenRefine a d members inner → childrenWellFormed inner = true
  | [], inner, _, h => by
    simp only [childrenRefine] at h
    subst h
    rfl
  | m :: rest, inner, hS, h => by
    simp only [childrenRefine] at h
    obtain ⟨child, hr, h⟩ := h
    have hw := wellFormed_of_good ((hS m (by simp)).refinementsGood a d hc child hr)
    rcases h with ⟨_, rfl⟩ | ⟨_, tail, ht, rfl⟩
    · simp [childrenWellFormed, hw]
    · simp [childrenWellFormed, hw,
        childrenRefine_wellFormed hc rest tail (fun x hx => hS x (by simp [hx])) ht]

/-- The children a union issues follow its members. -/
theorem childrenRefine_unionConditionsAwareAuthorize {a : W.Attributes} {d : W.ConditionsData}
    (hc : W.Consistent a d) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Sound m.full m.refinements m.authorizer) →
      childrenRefine a d members (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a)
  | [], _ => rfl
  | m :: rest, hS => by
    have hi := (hS m (by simp)).issued a d hc
    simp only [List.map_cons, unionConditionsAwareAuthorize, UnionMember.namedAuthorizer_authorizerName,
      UnionMember.namedAuthorizer_authorizer, childrenRefine]
    refine ⟨m.authorizer.conditionsAwareAuthorize a, hi, ?_⟩
    by_cases hcont : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · exact Or.inl ⟨hcont, by simp [hcont]⟩
    · have hcont' : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = false := by
        simpa using hcont
      exact Or.inr ⟨hcont', _, childrenRefine_unionConditionsAwareAuthorize hc rest
        (fun x hx => hS x (by simp [hx])), by simp [hcont']⟩

/-! ### evaluating the children of a union -/

/-- For `Lawful` members in their domains: the children evaluate to the union's `full`, and that
is one of the possible decisions of the union of the children. -/
theorem union_exact_of_childrenRefine {allNamed : List (NamedAuthorizer W)} {a : W.Attributes} {d : W.ConditionsData}
    (hc : W.Consistent a d) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Lawful m.Domain m.full m.refinements m.authorizer) →
      (∀ m ∈ members, findAuthorizer allNamed m.authorizerName = some m.authorizer) →
      unionDomain members a d →
      ∀ inner, childrenRefine a d members inner →
        unionEvaluateConditions allNamed d inner = unionFull members a d ∧
        (ConditionsAwareDecision.union inner).possibleDecisions.has (unionFull members a d) = true
  | [], _, _, _, inner, hr => by
    simp only [childrenRefine] at hr
    subst hr
    simp [unionEvaluateConditions, unionFull, possibleDecisions, childrenPossibleDecisions,
      childrenContainUnconditionalAllowOrDeny, DecisionSet.has]
  | m :: rest, hL, hfind, hD, inner, hr => by
    simp only [childrenRefine] at hr
    obtain ⟨child, hrc, hcase⟩ := hr
    have hv := child_value_exact (hL m (by simp)) (hfind m (by simp)) hc hD.1 hrc
    have hp := (hL m (by simp)).fullPossible a d hc hD.1 child hrc
    rcases hcase with ⟨hcont, rfl⟩ | ⟨hncont, tail, htail, rfl⟩
    · have hno := (possibleDecisions_of_containsUnconditionalAllowOrDeny child hcont).1
      have hne : m.full a d ≠ .noOpinion := by
        intro e
        rw [e] at hp
        simp [DecisionSet.has, hno] at hp
      refine ⟨by simp [unionEvaluateConditions, hv, unionFull, firstNonNoOpinion, hne], ?_⟩
      rw [show unionFull (m :: rest) a d = m.full a d by simp [unionFull, firstNonNoOpinion, hne]]
      revert hp hne
      generalize m.full a d = f
      intro hp hne
      cases f <;> simp_all [possibleDecisions, childrenPossibleDecisions,
        childrenContainUnconditionalAllowOrDeny, DecisionSet.has, DecisionSet.union, DecisionSet.empty]
    · obtain ⟨ihE, ihP⟩ := union_exact_of_childrenRefine hc rest (fun x hx => hL x (by simp [hx]))
        (fun x hx => hfind x (by simp [hx])) hD.2 tail htail
      refine ⟨by simp [unionEvaluateConditions, hv, ihE, unionFull], ?_⟩
      simp only [unionFull]
      revert hp ihP
      generalize m.full a d = f
      generalize unionFull rest a d = g
      intro hp ihP
      cases f <;> cases g <;> simp_all [firstNonNoOpinion, possibleDecisions, childrenPossibleDecisions,
        childrenContainUnconditionalAllowOrDeny, DecisionSet.has, DecisionSet.union]

/-- For `Sound` members: children that evaluate to Allow, or that can give neither Deny nor
NoOpinion, mean an Allow of the union's `full`; and a Deny of the union's `full` shows in the
children. -/
theorem union_sound_of_childrenRefine {allNamed : List (NamedAuthorizer W)} {a : W.Attributes} {d : W.ConditionsData}
    (hc : W.Consistent a d) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Sound m.full m.refinements m.authorizer) →
      (∀ m ∈ members, findAuthorizer allNamed m.authorizerName = some m.authorizer) →
      ∀ inner, childrenRefine a d members inner →
        (unionEvaluateConditions allNamed d inner = .allow → unionFull members a d = .allow) ∧
        ((childrenPossibleDecisions inner).deny = false →
          childrenContainUnconditionalAllowOrDeny inner = true → unionFull members a d = .allow) ∧
        (unionFull members a d = .deny →
          unionEvaluateConditions allNamed d inner = .deny ∧ (childrenPossibleDecisions inner).deny = true)
  | [], _, _, inner, hr => by
    simp only [childrenRefine] at hr
    subst hr
    simp [unionEvaluateConditions, unionFull, childrenContainUnconditionalAllowOrDeny]
  | m :: rest, hS, hfind, inner, hr => by
    simp only [childrenRefine] at hr
    obtain ⟨child, hrc, hcase⟩ := hr
    have hSm := hS m (by simp)
    have hfm := hfind m (by simp)
    have hpv := child_value_possible hSm hfm hc hrc
    have hva := child_value_allow (child := child) hSm hfm hc hrc
    have hvd := child_value_deny (child := child) hSm hfm hc hrc
    have hgood := hSm.refinementsGood a d hc child hrc
    rcases hcase with ⟨hcont, rfl⟩ | ⟨hncont, tail, htail, rfl⟩
    · have hno := (possibleDecisions_of_containsUnconditionalAllowOrDeny child hcont).1
      -- a child that cannot give Deny is an unconditional Allow, which is an Allow of `full`
      have hallow : child.possibleDecisions.deny = false → m.full a d = .allow := by
        intro hd
        have e := unconditional_allow_of_contains_not_deny hgood hcont hd
        rw [e] at hrc
        exact hSm.allowSoundUnconditional a d hc hrc
      simp only [unionEvaluateConditions, unionFull, childrenPossibleDecisions, DecisionSet.union,
        DecisionSet.empty, Bool.or_false]
      revert hpv hva hvd hallow
      generalize evaluateChild allNamed d m.authorizerName child = v
      generalize m.full a d = f
      generalize unionFull rest a d = g
      intro hpv hva hvd hallow
      refine ⟨?_, ?_, ?_⟩
      · intro h
        have : v = .allow := by
          revert h; cases v <;> simp [firstNonNoOpinion]
        simp [hva this, firstNonNoOpinion]
      · intro hd _
        simp [hallow hd, firstNonNoOpinion]
      · intro h
        cases f with
        | deny =>
          obtain ⟨h1, h2⟩ := hvd rfl
          simp [h1, h2, firstNonNoOpinion]
        | allow => simp [firstNonNoOpinion] at h
        | noOpinion =>
          cases v with
          | allow => simp at hva
          | noOpinion => simp [DecisionSet.has, hno] at hpv
          | deny =>
            refine ⟨by simp [firstNonNoOpinion], ?_⟩
            simpa [DecisionSet.has] using hpv
    · obtain ⟨ih1, ih2, ih3⟩ := union_sound_of_childrenRefine hc rest (fun x hx => hS x (by simp [hx]))
        (fun x hx => hfind x (by simp [hx])) tail htail
      simp only [unionEvaluateConditions, unionFull, childrenPossibleDecisions, DecisionSet.union,
        childrenContainUnconditionalAllowOrDeny, hncont, Bool.false_or]
      revert hpv hva hvd ih1 ih2 ih3
      generalize evaluateChild allNamed d m.authorizerName child = v
      generalize m.full a d = f
      generalize unionFull rest a d = g
      generalize unionEvaluateConditions allNamed d tail = e
      intro hpv hva hvd ih1 ih2 ih3
      refine ⟨?_, ?_, ?_⟩
      · intro h
        cases v with
        | allow => simp [hva rfl, firstNonNoOpinion]
        | deny => simp [firstNonNoOpinion] at h
        | noOpinion =>
          have hg : g = .allow := ih1 (by simpa [firstNonNoOpinion] using h)
          cases f with
          | deny => simp at hvd
          | allow => simp [firstNonNoOpinion]
          | noOpinion => simp [firstNonNoOpinion, hg]
      · intro hd hcc
        simp only [Bool.or_eq_false_iff] at hd
        have hg : g = .allow := ih2 hd.2 hcc
        cases f with
        | deny => simp [hd.1] at hvd
        | allow => simp [firstNonNoOpinion]
        | noOpinion => simp [firstNonNoOpinion, hg]
      · intro h
        cases f with
        | deny =>
          obtain ⟨h1, h2⟩ := hvd rfl
          simp [h1, h2, firstNonNoOpinion]
        | allow => simp [firstNonNoOpinion] at h
        | noOpinion =>
          have hg : g = .deny := by simpa [firstNonNoOpinion] using h
          obtain ⟨h1, h2⟩ := ih3 hg
          cases v with
          | allow => simp at hva
          | noOpinion => simp [firstNonNoOpinion, h1, h2]
          | deny =>
            refine ⟨by simp [firstNonNoOpinion], ?_⟩
            have : child.possibleDecisions.deny = true := by simpa [DecisionSet.has] using hpv
            simp [this]

/-! ### what a caller that does not understand conditions gets from a union -/

/-- The first folded-down member decision that is not NoOpinion. -/
def unionFoldDown : List (UnionMember W) → W.Attributes → Decision
  | [], _ => .noOpinion
  | m :: rest, a => firstNonNoOpinion (m.authorizer.conditionsAwareAuthorize a).foldDown (unionFoldDown rest a)

/-- The possible decisions of the children a union issues determine the first folded-down member
decision that is not NoOpinion. -/
theorem unionFoldDown_eq (a : W.Attributes) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, (m.authorizer.conditionsAwareAuthorize a).good = true) →
      unionFoldDown members a =
        if (childrenPossibleDecisions (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a)).deny
        then .deny
        else if childrenContainUnconditionalAllowOrDeny
            (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a) then .allow
        else .noOpinion
  | [], _ => by
    simp [unionFoldDown, unionConditionsAwareAuthorize, childrenPossibleDecisions,
      childrenContainUnconditionalAllowOrDeny, DecisionSet.empty]
  | m :: rest, hg => by
    have ih := unionFoldDown_eq a rest (fun x hx => hg x (by simp [hx]))
    have hgm := hg m (by simp)
    simp only [unionFoldDown, List.map_cons, unionConditionsAwareAuthorize,
      UnionMember.namedAuthorizer_authorizerName, UnionMember.namedAuthorizer_authorizer]
    by_cases hcont : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · rw [foldDown_of_contains hgm hcont]
      simp only [hcont, ite_true, childrenPossibleDecisions, childrenContainUnconditionalAllowOrDeny,
        DecisionSet.union, DecisionSet.empty, Bool.or_false]
      cases (m.authorizer.conditionsAwareAuthorize a).possibleDecisions.deny <;> simp [firstNonNoOpinion]
    · have hcont' : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = false := by
        simpa using hcont
      rw [foldDown_of_not_contains hcont', ih]
      simp only [hcont', Bool.false_eq_true, ite_false, childrenPossibleDecisions,
        childrenContainUnconditionalAllowOrDeny, DecisionSet.union, Bool.false_or]
      cases (m.authorizer.conditionsAwareAuthorize a).possibleDecisions.deny <;> simp [firstNonNoOpinion]

/-- What a caller that does not understand conditions gets from the union's decision is the first
folded-down member decision that is not NoOpinion. -/
theorem foldDown_unionOfMembers (members : List (UnionMember W))
    (hnames : namesAreValid (members.map (·.authorizerName)) = true)
    (hg : ∀ m ∈ members, ∀ a, (m.authorizer.conditionsAwareAuthorize a).good = true) (a : W.Attributes) :
    ((unionOfMembers members).conditionsAwareAuthorize a).foldDown = unionFoldDown members a := by
  have hn := namesAreValid_of_prefix (unionConditionsAwareAuthorize_names a members) hnames
  show (buildUnion (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a)).foldDown = _
  rw [foldDown_buildUnion _ hn, unionFoldDown_eq a members (fun m hm => hg m hm a)]
  simp only [possibleDecisions]
  by_cases h1 : (childrenPossibleDecisions
      (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a)).deny = true
  · simp [h1]
  · by_cases h2 : childrenContainUnconditionalAllowOrDeny
        (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a) = true <;> simp [h1, h2]

theorem unionAuthorize_notMorePermissive (a : W.Attributes) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Sound m.full m.refinements m.authorizer) →
      (unionAuthorize (members.map (·.namedAuthorizer)) a).rank ≤ (unionFoldDown members a).rank ∧
      (unionFoldDown members a = .deny → unionAuthorize (members.map (·.namedAuthorizer)) a = .deny)
  | [], _ => by simp [unionAuthorize, unionFoldDown]
  | m :: rest, hS => by
    simp only [List.map_cons, unionAuthorize, unionFoldDown, UnionMember.namedAuthorizer_authorizer]
    exact firstNonNoOpinion_notMorePermissive _ _ _ _ ((hS m (by simp)).authorizeNotMorePermissive a)
      (unionAuthorize_notMorePermissive a rest (fun x hx => hS x (by simp [hx])))

theorem unionAuthorize_eq_unionFoldDown {a : W.Attributes} {d : W.ConditionsData} (hc : W.Consistent a d) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Lawful m.Domain m.full m.refinements m.authorizer) → unionDomain members a d →
      unionAuthorize (members.map (·.namedAuthorizer)) a = unionFoldDown members a
  | [], _, _ => rfl
  | m :: rest, hL, hD => by
    simp only [List.map_cons, unionAuthorize, unionFoldDown, UnionMember.namedAuthorizer_authorizer]
    rw [(hL m (by simp)).authorizeFoldDown a d hc hD.1,
      unionAuthorize_eq_unionFoldDown hc rest (fun x hx => hL x (by simp [hx])) hD.2]

/-! ### the union is `Sound` and `Lawful` -/

theorem union_sound : UnionSound := by
  intro W members hnames hS
  have hfind := findAuthorizer_of_mem members hnames
  have hvalid : ∀ {a d inner}, childrenRefine a d members inner → namesAreValid (inner.map (·.1)) = true :=
    fun h => namesAreValid_of_prefix (childrenRefine_names members _ h) hnames
  have hgoodMembers : ∀ m ∈ members, ∀ a, (m.authorizer.conditionsAwareAuthorize a).good = true :=
    fun m hm a => (hS m hm).issuedGood a
  have hevaluate : ∀ inner d,
      (unionOfMembers members).evaluateConditions (.union inner) d =
        unionEvaluateConditions (members.map (·.namedAuthorizer)) d inner := fun _ _ => rfl
  refine ⟨?_, ?_, ?_, fun _ _ => rfl, 
    fun _ _ _ _ _ _ hinterpretation => (by cases hinterpretation), ?_, ?_, ?_, ?_⟩
  · intro a
    exact good_buildUnion _ (namesAreValid_of_prefix (unionConditionsAwareAuthorize_names a members) hnames)
      (unionConditionsAwareAuthorize_wellFormed a members (fun m hm => hgoodMembers m hm a))
  · intro a d hc
    exact ⟨_, childrenRefine_unionConditionsAwareAuthorize hc members hS, rfl⟩
  · rintro a d hc x ⟨inner, hr, rfl⟩
    exact good_buildUnion _ (hvalid hr) (childrenRefine_wellFormed hc members inner hS hr)
  · intro a
    rw [foldDown_unionOfMembers members hnames hgoodMembers a]
    exact unionAuthorize_notMorePermissive a members hS
  · rintro a d hc ⟨inner, hr, hx⟩
    obtain ⟨_, h2, _⟩ := union_sound_of_childrenRefine hc members hS hfind inner hr
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, hy, hb⟩ | ⟨_, hb⟩
    · rw [hb] at hx
      injection hx with hx
      subst hx
      have hP : (ConditionsAwareDecision.union inner).possibleDecisions.theOnly = some .allow := hy
      simp only [possibleDecisions] at hP
      apply h2
      · revert hP
        cases (childrenPossibleDecisions inner).allow <;> cases (childrenPossibleDecisions inner).deny <;>
          cases childrenContainUnconditionalAllowOrDeny inner <;> simp [DecisionSet.theOnly]
      · revert hP
        cases (childrenPossibleDecisions inner).allow <;> cases (childrenPossibleDecisions inner).deny <;>
          cases childrenContainUnconditionalAllowOrDeny inner <;> simp [DecisionSet.theOnly]
    · rw [hb] at hx; cases hx
  · rintro a d hc x ⟨inner, hr, rfl⟩ hu h
    obtain ⟨h1, _, _⟩ := union_sound_of_childrenRefine hc members hS hfind inner hr
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, _, hb⟩ | ⟨_, hb⟩
    · rw [hb] at hu; simp [isUnconditional] at hu
    · rw [hb, hevaluate] at h
      exact h1 h
  · rintro a d hc hf x ⟨inner, hr, rfl⟩
    obtain ⟨_, _, h3⟩ := union_sound_of_childrenRefine hc members hS hfind inner hr
    obtain ⟨hE, hdeny⟩ := h3 hf
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, hy, hb⟩ | ⟨_, hb⟩
    · have hy' : y = .deny := by
        have : (ConditionsAwareDecision.union inner).possibleDecisions.has .deny = true := by
          simpa [possibleDecisions, DecisionSet.has] using hdeny
        exact (DecisionSet.theOnly_has hy this).symm
      subst hy'
      rw [hb]
      exact ⟨rfl, fun _ => rfl, fun hu => by simp [isUnconditional] at hu⟩
    · rw [hb]
      refine ⟨by simpa [possibleDecisions] using hdeny, fun hu => by simp [isUnconditional] at hu, fun _ => ?_⟩
      rw [hevaluate]; exact hE

theorem union_lawful : UnionLawful := by
  intro W members hnames hL
  have hS : ∀ m ∈ members, Sound m.full m.refinements m.authorizer := fun m hm => (hL m hm).sound
  have hfind := findAuthorizer_of_mem members hnames
  have hvalid : ∀ {a d inner}, childrenRefine a d members inner → namesAreValid (inner.map (·.1)) = true :=
    fun h => namesAreValid_of_prefix (childrenRefine_names members _ h) hnames
  refine ⟨union_sound members hnames hS, ?_, ?_, ?_, ?_⟩
  · intro a d hc hD
    rw [foldDown_unionOfMembers members hnames (fun m hm a => (hS m hm).issuedGood a) a]
    exact unionAuthorize_eq_unionFoldDown hc members hL hD
  · rintro a d hc hD x ⟨inner, hr, rfl⟩
    obtain ⟨_, hP⟩ := union_exact_of_childrenRefine hc members hL hfind hD inner hr
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, hy, hb⟩ | ⟨_, hb⟩
    · rw [hb, DecisionSet.theOnly_has hy hP]
      simp [possibleDecisions_unconditional_has]
    · rw [hb]; exact hP
  · rintro a d hc hD decision ⟨inner, hr, hx⟩
    obtain ⟨_, hP⟩ := union_exact_of_childrenRefine hc members hL hfind hD inner hr
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, hy, hb⟩ | ⟨_, hb⟩
    · rw [hb] at hx
      injection hx with hx
      rw [hx, DecisionSet.theOnly_has hy hP]
    · rw [hb] at hx; cases hx
  · rintro a d hc hD x ⟨inner, hr, rfl⟩ hu
    obtain ⟨hE, _⟩ := union_exact_of_childrenRefine hc members hL hfind hD inner hr
    rcases buildUnion_cases inner (hvalid hr) with ⟨y, _, hb⟩ | ⟨_, hb⟩
    · rw [hb] at hu; simp [isUnconditional] at hu
    · rw [hb]; exact hE

/-! ### partial evaluation of a union's decision -/

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

theorem addUntilUnconditionalAllowOrDeny_names :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      (addUntilUnconditionalAllowOrDeny inner).map (·.1) <+: inner.map (·.1)
  | [] => List.nil_prefix
  | (name, child) :: rest => by
    simp only [addUntilUnconditionalAllowOrDeny]
    by_cases h : child.containsUnconditionalAllowOrDeny = true
    · simp [h]
    · simpa [h] using addUntilUnconditionalAllowOrDeny_names rest

theorem childrenContain_addUntilUnconditionalAllowOrDeny :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      childrenContainUnconditionalAllowOrDeny (addUntilUnconditionalAllowOrDeny inner) =
        childrenContainUnconditionalAllowOrDeny inner
  | [] => rfl
  | (name, child) :: rest => by
    simp only [addUntilUnconditionalAllowOrDeny]
    by_cases h : child.containsUnconditionalAllowOrDeny = true
    · simp [h, childrenContainUnconditionalAllowOrDeny]
    · simp [h, childrenContainUnconditionalAllowOrDeny, childrenContain_addUntilUnconditionalAllowOrDeny rest]

theorem partiallyEvaluateChildren_names (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData),
      (partiallyEvaluateChildren fn inner).map (·.1) <+: inner.map (·.1)
  | [] => List.nil_prefix
  | (name, child) :: rest => by
    simp only [partiallyEvaluateChildren]
    by_cases h1 : (child.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
    · simp [h1]
    · by_cases h2 : (child.partiallyEvaluate fn).isUnconditional = true
      · simpa [h1, h2] using partiallyEvaluateChildren_names fn rest
      · simpa [h1, h2] using addUntilUnconditionalAllowOrDeny_names rest

mutual
/-- Partial evaluation keeps an unconditional Allow or Deny in a well-formed decision. -/
theorem contains_partiallyEvaluate (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ x : ConditionsAwareDecision ConditionsData, x.wellFormed = true →
      x.containsUnconditionalAllowOrDeny = true →
      (x.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
  | .unconditional y, _, h => by simpa [partiallyEvaluate] using h
  | .conditionsMap m, _, h => by simp [containsUnconditionalAllowOrDeny] at h
  | .union inner, hw, h => by
    simp only [wellFormed, Bool.and_eq_true] at hw
    simp only [containsUnconditionalAllowOrDeny] at h
    have hcc := childrenContain_partiallyEvaluateChildren fn inner hw.2 h
    have hn := namesAreValid_of_prefix (partiallyEvaluateChildren_names fn inner) hw.1
    simp only [partiallyEvaluate]
    rcases buildUnion_cases (partiallyEvaluateChildren fn inner) hn with ⟨y, hy, hb⟩ | ⟨_, hb⟩
    · rw [hb]
      simp only [possibleDecisions, hcc, Bool.not_true] at hy
      cases y with
      | noOpinion =>
        revert hy
        cases (childrenPossibleDecisions (partiallyEvaluateChildren fn inner)).allow <;>
          cases (childrenPossibleDecisions (partiallyEvaluateChildren fn inner)).deny <;>
          simp [DecisionSet.theOnly]
      | allow => rfl
      | deny => rfl
    · rw [hb]; exact hcc
theorem childrenContain_partiallyEvaluateChildren (fn : Condition ConditionsData → ConditionEvaluationResult) :
    ∀ inner : List (String × ConditionsAwareDecision ConditionsData), childrenWellFormed inner = true →
      childrenContainUnconditionalAllowOrDeny inner = true →
      childrenContainUnconditionalAllowOrDeny (partiallyEvaluateChildren fn inner) = true
  | [], _, h => by simp [childrenContainUnconditionalAllowOrDeny] at h
  | (name, child) :: rest, hw, h => by
    simp only [childrenWellFormed, Bool.and_eq_true] at hw
    simp only [childrenContainUnconditionalAllowOrDeny, Bool.or_eq_true] at h
    simp only [partiallyEvaluateChildren]
    by_cases h1 : (child.partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
    · simp [h1, childrenContainUnconditionalAllowOrDeny]
    · have hrest : childrenContainUnconditionalAllowOrDeny rest = true := by
        rcases h with h | h
        · exact absurd (contains_partiallyEvaluate fn child hw.1 h) h1
        · exact h
      by_cases h2 : (child.partiallyEvaluate fn).isUnconditional = true
      · simp [h1, h2, childrenContainUnconditionalAllowOrDeny,
          childrenContain_partiallyEvaluateChildren fn rest hw.2 hrest]
      · simp [h1, h2, childrenContainUnconditionalAllowOrDeny,
          childrenContain_addUntilUnconditionalAllowOrDeny, hrest]
end

end ConditionsAwareDecision

/-- The children a union issues already end after the first that contains an unconditional Allow
or Deny. -/
theorem addUntil_unionConditionsAwareAuthorize (a : W.Attributes) :
    ∀ members : List (NamedAuthorizer W),
      addUntilUnconditionalAllowOrDeny (unionConditionsAwareAuthorize members a) =
        unionConditionsAwareAuthorize members a
  | [] => rfl
  | m :: rest => by
    simp only [unionConditionsAwareAuthorize]
    by_cases h : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · simp [h, addUntilUnconditionalAllowOrDeny]
    · simp [h, addUntilUnconditionalAllowOrDeny, addUntil_unionConditionsAwareAuthorize a rest]

/-- Partially evaluating the children a union issues, with a function that is safe for every
member, gives children that follow the members. -/
theorem childrenRefine_partiallyEvaluateChildren {a : W.Attributes} {d : W.ConditionsData}
    (hc : W.Consistent a d) (fn : Condition W.ConditionsData → ConditionEvaluationResult) :
    ∀ members : List (UnionMember W),
      (∀ m ∈ members, Sound m.full m.refinements m.authorizer) →
      (∀ m ∈ members, m.refinements a d ((m.authorizer.conditionsAwareAuthorize a).partiallyEvaluate fn)) →
      childrenRefine a d members
        (partiallyEvaluateChildren fn (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a))
  | [], _, _ => rfl
  | m :: rest, hS, hsafe => by
    have hSm := hS m (by simp)
    have hr := hsafe m (by simp)
    have ih := childrenRefine_partiallyEvaluateChildren hc fn rest (fun x hx => hS x (by simp [hx]))
      (fun x hx => hsafe x (by simp [hx]))
    simp only [List.map_cons, unionConditionsAwareAuthorize, UnionMember.namedAuthorizer_authorizerName,
      UnionMember.namedAuthorizer_authorizer, childrenRefine]
    refine ⟨(m.authorizer.conditionsAwareAuthorize a).partiallyEvaluate fn, hr, ?_⟩
    by_cases hcont : (m.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny = true
    · have hcont' := contains_partiallyEvaluate fn _ (wellFormed_of_good (hSm.issuedGood a)) hcont
      exact Or.inl ⟨hcont', by simp [hcont, partiallyEvaluateChildren, hcont']⟩
    · by_cases h1 : ((m.authorizer.conditionsAwareAuthorize a).partiallyEvaluate fn).containsUnconditionalAllowOrDeny = true
      · exact Or.inl ⟨h1, by simp [hcont, partiallyEvaluateChildren, h1]⟩
      · have h1' : ((m.authorizer.conditionsAwareAuthorize a).partiallyEvaluate fn).containsUnconditionalAllowOrDeny
            = false := by simpa using h1
        by_cases h2 : ((m.authorizer.conditionsAwareAuthorize a).partiallyEvaluate fn).isUnconditional = true
        · exact Or.inr ⟨h1', _, ih, by simp [hcont, partiallyEvaluateChildren, h1, h2]⟩
        · refine Or.inr ⟨h1', _, childrenRefine_unionConditionsAwareAuthorize hc rest
            (fun x hx => hS x (by simp [hx])), ?_⟩
          simp [hcont, partiallyEvaluateChildren, h1, h2, addUntil_unionConditionsAwareAuthorize]

theorem union_partialEvaluationSafe : UnionPartialEvaluationSafe := by
  intro W members fn hnames hS hsafe a d hc
  have hn := namesAreValid_of_prefix (unionConditionsAwareAuthorize_names a members) hnames
  show unionRefinements members a d
    ((buildUnion (unionConditionsAwareAuthorize (members.map (·.namedAuthorizer)) a)).partiallyEvaluate (fn d))
  rcases buildUnion_cases _ hn with ⟨y, _, hb⟩ | ⟨_, hb⟩
  · refine ⟨_, childrenRefine_unionConditionsAwareAuthorize hc members hS, ?_⟩
    rw [hb]; rfl
  · rw [hb]
    exact ⟨_, childrenRefine_partiallyEvaluateChildren hc (fn d) members hS
      (fun m hm => hsafe m hm a d hc), by simp [ConditionsAwareDecision.partiallyEvaluate]⟩

theorem unionOfPlain_partialEvaluationSafe : UnionOfPlainPartialEvaluationSafe := by
  intro W members fn hnames hS hplain
  refine union_partialEvaluationSafe members fn hnames hS (fun member hmember => ?_)
  obtain ⟨hrefinements, hnounion, hsome, hagree⟩ := hplain member hmember
  rw [hrefinements]
  exact plain_partialEvaluationSafe member.authorizer fn hnounion hsome hagree

end K8sAuthz
