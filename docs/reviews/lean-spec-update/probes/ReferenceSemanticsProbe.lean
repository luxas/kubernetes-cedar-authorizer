/-! Probe for the U-2..U-5 plan: reference data types, per-authorizer interpretation routed by
authorizer name, flat n-member union, authorizer without a name. Lean core only. -/
namespace Probe

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr

/-- Go `ConditionEvaluationResult` (`evaluate.go:38-45`): four variants. -/
inductive ConditionEvaluationResult | true | false | error | unevaluatable deriving DecidableEq, Repr

/-- result of Go `EvaluateConditionFunc` (`interfaces.go:299`, `(bool, error)`): three variants. Name TBD. -/
inductive EvaluateConditionFuncResult | true | false | error deriving DecidableEq, Repr

def EvaluateConditionFuncResult.toConditionEvaluationResult : EvaluateConditionFuncResult → ConditionEvaluationResult
  | .true => .true | .false => .false | .error => .error

structure ConditionsMap (Condition : Type) where
  denyConditions : List Condition
  noOpinionConditions : List Condition
  allowConditions : List Condition
  deriving Repr

inductive ConditionsAwareDecision (Condition : Type) where
  | unconditional (d : Decision)
  | conditionsMap (m : ConditionsMap Condition)
  | union (inner : List (String × ConditionsAwareDecision Condition))
  deriving Repr

variable {Condition : Type}

/-! ### maps -/

/-- Go `ConditionsMap.Evaluate` (`evaluate.go:102`), decision only: Deny > NoOpinion > Allow, and
within one effect true > error > false. -/
def ConditionsMap.Evaluate (evaluateConditionFn : Condition → EvaluateConditionFuncResult)
    (m : ConditionsMap Condition) : Decision :=
  if m.denyConditions.any (fun c => evaluateConditionFn c != .false) then .deny
  else if m.noOpinionConditions.any (fun c => evaluateConditionFn c != .false) then .noOpinion
  else if m.allowConditions.any (fun c => evaluateConditionFn c == .true) then .allow
  else .noOpinion

/-- Go smart constructor `ConditionsAwareDecisionConditionsMap`, shape only: a map without Deny and
Allow conditions is an unconditional NoOpinion. -/
def ConditionsAwareDecision.ofConditionsMap (m : ConditionsMap Condition) : ConditionsAwareDecision Condition :=
  if m.denyConditions.isEmpty && m.allowConditions.isEmpty then .unconditional .noOpinion else .conditionsMap m

inductive PhaseOutcome (Condition : Type) | applied | errored | unevaluated (rest : List Condition) | nothing

/-- one effect list (`conditionsToAppliedErroredUnevaluated`): true > error > unevaluatable > false -/
def phase (r : Condition → ConditionEvaluationResult) (l : List Condition) : PhaseOutcome Condition :=
  if l.any (fun c => r c == .true) then .applied
  else if l.any (fun c => r c == .error) then .errored
  else match l.filter (fun c => r c == .unevaluatable) with
    | [] => .nothing
    | u => .unevaluated u

/-- Go `partiallyEvaluateConditionsMapInternal` (`evaluate.go:121`), decision shape only. -/
def ConditionsMap.partiallyEvaluate (r : Condition → ConditionEvaluationResult)
    (m : ConditionsMap Condition) : ConditionsAwareDecision Condition :=
  match phase r m.denyConditions with
  | .applied | .errored => .unconditional .deny
  | .unevaluated u => .ofConditionsMap ⟨u, m.noOpinionConditions, m.allowConditions⟩
  | .nothing =>
  match phase r m.noOpinionConditions with
  | .applied | .errored => .unconditional .noOpinion
  | .unevaluated u => .ofConditionsMap ⟨[], u, m.allowConditions⟩
  | .nothing =>
  match phase r m.allowConditions with
  | .applied => .unconditional .allow
  | .errored => .unconditional .noOpinion
  | .unevaluated u => .ofConditionsMap ⟨[], [], u⟩
  | .nothing => .unconditional .noOpinion

theorem filter_unevaluatable_nil (f : Condition → EvaluateConditionFuncResult) (l : List Condition) :
    l.filter (fun c => (f c).toConditionEvaluationResult == .unevaluatable) = [] := by
  apply List.filter_eq_nil_iff.mpr
  intro c _
  cases f c <;> decide

theorem any_true (f : Condition → EvaluateConditionFuncResult) (l : List Condition) :
    l.any (fun c => (f c).toConditionEvaluationResult == .true) = l.any (fun c => f c == .true) := by
  congr; funext c; cases f c <;> rfl

theorem any_error (f : Condition → EvaluateConditionFuncResult) (l : List Condition) :
    l.any (fun c => (f c).toConditionEvaluationResult == .error) = l.any (fun c => f c == .error) := by
  congr; funext c; cases f c <;> rfl

