import K8sAuthz.Spec.ConditionsMap
import K8sAuthz.Proofs.Decision

/-! # Proofs for `K8sAuthz.Spec.ConditionsMap` -/

namespace K8sAuthz

variable {ConditionsData : Type}

/-! ### list facts used by the evaluation proofs -/

theorem any_congr_filter {α : Type} (l : List α) (keep g : α → Bool)
    (h : ∀ c ∈ l, keep c = false → g c = false) : l.any g = (l.filter keep).any g := by
  induction l with
  | nil => rfl
  | cons c r ih =>
    have ih' := ih (fun x hx => h x (by simp [hx]))
    by_cases hk : keep c = true
    · simp [List.filter, hk, ih']
    · have hk' : keep c = false := by simpa using hk
      simp [List.filter, hk', h c (by simp) hk', ih']

theorem any_false_of {α : Type} (l : List α) (g : α → Bool) (h : ∀ c ∈ l, g c = false) :
    l.any g = false := by
  induction l with
  | nil => rfl
  | cons c r ih => simp [h c (by simp), ih (fun x hx => h x (by simp [hx]))]

theorem any_true_of {α : Type} {l : List α} {g g' : α → Bool} (h : ∀ c ∈ l, g c = true → g' c = true)
    (hg : l.any g = true) : l.any g' = true := by
  simp only [List.any_eq_true] at hg ⊢
  obtain ⟨c, hc, hgc⟩ := hg
  exact ⟨c, hc, h c hc hgc⟩

theorem all_false_of_any {α : Type} {l : List α} {g : α → Bool} (h : l.any g = false) :
    ∀ c ∈ l, g c = false := by
  intro c hc
  cases hg : g c
  · rfl
  · have : l.any g = true := List.any_eq_true.mpr ⟨c, hc, hg⟩
    rw [h] at this; cases this

theorem any_or {α : Type} (l : List α) (g h : α → Bool) :
    l.any (fun c => g c || h c) = (l.any g || l.any h) := by
  induction l with
  | nil => rfl
  | cons c r ih =>
    simp only [List.any, ih]
    cases g c <;> cases h c <;> cases r.any g <;> cases r.any h <;> rfl

theorem ne_nil_of_any {α : Type} {l : List α} {g : α → Bool} (h : l.any g = true) : l.isEmpty = false := by
  cases l with
  | nil => simp at h
  | cons _ _ => rfl

namespace ConditionsMap

theorem evaluate_mem_possibleDecisions : EvaluateMemPossibleDecisions := by
  intro ConditionsData f m
  obtain ⟨D, N, A⟩ := m
  simp only [evaluate, possibleDecisions]
  split
  · rename_i h; simp [DecisionSet.has, ne_nil_of_any h]
  · split
    · simp [DecisionSet.has]
    · split
      · rename_i h; simp [DecisionSet.has, ne_nil_of_any h]
      · simp [DecisionSet.has]

theorem refines_refl : RefinesRefl := by
  intro ConditionsData f m hw
  exact ⟨List.Sublist.refl _, List.Sublist.refl _, List.Sublist.refl _, hw, rfl⟩

/-- A map without Deny and Allow conditions means NoOpinion. -/
theorem evaluate_of_not_wellFormed (f : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData) (h : m.wellFormed = false) : m.evaluate f = .noOpinion := by
  obtain ⟨D, N, A⟩ := m
  simp only [wellFormed, Bool.or_eq_false_iff, Bool.not_eq_false', List.isEmpty_iff] at h
  obtain ⟨rfl, rfl⟩ := h
  simp [evaluate]

end ConditionsMap

end K8sAuthz
