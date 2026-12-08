/-! Probe (F-12): the interpretation without `List String`, as data that mirrors the union. -/
namespace Probe

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr
inductive BooleanOrError | true | false | error deriving DecidableEq, Repr
def BooleanOrError.isTrue : BooleanOrError → Bool | .true => Bool.true | _ => Bool.false
def BooleanOrError.isError : BooleanOrError → Bool | .error => Bool.true | _ => Bool.false

structure Condition (ConditionsData : Type) where
  id : String

structure ConditionsMap (ConditionsData : Type) where
  denyConditions : List (Condition ConditionsData)
  noOpinionConditions : List (Condition ConditionsData)
  allowConditions : List (Condition ConditionsData)

inductive ConditionsAwareDecision (ConditionsData : Type) where
  | unconditional (d : Decision)
  | conditionsMap (m : ConditionsMap ConditionsData)
  | union (inner : List (String × ConditionsAwareDecision ConditionsData))

variable {ConditionsData : Type}

def ConditionsMap.evaluate (f : Condition ConditionsData → BooleanOrError) (m : ConditionsMap ConditionsData) : Decision :=
  if m.denyConditions.any (fun c => (f c).isTrue || (f c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (f c).isTrue || (f c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (f c).isTrue) then .allow
  else .noOpinion

def firstNonNoOpinion (x y : Decision) : Decision := if x = .noOpinion then y else x

/-- What an authorizer means by the conditions in the decisions it issues (data already applied).
A plain authorizer has one function. A union has its members' interpretations, by authorizer name. -/
inductive Interpretation (ConditionsData : Type) where
  | evaluateConditionFunc (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
  | union (members : List (String × Interpretation ConditionsData))

/-- the function for a ConditionsMap issued directly by this authorizer -/
def Interpretation.forConditionsMap : Interpretation ConditionsData → Condition ConditionsData → BooleanOrError
  | .evaluateConditionFunc f => f
  | .union _ => fun _ => .error            -- a union issues no ConditionsMap of its own

/-- the interpretation for the sub-decision that carries authorizer name `n` -/
def Interpretation.forMember (i : Interpretation ConditionsData) (n : String) : Interpretation ConditionsData :=
  match i with
  | .evaluateConditionFunc f => .evaluateConditionFunc f
  | .union members => (members.lookup n).getD (.evaluateConditionFunc fun _ => .error)

mutual
def referenceSemantics (i : Interpretation ConditionsData) : ConditionsAwareDecision ConditionsData → Decision
  | .unconditional d => d
  | .conditionsMap m => m.evaluate i.forConditionsMap
  | .union l => referenceSemanticsList i l
def referenceSemanticsList (i : Interpretation ConditionsData) :
    List (String × ConditionsAwareDecision ConditionsData) → Decision
  | [] => .noOpinion
  | (n, c) :: r => firstNonNoOpinion (referenceSemantics (i.forMember n) c) (referenceSemanticsList i r)
end

/-- compositionality: a union decision means the first non-NoOpinion of each child under its own
member's interpretation -/
theorem referenceSemanticsList_union (members : List (String × Interpretation ConditionsData)) :
    ∀ l : List (String × ConditionsAwareDecision ConditionsData),
    referenceSemanticsList (.union members) l =
      l.foldr (fun p acc => firstNonNoOpinion
        (referenceSemantics ((members.lookup p.1).getD (.evaluateConditionFunc fun _ => .error)) p.2) acc) .noOpinion
  | [] => by simp [referenceSemanticsList]
  | (n, c) :: r => by
    simp only [referenceSemanticsList, List.foldr, Interpretation.forMember, referenceSemanticsList_union members r]

/-- two members, the same condition, different meanings -/
def check : Condition Nat := { id := "example.com/check" }
def unionInterpretation (data : Nat) : Interpretation Nat :=
  .union [("even", .evaluateConditionFunc fun _ => if data % 2 = 0 then .true else .false),
          ("odd", .evaluateConditionFunc fun _ => if data % 2 = 1 then .true else .false)]
def decision : ConditionsAwareDecision Nat :=
  .union [("even", .conditionsMap ⟨[], [], [check]⟩), ("odd", .conditionsMap ⟨[check], [], []⟩)]

example : referenceSemantics (unionInterpretation 4) decision = .allow := by decide   -- "even" allows
example : referenceSemantics (unionInterpretation 3) decision = .deny := by decide    -- "odd" denies

#print axioms referenceSemanticsList_union
end Probe
