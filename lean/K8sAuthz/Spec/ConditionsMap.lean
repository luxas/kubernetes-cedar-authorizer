import K8sAuthz.Spec.Decision

/-!
# `K8sAuthz.Spec.ConditionsMap`: `Condition`, `ConditionsMap` and what a map evaluates to

Go: `pkg/authorization/authorizer/interfaces.go` (`Condition`), `conditionsmap.go` (`ConditionsMap`),
`evaluate.go` (`ConditionsMap.Evaluate`).

A `ConditionsMap` is data: three lists of conditions, one per effect. What its conditions mean is
not part of it. The authorizer that issued the map says so, through a function from conditions to
`BooleanOrError` (Go `evaluateConditionFn EvaluateConditionFunc`), and `ConditionsMap.evaluate`
folds the three lists under that function.
-/

namespace K8sAuthz

/-- Go `Condition` (`interfaces.go:262-296`) as data. `evaluate` is Go `Condition.Evaluate`:
a condition can carry a function for ready evaluation; `none` when it cannot evaluate itself,
for example after it was serialized. -/
structure Condition (ConditionsData : Type) where
  id : String
  type : String := ""
  condition : String := ""
  description : String := ""
  evaluate : Option (ConditionsData → ConditionEvaluationResult) := none

variable {ConditionsData : Type}

/-- Go `GenericCondition.Evaluate` (`conditionsmap.go:249`): unevaluatable without a function. -/
def Condition.selfEvaluate (c : Condition ConditionsData) (data : ConditionsData) :
    ConditionEvaluationResult :=
  match c.evaluate with
  | some evaluate => evaluate data
  | none => .unevaluatable

/-- Go `ConditionsMap` (`conditionsmap.go:34-47`). -/
structure ConditionsMap (ConditionsData : Type) where
  denyConditions : List (Condition ConditionsData)
  noOpinionConditions : List (Condition ConditionsData)
  allowConditions : List (Condition ConditionsData)

namespace ConditionsMap

/-- All conditions, in evaluation order. -/
def all (m : ConditionsMap ConditionsData) : List (Condition ConditionsData) :=
  m.denyConditions ++ m.noOpinionConditions ++ m.allowConditions

/-- Go `ConditionsMap.PossibleDecisions` (`conditionsmap.go:103-112`): NoOpinion always, Allow if
there is an Allow condition, Deny if there is a Deny condition. -/
def possibleDecisions (m : ConditionsMap ConditionsData) : DecisionSet :=
  ⟨!m.allowConditions.isEmpty, !m.denyConditions.isEmpty, true⟩

/-- Go `ConditionsMap.FailureDecision` (`conditionsmap.go:50-56`). -/
def failureDecision (m : ConditionsMap ConditionsData) : Decision :=
  if m.possibleDecisions.deny then .deny else .noOpinion

/-- What the Go constructor `ConditionsAwareDecisionConditionsMap` guarantees about the shape of a
map it returns: it is not NoOpinion-only (`conditionsmap.go:158-162`). Limits and validation of
the conditions (`conditionsmap.go:138-185`: at most 128 conditions, unique domain-prefixed IDs,
byte limits) are not modelled, so the statements range over more maps than Go can return. -/
def wellFormed (m : ConditionsMap ConditionsData) : Bool :=
  !m.denyConditions.isEmpty || !m.allowConditions.isEmpty

/-- **The meaning of a map** under what its issuer says about each condition. Go
`ConditionsMap.Evaluate` (`evaluate.go:102`), the decision: Deny > NoOpinion > Allow, and within one
effect true > error > false. A Deny condition that is true or fails to evaluate denies; otherwise a
NoOpinion condition that is true or fails gives NoOpinion; otherwise a true Allow condition allows;
otherwise NoOpinion. -/
def evaluate (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData) : Decision :=
  if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (evaluateConditionFn c).isTrue) then .allow
  else .noOpinion

/-- The number of errors `ConditionsMap.Evaluate` reports next to its decision: the errors of the
effect that decided, and none when that effect had a true condition (`evaluate.go:134-191`). -/
def evaluateErrorCount (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData) : Nat :=
  if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue) then 0
  else if m.denyConditions.any (fun c => (evaluateConditionFn c).isError) then
    m.denyConditions.countP (fun c => (evaluateConditionFn c).isError)
  else if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue) then 0
  else if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isError) then
    m.noOpinionConditions.countP (fun c => (evaluateConditionFn c).isError)
  else if m.allowConditions.any (fun c => (evaluateConditionFn c).isTrue) then 0
  else m.allowConditions.countP (fun c => (evaluateConditionFn c).isError)

/-- `refined` is a correct partial evaluation of `m` under `evaluateConditionFn`: no condition was
added, it is still a well-formed map, and it means the same. -/
def Refines (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (refined m : ConditionsMap ConditionsData) : Prop :=
  refined.denyConditions.Sublist m.denyConditions ∧
  refined.noOpinionConditions.Sublist m.noOpinionConditions ∧
  refined.allowConditions.Sublist m.allowConditions ∧
  refined.wellFormed = true ∧
  refined.evaluate evaluateConditionFn = m.evaluate evaluateConditionFn

/-- The meaning of a map is one of its possible decisions.
Proof: `ConditionsMap.evaluate_mem_possibleDecisions`. -/
abbrev EvaluateMemPossibleDecisions : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData),
    m.possibleDecisions.has (m.evaluate evaluateConditionFn) = true

/-- A map is a refinement of itself, if it is well-formed.
Proof: `ConditionsMap.refines_refl`. -/
abbrev RefinesRefl : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData), m.wellFormed = true → m.Refines evaluateConditionFn m

end ConditionsMap

end K8sAuthz
