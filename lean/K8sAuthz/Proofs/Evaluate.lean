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

theorem partiallyEvaluate_residual : PartiallyEvaluateResidual := by
  intro ConditionsData r m remaining h
  obtain ⟨D, N, A⟩ := m
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount at h
  simp only [any_or, Bool.or_eq_false_iff] at *
  repeat' split at h
  all_goals first
    | (simp only [ConditionsAwareDecision.ofConditionsMap] at h
       split at h <;> simp_all)
    | simp at h
    | skip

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

theorem ne_nil_of_filter_ne_nil {l : List (Condition ConditionsData)} {q : Condition ConditionsData → Bool}
    (h : l.filter q ≠ []) : l ≠ [] := by
  rintro rfl
  simp at h

theorem possibleDecisions_ofConditionsMap (m : ConditionsMap ConditionsData) :
    (ConditionsAwareDecision.ofConditionsMap m).possibleDecisions = m.possibleDecisions := by
  obtain ⟨D, N, A⟩ := m
  unfold ConditionsAwareDecision.ofConditionsMap wellFormed
  cases D <;> cases A <;> simp [ConditionsAwareDecision.possibleDecisions, possibleDecisions,
    DecisionSet.singleton]

theorem partiallyEvaluate_possibleDecisions : PartiallyEvaluatePossibleDecisions := by
  intro ConditionsData r m decision
  obtain ⟨D, N, A⟩ := m
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount
  simp only
  repeat' split
  all_goals (try (rename_i h; have := ne_nil_of_any h))
  all_goals (simp only [possibleDecisions_ofConditionsMap]
             cases decision <;> simp_all [ConditionsAwareDecision.possibleDecisions, possibleDecisions,
               DecisionSet.singleton, DecisionSet.has])

theorem good_ofConditionsMap (m : ConditionsMap ConditionsData) :
    (ConditionsAwareDecision.ofConditionsMap m).good = true := by
  unfold ConditionsAwareDecision.ofConditionsMap
  split
  · rename_i h
    simp only [ConditionsAwareDecision.good, ConditionsAwareDecision.wellFormed, h, Bool.true_and,
      ConditionsAwareDecision.isUnconditional, Bool.false_or, ConditionsAwareDecision.failureDecision,
      ConditionsAwareDecision.possibleDecisions, possibleDecisions]
    by_cases hd : (!m.denyConditions.isEmpty) = true <;> simp [hd, DecisionSet.has]
  · simp [ConditionsAwareDecision.good, ConditionsAwareDecision.wellFormed, ConditionsAwareDecision.isUnconditional]

theorem partiallyEvaluate_good : PartiallyEvaluateGood := by
  intro ConditionsData r m
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount
  repeat' split
  all_goals first
    | exact good_ofConditionsMap _
    | simp [ConditionsAwareDecision.good, ConditionsAwareDecision.wellFormed, ConditionsAwareDecision.isUnconditional]

theorem ofConditionsMap_of_wellFormed {m : ConditionsMap ConditionsData} (h : m.wellFormed = true) :
    ConditionsAwareDecision.ofConditionsMap m = .conditionsMap m := by
  simp [ConditionsAwareDecision.ofConditionsMap, h]

/-- Partial evaluation leaves a decision fixed when it leaves the map it was given fixed. -/
theorem partiallyEvaluate_ofConditionsMap (r : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData) (h : m.partiallyEvaluate r = ConditionsAwareDecision.ofConditionsMap m) :
    (ConditionsAwareDecision.ofConditionsMap m).partiallyEvaluate r = ConditionsAwareDecision.ofConditionsMap m := by
  cases hw : m.wellFormed with
  | true => rw [ofConditionsMap_of_wellFormed hw]; rw [ofConditionsMap_of_wellFormed hw] at h; exact h
  | false => simp [ConditionsAwareDecision.ofConditionsMap, hw, ConditionsAwareDecision.partiallyEvaluate]

section
variable (r : Condition ConditionsData → ConditionEvaluationResult)

@[simp] theorem any_isTrue_filter_unevaluatable (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable)).any (fun c => (r c).isTrue) = false :=
  any_false_of _ _ fun c hc => by
    simp only [List.mem_filter] at hc
    cases h : r c <;> simp_all [ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isUnevaluatable]

