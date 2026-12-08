import K8sAuthz.BridgeUnion
import K8sAuthz.Proofs.Enforcement
import K8sAuthz.Proofs.EvaluateDecision

/-!
# `K8sAuthz.BridgeUnionTheorems`: the Go port's union theorems, from the specification's

The mirror proves facts about the Go union directly (`P_41`, `P_44`, `end_to_end_safety`, `P_27`,
`P_25`). The theorems here are the corresponding facts derived from the specification's theorems
(`union_lawful`, `union_sound`, `union_evaluateConditions_clamped`, `union_partialEvaluationSafe`,
`partialEvaluation_exact`, `partiallyEvaluate_possibleDecisions`) through the equalities of the
bridge. They are related to the mirror's theorems, not the same statements:

| here | mirror | relation |
|---|---|---|
| `authorize_eq_foldDown_of_lawful` | `P_41_CAA_agrees_with_Authorize` | different premises: `Lawful` members in their domain instead of legacy-lifted members; neither implies the other. For legacy-lifted members the mirror's is stronger (the decision is unconditional) |
| `evaluateConditions_in_possibleDecisions` | `P_44_EvaluateConditions_in_PD` | weaker: needs members that correspond (they do not read reason or error text) and good children, where the mirror's holds for any members and children with at least two possible decisions |
| `allowed_is_full_allow_of_sound`, `decision_is_full_of_lawful` | the union part of `end_to_end_safety` | stronger in the conclusion (the union's `full` is Allow, where the mirror has no `full`), with `Sound` (`Lawful`) members as premise |
| `partiallyEvaluate_is_full_of_lawful` | `P_27_confluence` | different: the union's `full`, not the reference semantics under a total oracle |
| `possibleDecisions_partiallyEvaluate` | `P_25_monotone` | weaker: excludes the GO-1 case (`NoAllowErrorWithUnevaluatable`), which the mirror's does not need |

Two lemmas, `builder_reachable_of` and `wellFormed_conditionsAwareAuthorize`, induct on the loop of
`ConditionsAwareAuthorize` to derive the mirror's `WF` of the issued decision; everything else is the
specification's theorem and a bridge equality.

Setting of all the union theorems: `handlers` are the mirror's members, `New handlers` returned
`handler`, `members` are specification members (`UnionMember`: with `full`, `Domain`, `refinements`)
whose named authorizers the handlers correspond to. DNS-1123 of the names is a premise only where
the theorem uses `ConditionsAwareAuthorize`.
-/

namespace K8sAuthz.Bridge

open K8sAuthz

/-- The specification accepts the names of the members a `New` that succeeded accepted. -/
theorem membersNamesAreValid {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer))) :
    namesAreValid (members.map (·.authorizerName)) = true := by
  have := (new_of_namedCorresponds h).1.1 ⟨handler, hnew⟩
  simpa [List.map_map, Function.comp_def, UnionMember.namedAuthorizer] using this

/-! ### P-41 on the Go port -/

/-- **`P_41_CAA_agrees_with_Authorize`, from `union_lawful`.** For `Lawful` members and a datum in
`unionDomain`, the handler's `Authorize` is the fold-down of its `ConditionsAwareAuthorize`. The
mirror proves this only for members that are the legacy lift of their `Authorize`. -/
theorem authorize_eq_foldDown_of_lawful {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer)))
    (hdns : ∀ member ∈ handlers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (hlawful : ∀ member ∈ members, Lawful member.Domain member.full member.refinements member.authorizer)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) (hdomain : unionDomain members a d) :
    toDecision (handler.Authorize a).1 =
      (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).foldDown := by
  have hcorresponds := corresponds_toAuthorizer hnew h hdns
  have key := (union_lawful members (membersNamesAreValid hnew h) hlawful).authorizeFoldDown a d trivial hdomain
  have h1 := hcorresponds.authorize a
  have h2 := hcorresponds.conditionsAwareAuthorize a
  have key' : (union (members.map (·.namedAuthorizer))).authorize a =
      ((union (members.map (·.namedAuthorizer))).conditionsAwareAuthorize a).foldDown := key
  rw [h2] at key'
  exact h1.symm.trans key'

