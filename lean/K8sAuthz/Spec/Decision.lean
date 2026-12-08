/-!
# `K8sAuthz.Spec.Decision`: decisions, sets of decisions, results of evaluating a condition

Go: `pkg/authorization/authorizer/interfaces.go` (`Decision`, `EvaluateConditionFunc`),
`evaluate.go` (`ConditionEvaluationResult`). Reason and error text are not modelled.

This directory holds data types, reference functions and theorem statements. A statement is a
`Prop` next to the definitions it is about; its proof is in `K8sAuthz/Proofs/`, in the file of the
same name, and `K8sAuthz/Proofs/Audit.lean` ties every statement to its proof.
-/

namespace K8sAuthz

/-- Go `authorizer.Decision`. -/
inductive Decision | allow | deny | noOpinion
  deriving DecidableEq, Repr

/-- Order `Deny < NoOpinion < Allow`: how permissive a decision is. -/
def Decision.rank : Decision → Nat
  | .deny => 0
  | .noOpinion => 1
  | .allow => 2

/-- The first of two decisions that is not `NoOpinion`: how a union combines its members. -/
def firstNonNoOpinion (first second : Decision) : Decision :=
  if first = .noOpinion then second else first

/-- A set of decisions, the type of Go `PossibleDecisions()` (`sets.Set[Decision]`). -/
structure DecisionSet where
  allow : Bool
  deny : Bool
  noOpinion : Bool
  deriving DecidableEq, Repr

namespace DecisionSet

def has (s : DecisionSet) : Decision → Bool
  | .allow => s.allow
  | .deny => s.deny
  | .noOpinion => s.noOpinion

def singleton : Decision → DecisionSet
  | .allow => ⟨true, false, false⟩
  | .deny => ⟨false, true, false⟩
  | .noOpinion => ⟨false, false, true⟩

def union (s t : DecisionSet) : DecisionSet :=
  ⟨s.allow || t.allow, s.deny || t.deny, s.noOpinion || t.noOpinion⟩

def empty : DecisionSet := ⟨false, false, false⟩

/-- The single member of a one-element set. -/
def theOnly (s : DecisionSet) : Option Decision :=
  match s.allow, s.deny, s.noOpinion with
  | true, false, false => some .allow
  | false, true, false => some .deny
  | false, false, true => some .noOpinion
  | _, _, _ => none

end DecisionSet

/-- Go `ConditionEvaluationResult` (`evaluate.go:38-45`), four variants: the condition evaluated
to true or to false, evaluating it failed, or it cannot be evaluated here. -/
inductive ConditionEvaluationResult | true | false | error | unevaluatable
  deriving DecidableEq, Repr

namespace ConditionEvaluationResult

def isTrue : ConditionEvaluationResult → Bool
  | .true => Bool.true
  | _ => Bool.false

def isError : ConditionEvaluationResult → Bool
  | .error => Bool.true
  | _ => Bool.false

def isUnevaluatable : ConditionEvaluationResult → Bool
  | .unevaluatable => Bool.true
  | _ => Bool.false

end ConditionEvaluationResult

/-- What Go `EvaluateConditionFunc` (`interfaces.go:299`) returns, `(bool, error)`: three variants.
It cannot answer "unevaluatable". -/
inductive BooleanOrError | true | false | error
  deriving DecidableEq, Repr

namespace BooleanOrError

def isTrue : BooleanOrError → Bool
  | .true => Bool.true
  | _ => Bool.false

def isError : BooleanOrError → Bool
  | .error => Bool.true
  | _ => Bool.false

/-- Go `ConditionEvaluationResultBoolean` and `ConditionEvaluationResultError` (`evaluate.go:48-67`). -/
def toConditionEvaluationResult : BooleanOrError → ConditionEvaluationResult
  | .true => .true
  | .false => .false
  | .error => .error

end BooleanOrError

end K8sAuthz
