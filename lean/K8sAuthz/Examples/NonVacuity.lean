import K8sAuthz.Proofs.Enforcement
import K8sAuthz.Proofs.EvaluateDecision

/-!
# `K8sAuthz.Examples.NonVacuity`: the contract has instances

Toy authorizers that satisfy `Lawful`, so the theorems of `K8sAuthz/Spec` are not vacuous:
authorizers with real conditions (one that evaluates itself, one that errors), unions of two and
three members, a nested union, a forwarding authorizer in front of a union, two members that
read the same condition differently, and an authorizer that is exact only on a domain.

Nothing under `K8sAuthz/Spec` imports this directory.
-/

namespace K8sAuthz.Examples

open K8sAuthz ConditionsAwareDecision

/-- Attributes `none` (the authorizer does not know the data yet) or `some b`; data `b : Bool`. -/
abbrev toyWorld : World where
  Attributes := Option Bool
  ConditionsData := Bool
  Consistent a d := a = none ∨ a = some d

/-- `Consistent` is neither empty nor total, and the attributes know less than the data. -/
theorem toyWorld_consistent_nontrivial :
    toyWorld.Consistent none true ∧ toyWorld.Consistent (some true) true ∧
    ¬ toyWorld.Consistent (some true) false := by
  refine ⟨Or.inl rfl, Or.inr rfl, ?_⟩
  intro h
  rcases h with h | h <;> cases h

/-! ## An authorizer whose condition evaluates itself -/

/-- "The data bit is set", with its own evaluate function. -/
def dataIsTrue : Condition Bool :=
  { id := "example.com/data-is-true", evaluate := some (fun d => if d then .true else .false) }

def toyFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .allow else .noOpinion

/-- Allows when the data bit is set. Without the data it returns one Allow condition. -/
def toyAuthorizer : Authorizer toyWorld where
  authorize a := match a with
    | some true => .allow
    | _ => .noOpinion
  conditionsAwareAuthorize a := match a with
    | some true => .unconditional .allow
    | some false => .unconditional .noOpinion
    | none => .conditionsMap ⟨[], [], [dataIsTrue]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => m.evaluate (fun _ => if d then .true else .false)
    | x => x.failureDecision
  interpretation := fun (d : Bool) => some (fun _ => if d then .true else .false)

/-- The condition's own evaluate function agrees with the authorizer's interpretation. -/
theorem toyAuthorizer_selfEvaluationAgrees : SelfEvaluationAgrees toyAuthorizer := by
  intro a d m f hc hcaa hf c hmem
  cases a with
  | none =>
    injection hcaa with hcaa
    subst hcaa
    injection hf with hf
    subst hf
    have : c = dataIsTrue := by simpa [ConditionsMap.all] using hmem
    subst this
    right
    cases d <;> rfl
  | some b => cases b <;> cases hcaa

theorem toyAuthorizer_lawful :
    Lawful (fun _ _ => True) toyFull (plainRefinements toyAuthorizer) toyAuthorizer := by
  refine lawful_of_plain _ toyFull toyAuthorizer ?_ ?_ ?_ ?_ toyAuthorizer_selfEvaluationAgrees ?_ ?_ ?_
  · intro a
    cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro a
    cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro a inner h
    cases a with
    | none => cases h
    | some b => cases b <;> cases h
  · intro h
    exact absurd rfl (h none _)
  · intro a d decision hc h
    cases a with
    | none => cases h
    | some b =>
      have hd : b = d := by
        rcases hc with hc | hc
        · cases hc
        · exact Option.some.inj hc
      subst hd
      cases b <;> cases h <;> rfl
  · intro a d m hc h
    cases a with
    | none =>
      injection h with h
      subst h
      exact ⟨_, rfl, by cases d <;> rfl⟩
    | some b => cases b <;> cases h
  · intro d f m h
    injection h with h
    subst h
    rfl

/-- `refinements` is part of the claim: the toy authorizer is also `Lawful` for its issued decision
alone, which says nothing about a refined map. -/
example : Lawful (fun _ _ => True) toyFull (fun a _ x => x = toyAuthorizer.conditionsAwareAuthorize a)
    toyAuthorizer :=
  lawful_of_issued_only toyAuthorizer toyAuthorizer_lawful

/-- So evaluating the conditions that can evaluate themselves is safe for it. -/
theorem toyAuthorizer_selfEvaluationSafe :
    PartialEvaluationSafe (fun d c => c.selfEvaluate d) (plainRefinements toyAuthorizer) toyAuthorizer := by
  refine plain_partialEvaluationSafe toyAuthorizer _ ?_ ?_ toyAuthorizer_selfEvaluationAgrees
  · intro a inner h
    cases a with
    | none => cases h
    | some b => cases b <;> cases h
  · intro a d m _ _
    exact ⟨_, rfl⟩

