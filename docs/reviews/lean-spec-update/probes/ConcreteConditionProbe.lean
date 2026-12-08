/-! Probe (F-11): `Condition` as a concrete struct with an optional evaluate function, the
interpretation as a field of the authorizer, and the law "a condition's own evaluate function
agrees with the issuing authorizer's interpretation". Lean core only. -/
namespace Probe

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr
inductive ConditionEvaluationResult | true | false | error | unevaluatable deriving DecidableEq, Repr
inductive BooleanOrError | true | false | error deriving DecidableEq, Repr
def BooleanOrError.toConditionEvaluationResult : BooleanOrError → ConditionEvaluationResult
  | .true => .true | .false => .false | .error => .error
def BooleanOrError.isTrue : BooleanOrError → Bool | .true => Bool.true | _ => Bool.false
def BooleanOrError.isError : BooleanOrError → Bool | .error => Bool.true | _ => Bool.false

/-- Go `Condition` (interfaces.go:262-296) as data; `evaluate` is Go `Condition.Evaluate`,
`none` when the condition cannot evaluate itself (for example after serialization). -/
structure Condition (ConditionsData : Type) where
  id : String
  type : String := ""
  condition : String := ""
  description : String := ""
  evaluate : Option (ConditionsData → ConditionEvaluationResult) := none

variable {ConditionsData : Type}

/-- Go `GenericCondition.Evaluate` (conditionsmap.go:249): unevaluatable without a function. -/
def Condition.selfEvaluate (c : Condition ConditionsData) (data : ConditionsData) : ConditionEvaluationResult :=
  match c.evaluate with
  | some f => f data
  | none => .unevaluatable

structure ConditionsMap (ConditionsData : Type) where
  denyConditions : List (Condition ConditionsData)
  noOpinionConditions : List (Condition ConditionsData)
  allowConditions : List (Condition ConditionsData)

def ConditionsMap.all (m : ConditionsMap ConditionsData) : List (Condition ConditionsData) :=
  m.denyConditions ++ m.noOpinionConditions ++ m.allowConditions

inductive ConditionsAwareDecision (ConditionsData : Type) where
  | unconditional (d : Decision)
  | conditionsMap (m : ConditionsMap ConditionsData)
  | union (inner : List (String × ConditionsAwareDecision ConditionsData))

