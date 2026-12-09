import CedarK8s.Proofs.Issued

/-!
# Proofs, part 3: the decision the authorizer issues

The issued decision is the spec's partial evaluation of the map of residual policies, limited to the
condition limit. Each shape it can take is `Faithful` to `full`, and exact on the domain.
-/

namespace CedarK8s

open K8sAuthz

variable {configuration : CedarConfiguration}

theorem ofConditionsMap_good {ConditionsData : Type} (m : ConditionsMap ConditionsData) :
    (ConditionsAwareDecision.ofConditionsMap m).good = true := by
  unfold ConditionsAwareDecision.ofConditionsMap
  split
  · rename_i h; exact ConditionsAwareDecision.good_conditionsMap h
  · exact ConditionsAwareDecision.good_unconditional _

/-- Partial evaluation of a map always returns a good decision (no premise on the function). -/
theorem partiallyEvaluate_good {ConditionsData : Type}
    (r : Condition ConditionsData → ConditionEvaluationResult) (m : ConditionsMap ConditionsData) :
    (m.partiallyEvaluate r).good = true := by
  unfold ConditionsMap.partiallyEvaluate ConditionsMap.partiallyEvaluateWithErrorCount
  repeat' split
  all_goals first
    | exact ConditionsAwareDecision.good_unconditional _
    | exact ofConditionsMap_good _

theorem limitConditions_good (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData)
    (h : x.good = true) : (limitConditions configuration x).good = true := by
  unfold limitConditions
  split
  · split
    · exact h
    · exact ConditionsAwareDecision.good_unconditional _
  · exact h

theorem issueFromResiduals_good (rps : List Cedar.TPE.ResidualPolicy) :
    (issueFromResiduals configuration rps).good = true :=
  limitConditions_good _ (partiallyEvaluate_good _ _)

theorem conditionsAwareAuthorize_good (a : (cedarWorld configuration).Attributes) :
    (conditionsAwareAuthorize configuration a).good = true := by
  unfold conditionsAwareAuthorize
  split
  · exact ConditionsAwareDecision.good_unconditional _
  · split
    · exact ConditionsAwareDecision.good_unconditional _
    · exact issueFromResiduals_good _

theorem partiallyEvaluate_ne_union {ConditionsData : Type}
    (r : Condition ConditionsData → ConditionEvaluationResult) (m : ConditionsMap ConditionsData) (inner) :
    m.partiallyEvaluate r ≠ .union inner := by
  intro h
  unfold ConditionsMap.partiallyEvaluate ConditionsMap.partiallyEvaluateWithErrorCount at h
  repeat' split at h
  all_goals first
    | (simp only [ConditionsAwareDecision.ofConditionsMap] at h; split at h <;> cases h)
    | cases h

theorem limitConditions_ne_union (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData) (inner)
    (h : x ≠ .union inner) : limitConditions configuration x ≠ .union inner := by
  cases x with
  | unconditional decision => simp [limitConditions]
  | conditionsMap m =>
    show (if m.all.length ≤ configuration.conditionLimit then _ else _) ≠ _
    split <;> simp
  | union inner' =>
    simp only [limitConditions]
    exact h

theorem conditionsAwareAuthorize_ne_union (a : (cedarWorld configuration).Attributes) (inner) :
    conditionsAwareAuthorize configuration a ≠ .union inner := by
  unfold conditionsAwareAuthorize
  split
  · intro h; cases h
  · split
    · intro h; cases h
    · exact limitConditions_ne_union _ _ (partiallyEvaluate_ne_union _ _ _)

/-- What the issued decision is, in terms of `full`, for every shape it can take. -/
structure IssuedFaithful (f : Decision) (fn : Condition (cedarWorld configuration).ConditionsData → BooleanOrError)
    (g : ConditionsAwareDecision (cedarWorld configuration).ConditionsData) : Prop where
  unconditional : ∀ decision, g = .unconditional decision → Faithful f decision
  conditionsMap : ∀ m, g = .conditionsMap m → m.wellFormed = true ∧ Faithful f (m.evaluate fn)