@[simp] theorem any_isError_filter_unevaluatable (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable)).any (fun c => (r c).isError) = false :=
  any_false_of _ _ fun c hc => by
    simp only [List.mem_filter] at hc
    cases h : r c <;> simp_all [ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable]

@[simp] theorem any_isUnevaluatable_filter_unevaluatable (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable)).any (fun c => (r c).isUnevaluatable) =
      l.any (fun c => (r c).isUnevaluatable) := by
  simp [List.any_filter]

@[simp] theorem filter_unevaluatable_filter_unevaluatable (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable)).filter (fun c => (r c).isUnevaluatable) =
      l.filter (fun c => (r c).isUnevaluatable) := by
  simp [List.filter_filter]

@[simp] theorem any_isTrue_filter_unevaluatable_or_error (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable || (r c).isError)).any (fun c => (r c).isTrue) = false :=
  any_false_of _ _ fun c hc => by
    simp only [List.mem_filter] at hc
    cases h : r c <;> simp_all [ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError,
      ConditionEvaluationResult.isUnevaluatable]

@[simp] theorem any_isUnevaluatable_filter_unevaluatable_or_error (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable || (r c).isError)).any (fun c => (r c).isUnevaluatable) =
      l.any (fun c => (r c).isUnevaluatable) := by
  simp only [List.any_filter]
  congr 1; funext c; cases r c <;> rfl

@[simp] theorem filter_unevaluatable_or_error_filter (l : List (Condition ConditionsData)) :
    (l.filter (fun c => (r c).isUnevaluatable || (r c).isError)).filter
        (fun c => (r c).isUnevaluatable || (r c).isError) =
      l.filter (fun c => (r c).isUnevaluatable || (r c).isError) := by
  simp [List.filter_filter]
end

theorem partiallyEvaluate_idempotent : PartiallyEvaluateIdempotent := by
  intro ConditionsData r m
  obtain ⟨D, N, A⟩ := m
  unfold partiallyEvaluate partiallyEvaluateWithErrorCount
  simp only
  repeat' split
  all_goals first
    | rfl
    | (apply partiallyEvaluate_ofConditionsMap
       unfold partiallyEvaluate partiallyEvaluateWithErrorCount
       simp only [*, any_isTrue_filter_unevaluatable, any_isError_filter_unevaluatable,
         any_isUnevaluatable_filter_unevaluatable, filter_unevaluatable_filter_unevaluatable,
         any_isTrue_filter_unevaluatable_or_error, any_isUnevaluatable_filter_unevaluatable_or_error,
         filter_unevaluatable_or_error_filter, Bool.false_eq_true, ite_false, ite_true, List.any_nil])