/-- **The `Sound`-only form of P-41**: with no domain, the handler's `Authorize` is no more
permissive than the fold-down of its `ConditionsAwareAuthorize`, and keeps a Deny. -/
theorem authorize_notMorePermissive_of_sound {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer)))
    (hdns : ∀ member ∈ handlers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (hsound : ∀ member ∈ members, Sound member.full member.refinements member.authorizer)
    (a : _root_.union.Attributes) :
    (toDecision (handler.Authorize a).1).rank ≤
        (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).foldDown.rank ∧
      ((toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).foldDown = .deny →
        toDecision (handler.Authorize a).1 = .deny) := by
  have hcorresponds := corresponds_toAuthorizer hnew h hdns
  have key := (union_sound members (membersNamesAreValid hnew h) hsound).authorizeNotMorePermissive a
  have key' : ((union (members.map (·.namedAuthorizer))).authorize a).rank ≤
      ((union (members.map (·.namedAuthorizer))).conditionsAwareAuthorize a).foldDown.rank ∧
      (((union (members.map (·.namedAuthorizer))).conditionsAwareAuthorize a).foldDown = .deny →
        (union (members.map (·.namedAuthorizer))).authorize a = .deny) := key
  rw [hcorresponds.authorize a, hcorresponds.conditionsAwareAuthorize a] at key'
  exact key'

/-! ### P-44 on the Go port -/

/-- **P-44 on the Go port, from `union_evaluateConditions_clamped`.** For members that correspond to
specification authorizers (the routing table routes each name to one, `Routes`), the handler's
`EvaluateConditions` of a union whose translated children are good is one of the possible decisions
of that union. Weaker than the mirror's `P_44_EvaluateConditions_in_PD`, which holds for any members:
`Routes` excludes members that read reason or error text (`exists_corresponds_iff`), and `good` is
more than the mirror's `ChildWF`. -/
theorem evaluateConditions_in_possibleDecisions (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (hr : Routes handler.nameToAuthorizer specification)
    (inner : List (String × authorizer.ConditionsAwareDecision))
    (hgood : ∀ child ∈ toConditionsAwareDecisionChildren inner, child.2.good = true)
    (data : authorizer.ConditionsData) :
    (authorizer.ConditionsAwareDecision.union inner).PossibleDecisions.Has
      (handler.EvaluateConditions (.union inner) data).1 = true := by
  have key := union_evaluateConditions_clamped specification data _ hgood
  have he : toDecision (handler.EvaluateConditions (.union inner) data).1 =
      (K8sAuthz.union specification).evaluateConditions
        (.union (toConditionsAwareDecisionChildren inner)) data :=
    evaluateConditions_toDecision handler hr (.union inner) data
  rw [← he] at key
  have h1 := (possibleDecisions_toConditionsAwareDecision (.union inner)).1
  have h2 : (toConditionsAwareDecision (.union inner)).possibleDecisions =
      (K8sAuthz.ConditionsAwareDecision.union (toConditionsAwareDecisionChildren inner)).possibleDecisions := rfl
  rw [← h2, h1, toDecisionSet_has] at key
  exact key

/-! ### Whatever the Go union admits is allowed -/

/-- **The union part of `end_to_end_safety`, from `union_sound`.** For `Sound` members: if the
handler's decision is an unconditional Allow, or is conditional and its `EvaluateConditions` with
the data is Allow, then the `full` of the union is Allow. -/
theorem allowed_is_full_allow_of_sound {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer)))
    (hdns : ∀ member ∈ handlers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (hsound : ∀ member ∈ members, Sound member.full member.refinements member.authorizer)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) :
    (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) = .unconditional .allow ∨
      ((toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).isUnconditional = false ∧
        (handler.EvaluateConditions (handler.ConditionsAwareAuthorize a) d).1 = .Allow)) →
    unionFull members a d = .allow := by
  have hcorresponds := corresponds_toAuthorizer hnew h hdns
  have hS := union_sound members (membersNamesAreValid hnew h) hsound
  have hissued := hS.issued a d trivial
  have hcaa := hcorresponds.conditionsAwareAuthorize a
  have hissued' : unionRefinements members a d
      (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)) := by
    have hcaa' : toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) =
        (union (members.map (·.namedAuthorizer))).conditionsAwareAuthorize a := hcaa.symm
    rw [hcaa']; exact hissued
  rintro (hu | ⟨hnot, hallow⟩)
  · rw [hu] at hissued'
    exact hS.allowSoundUnconditional a d trivial hissued'
  · refine hS.allowSoundEvaluate a d trivial _ hissued' hnot ?_
    have : (union (members.map (·.namedAuthorizer))).evaluateConditions
        (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)) d =
        toDecision (handler.EvaluateConditions (handler.ConditionsAwareAuthorize a) d).1 :=
      hcorresponds.evaluateConditions _ d
    rw [hallow] at this
    exact this