/-- Go's partial evaluation asks the condition first. With no function at all (Go `nil`) the
toy authorizer's condition still evaluates itself: the decision becomes unconditional. Applied to
the conditions as given, a function that answers nothing leaves the decision as it is. -/
example : (toyAuthorizer.conditionsAwareAuthorize none).partiallyEvaluate
    (effectiveConditionEvaluationResult (fun _ => .unevaluatable) true) = .unconditional .allow := rfl
example : (toyAuthorizer.conditionsAwareAuthorize none).partiallyEvaluate
    (effectiveConditionEvaluationResult (fun _ => .unevaluatable) false) = .unconditional .noOpinion := rfl
example : (toyAuthorizer.conditionsAwareAuthorize none).partiallyEvaluate (fun _ => .unevaluatable) =
    toyAuthorizer.conditionsAwareAuthorize none := rfl

/-- A Deny condition that evaluates itself to true denies at once under Go's order, whatever the
function passed. -/
example : (ConditionsAwareDecision.conditionsMap
      ⟨[{ id := "example.com/own", evaluate := some (fun (_ : Bool) => .true) }], [], []⟩).partiallyEvaluate
    (effectiveConditionEvaluationResult (fun _ => .unevaluatable) true) = .unconditional .deny := rfl

/-- What Go applies for the toy authorizer, with any function that agrees with its interpretation,
agrees with its interpretation; so partial evaluation the way Go does it is safe for it. -/
theorem toyAuthorizer_partialEvaluationSafe_as_go
    (maybeEvaluateConditionFunc : Bool → Condition Bool → ConditionEvaluationResult)
    (h : AgreesWithInterpretation maybeEvaluateConditionFunc toyAuthorizer) :
    PartialEvaluationSafe (fun d => effectiveConditionEvaluationResult (maybeEvaluateConditionFunc d) d)
      (plainRefinements toyAuthorizer) toyAuthorizer := by
  refine plain_partialEvaluationSafe toyAuthorizer _ ?_ ?_
    (effectiveConditionEvaluationResult_agreesWithInterpretation toyAuthorizer _
      toyAuthorizer_selfEvaluationAgrees h)
  · intro a inner h
    cases a with
    | none => cases h
    | some b => cases b <;> cases h
  · intro a d m _ _
    exact ⟨_, rfl⟩

/-- It has a conditional decision, and the enforcement theorem says exactly when it admits. -/
example : served toyAuthorizer none true = true := by decide
example : served toyAuthorizer none false = false := by decide

theorem toyAuthorizer_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    served toyAuthorizer a d = decide (toyFull a d = .allow) :=
  enforcement_exact toyAuthorizer toyAuthorizer_lawful a d hc trivial

/-! ## An authorizer with conditions of all three effects, one of which errors -/

def denyIfFalse : Condition Bool := { id := "example.com/deny-if-false" }
def noOpinionErrors : Condition Bool := { id := "example.com/no-opinion-errors" }
def allowAlways : Condition Bool := { id := "example.com/allow-always" }

/-- What the strict authorizer means by its conditions. -/
def strictInterpretation (d : Bool) (c : Condition Bool) : BooleanOrError :=
  if c.id = "example.com/deny-if-false" then (if d then .false else .true)
  else if c.id = "example.com/no-opinion-errors" then .error
  else .true

def strictFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .noOpinion else .deny

/-- Denies when the data bit is not set. Otherwise its NoOpinion condition errors, which gives
NoOpinion and shadows its Allow condition. -/
def strictAuthorizer : Authorizer toyWorld where
  authorize _ := .deny
  conditionsAwareAuthorize _ := .conditionsMap ⟨[denyIfFalse], [noOpinionErrors], [allowAlways]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => m.evaluate (strictInterpretation d)
    | x => x.failureDecision
  interpretation := fun (d : Bool) => some (strictInterpretation d)

theorem strictAuthorizer_lawful :
    Lawful (fun _ _ => True) strictFull (plainRefinements strictAuthorizer) strictAuthorizer := by
  refine lawful_of_plain _ strictFull strictAuthorizer ?_ ?_ ?_ ?_
    (selfEvaluationAgrees_of_evaluate_none _ (fun a m h c hc => by
      injection h with h
      subst h
      simp only [ConditionsMap.all, List.cons_append, List.nil_append, List.mem_cons, List.mem_nil_iff,
        or_false] at hc
      rcases hc with rfl | rfl | rfl <;> rfl)) ?_ ?_ ?_
  · intro a; rfl
  · intro a; rfl
  · intro a inner h; cases h
  · intro h; exact absurd rfl (h none _)
  · intro a d decision _ h; cases h
  · intro a d m _ h
    injection h with h
    subst h
    exact ⟨_, rfl, by cases d <;> rfl⟩
  · intro d f m h
    injection h with h
    subst h
    rfl

example : served strictAuthorizer none true = false := by decide

/-! ## An authorizer that never has an opinion -/

