/-! Probe (F-13): the user's guard "a union has no interpretation of its own", made structural.
An authorizer is either a plain one (the Go interface plus ONE interpretation function) or a union
of named authorizers. No `Interpretation` type, no `List String`, no `Option`. -/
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

def ConditionsMap.evaluate {ConditionsData : Type} (f : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData) : Decision :=
  if m.denyConditions.any (fun c => (f c).isTrue || (f c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (f c).isTrue || (f c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (f c).isTrue) then .allow
  else .noOpinion

def firstNonNoOpinion (x y : Decision) : Decision := if x = .noOpinion then y else x

structure World where
  Attributes : Type
  ConditionsData : Type
  Consistent : Attributes → ConditionsData → Prop

/-- the three Go interface methods plus what this authorizer means by the conditions it issues -/
structure PlainAuthorizer (W : World) where
  authorize : W.Attributes → Decision
  conditionsAwareAuthorize : W.Attributes → ConditionsAwareDecision W.ConditionsData
  evaluateConditions : ConditionsAwareDecision W.ConditionsData → W.ConditionsData → Decision
  interpretation : W.ConditionsData → Condition W.ConditionsData → BooleanOrError

inductive Authorizer (W : World) where
  | plain (p : PlainAuthorizer W)
  | union (members : List (String × Authorizer W))      -- Go `union.New(...NamedAuthorizer)`

variable {W : World}

mutual
/-- Go `unionAuthzHandler.Authorize` (union.go:77): first member that is not NoOpinion -/
def Authorizer.authorize : Authorizer W → W.Attributes → Decision
  | .plain p, a => p.authorize a
  | .union members, a => authorizeMembers members a
def authorizeMembers : List (String × Authorizer W) → W.Attributes → Decision
  | [], _ => .noOpinion
  | (_, A) :: rest, a => firstNonNoOpinion (A.authorize a) (authorizeMembers rest a)
end

/-- the member a sub-decision with authorizer name `n` belongs to -/
def Authorizer.member? : Authorizer W → String → Option (Authorizer W)
  | .plain _, _ => none
  | .union members, n => members.lookup n

mutual
/-- Reference semantics of a decision issued by authorizer `A`. A ConditionsMap means the
Deny > NoOpinion > Allow fold under the interpretation of the plain authorizer that issued it.
A union decision means the first non-NoOpinion of its children, each under its own member.
Shapes an authorizer never issues (a map from a union, a union from a plain authorizer, an
unknown name) get the fail-closed reading: every condition errors. -/
def referenceSemantics (A : Option (Authorizer W)) (data : W.ConditionsData) :
    ConditionsAwareDecision W.ConditionsData → Decision
  | .unconditional d => d
  | .conditionsMap m => match A with
    | some (.plain p) => m.evaluate (p.interpretation data)
    | _ => m.evaluate (fun _ => .error)
  | .union l => referenceSemanticsList A data l
def referenceSemanticsList (A : Option (Authorizer W)) (data : W.ConditionsData) :
    List (String × ConditionsAwareDecision W.ConditionsData) → Decision
  | [] => .noOpinion
  | (n, c) :: r =>
    firstNonNoOpinion (referenceSemantics (A.bind (·.member? n)) data c) (referenceSemanticsList A data r)
end

/-- compositionality for a union -/
theorem referenceSemanticsList_union (members : List (String × Authorizer W)) (data : W.ConditionsData) :
    ∀ l : List (String × ConditionsAwareDecision W.ConditionsData),
    referenceSemanticsList (some (.union members)) data l =
      l.foldr (fun p acc => firstNonNoOpinion (referenceSemantics (members.lookup p.1) data p.2) acc) .noOpinion
  | [] => by simp [referenceSemanticsList]
  | (n, c) :: r => by
    simp only [referenceSemanticsList, List.foldr, Option.bind, Authorizer.member?,
      referenceSemanticsList_union members data r]

/-! two members, the same condition, different meanings -/
abbrev toyWorld : World := { Attributes := Unit, ConditionsData := Nat, Consistent := fun _ _ => True }
def check : Condition Nat := { id := "example.com/check" }
def evenAuthorizer : Authorizer toyWorld := .plain
  { authorize := fun _ => .noOpinion
    conditionsAwareAuthorize := fun _ => .conditionsMap ⟨[], [], [check]⟩
    evaluateConditions := fun _ _ => .noOpinion
    interpretation := fun (data : Nat) _ => if data % 2 = 0 then .true else .false }
def oddAuthorizer : Authorizer toyWorld := .plain
  { authorize := fun _ => .noOpinion
    conditionsAwareAuthorize := fun _ => .conditionsMap ⟨[check], [], []⟩
    evaluateConditions := fun _ _ => .noOpinion
    interpretation := fun (data : Nat) _ => if data % 2 = 1 then .true else .false }
def both : Authorizer toyWorld := .union [("even", evenAuthorizer), ("odd", oddAuthorizer)]
def decision : ConditionsAwareDecision Nat :=
  .union [("even", .conditionsMap ⟨[], [], [check]⟩), ("odd", .conditionsMap ⟨[check], [], []⟩)]

example : referenceSemantics (some both) (4 : Nat) decision = .allow := by decide   -- "even" allows
example : referenceSemantics (some both) (3 : Nat) decision = .deny := by decide    -- "odd" denies
example : both.authorize () = .noOpinion := by decide

#print axioms referenceSemanticsList_union
end Probe
