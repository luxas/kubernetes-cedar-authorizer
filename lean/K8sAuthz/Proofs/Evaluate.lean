import K8sAuthz.Spec.Evaluate
import K8sAuthz.Proofs.ConditionsAwareDecision

/-! # Proofs for `K8sAuthz.Spec.Evaluate` -/

namespace K8sAuthz

variable {ConditionsData : Type}

/-! ### what agreement gives for one condition -/
section
variable {r : Condition ConditionsData → ConditionEvaluationResult}
  {f : Condition ConditionsData → BooleanOrError} {c : Condition ConditionsData}

theorem AgreesOn.isTrue (h : AgreesOn r f c) (ht : (r c).isTrue = true) : (f c).isTrue = true := by
  rcases h with e | e <;> rw [e] at ht
  · cases ht
  · cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue,
      BooleanOrError.isTrue]

theorem AgreesOn.isError (h : AgreesOn r f c) (ht : (r c).isError = true) : (f c).isError = true := by
  rcases h with e | e <;> rw [e] at ht
  · cases ht
  · cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isError,
      BooleanOrError.isError]

/-- a condition the function answers false for is false -/
theorem AgreesOn.isFalse (h : AgreesOn r f c) (h1 : (r c).isTrue = false) (h2 : (r c).isError = false)
    (h3 : (r c).isUnevaluatable = false) : (f c).isTrue = false ∧ (f c).isError = false := by
  rcases h with e | e
  · rw [e] at h3; cases h3
  · rw [e] at h1 h2
    cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue,
      ConditionEvaluationResult.isError, BooleanOrError.isTrue, BooleanOrError.isError]

/-- a condition the function answers false or error for is not true -/
theorem AgreesOn.not_isTrue (h : AgreesOn r f c) (h1 : (r c).isTrue = false)
    (h3 : (r c).isUnevaluatable = false) : (f c).isTrue = false := by
  rcases h with e | e
  · rw [e] at h3; cases h3
  · rw [e] at h1
    cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue,
      BooleanOrError.isTrue]
end

namespace ConditionsMap

/-- What partial evaluation leaves, when it means the same as the map, is the map's meaning or a
refinement of the map. -/
theorem ofConditionsMap_refines (f : Condition ConditionsData → BooleanOrError)
    (m remaining : ConditionsMap ConditionsData)
    (h1 : remaining.denyConditions.Sublist m.denyConditions)
    (h2 : remaining.noOpinionConditions.Sublist m.noOpinionConditions)
    (h3 : remaining.allowConditions.Sublist m.allowConditions)
    (he : remaining.evaluate f = m.evaluate f) :
    ConditionsAwareDecision.ofConditionsMap remaining = .unconditional (m.evaluate f) ∨
    ∃ refined, ConditionsAwareDecision.ofConditionsMap remaining = .conditionsMap refined ∧ refined.Refines f m := by
  unfold ConditionsAwareDecision.ofConditionsMap
  cases hw : remaining.wellFormed with
  | true => exact Or.inr ⟨remaining, by simp, h1, h2, h3, hw, he⟩
  | false =>
    left
    rw [← he, evaluate_of_not_wellFormed f remaining hw]
    simp