def noOpinionAuthorizer : Authorizer toyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .unconditional .noOpinion
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none

theorem noOpinionAuthorizer_lawful :
    Lawful (fun _ _ => True) (fun _ _ => Decision.noOpinion) (plainRefinements noOpinionAuthorizer)
      noOpinionAuthorizer := by
  refine lawful_of_plain _ _ noOpinionAuthorizer ?_ ?_ ?_ ?_
    (selfEvaluationAgrees_of_evaluate_none _ (fun a m h => by cases h)) ?_ ?_ ?_
  · intro a; rfl
  · intro a; rfl
  · intro a inner h; cases h
  · intro _ _; rfl
  · intro a d decision _ h; cases h; rfl
  · intro a d m _ h; cases h
  · intro d f m h; cases h

/-! ## Unions -/

def toyMember : UnionMember toyWorld :=
  ⟨"toy", toyAuthorizer, fun _ _ => True, toyFull, plainRefinements toyAuthorizer⟩
def strictMember : UnionMember toyWorld :=
  ⟨"strict", strictAuthorizer, fun _ _ => True, strictFull, plainRefinements strictAuthorizer⟩
def noOpinionMember : UnionMember toyWorld :=
  ⟨"no-opinion", noOpinionAuthorizer, fun _ _ => True, fun _ _ => .noOpinion,
    plainRefinements noOpinionAuthorizer⟩

/-- Two members. -/
def twoMembers : List (UnionMember toyWorld) := [toyMember, strictMember]

