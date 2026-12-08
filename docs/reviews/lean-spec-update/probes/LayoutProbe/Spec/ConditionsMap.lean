/-! Spec file: data types, reference functions and theorem STATEMENTS. No proofs, no imports
outside `Demo.Spec`. -/
namespace Demo

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr
inductive BooleanOrError | true | false | error deriving DecidableEq, Repr

structure ConditionsMap (Condition : Type) where
  denyConditions : List Condition
  noOpinionConditions : List Condition
  allowConditions : List Condition

variable {Condition : Type}

def ConditionsMap.evaluate (evaluateConditionFn : Condition → BooleanOrError)
    (m : ConditionsMap Condition) : Decision :=
  if m.denyConditions.any (fun c => evaluateConditionFn c != .false) then .deny
  else if m.noOpinionConditions.any (fun c => evaluateConditionFn c != .false) then .noOpinion
  else if m.allowConditions.any (fun c => evaluateConditionFn c == .true) then .allow
  else .noOpinion

/-- A map without Allow conditions never evaluates to Allow.
Proof: `Demo.ConditionsMap.evaluate_ne_allow` in `Demo/Proofs/ConditionsMap.lean`. -/
abbrev ConditionsMap.EvaluateNeAllow : Prop :=
  ∀ {Condition : Type} (f : Condition → BooleanOrError) (m : ConditionsMap Condition),
    m.allowConditions = [] → m.evaluate f ≠ .allow

/-- A map without Deny conditions never evaluates to Deny, and one without Allow conditions never
to Allow. Proof: `Demo.ConditionsMap.evaluate_possible`. -/
abbrev ConditionsMap.EvaluatePossible : Prop :=
  ∀ {Condition : Type} (f : Condition → BooleanOrError) (m : ConditionsMap Condition),
    (m.denyConditions = [] → m.evaluate f ≠ .deny) ∧ (m.allowConditions = [] → m.evaluate f ≠ .allow)

/-- Evaluating the empty map gives NoOpinion. Proof: `Demo.ConditionsMap.evaluate_empty`. -/
abbrev ConditionsMap.EvaluateEmpty : Prop :=
  ∀ {Condition : Type} (f : Condition → BooleanOrError),
    (⟨[], [], []⟩ : ConditionsMap Condition).evaluate f = .noOpinion

end Demo