def ConditionsMap.evaluate (f : Condition ConditionsData → BooleanOrError) (m : ConditionsMap ConditionsData) : Decision :=
  if m.denyConditions.any (fun c => (f c).isTrue || (f c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (f c).isTrue || (f c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (f c).isTrue) then .allow
  else .noOpinion

/-- per-authorizer meaning of a condition, addressed by the path of authorizer names below the
authorizer's own decision root; data already applied -/
abbrev Interpretation (ConditionsData : Type) := List String → Condition ConditionsData → BooleanOrError

mutual
def conditionsMapsWithPath : ConditionsAwareDecision ConditionsData → List (List String × ConditionsMap ConditionsData)
  | .unconditional _ => []
  | .conditionsMap m => [([], m)]
  | .union l => conditionsMapsWithPathList l
def conditionsMapsWithPathList : List (String × ConditionsAwareDecision ConditionsData) →
    List (List String × ConditionsMap ConditionsData)
  | [] => []
  | (n, c) :: r => (conditionsMapsWithPath c).map (fun pm => (n :: pm.1, pm.2)) ++ conditionsMapsWithPathList r
end

structure World where
  Attributes : Type
  ConditionsData : Type
  Consistent : Attributes → ConditionsData → Prop

/-- the three Go interface methods, plus the spec-only `interpretation` -/
structure Authorizer (W : World) where
  authorize : W.Attributes → Decision
  conditionsAwareAuthorize : W.Attributes → ConditionsAwareDecision W.ConditionsData
  evaluateConditions : ConditionsAwareDecision W.ConditionsData → W.ConditionsData → Decision
  interpretation : W.ConditionsData → Interpretation W.ConditionsData

/-- **the law the user asked for**: a condition returned by the authorizer may carry its own
evaluate function, and whenever that function answers, it answers what the authorizer's
interpretation answers. -/
def SelfEvaluationAgrees {W : World} (A : Authorizer W) : Prop :=
  ∀ a data, W.Consistent a data →
    ∀ pm ∈ conditionsMapsWithPath (A.conditionsAwareAuthorize a), ∀ c ∈ pm.2.all,
      c.selfEvaluate data ≠ .unevaluatable →
      c.selfEvaluate data = (A.interpretation data pm.1 c).toConditionEvaluationResult

/-- Go `evalCond` (evaluate.go:122-131): the condition's own function first, the authorizer's
`evaluateConditionFn` only when that is unevaluatable. -/
def effectiveResult (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (data : ConditionsData) (c : Condition ConditionsData) : ConditionEvaluationResult :=
  match c.selfEvaluate data with
  | .unevaluatable => (evaluateConditionFn c).toConditionEvaluationResult
  | r => r

/-- consequence: under the law, Go's "self first" evaluation of a condition gives exactly the
authorizer's interpretation, so self-evaluation is a shortcut that cannot change an outcome. -/
theorem effectiveResult_eq_interpretation {W : World} (A : Authorizer W) (h : SelfEvaluationAgrees A)
    (a : W.Attributes) (data : W.ConditionsData) (hc : W.Consistent a data)
    (pm : List String × ConditionsMap W.ConditionsData)
    (hpm : pm ∈ conditionsMapsWithPath (A.conditionsAwareAuthorize a))
    (c : Condition W.ConditionsData) (hcm : c ∈ pm.2.all) :
    effectiveResult (A.interpretation data pm.1) data c =
      (A.interpretation data pm.1 c).toConditionEvaluationResult := by
  have := h a data hc pm hpm c hcm
  unfold effectiveResult
  cases hs : c.selfEvaluate data <;> simp_all

/-! toy: two authorizers that give the SAME serialized condition different meanings -/
abbrev toyWorld : World := { Attributes := Unit, ConditionsData := Nat, Consistent := fun _ _ => True }

def isEvenCondition : Condition Nat := { id := "example.com/check" }      -- no evaluate function
def isEvenConditionSelfEvaluating : Condition Nat :=
  { id := "example.com/check", evaluate := some (fun n => if n % 2 = 0 then .true else .false) }

def evenAuthorizer : Authorizer toyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .conditionsMap ⟨[], [], [isEvenConditionSelfEvaluating]⟩
  evaluateConditions _ _ := .noOpinion
  interpretation := fun (data : Nat) _ _ => if data % 2 = 0 then .true else .false

def oddAuthorizer : Authorizer toyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .conditionsMap ⟨[], [], [isEvenCondition]⟩
  evaluateConditions _ _ := .noOpinion
  interpretation := fun (data : Nat) _ _ => if data % 2 = 1 then .true else .false

theorem evenAuthorizer_selfEvaluationAgrees : SelfEvaluationAgrees evenAuthorizer := by
  intro a data _ pm hpm c hc hne
  have hpm' : pm = ([], ⟨[], [], [isEvenConditionSelfEvaluating]⟩) := by
    simpa [evenAuthorizer, conditionsMapsWithPath] using hpm
  subst hpm'
  have hc' : c = isEvenConditionSelfEvaluating := by
    simp only [ConditionsMap.all, List.nil_append] at hc
    exact List.mem_singleton.mp hc
  subst hc'
  have hd : ∀ n : Nat, (if n % 2 = 0 then ConditionEvaluationResult.true else .false) =
      (if n % 2 = 0 then BooleanOrError.true else .false).toConditionEvaluationResult := by
    intro n; by_cases h : n % 2 = 0 <;> simp [h, BooleanOrError.toConditionEvaluationResult]
  exact hd data

/-- the same serialized condition, evaluated on the same data, under each authorizer's meaning -/
example : (⟨[], [], [isEvenCondition]⟩ : ConditionsMap Nat).evaluate (evenAuthorizer.interpretation (4 : Nat) []) = .allow := by decide
example : (⟨[], [], [isEvenCondition]⟩ : ConditionsMap Nat).evaluate (oddAuthorizer.interpretation (4 : Nat) []) = .noOpinion := by decide

#print axioms effectiveResult_eq_interpretation
#print axioms evenAuthorizer_selfEvaluationAgrees
end Probe