theorem twoMembers_lawful :
    Lawful (unionDomain twoMembers) (unionFull twoMembers) (unionRefinements twoMembers)
      (unionOfMembers twoMembers) := by
  refine union_lawful twoMembers (by decide) ?_
  intro m hm
  simp only [twoMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl
  · exact toyAuthorizer_lawful
  · exact strictAuthorizer_lawful

/-- Without the data the union returns a union decision; it admits exactly when the data bit is set. -/
example : ((unionOfMembers twoMembers).conditionsAwareAuthorize none).isUnconditional = false := by decide
example : served (unionOfMembers twoMembers) none true = true := by decide
example : served (unionOfMembers twoMembers) none false = false := by decide
example : unionFull twoMembers none false = .deny := by decide

theorem twoMembers_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    served (unionOfMembers twoMembers) a d = decide (unionFull twoMembers a d = .allow) :=
  union_enforcement_exact twoMembers (by decide) (by
    intro m hm
    simp only [twoMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl
    · exact toyAuthorizer_lawful
    · exact strictAuthorizer_lawful) a d hc ⟨trivial, trivial, trivial⟩

/-- Three members, the middle one conditional. -/
def threeMembers : List (UnionMember toyWorld) := [noOpinionMember, toyMember, strictMember]

theorem threeMembers_lawful :
    Lawful (unionDomain threeMembers) (unionFull threeMembers) (unionRefinements threeMembers)
      (unionOfMembers threeMembers) := by
  refine union_lawful threeMembers (by decide) ?_
  intro m hm
  simp only [threeMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl | rfl
  · exact noOpinionAuthorizer_lawful
  · exact toyAuthorizer_lawful
  · exact strictAuthorizer_lawful

example : served (unionOfMembers threeMembers) none true = true := by decide
example : served (unionOfMembers threeMembers) none false = false := by decide

/-- Evaluating the conditions that can evaluate themselves is safe for the union: `toy` has such a
condition, the other two members have none. Each member defines its own conditions, and the
function agrees with each member's interpretation (`unionOfPlain_partialEvaluationSafe`). -/
theorem threeMembers_selfEvaluationSafe :
    PartialEvaluationSafe (fun d c => c.selfEvaluate d) (unionRefinements threeMembers)
      (unionOfMembers threeMembers) := by
  refine unionOfPlain_partialEvaluationSafe threeMembers _ (by decide) ?_ ?_
  · intro m hm
    simp only [threeMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl | rfl
    · exact noOpinionAuthorizer_lawful.sound
    · exact toyAuthorizer_lawful.sound
    · exact strictAuthorizer_lawful.sound
  · intro m hm
    simp only [threeMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
    rcases hm with rfl | rfl | rfl
    · exact ⟨rfl, fun a inner h => (by cases h), fun a d m _ h => (by cases h),
        fun a d m f _ h => (by cases h)⟩
    · refine ⟨rfl, ?_, fun a d m _ _ => ⟨_, rfl⟩, toyAuthorizer_selfEvaluationAgrees⟩
      intro a inner h
      cases a with
      | none => cases h
      | some b => cases b <;> cases h
    · refine ⟨rfl, fun a inner h => (by cases h), fun a d m _ _ => ⟨_, rfl⟩, ?_⟩
      intro a d m f _ hcaa _ c hmem
      injection hcaa with hcaa
      subst hcaa
      left
      simp only [ConditionsMap.all, List.cons_append, List.nil_append, List.mem_cons, List.mem_nil_iff,
        or_false] at hmem
      rcases hmem with rfl | rfl | rfl <;> rfl

/-- So `Lawful` and the safe function together say what evaluating the partially evaluated
decision gives: the union's `full`. -/
theorem threeMembers_partialEvaluationExact (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    (∀ decision,
      ((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate (fun c => c.selfEvaluate d) =
        .unconditional decision → decision = unionFull threeMembers a d) ∧
    ((((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate
        (fun c => c.selfEvaluate d)).isUnconditional = false →
      (unionOfMembers threeMembers).evaluateConditions
        (((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate (fun c => c.selfEvaluate d)) d =
        unionFull threeMembers a d) :=
  partialEvaluation_exact (unionOfMembers threeMembers) (fun d c => c.selfEvaluate d) threeMembers_lawful
    threeMembers_selfEvaluationSafe a d hc ⟨trivial, trivial, trivial, trivial⟩

/-- And on every consistent request, also outside a domain, what partial evaluation leaves allows
only if the union's `full` allows. -/
theorem threeMembers_partialEvaluationAllowSound (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    (((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate (fun c => c.selfEvaluate d) =
        .unconditional .allow → unionFull threeMembers a d = .allow) ∧
    ((((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate
        (fun c => c.selfEvaluate d)).isUnconditional = false →
      (unionOfMembers threeMembers).evaluateConditions
        (((unionOfMembers threeMembers).conditionsAwareAuthorize a).partiallyEvaluate (fun c => c.selfEvaluate d)) d =
        .allow → unionFull threeMembers a d = .allow) :=
  partialEvaluation_allowSound (unionOfMembers threeMembers) (fun d c => c.selfEvaluate d)
    threeMembers_lawful.sound threeMembers_selfEvaluationSafe a d hc

/-- With the data bit set, partial evaluation of the union's decision leaves an unconditional
Allow: the `toy` child evaluates itself to Allow and the builder collapses the union. With the bit
unset the `strict` child stays conditional. -/
example : (((unionOfMembers threeMembers).conditionsAwareAuthorize none).partiallyEvaluate
    (fun c => c.selfEvaluate true)).foldDown = .allow := by decide
example : (((unionOfMembers threeMembers).conditionsAwareAuthorize none).partiallyEvaluate
    (fun c => c.selfEvaluate true)).isUnconditional = true := by decide
example : (((unionOfMembers threeMembers).conditionsAwareAuthorize none).partiallyEvaluate
    (fun c => c.selfEvaluate false)).isUnconditional = false := by decide

/-- A union as a member of another union. -/
def innerMember : UnionMember toyWorld :=
  ⟨"inner", unionOfMembers twoMembers, unionDomain twoMembers, unionFull twoMembers,
    unionRefinements twoMembers⟩

def nestedMembers : List (UnionMember toyWorld) := [noOpinionMember, innerMember]

theorem nestedMembers_lawful :
    Lawful (unionDomain nestedMembers) (unionFull nestedMembers) (unionRefinements nestedMembers)
      (unionOfMembers nestedMembers) := by
  refine union_lawful nestedMembers (by decide) ?_
  intro m hm
  simp only [nestedMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl
  · exact noOpinionAuthorizer_lawful
  · exact twoMembers_lawful

example : served (unionOfMembers nestedMembers) none true = true := by decide
example : served (unionOfMembers nestedMembers) none false = false := by decide

/-! ## A forwarding authorizer (a webhook without failures or serialization)

Its `conditionsAwareAuthorize` and `evaluateConditions` are the remote authorizer's, as through a
SubjectAccessReview and an AuthorizationConditionsReview. It is `Lawful` with the remote's `full`
and the remote's refinements, whatever shape the remote's decisions have. This holds by definition:
`forwarding remote` has the remote's four fields. It shows that the contract lets a webhook inherit
from its remote; a webhook with failures and serialization is a follow-up (FU-8). -/

def forwarding {W : World} (remote : Authorizer W) : Authorizer W where
  authorize := remote.authorize
  conditionsAwareAuthorize := remote.conditionsAwareAuthorize
  evaluateConditions := remote.evaluateConditions
  interpretation := remote.interpretation

theorem forwarding_lawful {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    {remote : Authorizer W} (h : Lawful Domain full refinements remote) :
    Lawful Domain full refinements (forwarding remote) := h

/-- In front of a union it returns union decisions, and it can be a member of a local union. -/
def forwardingMember : UnionMember toyWorld :=
  ⟨"webhook", forwarding (unionOfMembers twoMembers), unionDomain twoMembers, unionFull twoMembers,
    unionRefinements twoMembers⟩

theorem forwardingMembers_lawful :
    Lawful (unionDomain [forwardingMember, noOpinionMember]) (unionFull [forwardingMember, noOpinionMember])
      (unionRefinements [forwardingMember, noOpinionMember])
      (unionOfMembers [forwardingMember, noOpinionMember]) := by
  refine union_lawful _ (by decide) ?_
  intro m hm
  simp only [List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl
  · exact forwarding_lawful twoMembers_lawful
  · exact noOpinionAuthorizer_lawful

example : served (unionOfMembers [forwardingMember, noOpinionMember]) none true = true := by decide

/-! ## Two members that read the same condition differently -/

def check : Condition Bool := { id := "example.com/check" }

/-- Reads `check` as "the data bit is set". -/
def setAuthorizer : Authorizer toyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .conditionsMap ⟨[], [], [check]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => m.evaluate (fun _ => if d then .true else .false)
    | x => x.failureDecision
  interpretation := fun (d : Bool) => some (fun _ => if d then .true else .false)

/-- Reads the same `check` as "the data bit is not set". -/
def unsetAuthorizer : Authorizer toyWorld where
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .conditionsMap ⟨[], [], [check]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => m.evaluate (fun _ => if d then .false else .true)
    | x => x.failureDecision
  interpretation := fun (d : Bool) => some (fun _ => if d then .false else .true)

def setFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .allow else .noOpinion
def unsetFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .noOpinion else .allow

theorem setAuthorizer_lawful :
    Lawful (fun _ _ => True) setFull (plainRefinements setAuthorizer) setAuthorizer := by
  refine lawful_of_plain _ setFull setAuthorizer ?_ ?_ ?_ ?_
    (selfEvaluationAgrees_of_evaluate_none _ (fun a m h c hc => by
      injection h with h
      subst h
      simp only [ConditionsMap.all, List.nil_append, List.mem_cons, List.mem_nil_iff, or_false] at hc
      subst hc
      rfl)) ?_ ?_ ?_
  · intro a; rfl
  · intro a; rfl
  · intro a inner h; cases h
  · intro h; exact absurd rfl (h none _)
  · intro a d decision _ h; cases h
  · intro a d m _ h
    injection h with h
    subst h
    exact ⟨_, rfl, by cases d <;> rfl⟩
  · intro d f m h
    injection h with h
    subst h
    rfl

theorem unsetAuthorizer_lawful :
    Lawful (fun _ _ => True) unsetFull (plainRefinements unsetAuthorizer) unsetAuthorizer := by
  refine lawful_of_plain _ unsetFull unsetAuthorizer ?_ ?_ ?_ ?_
    (selfEvaluationAgrees_of_evaluate_none _ (fun a m h c hc => by
      injection h with h
      subst h
      simp only [ConditionsMap.all, List.nil_append, List.mem_cons, List.mem_nil_iff, or_false] at hc
      subst hc
      rfl)) ?_ ?_ ?_
  · intro a; rfl
  · intro a; rfl
  · intro a inner h; cases h
  · intro h; exact absurd rfl (h none _)
  · intro a d decision _ h; cases h
  · intro a d m _ h
    injection h with h
    subst h
    exact ⟨_, rfl, by cases d <;> rfl⟩
  · intro d f m h
    injection h with h
    subst h
    rfl

def differingMembers : List (UnionMember toyWorld) :=
  [⟨"set", setAuthorizer, fun _ _ => True, setFull, plainRefinements setAuthorizer⟩,
   ⟨"unset", unsetAuthorizer, fun _ _ => True, unsetFull, plainRefinements unsetAuthorizer⟩]

theorem differingMembers_lawful :
    Lawful (unionDomain differingMembers) (unionFull differingMembers) (unionRefinements differingMembers)
      (unionOfMembers differingMembers) := by
  refine union_lawful differingMembers (by decide) ?_
  intro m hm
  simp only [differingMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl
  · exact setAuthorizer_lawful
  · exact unsetAuthorizer_lawful

/-- The union holds the same condition twice, once per member, and each child is evaluated by its
own member: one of the two always allows. -/
example : served (unionOfMembers differingMembers) none true = true := by decide
example : served (unionOfMembers differingMembers) none false = true := by decide

/-! ## The union clamps a member that answers anything -/

/-- A member that answers Allow to everything. It is not `Sound` for any sensible `full`. -/
def allowEverythingAuthorizer : Authorizer toyWorld where
  authorize _ := .allow
  conditionsAwareAuthorize _ := .unconditional .allow
  evaluateConditions _ _ := .allow
  interpretation _ := none

/-- A child that can only deny or give NoOpinion. -/
def denyOnlyChild : ConditionsAwareDecision Bool := .conditionsMap ⟨[denyIfFalse], [], []⟩

/-- The union does not pass that member's Allow on: the child comes out as its failure decision,
Deny, which is one of the possible decisions (`union_evaluateConditions_clamped`). -/
example : (union [⟨"anything", allowEverythingAuthorizer⟩]).evaluateConditions
    (.union [("anything", denyOnlyChild)]) true = .deny := by decide
example : (ConditionsAwareDecision.union [("anything", denyOnlyChild)]).possibleDecisions.has
    ((union [⟨"anything", allowEverythingAuthorizer⟩]).evaluateConditions
      (.union [("anything", denyOnlyChild)]) true) = true :=
  union_evaluateConditions_clamped [⟨"anything", allowEverythingAuthorizer⟩] true [("anything", denyOnlyChild)]
    (by
      intro child hchild
      simp only [List.mem_cons, List.mem_nil_iff, or_false] at hchild
      subst hchild
      decide)

/-! ## Sound on every request, exact only on a domain -/

/-- Like `toyAuthorizer` when it knows the data bit. When it does not, it fails closed with an
unconditional NoOpinion instead of returning a condition, as a webhook does when the remote call
fails. -/
def failsClosedAuthorizer : Authorizer toyWorld where
  authorize a := match a with
    | some true => .allow
    | _ => .noOpinion
  conditionsAwareAuthorize a := match a with
    | some true => .unconditional .allow
    | _ => .unconditional .noOpinion
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none

/-- It is `Lawful` for `toyFull` on the requests where it knows the data bit (a domain that is not
everything), and therefore `Sound` on every consistent request, also where it fails closed. -/
theorem failsClosedAuthorizer_lawful :
    Lawful (fun a _ => a ≠ none) toyFull (plainRefinements failsClosedAuthorizer) failsClosedAuthorizer := by
  have hdata : ∀ (b d : Bool), toyWorld.Consistent (some b) d → b = d := by
    intro b d hc
    rcases hc with hc | hc
    · cases hc
    · exact Option.some.inj hc
  have hnotMap : ∀ a m, failsClosedAuthorizer.conditionsAwareAuthorize a ≠ .conditionsMap m := by
    intro a m h
    cases a with
    | none => cases h
    | some b => cases b <;> cases h
  refine lawful_of_plain_on _ toyFull failsClosedAuthorizer ?_ ?_ ?_
    (selfEvaluationAgrees_of_evaluate_none _ (fun a m h => absurd h (hnotMap a m))) ?_ ?_ ?_ ?_ ?_ ?_ ?_ ?_
  · intro a
    cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro a inner h
    cases a with
    | none => cases h
    | some b => cases b <;> cases h
  · intro _ _; rfl
  · intro a
    cases a with
    | none => decide
    | some b => cases b <;> decide
  · intro a d decision hc h
    cases a with
    | none => cases h; cases d <;> decide
    | some b =>
      have hd := hdata b d hc
      subst hd
      cases b <;> cases h <;> decide
  · intro a d m _ h; exact absurd h (hnotMap a m)
  · intro a d m _ _ _ h; exact absurd h (hnotMap a m)
  · intro a d _ _
    cases a with
    | none => rfl
    | some b => cases b <;> rfl
  · intro a d decision hc hD h
    cases a with
    | none => exact absurd rfl hD
    | some b =>
      have hd := hdata b d hc
      subst hd
      cases b <;> cases h <;> rfl
  · intro a d m _ _ _ h; exact absurd h (hnotMap a m)
  · intro a d m _ _ _ _ h; exact absurd h (hnotMap a m)

/-- It is not exact outside that domain, whatever refinements it is judged with: without the data
bit it answers NoOpinion where `toyFull` allows. So `Sound` is the weaker predicate. -/
theorem failsClosedAuthorizer_not_lawful_everywhere (refinements : Refinements toyWorld) :
    ¬ Lawful (fun _ _ => True) toyFull refinements failsClosedAuthorizer := by
  intro h
  have hissued := h.sound.issued none true (Or.inl rfl)
  exact absurd (h.exactUnconditional none true (Or.inl rfl) trivial .noOpinion hissued) (by decide)


/-! ## Exact on a domain, fails closed outside it, with a map that has a Deny and an Allow condition -/

/-- Attributes carry nothing. The data is a pair: whether the remote answer arrived (`fst`) and a
bit the conditions are about (`snd`). Every request is consistent. -/
abbrev remoteWorld : World where
  Attributes := Unit
  ConditionsData := Bool × Bool
  Consistent _ _ := True

def denyIfBitUnset : Condition (Bool × Bool) := { id := "example.com/deny-if-bit-unset" }
def allowAlwaysRemote : Condition (Bool × Bool) := { id := "example.com/allow-always" }

/-- What the authorizer means by its conditions: the Allow condition is true, the Deny condition is
true when the bit is not set. -/
def remoteInterpretation (d : Bool × Bool) (c : Condition (Bool × Bool)) : BooleanOrError :=
  if c.id = "example.com/allow-always" then .true else if d.2 then .false else .true

/-- Allow when the bit is set, otherwise Deny. -/
def remoteFull : remoteWorld.Attributes → remoteWorld.ConditionsData → Decision :=
  fun _ d => if d.2 then .allow else .deny

/-- Issues a map with a Deny and an Allow condition. It evaluates the map when the remote answer
arrived, and fails closed (the failure decision of the map, Deny) when it did not. -/
def remoteAuthorizer : Authorizer remoteWorld where
  authorize _ := .deny
  conditionsAwareAuthorize _ := .conditionsMap ⟨[denyIfBitUnset], [], [allowAlwaysRemote]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => if d.1 then m.evaluate (remoteInterpretation d) else m.failureDecision
    | x => x.failureDecision
  interpretation d := some (remoteInterpretation d)

/-- The failure decision of a map is no more permissive than what it evaluates to. -/
theorem failureDecision_rank_le_evaluate {ConditionsData : Type} (m : ConditionsMap ConditionsData)
    (f : Condition ConditionsData → BooleanOrError) : m.failureDecision.rank ≤ (m.evaluate f).rank := by
  have h := ConditionsMap.evaluate_mem_possibleDecisions f m
  unfold ConditionsMap.failureDecision
  cases hd : m.possibleDecisions.deny
  · cases he : m.evaluate f <;> simp_all [DecisionSet.has, Decision.rank]
  · simp [Decision.rank]

theorem remoteAuthorizer_evaluateConditions (m : ConditionsMap (Bool × Bool)) (d : Bool × Bool) :
    remoteAuthorizer.evaluateConditions (.conditionsMap m) d =
      if d.1 = true then m.evaluate (remoteInterpretation d) else m.failureDecision := rfl

/-- `Lawful` where the remote answer arrived, and so `Sound` everywhere. -/
theorem remoteAuthorizer_lawful :
    Lawful (fun _ (d : Bool × Bool) => d.1 = true) remoteFull (plainRefinements remoteAuthorizer)
      remoteAuthorizer := by
  refine lawful_of_plain_on _ remoteFull remoteAuthorizer (fun _ => rfl) (fun _ _ h => by cases h)
    (fun h => absurd rfl (h () ⟨[denyIfBitUnset], [], [allowAlwaysRemote]⟩)) ?_ ?_
    (fun _ _ _ _ h => by cases h) ?_ ?_ ?_ (fun _ _ _ _ _ h => by cases h) ?_ ?_
  · exact selfEvaluationAgrees_of_evaluate_none _ (fun a m h c hc => by
      injection h with h
      subst h
      simp only [ConditionsMap.all, List.cons_append, List.nil_append, List.mem_cons, List.mem_nil_iff,
        or_false] at hc
      rcases hc with rfl | rfl <;> rfl)
  · intro a
    cases a
    exact ⟨by decide, fun _ => rfl⟩
  · intro a d m _ h
    injection h with h
    subst h
    cases a
    exact ⟨_, rfl, by rcases d with ⟨b, c⟩; cases b <;> cases c <;> decide⟩
  · intro a d m f refined _ h hf hr
    injection hf with hf
    subst hf
    injection h with h
    subst h
    rw [remoteAuthorizer_evaluateConditions]
    split
    · exact Nat.le_refl _
    · exact failureDecision_rank_le_evaluate refined _
  · intro a d _ _
    cases a
    rfl
  · intro a d m f _ _ h hf
    injection hf with hf
    subst hf
    injection h with h
    subst h
    cases a
    rcases d with ⟨b, c⟩
    cases c <;> rfl
  · intro a d m f refined _ hD h hf hr
    injection hf with hf
    subst hf
    rw [remoteAuthorizer_evaluateConditions]
    simp [hD]

/-- It is not exact for requests where the remote answer did not arrive: `remoteFull` allows when
the bit is set, and the authorizer returns the failure decision of the map, Deny. -/
theorem remoteAuthorizer_not_lawful_everywhere :
    ¬ Lawful (fun _ _ => True) remoteFull (plainRefinements remoteAuthorizer) remoteAuthorizer := by
  intro h
  have hissued := h.sound.issued () (false, true) trivial
  have := h.exactEvaluate () (false, true) trivial trivial _ hissued rfl
  exact absurd this (by decide)


/-! ## A union with members that do not understand conditions -/

/-- Never has an opinion. -/
def unawareNoOpinion : Authorizer toyWorld := unaware fun _ => .noOpinion
/-- Denies when the data bit is known to be unset. -/
def unawareDeny : Authorizer toyWorld := unaware fun a => if a = some false then .deny else .noOpinion

def unawareNoOpinionMember : UnionMember toyWorld :=
  ⟨"unaware-no-opinion", unawareNoOpinion, fun _ _ => True, fun _ _ => .noOpinion,
    plainRefinements unawareNoOpinion⟩
def unawareDenyMember : UnionMember toyWorld :=
  ⟨"unaware-deny", unawareDeny, fun _ _ => True, fun a _ => if a = some false then .deny else .noOpinion,
    plainRefinements unawareDeny⟩

/-- An unaware member, the conditional `toy` member, and another unaware member. -/
def unawareMembers : List (UnionMember toyWorld) := [unawareNoOpinionMember, toyMember, unawareDenyMember]

theorem unawareMembers_lawful :
    Lawful (unionDomain unawareMembers) (unionFull unawareMembers) (unionRefinements unawareMembers)
      (unionOfMembers unawareMembers) := by
  refine union_lawful unawareMembers (by decide) ?_
  intro m hm
  simp only [unawareMembers, List.mem_cons, List.mem_nil_iff, or_false] at hm
  rcases hm with rfl | rfl | rfl
  · exact lawful_of_unaware _
  · exact toyAuthorizer_lawful
  · exact lawful_of_unaware _

example : ((unionOfMembers unawareMembers).conditionsAwareAuthorize none).isUnconditional = false := by decide
example : served (unionOfMembers unawareMembers) none true = true := by decide
example : served (unionOfMembers unawareMembers) none false = false := by decide
example : served (unionOfMembers unawareMembers) (some true) true = true := by decide
example : served (unionOfMembers unawareMembers) (some false) false = false := by decide
example : unionFull unawareMembers (some false) false = .deny := by decide
/-! ### partial evaluation of a nested union decision -/

/-- A condition with only an identifier. -/
def conditionWithId (id : String) : Condition Unit := { id }

/-- A map with a condition of every effect. -/
def mapOfEveryEffect : ConditionsMap Unit :=
  ⟨[conditionWithId "d"], [conditionWithId "n"], [conditionWithId "a"]⟩

/-- A union with a union child: the inner union holds a map of every effect and an Allow map, the
outer union a conditional Allow map after it. Well-formed, with valid names. -/
def nestedDecision : ConditionsAwareDecision Unit :=
  .union [("first", .union [("x", .conditionsMap mapOfEveryEffect),
                            ("y", .conditionsMap ⟨[], [], [conditionWithId "a2"]⟩)]),
          ("second", .conditionsMap ⟨[], [], [conditionWithId "a3"]⟩)]

example : nestedDecision.wellFormed = true := by decide
example : nestedDecision.good = true := by decide

/-- Condition `d` is false, the others cannot be decided: the Deny condition is gone. -/
def denyConditionFalse (c : Condition Unit) : ConditionEvaluationResult :=
  if c.id = "d" then .false else .unevaluatable

/-- Every possible decision before: Allow, Deny and NoOpinion. -/
example : nestedDecision.possibleDecisions = ⟨true, true, true⟩ := by decide
/-- After: Deny is no longer possible, and the result is still a conditional decision. -/
example : (nestedDecision.partiallyEvaluate denyConditionFalse).possibleDecisions = ⟨true, false, true⟩ := by decide
example : (nestedDecision.partiallyEvaluate denyConditionFalse).isUnconditional = false := by decide
example : (nestedDecision.partiallyEvaluate denyConditionFalse).good = true := by decide

/-- P-25 on it. -/
example : ∀ decision, (nestedDecision.partiallyEvaluate denyConditionFalse).possibleDecisions.has decision = true →
    nestedDecision.possibleDecisions.has decision = true :=
  ConditionsAwareDecision.partiallyEvaluate_possibleDecisions denyConditionFalse nestedDecision (by decide)

/-- P-31 on it, and a decide check that the second pass changes nothing. -/
example : (nestedDecision.partiallyEvaluate denyConditionFalse).partiallyEvaluate denyConditionFalse =
    nestedDecision.partiallyEvaluate denyConditionFalse :=
  ConditionsAwareDecision.partiallyEvaluate_idempotent denyConditionFalse nestedDecision
example : ((nestedDecision.partiallyEvaluate denyConditionFalse).partiallyEvaluate denyConditionFalse).possibleDecisions
    = (nestedDecision.partiallyEvaluate denyConditionFalse).possibleDecisions := by decide

/-- P-28: a function that answers true or false for every condition (here: only `a` holds). Nothing
stays conditional, and the first child decides: the nested decision is an unconditional Allow. -/
def onlyAllowConditionHolds (c : Condition Unit) : BooleanOrError :=
  if c.id = "a" then .true else .false

example : (nestedDecision.partiallyEvaluate
    (fun c => (onlyAllowConditionHolds c).toConditionEvaluationResult)).isUnconditional = true :=
  ConditionsAwareDecision.partiallyEvaluate_booleanOrError onlyAllowConditionHolds nestedDecision
example : (nestedDecision.partiallyEvaluate
    (fun c => (onlyAllowConditionHolds c).toConditionEvaluationResult)).foldDown = .allow := by decide
/-- Possible decisions before (all three) and after (only Allow). -/
example : (nestedDecision.partiallyEvaluate
    (fun c => (onlyAllowConditionHolds c).toConditionEvaluationResult)).possibleDecisions =
    ⟨true, false, false⟩ := by decide

end K8sAuthz.Examples