/-- **The exact form**, from `union_lawful`: for `Lawful` members in `unionDomain`, an unconditional
decision of the handler is `unionFull`, and its evaluation of a conditional decision is
`unionFull`. -/
theorem decision_is_full_of_lawful {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer)))
    (hdns : ∀ member ∈ handlers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (hlawful : ∀ member ∈ members, Lawful member.Domain member.full member.refinements member.authorizer)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData) (hdomain : unionDomain members a d) :
    (∀ decision, toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) = .unconditional decision →
      decision = unionFull members a d) ∧
    ((toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).isUnconditional = false →
      toDecision (handler.EvaluateConditions (handler.ConditionsAwareAuthorize a) d).1 = unionFull members a d) := by
  have hcorresponds := corresponds_toAuthorizer hnew h hdns
  have hL := union_lawful members (membersNamesAreValid hnew h) hlawful
  have hissued := hL.sound.issued a d trivial
  have hcaa := hcorresponds.conditionsAwareAuthorize a
  have hissued' : unionRefinements members a d
      (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)) := by
    have hcaa' : toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) =
        (union (members.map (·.namedAuthorizer))).conditionsAwareAuthorize a := hcaa.symm
    rw [hcaa']; exact hissued
  refine ⟨fun decision hu => ?_, fun hnot => ?_⟩
  · rw [hu] at hissued'
    exact hL.exactUnconditional a d trivial hdomain decision hissued'
  · have he : (union (members.map (·.namedAuthorizer))).evaluateConditions
        (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)) d =
        toDecision (handler.EvaluateConditions (handler.ConditionsAwareAuthorize a) d).1 :=
      hcorresponds.evaluateConditions _ d
    rw [← he]
    exact hL.exactEvaluate a d trivial hdomain _ hissued' hnot

/-! ### P-25 on the Go port -/

/-- **`P_25_monotone`, from `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions`.** Under the
premises of the bridge, the possible decisions of the mirror's partially evaluated decision are among
those of the decision. -/
theorem possibleDecisions_partiallyEvaluate {d : authorizer.ConditionsAwareDecision}
    (hw : authorizer.ConditionsAwareDecision.WF d) {p : authorizer.MaybeEvaluateConditionFunc}
    (hp : NoAllowErrorWithUnevaluatable p d) (decision : authorizer.Decision) :
    (authorizer.PartiallyEvaluateConditionsAwareDecision d p).PossibleDecisions.Has decision = true →
    d.PossibleDecisions.Has decision = true := by
  intro h
  have hbridge := partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision hw hp
  have h1 := (possibleDecisions_toConditionsAwareDecision
    (authorizer.PartiallyEvaluateConditionsAwareDecision d p)).1
  have h2 := (possibleDecisions_toConditionsAwareDecision d).1
  rw [← toDecisionSet_has, ← h1, hbridge] at h
  have := K8sAuthz.ConditionsAwareDecision.partiallyEvaluate_possibleDecisions
    (toMaybeEvaluateConditionFunc p) _ (wellFormed_toConditionsAwareDecision hw) (toDecision decision) h
  rwa [h2, toDecisionSet_has] at this

/-! ### P-27 on the Go port -/

