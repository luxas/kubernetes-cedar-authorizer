import CedarK8s.Proofs.Decision

/-!
# Proofs, part 4: `Sound`, `Lawful`, `Guarded`, partial evaluation, the union

From `issued_faithful` and `issued_exact`: every refinement of the issued decision has a decision
that is faithful to `full`, and equal to it on the domain.
-/

namespace CedarK8s

open K8sAuthz

variable {configuration : CedarConfiguration}

theorem interpretation_of_issued_map {a : (cedarWorld configuration).Attributes}
    {m : ConditionsMap (cedarWorld configuration).ConditionsData}
    (h : conditionsAwareAuthorize configuration a = .conditionsMap m) (d : (cedarWorld configuration).ConditionsData) :
    (cedarAuthorizer configuration).interpretation d = some (conditionOutcome configuration d) := by
  have hex : ∃ a m, conditionsAwareAuthorize configuration a = .conditionsMap m := ⟨a, m, h⟩
  simp [cedarAuthorizer, hex]

/-- Every refinement of the issued decision: an unconditional decision, or a map that refines the
issued one, each faithful to `full` and, on the domain, equal to it. -/
theorem refinement_cases (hO : OracleSound configuration) {a : (cedarWorld configuration).Attributes} {d : (cedarWorld configuration).ConditionsData}
    (hc : (cedarWorld configuration).Consistent a d)
    {x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData}
    (hx : plainRefinements (cedarAuthorizer configuration) a d x) :
    (∃ y, x = .unconditional y ∧ Faithful (full configuration a d) y ∧
        (Domain configuration a d → y = full configuration a d)) ∨
    (∃ refined, x = .conditionsMap refined ∧ refined.wellFormed = true ∧
        Faithful (full configuration a d) (refined.evaluate (conditionOutcome configuration d)) ∧
        (Domain configuration a d → refined.evaluate (conditionOutcome configuration d) = full configuration a d)) := by
  have hfaith := issued_faithful hO hc
  have hexact := fun hD => issued_exact hc hD
  unfold plainRefinements at hx
  cases h : conditionsAwareAuthorize configuration a with
  | unconditional decision =>
    simp only [cedarAuthorizer, h] at hx
    exact Or.inl ⟨decision, hx, hfaith.unconditional decision h, fun hD => (hexact hD).unconditional decision h⟩
  | conditionsMap m =>
    have hi := interpretation_of_issued_map h d
    simp only [cedarAuthorizer, h] at hx hi
    rw [hi] at hx
    obtain ⟨hwf, hf⟩ := hfaith.conditionsMap m h
    rcases hx with hx | ⟨refined, hx, hr⟩
    · exact Or.inl ⟨_, hx, hf, fun hD => (hexact hD).conditionsMap m h⟩
    · refine Or.inr ⟨refined, hx, hr.2.2.2.1, hr.2.2.2.2 ▸ hf, fun hD => hr.2.2.2.2.trans ((hexact hD).conditionsMap m h)⟩
  | union inner => exact absurd h (conditionsAwareAuthorize_ne_union a inner)

/-- Every condition of a map issued for residual policies is the condition of one of them, and so
carries no evaluate function. -/
theorem issueFromResiduals_condition_evaluate_none (rps : List Cedar.TPE.ResidualPolicy)
    {m : ConditionsMap (cedarWorld configuration).ConditionsData}
    (hm : issueFromResiduals configuration rps = .conditionsMap m) :
    ∀ c ∈ m.all, c.evaluate = none := by
  unfold issueFromResiduals at hm
  rcases partiallyEvaluate_shape (configuration := configuration) rps with ⟨decision, h⟩ | ⟨refined, h, hr⟩
  · rw [h] at hm; simp [limitConditions] at hm
  · rw [h] at hm
    have hrefined : refined = m := by
      by_cases hlen : refined.all.length ≤ configuration.conditionLimit
      · simp only [limitConditions, hlen, ite_true] at hm
        injection hm
      · simp only [limitConditions, hlen, ite_false] at hm
        cases hm
    subst hrefined
    intro c hc
    have hmem : c ∈ (conditionsMapOfResiduals configuration rps).all := by
      simp only [ConditionsMap.all, List.mem_append] at hc ⊢
      rcases hc with (hc | hc) | hc
      · exact Or.inl (Or.inl (hr.1.subset hc))
      · exact Or.inl (Or.inr (hr.2.1.subset hc))
      · exact Or.inr (hr.2.2.1.subset hc)
    simp only [ConditionsMap.all, conditionsMapOfResiduals, List.append_nil, List.mem_append,
      List.mem_map] at hmem
    rcases hmem with ⟨r, _, rfl⟩ | ⟨r, _, rfl⟩ <;>
      exact (conditionOf_carries_policy configuration r).2.2.1