theorem partiallyEvaluate_refines : PartiallyEvaluateRefines := by
  intro ConditionsData r f m hagree
  obtain ⟨D, N, A⟩ := m
  have hD : ∀ c ∈ D, AgreesOn r f c := fun c hc => hagree c (by simp [all, hc])
  have hN : ∀ c ∈ N, AgreesOn r f c := fun c hc => hagree c (by simp [all, hc])
  have hA : ∀ c ∈ A, AgreesOn r f c := fun c hc => hagree c (by simp [all, hc])
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount
  simp only
  -- Deny conditions
  by_cases hDt : D.any (fun c => (r c).isTrue) = true
  · have : D.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c hc h => by simp [(hD c hc).isTrue h]) hDt
    left; simp [hDt, evaluate, this]
  have hDt' : D.any (fun c => (r c).isTrue) = false := by simpa using hDt
  by_cases hDe : D.any (fun c => (r c).isError) = true
  · have : D.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c hc h => by simp [(hD c hc).isError h]) hDe
    left; simp [hDt', hDe, evaluate, this]
  have hDe' : D.any (fun c => (r c).isError) = false := by simpa using hDe
  by_cases hDu : D.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu, Bool.false_eq_true, ite_false, ite_true]
    refine ofConditionsMap_refines f ⟨D, N, A⟩ _ List.filter_sublist (List.Sublist.refl _) (List.Sublist.refl _) ?_
    have e : D.any (fun c => (f c).isTrue || (f c).isError) =
        (D.filter (fun c => (r c).isUnevaluatable)).any (fun c => (f c).isTrue || (f c).isError) :=
      any_congr_filter D _ _ (fun c hc hk => by
        have := (hD c hc).isFalse (all_false_of_any hDt' c hc) (all_false_of_any hDe' c hc) hk
        simp [this.1, this.2])
    simp [evaluate, e]
  have hDu' : D.any (fun c => (r c).isUnevaluatable) = false := by simpa using hDu
  have hDf : D.any (fun c => (f c).isTrue || (f c).isError) = false :=
    any_false_of D _ (fun c hc => by
      have := (hD c hc).isFalse (all_false_of_any hDt' c hc) (all_false_of_any hDe' c hc)
        (all_false_of_any hDu' c hc)
      simp [this.1, this.2])
  -- NoOpinion conditions
  by_cases hNt : N.any (fun c => (r c).isTrue) = true
  · have : N.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c hc h => by simp [(hN c hc).isTrue h]) hNt
    left; simp [hDt', hDe', hDu', hNt, evaluate, hDf, this]
  have hNt' : N.any (fun c => (r c).isTrue) = false := by simpa using hNt
  by_cases hNe : N.any (fun c => (r c).isError) = true
  · have : N.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c hc h => by simp [(hN c hc).isError h]) hNe
    left; simp [hDt', hDe', hDu', hNt', hNe, evaluate, hDf, this]
  have hNe' : N.any (fun c => (r c).isError) = false := by simpa using hNe
  by_cases hNu : N.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu', hNt', hNe', hNu, Bool.false_eq_true, ite_false, ite_true]
    refine ofConditionsMap_refines f ⟨D, N, A⟩ _ (List.nil_sublist _) List.filter_sublist (List.Sublist.refl _) ?_
    have e : N.any (fun c => (f c).isTrue || (f c).isError) =
        (N.filter (fun c => (r c).isUnevaluatable)).any (fun c => (f c).isTrue || (f c).isError) :=
      any_congr_filter N _ _ (fun c hc hk => by
        have := (hN c hc).isFalse (all_false_of_any hNt' c hc) (all_false_of_any hNe' c hc) hk
        simp [this.1, this.2])
    simp [evaluate, hDf, e]
  have hNu' : N.any (fun c => (r c).isUnevaluatable) = false := by simpa using hNu
  have hNf : N.any (fun c => (f c).isTrue || (f c).isError) = false :=
    any_false_of N _ (fun c hc => by
      have := (hN c hc).isFalse (all_false_of_any hNt' c hc) (all_false_of_any hNe' c hc)
        (all_false_of_any hNu' c hc)
      simp [this.1, this.2])
  -- Allow conditions: unevaluatable before error
  by_cases hAt : A.any (fun c => (r c).isTrue) = true
  · have : A.any (fun c => (f c).isTrue) = true := any_true_of (fun c hc h => (hA c hc).isTrue h) hAt
    left; simp [hDt', hDe', hDu', hNt', hNe', hNu', hAt, evaluate, hDf, hNf, this]
  have hAt' : A.any (fun c => (r c).isTrue) = false := by simpa using hAt
  by_cases hAu : A.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu', hNt', hNe', hNu', hAt', hAu, Bool.false_eq_true, ite_false, ite_true]
    refine ofConditionsMap_refines f ⟨D, N, A⟩ _ (List.nil_sublist _) (List.nil_sublist _) List.filter_sublist ?_
    have e : A.any (fun c => (f c).isTrue) =
        (A.filter (fun c => (r c).isUnevaluatable || (r c).isError)).any (fun c => (f c).isTrue) :=
      any_congr_filter A _ _ (fun c hc hk => by
        simp only [Bool.or_eq_false_iff] at hk
        exact ((hA c hc).isFalse (all_false_of_any hAt' c hc) hk.2 hk.1).1)
    simp [evaluate, hDf, hNf, e]
  have hAu' : A.any (fun c => (r c).isUnevaluatable) = false := by simpa using hAu
  have hAf : A.any (fun c => (f c).isTrue) = false :=
    any_false_of A _ (fun c hc =>
      (hA c hc).not_isTrue (all_false_of_any hAt' c hc) (all_false_of_any hAu' c hc))
  left; simp [hDt', hDe', hDu', hNt', hNe', hNu', hAt', hAu', evaluate, hDf, hNf, hAf]

theorem partiallyEvaluate_decides_early : PartiallyEvaluateDecidesEarly := by
  intro ConditionsData r m
  obtain ⟨D, N, A⟩ := m
  simp only [any_or, Bool.or_eq_true, Bool.or_eq_false_iff]
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount
  refine ⟨?_, ?_, ?_⟩
  · intro h
    rcases h with h | h
    · simp [h]
    · cases ht : D.any (fun c => (r c).isTrue) <;> simp [ht, h]
  · rintro ⟨⟨h1, h2⟩, h3⟩ h
    rcases h with h | h
    · simp [h1, h2, h3, h]
    · cases ht : N.any (fun c => (r c).isTrue) <;> simp [h1, h2, h3, ht, h]
  · rintro ⟨⟨h1, h2⟩, h3⟩ ⟨⟨h4, h5⟩, h6⟩ h
    simp [h1, h2, h3, h4, h5, h6, h]

theorem partiallyEvaluate_does_not_preserve_errorCount : PartiallyEvaluateDoesNotPreserveErrorCount :=
  ⟨⟨[{ id := "d" }], [{ id := "n1" }, { id := "n2" }], []⟩,
   fun c => if c.id = "n1" then .error else if c.id = "n2" then .unevaluatable else .false,
   fun c => if c.id = "n1" then .error else if c.id = "n2" then .true else .false,
   by
     intro c hc
     simp only [all, List.cons_append, List.nil_append, List.append_nil, List.mem_cons, List.mem_nil_iff,
       or_false] at hc
     rcases hc with rfl | rfl | rfl <;> simp [AgreesOn, BooleanOrError.toConditionEvaluationResult],
   rfl, by decide⟩

theorem partiallyEvaluate_booleanOrError : PartiallyEvaluateBooleanOrError := by
  intro ConditionsData f m
  have hu : ∀ l : List (Condition ConditionsData),
      l.any (fun c => ((f c).toConditionEvaluationResult).isUnevaluatable) = false :=
    fun l => any_false_of l _ (fun c _ => by cases f c <;> rfl)
  rcases partiallyEvaluate_refines (fun c => (f c).toConditionEvaluationResult) f m
    (fun c _ => Or.inr rfl) with h | ⟨refined, h, _⟩
  · exact h
  · exfalso
    obtain ⟨D, N, A⟩ := m
    unfold partiallyEvaluate partiallyEvaluateWithErrorCount at h
    simp only [hu, Bool.false_eq_true, ite_false] at h
    revert h
    (repeat' split) <;> simp

end ConditionsMap

theorem effectiveResult_eq_effectiveConditionEvaluationResult :
    EffectiveResultIsEffectiveConditionEvaluationResult := by
  intro ConditionsData evaluateConditionFn data c
  simp only [effectiveResult, effectiveConditionEvaluationResult]
  cases c.selfEvaluate data <;> rfl

end K8sAuthz