theorem builder_reachable_of (property : authorizer.ConditionsAwareDecision → Prop)
    (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (builder : authorizer.ConditionsAwareDecisionUnion),
      (∀ member ∈ chain, property (member.Authorizer.ConditionsAwareAuthorize a)) →
      authorizer.ConditionsAwareDecisionUnion.Reachable property builder →
      authorizer.ConditionsAwareDecisionUnion.Reachable property (conditionsAwareAuthorizeBuilder a chain builder)
  | [], _, _, h => h
  | z :: rest, builder, hmembers, h => by
    simp only [conditionsAwareAuthorizeBuilder]
    split
    · exact .add _ _ h (hmembers z (by simp))
    · exact builder_reachable_of property a rest _ (fun member hm => hmembers member (by simp [hm]))
        (.add _ _ h (hmembers z (by simp)))

/-- **The decision the handler issues is well formed** when every member's decision is. This is what
the mirror proves for the builder (`WF_ToDecision`); it needs nothing on the names, because a
bad name fails closed to a well-formed unconditional decision. -/
theorem wellFormed_conditionsAwareAuthorize (handler : _root_.union.unionAuthzHandler)
    (hwellFormed : ∀ member ∈ handler.chain, ∀ a,
      authorizer.ConditionsAwareDecision.WF (member.Authorizer.ConditionsAwareAuthorize a))
    (a : _root_.union.Attributes) :
    authorizer.ConditionsAwareDecision.WF (handler.ConditionsAwareAuthorize a) := by
  unfold _root_.union.unionAuthzHandler.ConditionsAwareAuthorize
  rw [conditionsAwareAuthorizeLoop_eq_toDecision]
  exact authorizer.ConditionsAwareDecisionUnion.WF_ToDecision
    (builder_reachable_of _ a handler.chain {} (fun member hm => hwellFormed member hm a) .empty)

/-- **`P_27_confluence` on the fixed rule's domain, from `union_partialEvaluationSafe` and
`partialEvaluation_exact`.** For `Lawful` members in `unionDomain`, whose decisions are well formed,
and which are each safe for the oracle `p`: if partial evaluation of the handler's decision leaves an
unconditional decision, that is `unionFull`; otherwise the handler's `EvaluateConditions` of what is
left is `unionFull`. The premise `NoAllowErrorWithUnevaluatable p issued` is the bridge's
(without it the mirror's partial evaluation is not the specification's, finding GO-1). -/
theorem partiallyEvaluate_is_full_of_lawful {handlers : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New handlers = .ok handler)
    {members : List (UnionMember mirrorWorld)}
    (h : NamedCorresponds handlers (members.map (·.namedAuthorizer)))
    (hdns : ∀ member ∈ handlers, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (hlawful : ∀ member ∈ members, Lawful member.Domain member.full member.refinements member.authorizer)
    (hwellFormed : ∀ member ∈ handlers, ∀ a,
      authorizer.ConditionsAwareDecision.WF (member.Authorizer.ConditionsAwareAuthorize a))
    (p : authorizer.MaybeEvaluateConditionFunc)
    (hsafe : ∀ member ∈ members,
      PartialEvaluationSafe (fun _ => toMaybeEvaluateConditionFunc p) member.refinements member.authorizer)
    (a : _root_.union.Attributes) (d : authorizer.ConditionsData)
    (hnoAllowError : NoAllowErrorWithUnevaluatable p (handler.ConditionsAwareAuthorize a))
    (hdomain : unionDomain members a d) :
    (∀ decision,
      toConditionsAwareDecision
          (authorizer.PartiallyEvaluateConditionsAwareDecision (handler.ConditionsAwareAuthorize a) p) =
        .unconditional decision → decision = unionFull members a d) ∧
    ((authorizer.PartiallyEvaluateConditionsAwareDecision (handler.ConditionsAwareAuthorize a) p).IsUnconditional
        = false →
      toDecision (handler.EvaluateConditions
        (authorizer.PartiallyEvaluateConditionsAwareDecision (handler.ConditionsAwareAuthorize a) p) d).1 =
        unionFull members a d) := by
  have hnames := membersNamesAreValid hnew h
  have hcorresponds := corresponds_toAuthorizer hnew h hdns
  have hL := union_lawful members hnames hlawful
  have hS := hL.sound
  have hsafeUnion := union_partialEvaluationSafe members (fun _ => toMaybeEvaluateConditionFunc p) hnames
    (fun member hm => (hlawful member hm).sound) hsafe
  have hexact := partialEvaluation_exact (unionOfMembers members) (fun _ => toMaybeEvaluateConditionFunc p)
    hL hsafeUnion a d trivial hdomain
  have hchain : handler.chain = handlers := new_chain hnew
  have hwf := wellFormed_conditionsAwareAuthorize handler (hchain ▸ hwellFormed) a
  have hbridge := partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision hwf hnoAllowError
  have hcaa : (unionOfMembers members).conditionsAwareAuthorize a =
      toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) := hcorresponds.conditionsAwareAuthorize a
  rw [hcaa, ← hbridge] at hexact
  refine ⟨hexact.1, fun hu => ?_⟩
  have hu' : (toConditionsAwareDecision (authorizer.PartiallyEvaluateConditionsAwareDecision
      (handler.ConditionsAwareAuthorize a) p)).isUnconditional = false := by
    rw [isUnconditional_toConditionsAwareDecision]; exact hu
  have he : (union (members.map (·.namedAuthorizer))).evaluateConditions
      (toConditionsAwareDecision (authorizer.PartiallyEvaluateConditionsAwareDecision
        (handler.ConditionsAwareAuthorize a) p)) d =
      toDecision (handler.EvaluateConditions (authorizer.PartiallyEvaluateConditionsAwareDecision
        (handler.ConditionsAwareAuthorize a) p) d).1 := hcorresponds.evaluateConditions _ d
  rw [← he]
  exact hexact.2 hu'

end K8sAuthz.Bridge