/-- Every condition of a map the authorizer issues carries no evaluate function. -/
theorem issued_condition_evaluate_none {a : (cedarWorld configuration).Attributes}
    {m : ConditionsMap (cedarWorld configuration).ConditionsData}
    (hm : conditionsAwareAuthorize configuration a = .conditionsMap m) :
    ∀ c ∈ m.all, c.evaluate = none := by
  unfold conditionsAwareAuthorize at hm
  split at hm
  · cases hm
  · split at hm
    · cases hm
    · split at hm
      · cases hm
      · exact issueFromResiduals_condition_evaluate_none _ hm

theorem cedar_selfEvaluationAgrees (configuration : CedarConfiguration) :
    SelfEvaluationAgrees (cedarAuthorizer configuration) := by
  intro a d m evaluateConditionFn _ hm _ c hc
  left
  have hnone : c.evaluate = none := issued_condition_evaluate_none hm c hc
  simp [Condition.selfEvaluate, hnone]

theorem cedarAuthorizer_sound (configuration : CedarConfiguration) (hO : OracleSound configuration) :
    Sound (full configuration) (plainRefinements (cedarAuthorizer configuration)) (cedarAuthorizer configuration) := by
  refine ⟨conditionsAwareAuthorize_good, ?_, ?_, ?_, cedar_selfEvaluationAgrees configuration, ?_, ?_, ?_, ?_⟩
  · intro a d hc
    have hfaith := issued_faithful hO hc
    unfold plainRefinements
    cases h : conditionsAwareAuthorize configuration a with
    | unconditional decision => simp only [cedarAuthorizer, h]
    | conditionsMap m =>
      have hi := interpretation_of_issued_map h d
      simp only [cedarAuthorizer, h] at hi ⊢
      rw [hi]
      exact Or.inr ⟨m, rfl, ConditionsMap.refines_refl _ m (hfaith.conditionsMap m h).1⟩
    | union inner => exact absurd h (conditionsAwareAuthorize_ne_union a inner)
  · intro a d hc x hx
    rcases refinement_cases hO hc hx with ⟨y, rfl, _⟩ | ⟨refined, rfl, hwf, _⟩
    · exact ConditionsAwareDecision.good_unconditional _
    · exact ConditionsAwareDecision.good_conditionsMap hwf
  · intro hnone d
    have hne : ¬ ∃ a m, conditionsAwareAuthorize configuration a = .conditionsMap m :=
      fun ⟨a, m, h⟩ => hnone a m h
    simp [cedarAuthorizer, hne]
  · intro a
    exact ⟨Nat.le_refl _, id⟩
  · intro a d hc hx
    rcases refinement_cases hO hc hx with ⟨y, hy, hf, _⟩ | ⟨refined, hy, _⟩
    · cases hy; exact hf.1 rfl
    · cases hy
  · intro a d hc x hx hu hev
    rcases refinement_cases hO hc hx with ⟨y, rfl, _⟩ | ⟨refined, rfl, _, hf, _⟩
    · simp [ConditionsAwareDecision.isUnconditional] at hu
    · exact hf.1 hev
  · intro a d hc hfull x hx
    rcases refinement_cases hO hc hx with ⟨y, rfl, hf, _⟩ | ⟨refined, rfl, _, hf, _⟩
    · have hy := hf.2 hfull
      subst hy
      refine ⟨by simp [ConditionsAwareDecision.possibleDecisions, DecisionSet.singleton], fun _ => rfl, fun hu => ?_⟩
      simp [ConditionsAwareDecision.isUnconditional] at hu
    · have hdeny := hf.2 hfull
      have hposs := ConditionsMap.evaluate_mem_possibleDecisions (conditionOutcome configuration d) refined
      rw [hdeny] at hposs
      refine ⟨by simpa [ConditionsAwareDecision.possibleDecisions, DecisionSet.has] using hposs, fun hu => ?_, fun _ => hdeny⟩
      simp [ConditionsAwareDecision.isUnconditional] at hu

