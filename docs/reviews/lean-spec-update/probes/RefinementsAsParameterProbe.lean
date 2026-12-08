/-! Probe (F-14): flat authorizer record, interpretation is an `Option`, `none` for a union.
The union proves the SAME predicate as every authorizer, from its members' predicates.
What makes that statable: the predicate takes, next to `full`, the set of refined decisions the
authorizer must evaluate correctly. The union theorem composes it from the members', as it
already composes `full`. No `Interpretation` type, no `List String`, authorizer stays a record.

Simplified union: two members, no truncation, no collapse to unconditional, no clamp, routing by
position. Lean core only. -/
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

def ConditionsAwareDecision.isUnconditional {ConditionsData : Type} : ConditionsAwareDecision ConditionsData → Bool
  | .unconditional _ => true | _ => false

def ConditionsMap.evaluate {ConditionsData : Type} (f : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData) : Decision :=
  if m.denyConditions.any (fun c => (f c).isTrue || (f c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (f c).isTrue || (f c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (f c).isTrue) then .allow
  else .noOpinion

/-- `m'` is a correct partial evaluation of `m` under `f`: nothing added, same outcome -/
def ConditionsMap.Refines {ConditionsData : Type} (f : Condition ConditionsData → BooleanOrError)
    (m' m : ConditionsMap ConditionsData) : Prop :=
  m'.denyConditions.Sublist m.denyConditions ∧ m'.noOpinionConditions.Sublist m.noOpinionConditions ∧
  m'.allowConditions.Sublist m.allowConditions ∧ m'.evaluate f = m.evaluate f

def firstNonNoOpinion (x y : Decision) : Decision := if x = .noOpinion then y else x

structure World where
  Attributes : Type
  ConditionsData : Type
  Consistent : Attributes → ConditionsData → Prop

/-- flat record: the three Go methods and the user's optional interpretation -/
structure Authorizer (W : World) where
  authorize : W.Attributes → Decision
  conditionsAwareAuthorize : W.Attributes → ConditionsAwareDecision W.ConditionsData
  evaluateConditions : ConditionsAwareDecision W.ConditionsData → W.ConditionsData → Decision
  interpretation : W.ConditionsData → Option (Condition W.ConditionsData → BooleanOrError)

/-- the refined forms of its own decision that an authorizer has to evaluate correctly -/
abbrev Refinements (W : World) :=
  W.Attributes → W.ConditionsData → ConditionsAwareDecision W.ConditionsData → Prop

variable {W : World}

/-- the evaluation core of `Lawful`, with `refinements` a parameter like `full` -/
structure Exact (full : W.Attributes → W.ConditionsData → Decision) (refinements : Refinements W)
    (A : Authorizer W) : Prop where
  issued : ∀ a d, W.Consistent a d → refinements a d (A.conditionsAwareAuthorize a)
  unconditional : ∀ a d, W.Consistent a d → ∀ y, refinements a d (.unconditional y) → y = full a d
  evaluate : ∀ a d, W.Consistent a d → ∀ x, refinements a d x → x.isUnconditional = false →
    A.evaluateConditions x d = full a d

/-- a plain authorizer's refinements come from its interpretation, and only for a ConditionsMap:
the user's guard. A union decision from a plain authorizer has none. -/
def plainRefinements (A : Authorizer W) : Refinements W := fun a d x =>
  match A.conditionsAwareAuthorize a with
  | .unconditional y => x = .unconditional y
  | .conditionsMap m => match A.interpretation d with
    | some f => x = .unconditional (m.evaluate f) ∨ ∃ m', x = .conditionsMap m' ∧ m'.Refines f m
    | none => False
  | .union _ => False

/-- recipe for a plain authorizer: say what `full` is on each shape, and evaluate maps with the
interpretation -/
theorem exact_of_plain (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W)
    (hu : ∀ a d y, W.Consistent a d → A.conditionsAwareAuthorize a = .unconditional y → full a d = y)
    (hm : ∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      ∃ f, A.interpretation d = some f ∧ full a d = m.evaluate f)
    (hn : ∀ a l, A.conditionsAwareAuthorize a ≠ .union l)
    (he : ∀ d f m', A.interpretation d = some f → A.evaluateConditions (.conditionsMap m') d = m'.evaluate f) :
    Exact full (plainRefinements A) A where
  issued a d hc := by
    unfold plainRefinements
    cases h : A.conditionsAwareAuthorize a with
    | unconditional y => simp
    | conditionsMap m =>
      obtain ⟨f, hf, _⟩ := hm a d m hc h
      simp only [hf]
      exact Or.inr ⟨m, rfl, List.Sublist.refl _, List.Sublist.refl _, List.Sublist.refl _, rfl⟩
    | union l => exact absurd h (hn a l)
  unconditional a d hc y hx := by
    unfold plainRefinements at hx
    cases h : A.conditionsAwareAuthorize a with
    | unconditional z =>
      rw [h] at hx
      have : y = z := by simpa using hx
      rw [this, hu a d z hc h]
    | conditionsMap m =>
      obtain ⟨f, hf, hfull⟩ := hm a d m hc h
      rw [h] at hx
      simp only [hf] at hx
      rcases hx with hx | ⟨m', hx, _⟩
      · have : y = m.evaluate f := by simpa using hx
        rw [this, hfull]
      · cases hx
    | union l => exact absurd h (hn a l)
  evaluate a d hc x hx hux := by
    unfold plainRefinements at hx
    cases h : A.conditionsAwareAuthorize a with
    | unconditional z => rw [h] at hx; simp only at hx; subst hx; simp [ConditionsAwareDecision.isUnconditional] at hux
    | conditionsMap m =>
      obtain ⟨f, hf, hfull⟩ := hm a d m hc h
      rw [h] at hx
      simp only [hf] at hx
      rcases hx with hx | ⟨m', hx, hr⟩
      · subst hx; simp [ConditionsAwareDecision.isUnconditional] at hux
      · subst hx; rw [he d f m' hf, hr.2.2.2, hfull]
    | union l => exact absurd h (hn a l)

/-! ### the union: flat record, interpretation `none` -/

def evaluateChild (A : Authorizer W) (c : ConditionsAwareDecision W.ConditionsData) (d : W.ConditionsData) : Decision :=
  match c with
  | .unconditional y => y
  | c => A.evaluateConditions c d

def unionOfTwo (nameA nameB : String) (A B : Authorizer W) : Authorizer W where
  authorize a := firstNonNoOpinion (A.authorize a) (B.authorize a)
  conditionsAwareAuthorize a := .union [(nameA, A.conditionsAwareAuthorize a), (nameB, B.conditionsAwareAuthorize a)]
  evaluateConditions x d := match x with
    | .union [(_, cA), (_, cB)] => firstNonNoOpinion (evaluateChild A cA d) (evaluateChild B cB d)
    | _ => .noOpinion
  interpretation _ := none                  -- the guard: a union issues no ConditionsMap of its own

/-- the union's refinements, composed from the members': each child is a refinement its own
member accepts -/
def unionRefinements (nameA nameB : String) (refinementsA refinementsB : Refinements W) : Refinements W :=
  fun a d x => ∃ cA cB, x = .union [(nameA, cA), (nameB, cB)] ∧ refinementsA a d cA ∧ refinementsB a d cB

theorem evaluateChild_exact {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    {A : Authorizer W} (h : Exact full refinements A) (a : W.Attributes) (d : W.ConditionsData)
    (hc : W.Consistent a d) (c : ConditionsAwareDecision W.ConditionsData) (hr : refinements a d c) :
    evaluateChild A c d = full a d := by
  cases c with
  | unconditional y => exact h.unconditional a d hc y hr
  | conditionsMap m => exact h.evaluate a d hc _ hr rfl
  | union l => exact h.evaluate a d hc _ hr rfl

/-- **the union satisfies the same predicate, using only its members' predicates** -/
theorem unionOfTwo_exact {fullA fullB : W.Attributes → W.ConditionsData → Decision}
    {refinementsA refinementsB : Refinements W} {A B : Authorizer W} (nameA nameB : String)
    (hA : Exact fullA refinementsA A) (hB : Exact fullB refinementsB B) :
    Exact (fun a d => firstNonNoOpinion (fullA a d) (fullB a d))
      (unionRefinements nameA nameB refinementsA refinementsB) (unionOfTwo nameA nameB A B) where
  issued a d hc := ⟨_, _, rfl, hA.issued a d hc, hB.issued a d hc⟩
  unconditional a d hc y hx := by
    obtain ⟨cA, cB, hx, _, _⟩ := hx
    cases hx
  evaluate a d hc x hx _ := by
    obtain ⟨cA, cB, rfl, hrA, hrB⟩ := hx
    show firstNonNoOpinion (evaluateChild A cA d) (evaluateChild B cB d) = _
    rw [evaluateChild_exact hA a d hc cA hrA, evaluateChild_exact hB a d hc cB hrB]

/-- unions nest: a union is a member like any other -/
example {fA fB fC : W.Attributes → W.ConditionsData → Decision} {rA rB rC : Refinements W}
    {A B C : Authorizer W} (hA : Exact fA rA A) (hB : Exact fB rB B) (hC : Exact fC rC C) :
    Exact (fun a d => firstNonNoOpinion (firstNonNoOpinion (fA a d) (fB a d)) (fC a d))
      (unionRefinements "inner" "c" (unionRefinements "a" "b" rA rB) rC)
      (unionOfTwo "inner" "c" (unionOfTwo "a" "b" A B) C) :=
  unionOfTwo_exact "inner" "c" (unionOfTwo_exact "a" "b" hA hB) hC

/-! ### a webhook in front of another authorizer (F-15)

The webhook's `conditionsAwareAuthorize` is the remote authorizer's, reached through a
SubjectAccessReview, and its `evaluateConditions` is the remote's, reached through an
AuthorizationConditionsReview. Modelled here without failures and without serialization. -/

def webhook (remote : Authorizer W) : Authorizer W where
  authorize a := remote.authorize a
  conditionsAwareAuthorize a := remote.conditionsAwareAuthorize a      -- SubjectAccessReview
  evaluateConditions x d := remote.evaluateConditions x d             -- AuthorizationConditionsReview
  interpretation d := remote.interpretation d

/-- the webhook satisfies the predicate with the remote's `full` and the remote's refinements,
whatever shape the remote's decisions have -/
theorem webhook_exact {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    {remote : Authorizer W} (h : Exact full refinements remote) : Exact full refinements (webhook remote) :=
  ⟨h.issued, h.unconditional, h.evaluate⟩

/-- a webhook in front of a remote union returns union decisions and is inside the predicate -/
example {fA fB : W.Attributes → W.ConditionsData → Decision} {rA rB : Refinements W} {A B : Authorizer W}
    (hA : Exact fA rA A) (hB : Exact fB rB B) :
    Exact (fun a d => firstNonNoOpinion (fA a d) (fB a d)) (unionRefinements "a" "b" rA rB)
      (webhook (unionOfTwo "a" "b" A B)) :=
  webhook_exact (unionOfTwo_exact "a" "b" hA hB)

/-- and it can itself be a member of a local union -/
example {fA fB fC : W.Attributes → W.ConditionsData → Decision} {rA rB rC : Refinements W}
    {A B C : Authorizer W} (hA : Exact fA rA A) (hB : Exact fB rB B) (hC : Exact fC rC C) :
    Exact (fun a d => firstNonNoOpinion (firstNonNoOpinion (fA a d) (fB a d)) (fC a d))
      (unionRefinements "webhook" "c" (unionRefinements "a" "b" rA rB) rC)
      (unionOfTwo "webhook" "c" (webhook (unionOfTwo "a" "b" A B)) C) :=
  unionOfTwo_exact "webhook" "c" (webhook_exact (unionOfTwo_exact "a" "b" hA hB)) hC

#print axioms webhook_exact

#print axioms exact_of_plain
#print axioms unionOfTwo_exact
end Probe