/-- The same, with equality: the shape is exact. -/
structure IssuedExact (f : Decision) (fn : Condition (cedarWorld configuration).ConditionsData → BooleanOrError)
    (g : ConditionsAwareDecision (cedarWorld configuration).ConditionsData) : Prop where
  unconditional : ∀ decision, g = .unconditional decision → decision = f
  conditionsMap : ∀ m, g = .conditionsMap m → m.evaluate fn = f

theorem faithful_deny (f : Decision) : Faithful f .deny := ⟨fun h => (by cases h), fun _ => rfl⟩

/-- A map that partial evaluation refined has the meaning of the map of residuals, for data that can be
built. -/
theorem partiallyEvaluate_cases {d : (cedarWorld configuration).ConditionsData}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hconcrete : configuration.builder.toConcrete d = some concreteInput)
    (rps : List Cedar.TPE.ResidualPolicy) :
    (conditionsMapOfResiduals configuration rps).partiallyEvaluate (staticConditionResult configuration) =
      .unconditional ((conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d)) ∨
    ∃ refined, (conditionsMapOfResiduals configuration rps).partiallyEvaluate (staticConditionResult configuration) =
        .conditionsMap refined ∧
      refined.Refines (conditionOutcome configuration d) (conditionsMapOfResiduals configuration rps) :=
  ConditionsMap.partiallyEvaluate_refines _ _ _ (fun c _ => staticConditionResult_agreesOn configuration hconcrete c)

/-- The shape of what partial evaluation returns, whatever the data: unconditional, or a map whose
conditions are conditions of the map of residuals. -/
theorem partiallyEvaluate_shape (rps : List Cedar.TPE.ResidualPolicy) :
    (∃ decision, (conditionsMapOfResiduals configuration rps).partiallyEvaluate (staticConditionResult configuration) =
      .unconditional decision) ∨
    ∃ refined, (conditionsMapOfResiduals configuration rps).partiallyEvaluate (staticConditionResult configuration) =
        .conditionsMap refined ∧
      refined.Refines (staticAsInterpretation configuration) (conditionsMapOfResiduals configuration rps) := by
  rcases ConditionsMap.partiallyEvaluate_refines (staticConditionResult configuration)
    (staticAsInterpretation configuration) (conditionsMapOfResiduals configuration rps)
    (fun c _ => staticConditionResult_agreesOn_static configuration c) with h | h
  · exact Or.inl ⟨_, h⟩
  · exact Or.inr h

/-- The decision issued for a list of residual policies is faithful to `f`, if the map of residuals is. -/
theorem issueFromResiduals_faithful {d : (cedarWorld configuration).ConditionsData}
    {concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities}
    (hconcrete : configuration.builder.toConcrete d = some concreteInput)
    (rps : List Cedar.TPE.ResidualPolicy) (f : Decision)
    (hv : Faithful f ((conditionsMapOfResiduals configuration rps).evaluate (conditionOutcome configuration d))) :
    IssuedFaithful f (conditionOutcome configuration d) (issueFromResiduals configuration rps) := by
  unfold issueFromResiduals
  rcases partiallyEvaluate_cases hconcrete rps with h | ⟨refined, h, hr⟩
  · rw [h]
    refine ⟨fun decision hd => ?_, fun m hm => ?_⟩
    · unfold limitConditions at hd; cases hd; exact hv
    · unfold limitConditions at hm; cases hm
  · rw [h]
    unfold limitConditions
    by_cases hlen : refined.all.length ≤ configuration.conditionLimit
    · simp only [hlen, ite_true]
      refine ⟨fun decision hd => (by cases hd), fun m hm => ?_⟩
      cases hm
      exact ⟨hr.2.2.2.1, hr.2.2.2.2 ▸ hv⟩
    · simp only [hlen, ite_false]
      refine ⟨fun decision hd => ?_, fun m hm => (by cases hm)⟩
      cases hd
      refine ⟨fun hallow => ?_, fun hdeny => ?_⟩
      · exact absurd hallow (ConditionsAwareDecision.failureDecision_ne_allow _)
      · have hdv : refined.evaluate (conditionOutcome configuration d) = .deny := hr.2.2.2.2 ▸ hv.2 hdeny
        have hposs := ConditionsMap.evaluate_mem_possibleDecisions (conditionOutcome configuration d) refined
        rw [hdv] at hposs
        simp [ConditionsAwareDecision.failureDecision, ConditionsAwareDecision.possibleDecisions,
          DecisionSet.has] at hposs ⊢
        simp [hposs]