theorem cedarAuthorizer_lawful (configuration : CedarConfiguration) (hO : OracleSound configuration) :
    Lawful (Domain configuration) (full configuration) (plainRefinements (cedarAuthorizer configuration))
      (cedarAuthorizer configuration) := by
  refine ⟨cedarAuthorizer_sound configuration hO, fun _ _ _ _ => rfl, ?_, ?_, ?_⟩
  · intro a d hc hD x hx
    rcases refinement_cases hO hc hx with ⟨y, rfl, _, he⟩ | ⟨refined, rfl, _, _, he⟩
    · rw [ConditionsAwareDecision.possibleDecisions_unconditional_has, he hD]; simp
    · have := ConditionsMap.evaluate_mem_possibleDecisions (conditionOutcome configuration d) refined
      rw [he hD] at this
      simpa [ConditionsAwareDecision.possibleDecisions] using this
  · intro a d hc hD decision hx
    rcases refinement_cases hO hc hx with ⟨y, hy, _, he⟩ | ⟨refined, hy, _⟩
    · injection hy with hy; rw [hy, he hD]
    · cases hy
  · intro a d hc hD x hx hu
    rcases refinement_cases hO hc hx with ⟨y, rfl, _⟩ | ⟨refined, rfl, _, _, he⟩
    · simp [ConditionsAwareDecision.isUnconditional] at hu
    · exact he hD

theorem cedarAuthorizer_guarded (configuration : CedarConfiguration) : Guarded (cedarAuthorizer configuration) := by
  refine ⟨?_, ?_, ?_⟩
  · intro x d hu hg
    cases x with
    | unconditional decision => simp [ConditionsAwareDecision.isUnconditional] at hu
    | conditionsMap m =>
      simp only [cedarAuthorizer, evaluateConditions]
      exact ConditionsMap.evaluate_mem_possibleDecisions _ m
    | union inner =>
      simpa [cedarAuthorizer, evaluateConditions] using ConditionsAwareDecision.good_failureDecision hg rfl
  · intro x d hu
    cases x with
    | unconditional decision => rfl
    | conditionsMap m => simp [ConditionsAwareDecision.isUnconditional] at hu
    | union inner => simp [ConditionsAwareDecision.isUnconditional] at hu
  · intro x d h
    cases x with
    | unconditional decision =>
      exact absurd h (by simpa [cedarAuthorizer, evaluateConditions] using ConditionsAwareDecision.failureDecision_ne_allow _)
    | conditionsMap m =>
      have := ConditionsMap.evaluate_mem_possibleDecisions (conditionOutcome configuration d) m
      simp only [cedarAuthorizer, evaluateConditions] at h
      rw [h] at this
      simpa [ConditionsAwareDecision.possibleDecisions, DecisionSet.has] using this
    | union inner =>
      exact absurd h (by simpa [cedarAuthorizer, evaluateConditions] using ConditionsAwareDecision.failureDecision_ne_allow _)

theorem staticConditionResult_agrees (configuration : CedarConfiguration) :
    AgreesWithInterpretation (fun _ => staticConditionResult configuration) (cedarAuthorizer configuration) := by
  intro a d m fn hc hm hfn c _
  obtain ⟨_, concreteInput, _, hconcrete, _⟩ := builder_of_consistent configuration hc
  have hi := interpretation_of_issued_map (a := a) (m := m) hm d
  rw [hi] at hfn
  cases hfn
  exact staticConditionResult_agreesOn configuration hconcrete c

theorem cedarPartialEvaluationSafe (configuration : CedarConfiguration) :
    PartialEvaluationSafe (fun _ => staticConditionResult configuration)
      (plainRefinements (cedarAuthorizer configuration)) (cedarAuthorizer configuration) :=
  plain_partialEvaluationSafe (cedarAuthorizer configuration) _
    (fun a inner => conditionsAwareAuthorize_ne_union a inner)
    (fun a d m _ hm => ⟨_, interpretation_of_issued_map hm d⟩)
    (staticConditionResult_agrees configuration)

end CedarK8s