theorem any_ne_false (f : Condition → EvaluateConditionFuncResult) (l : List Condition) :
    l.any (fun c => f c != .false) = (l.any (fun c => f c == .true) || l.any (fun c => f c == .error)) := by
  induction l with
  | nil => rfl
  | cons c r ih =>
    simp only [List.any, ih]
    have e1 : (EvaluateConditionFuncResult.false == EvaluateConditionFuncResult.true) = false := by decide
    have e2 : (EvaluateConditionFuncResult.false == EvaluateConditionFuncResult.error) = false := by decide
    have e3 : (EvaluateConditionFuncResult.true != EvaluateConditionFuncResult.false) = true := by decide
    have e4 : (EvaluateConditionFuncResult.error != EvaluateConditionFuncResult.false) = true := by decide
    have e5 : (EvaluateConditionFuncResult.false != EvaluateConditionFuncResult.false) = false := by decide
    have e6 : (EvaluateConditionFuncResult.true == EvaluateConditionFuncResult.true) = true := by decide
    have e7 : (EvaluateConditionFuncResult.error == EvaluateConditionFuncResult.error) = true := by decide
    cases f c <;> simp [e1, e2, e3, e4, e5, e6, e7]

/-- **the user's Q7 property**: with a three-variant `EvaluateConditionFunc` the partial evaluator
never leaves a conditional decision, and its decision is `ConditionsMap.Evaluate`. -/
theorem ConditionsMap.partiallyEvaluate_evaluateConditionFunc
    (f : Condition → EvaluateConditionFuncResult) (m : ConditionsMap Condition) :
    m.partiallyEvaluate (fun c => (f c).toConditionEvaluationResult) = .unconditional (m.Evaluate f) := by
  obtain ⟨D, N, A⟩ := m
  simp only [ConditionsMap.partiallyEvaluate, phase, filter_unevaluatable_nil, any_true, any_error,
    ConditionsMap.Evaluate, any_ne_false]
  cases D.any (fun c => f c == .true) <;> cases D.any (fun c => f c == .error) <;>
  cases N.any (fun c => f c == .true) <;> cases N.any (fun c => f c == .error) <;>
  cases A.any (fun c => f c == .true) <;> cases A.any (fun c => f c == .error) <;> simp

/-! ### trees: the interpretation is per authorizer, routed by authorizer name -/

def firstNonNoOpinion (x y : Decision) : Decision := if x = .noOpinion then y else x

/-- what the issuing authorizer means by each condition, addressed by the path of authorizer names
from the root of the decision down to the map. A leaf authorizer ignores the path. -/
abbrev Interpretation (Condition : Type) := List String → Condition → EvaluateConditionFuncResult

mutual
def referenceSemantics (i : Interpretation Condition) : ConditionsAwareDecision Condition → Decision
  | .unconditional d => d
  | .conditionsMap m => m.Evaluate (i [])
  | .union l => referenceSemanticsList i l
def referenceSemanticsList (i : Interpretation Condition) :
    List (String × ConditionsAwareDecision Condition) → Decision
  | [] => .noOpinion
  | (n, c) :: r => firstNonNoOpinion (referenceSemantics (fun p => i (n :: p)) c) (referenceSemanticsList i r)
end

/-- a leaf authorizer's `EvaluateConditionFunc`, as an interpretation -/
def Interpretation.ofEvaluateConditionFunc (f : Condition → EvaluateConditionFuncResult) : Interpretation Condition :=
  fun _ c => f c

/-- the union's interpretation: strip the first name and ask that member (unknown name: error) -/
def Interpretation.union (members : List (String × Interpretation Condition)) : Interpretation Condition
  | [], _ => .error
  | n :: p, c => match members.lookup n with
    | some i => i p c
    | none => .error

/-- compositionality: the meaning of a union decision under the union's interpretation is the
first non-NoOpinion of each child under its own member's interpretation. -/
theorem referenceSemanticsList_union (members : List (String × Interpretation Condition)) :
    ∀ l : List (String × ConditionsAwareDecision Condition),
    referenceSemanticsList (Interpretation.union members) l =
      l.foldr (fun p acc => firstNonNoOpinion
        (referenceSemantics ((members.lookup p.1).getD (fun _ _ => .error)) p.2) acc) .noOpinion
  | [] => by simp [referenceSemanticsList]
  | (n, c) :: r => by
    have hi : (fun p => Interpretation.union members (n :: p)) = (members.lookup n).getD (fun _ _ => .error) := by
      funext p c; simp only [Interpretation.union]; cases members.lookup n <;> rfl
    simp only [referenceSemanticsList, List.foldr, hi, referenceSemanticsList_union members r]

/-! ### authorizer without a name; names live in the union (Go `union.NamedAuthorizer`) -/

structure Authorizer (Attributes ConditionsData Condition : Type) where
  Authorize : Attributes → Decision
  ConditionsAwareAuthorize : Attributes → ConditionsAwareDecision Condition
  EvaluateConditions : ConditionsAwareDecision Condition → ConditionsData → Decision

structure NamedAuthorizer (Attributes ConditionsData Condition : Type) where
  AuthorizerName : String
  Authorizer : Authorizer Attributes ConditionsData Condition

#print axioms ConditionsMap.partiallyEvaluate_evaluateConditionFunc
#print axioms referenceSemanticsList_union
end Probe