theorem issued_faithful {a : (cedarWorld configuration).Attributes} {d : (cedarWorld configuration).ConditionsData}
    (hc : (cedarWorld configuration).Consistent a d) :
    IssuedFaithful (full configuration a d) (conditionOutcome configuration d) (conditionsAwareAuthorize configuration a) := by
  obtain ⟨partialInput, concreteInput, hpartial, hconcrete, hvalid⟩ := builder_of_consistent configuration hc
  unfold conditionsAwareAuthorize
  rw [hpartial]
  simp only
  split
  · exact ⟨fun decision h => by (cases h; exact faithful_deny _), fun m h => by (cases h)⟩
  · rename_i rps hrps
    have hfull := full_eq_fullOfResiduals configuration hpartial hconcrete hvalid hrps
    have hv := map_faithful hconcrete partialInput.1.action rps
    rw [← hfull] at hv
    exact issueFromResiduals_faithful hconcrete rps _ hv

theorem refined_all_length_le {m refined : ConditionsMap (cedarWorld configuration).ConditionsData}
    {fn : Condition (cedarWorld configuration).ConditionsData → BooleanOrError} (h : refined.Refines fn m) :
    refined.all.length ≤ m.all.length := by
  obtain ⟨h1, h2, h3, _⟩ := h
  simp only [ConditionsMap.all, List.length_append]
  have := h1.length_le; have := h2.length_le; have := h3.length_le
  omega

theorem issued_exact {a : (cedarWorld configuration).Attributes} {d : (cedarWorld configuration).ConditionsData}
    (hc : (cedarWorld configuration).Consistent a d) (hD : Domain configuration a d) :
    IssuedExact (full configuration a d) (conditionOutcome configuration d) (conditionsAwareAuthorize configuration a) := by
  obtain ⟨partialInput, concreteInput, hpartial, hconcrete, hvalid⟩ := builder_of_consistent configuration hc
  obtain ⟨partialInput', rps0, hpartial', hrps0, henc, hfit⟩ := hD
  rw [hpartial] at hpartial'
  cases hpartial'
  unfold conditionsAwareAuthorize
  rw [hpartial]
  simp only
  rw [hrps0]
  simp only
  have hfull := full_eq_fullOfResiduals configuration hpartial hconcrete hvalid hrps0
  have hv := map_exact hconcrete partialInput.1.action rps0 henc
  rw [← hfull] at hv
  unfold issueFromResiduals
  rcases partiallyEvaluate_cases hconcrete rps0 with h | ⟨refined, h, hr⟩
  · rw [h]
    refine ⟨fun decision hd => ?_, fun m hm => ?_⟩
    · unfold limitConditions at hd; cases hd; exact hv
    · unfold limitConditions at hm; cases hm
  · rw [h]
    unfold limitConditions
    have hlen : refined.all.length ≤ configuration.conditionLimit :=
      Nat.le_trans (refined_all_length_le hr) hfit
    simp only [hlen, ite_true]
    refine ⟨fun decision hd => (by cases hd), fun m hm => ?_⟩
    cases hm
    exact hr.2.2.2.2.trans hv

end CedarK8s
