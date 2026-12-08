import Demo.Spec.ConditionsMap
namespace Demo
variable {Condition : Type}

theorem ConditionsMap.evaluate_ne_allow : ConditionsMap.EvaluateNeAllow := by
  intro Condition f m h
  simp [ConditionsMap.evaluate, h]
  repeat' split
  all_goals simp

theorem ConditionsMap.evaluate_empty : ConditionsMap.EvaluateEmpty := by
  intro Condition f; simp [ConditionsMap.evaluate]

-- downstream use of a stated theorem: application, projection, rw, simp
theorem ConditionsMap.evaluate_possible : ConditionsMap.EvaluatePossible := by
  intro Condition f m
  refine ⟨?_, ConditionsMap.evaluate_ne_allow f m⟩      -- applied like an ordinary theorem
  intro h; simp [ConditionsMap.evaluate, h]; repeat' split
  all_goals simp

example (f : Nat → BooleanOrError) : (⟨[], [], []⟩ : ConditionsMap Nat).evaluate f = .noOpinion := by
  rw [ConditionsMap.evaluate_empty]
example (f : Nat → BooleanOrError) : (⟨[], [], []⟩ : ConditionsMap Nat).evaluate f = .noOpinion := by
  simp [ConditionsMap.evaluate_empty]
example (f : Nat → BooleanOrError) (m : ConditionsMap Nat) (h : m.allowConditions = []) :
    m.evaluate f ≠ .allow := (ConditionsMap.evaluate_possible f m).2 h

#print axioms ConditionsMap.evaluate_possible
end Demo
