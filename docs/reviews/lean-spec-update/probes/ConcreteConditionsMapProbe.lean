import K8sAuthz.Spec
/-! Probe for F-5: a concrete `ConditionsMap` with a per-condition interpretation, layered on the
UNCHANGED spec (viz-proofs 73310b3) by deriving the map-level `truth` from the interpretation. -/
namespace K8sAuthz.Concrete
open K8sAuthz

inductive ConditionEvaluationResult | true | false | error deriving DecidableEq, Repr

structure ConditionsMap (Condition : Type) where
  denyConditions : List Condition
  noOpinionConditions : List Condition
  allowConditions : List Condition
  deriving DecidableEq, Repr

variable {Condition : Type}

/-- the KEP rule (same formula as the mirror's `decSpec`) -/
def ConditionsMap.referenceSemantics (interpret : Condition → ConditionEvaluationResult)
    (m : ConditionsMap Condition) : Decision :=
  if m.denyConditions.any (fun c => interpret c != .false) then .deny
  else if m.noOpinionConditions.any (fun c => interpret c != .false) then .noOpinion
  else if m.allowConditions.any (fun c => interpret c == .true) then .allow
  else .noOpinion

def ConditionsMap.hasDenyConditions (m : ConditionsMap Condition) : Bool := !m.denyConditions.isEmpty
def ConditionsMap.hasAllowConditions (m : ConditionsMap Condition) : Bool := !m.allowConditions.isEmpty

/-- with a concrete map the clamp is the identity: the flags carry no extra information -/
theorem clamp_referenceSemantics (interpret : Condition → ConditionEvaluationResult) (m : ConditionsMap Condition) :
    clamp m.hasDenyConditions m.hasAllowConditions (m.referenceSemantics interpret) = m.referenceSemantics interpret := by
  obtain ⟨D, N, A⟩ := m
  unfold ConditionsMap.referenceSemantics ConditionsMap.hasDenyConditions ConditionsMap.hasAllowConditions
  cases D <;> cases A <;> simp [clamp] <;> (repeat' split) <;> simp_all [clamp]

/-- today's `World`, with `truth` derived from a per-condition interpretation -/
def worldOf (Attributes ConditionsData : Type) (Consistent : Attributes → ConditionsData → Prop)
    (interpret : ConditionsData → Condition → ConditionEvaluationResult) : World (ConditionsMap Condition) where
  Attributes := Attributes
  ConditionsData := ConditionsData
  Consistent := Consistent
  truth := fun d m => m.referenceSemantics (interpret d)

/-- the only way to build a map leaf: flags computed from the lists -/
def conditionsMap (m : ConditionsMap Condition) : ConditionsAwareDecision (ConditionsMap Condition) :=
  .conditionsMap m.hasDenyConditions m.hasAllowConditions m

/-! toy instance: one condition kind, "the data bit is set" -/
inductive ToyCondition | dataIsTrue deriving DecidableEq, Repr

def toyInterpret (d : Bool) : ToyCondition → ConditionEvaluationResult
  | .dataIsTrue => if d then .true else .false

def toyWorld : World (ConditionsMap ToyCondition) :=
  worldOf (Option Bool) Bool (fun a d => a = none ∨ a = some d) toyInterpret

def toyFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .allow else .noOpinion

def toyAuthorizer : Authorizer toyWorld where
  name := "toy"
  authorize a := match a with | some true => .allow | _ => .noOpinion
  conditionsAwareAuthorize a := match a with
    | some true => .unconditional .allow
    | some false => .unconditional .noOpinion
    | none => conditionsMap ⟨[], [], [.dataIsTrue]⟩
  evaluateConditions x d := if isUnconditional x then foldDown x else referenceSemantics (toyWorld.truth d) x

theorem toyAuthorizer_lawful : Lawful (fun _ _ => True) toyFull toyAuthorizer := by
  refine lawful_of_natural _ toyFull toyAuthorizer ?_ ?_ ?_ ?_
  · intro a; cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro a; cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro x d hx; simp [toyAuthorizer, hx]
  · intro a d hc
    rcases hc with h | h <;> subst h <;> (try cases d) <;> (try (rename_i b; cases b)) <;> decide

/-- the existing headline theorem applies without modification -/
theorem toy_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    served toyAuthorizer a d = decide (toyFull a d = .allow) :=
  enforcement_exact toyAuthorizer toyAuthorizer_lawful a d hc trivial

#print axioms toy_enforcement
#print axioms clamp_referenceSemantics
end K8sAuthz.Concrete