theorem partiallyEvaluate_keeps_errorCount_in_allowEffect :
    PartiallyEvaluateKeepsErrorCountInAllowEffect := by
  intro ConditionsData r f m hag hdn
  obtain ⟨D, N, A⟩ := m
  have hagDN : ∀ c ∈ D ++ N, AgreesOn r f c := fun c hc => hag c (by
    simp only [List.mem_append] at hc
    simp only [all, List.mem_append]
    rcases hc with hc | hc <;> simp [hc])
  have hagA : ∀ c ∈ A, AgreesOn r f c := fun c hc => hag c (by simp [all, hc])
  -- under `f` every Deny and NoOpinion condition is false, so the function never answers true or error
  have hf : ∀ l : List (Condition ConditionsData), (∀ c ∈ l, c ∈ D ++ N) →
      l.any (fun c => (f c).isTrue) = false ∧ l.any (fun c => (f c).isError) = false := by
    intro l hl
    exact ⟨any_false_of _ _ fun c hc => (hdn c (hl c hc)).1, any_false_of _ _ fun c hc => (hdn c (hl c hc)).2⟩
  have hr : ∀ l : List (Condition ConditionsData), (∀ c ∈ l, c ∈ D ++ N) →
      l.any (fun c => (r c).isTrue) = false ∧ l.any (fun c => (r c).isError) = false := by
    intro l hl
    refine ⟨any_false_of _ _ fun c hc => ?_, any_false_of _ _ fun c hc => ?_⟩
    · cases h : (r c).isTrue
      · rfl
      · have h1 := (hdn c (hl c hc)).1
        have h2 := AgreesOn.isTrue (hagDN c (hl c hc)) h
        rw [h1] at h2; cases h2
    · cases h : (r c).isError
      · rfl
      · have h1 := (hdn c (hl c hc)).2
        have h2 := AgreesOn.isError (hagDN c (hl c hc)) h
        rw [h1] at h2; cases h2
  have hDm : ∀ c ∈ D, c ∈ D ++ N := fun c hc => by simp [hc]
  have hNm : ∀ c ∈ N, c ∈ D ++ N := fun c hc => by simp [hc]
  obtain ⟨hDf1, hDf2⟩ := hf D hDm
  obtain ⟨hNf1, hNf2⟩ := hf N hNm
  obtain ⟨hDr1, hDr2⟩ := hr D hDm
  obtain ⟨hNr1, hNr2⟩ := hr N hNm
  have hDf' := hf (D.filter (fun c => (r c).isUnevaluatable)) (fun c hc => hDm c (List.mem_filter.mp hc).1)
  have hNf' := hf (N.filter (fun c => (r c).isUnevaluatable)) (fun c hc => hNm c (List.mem_filter.mp hc).1)
  unfold errorCountAfterPartialEvaluation partiallyEvaluateWithErrorCount
  simp only [hDr1, hDr2, hNr1, hNr2, Bool.false_eq_true, ite_false]
  by_cases hDu : D.any (fun c => (r c).isUnevaluatable) = true
  · have hw : (ConditionsMap.mk (D.filter (fun c => (r c).isUnevaluatable)) N A).wellFormed = true := by
      have := any_isUnevaluatable_filter_unevaluatable r D
      rw [hDu] at this
      have := ne_nil_of_any this
      simp [wellFormed, this]
    simp only [hDu, ite_true, ConditionsAwareDecision.ofConditionsMap, hw]
    simp [evaluateErrorCount, hDf1, hDf2, hNf1, hNf2, hDf'.1, hDf'.2]
  have hDu' : D.any (fun c => (r c).isUnevaluatable) = false := by simpa using hDu
  simp only [hDu', Bool.false_eq_true, ite_false]
  by_cases hNu : N.any (fun c => (r c).isUnevaluatable) = true
  · by_cases hAe : A.isEmpty = true
    · have hA : A = [] := List.isEmpty_iff.mp hAe
      subst hA
      simp [hNu, ConditionsAwareDecision.ofConditionsMap, wellFormed, evaluateErrorCount, hDf1, hDf2, hNf1, hNf2]
    · have hw : (ConditionsMap.mk [] (N.filter (fun c => (r c).isUnevaluatable)) A).wellFormed = true := by
        simp [wellFormed, hAe]
      simp only [hNu, ite_true, ConditionsAwareDecision.ofConditionsMap, hw]
      simp [evaluateErrorCount, hDf1, hDf2, hNf1, hNf2, hNf'.1, hNf'.2]
  have hNu' : N.any (fun c => (r c).isUnevaluatable) = false := by simpa using hNu
  simp only [hNu', Bool.false_eq_true, ite_false]
  simp only [evaluateErrorCount, hDf1, hDf2, hNf1, hNf2, Bool.false_eq_true, ite_false]
  by_cases hAt : A.any (fun c => (r c).isTrue) = true
  · have : A.any (fun c => (f c).isTrue) = true := any_true_of (fun c hc h => AgreesOn.isTrue (hagA c hc) h) hAt
    simp [hAt, this]
  have hAt' : A.any (fun c => (r c).isTrue) = false := by simpa using hAt
  by_cases hAu : A.any (fun c => (r c).isUnevaluatable) = true
  · -- the Allow conditions the function can still make true or error are kept
    have hkeep : ∀ c ∈ A, (!((r c).isUnevaluatable || (r c).isError)) = true →
        (f c).isTrue = false ∧ (f c).isError = false := by
      intro c hc hk
      have ha := hagA c hc
      have h1 : (r c).isTrue = false := all_false_of_any hAt' c hc
      have hk' : (r c).isUnevaluatable = false ∧ (r c).isError = false := by simpa using hk
      refine ⟨?_, ?_⟩
      · cases h : (f c).isTrue
        · rfl
        · rcases ha with e | e
          · rw [e] at hk'; cases hk'.1
          · rw [e] at h1; cases hf' : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult,
              ConditionEvaluationResult.isTrue, BooleanOrError.isTrue]
      · cases h : (f c).isError
        · rfl
        · rcases ha with e | e
          · rw [e] at hk'; cases hk'.1
          · rw [e] at hk'; cases hf' : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult,
              ConditionEvaluationResult.isError, BooleanOrError.isError]
    have hanyT : A.any (fun c => (f c).isTrue) =
        (A.filter (fun c => (r c).isUnevaluatable || (r c).isError)).any (fun c => (f c).isTrue) :=
      any_congr_filter A _ _ (fun c hc hk => (hkeep c hc (by simpa using hk)).1)
    have hcount : A.countP (fun c => (f c).isError) =
        (A.filter (fun c => (r c).isUnevaluatable || (r c).isError)).countP (fun c => (f c).isError) := by
      rw [List.countP_filter]
      apply List.countP_congr
      intro c hc
      by_cases hk : ((r c).isUnevaluatable || (r c).isError) = true
      · simp [hk]
      · have := (hkeep c hc (by simpa using hk)).2
        simp [this]
    have hw : (ConditionsMap.mk [] [] (A.filter (fun c => (r c).isUnevaluatable || (r c).isError))).wellFormed
        = true := by
      have := any_isUnevaluatable_filter_unevaluatable_or_error r A
      rw [hAu] at this
      have := ne_nil_of_any this
      simp [wellFormed, this]
    simp only [hAt', hAu, Bool.false_eq_true, ite_false, ite_true, ConditionsAwareDecision.ofConditionsMap, hw]
    simp [evaluateErrorCount, hanyT, hcount]
  · have hAu' : A.any (fun c => (r c).isUnevaluatable) = false := by simpa using hAu
    simp only [hAt', hAu', Bool.false_eq_true, ite_false]
    have h1 : A.any (fun c => (f c).isTrue) = false :=
      any_false_of _ _ fun c hc => by
        have := (hagA c hc).not_isTrue (all_false_of_any hAt' c hc) (all_false_of_any hAu' c hc)
        exact this
    have hcount : A.countP (fun c => (r c).isError) = A.countP (fun c => (f c).isError) := by
      apply List.countP_congr
      intro c hc
      have ha := hagA c hc
      have hu := all_false_of_any hAu' c hc
      constructor
      · intro h; exact AgreesOn.isError ha h
      · intro h
        rcases ha with e | e
        · rw [e] at hu; cases hu
        · rw [e]; revert h; cases f c <;> simp [BooleanOrError.toConditionEvaluationResult,
            ConditionEvaluationResult.isError, BooleanOrError.isError]
    simp [h1, hcount]

theorem partiallyEvaluate_booleanOrError_errorCount : PartiallyEvaluateBooleanOrErrorErrorCount := by
  intro ConditionsData f m
  have e1 : ∀ x : BooleanOrError, x.toConditionEvaluationResult.isTrue = x.isTrue := by intro x; cases x <;> rfl
  have e2 : ∀ x : BooleanOrError, x.toConditionEvaluationResult.isError = x.isError := by intro x; cases x <;> rfl
  have e3 : ∀ x : BooleanOrError, x.toConditionEvaluationResult.isUnevaluatable = false := by
    intro x; cases x <;> rfl
  have e4 : ∀ l : List (Condition ConditionsData), l.any (fun _ => false) = false := by
    intro l; induction l <;> simp_all
  obtain ⟨D, N, A⟩ := m
  unfold partiallyEvaluateWithErrorCount evaluateErrorCount
  simp only [e1, e2, e3, e4, Bool.false_eq_true, ite_false]
  (repeat' split) <;> rfl

end ConditionsMap

theorem effectiveResult_eq_effectiveConditionEvaluationResult :
    EffectiveResultIsEffectiveConditionEvaluationResult := by
  intro ConditionsData evaluateConditionFn data c
  simp only [effectiveResult, effectiveConditionEvaluationResult]
  cases c.selfEvaluate data <;> rfl

end K8sAuthz
