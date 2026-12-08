import K8sAuthz.Legacy.Negative

/-!
# `K8sAuthz.Legacy.Examples`: non-vacuity (A-8)

Compiled instances of `Lawful`, `Guarded`, chains and enforcement. `alwaysNoOpinionAuthorizer` (always `NoOpinion`,
from `Negative.lean`) is `Lawful` and `Guarded` although it is not (plan `Lawful` and plan
`Guarded`) (`alwaysNoOpinionAuthorizer_not_both`). `toyAuthorizer` is a conditional toy over `ConditionsData = Bool` whose `Consistent` is
neither empty nor total.
-/

namespace K8sAuthz

/-- An authorizer whose decision is always the unconditional `f a` is `Lawful` for any domain,
whatever its `evaluateConditions` does (conditional refinements of an unconditional decision do not exist). -/
theorem lawful_of_unconditional {ConditionsMap : Type} {W : World ConditionsMap} (A : Authorizer W) (f : W.Attributes → Decision)
    (hc : ∀ a, A.conditionsAwareAuthorize a = .unconditional (f a)) (ha : ∀ a, A.authorize a = f a)
    (Domain : W.Attributes → W.ConditionsData → Prop) (full : W.Attributes → W.ConditionsData → Decision)
    (hf : ∀ a d, W.Consistent a d → full a d = f a) : Lawful Domain full A := by
  have hr : ∀ a d x, Refines (W.truth d) x (A.conditionsAwareAuthorize a) → isUnconditional x = false → False := by
    intro a d x hr hx
    have := steps_unconditional (d := f a) (by simpa [Refines, hc a] using hr)
    subst this; simp [isUnconditional] at hx
  refine ⟨⟨fun a => by simp [hc a, good, wellFormed, isUnconditional], fun a => ?_, ?_, ?_, ?_, ?_⟩, ?_, ?_, ?_⟩
  · simp only [hc a, ha a, foldDown]
    exact ⟨Nat.le_refl _, id⟩
  · intro a d c h; rw [hf a d c]; simpa [hc a, referenceSemantics] using h
  · intro a d c x hx h; exact (hr a d x h hx).elim
  · intro a d c h; simp [hf a d c, hc a, referenceSemantics] at h ⊢; exact h
  · intro a d c x hx h; exact (hr a d x h hx).elim
  · intro a d c _; simp [ha a, hc a, foldDown]
  · intro a d c _; simp [hf a d c, hc a, referenceSemantics]
  · intro a d c _ x hx h; exact (hr a d x h hx).elim

theorem alwaysNoOpinionAuthorizer_lawful : Lawful (fun _ _ => True) alwaysNoOpinionFull alwaysNoOpinionAuthorizer :=
  lawful_of_unconditional alwaysNoOpinionAuthorizer (fun _ => .noOpinion) (fun _ => rfl) (fun _ => rfl) _ _ (fun _ _ _ => rfl)

theorem alwaysNoOpinionAuthorizer_guarded : Guarded (guard alwaysNoOpinionAuthorizer) := guard_guarded alwaysNoOpinionAuthorizer

/-- the toy conditional authorizer: attributes `none` (unknown) or `some b`, data `b : Bool`. -/
def toyWorld : World Nat where
  Attributes := Option Bool
  ConditionsData := Bool
  Consistent a d := a = none ∨ a = some d
  truth := fun (d : Bool) _ => if d then .allow else .noOpinion

def toyFull : toyWorld.Attributes → toyWorld.ConditionsData → Decision := fun _ (d : Bool) => if d then .allow else .noOpinion

def toyAuthorizer : Authorizer toyWorld where
  name := "toy"
  authorize a := match a with | some true => .allow | _ => .noOpinion
  conditionsAwareAuthorize a := match a with
    | some true => .unconditional .allow
    | some false => .unconditional .noOpinion
    | none => .conditionsMap false true 7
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

theorem toyAuthorizer_guarded : Guarded (guard toyAuthorizer) := guard_guarded toyAuthorizer

theorem toyAuthorizer_guard_lawful : Lawful (fun _ _ => True) toyFull (guard toyAuthorizer) := guard_lawful toyAuthorizer toyAuthorizer_lawful

/-- `Consistent` is neither empty nor total, and `Attributes` knows less than `ConditionsData`. -/
theorem toyWorld_consistent_nontrivial :
    toyWorld.Consistent none true ∧ toyWorld.Consistent (some true) true ∧ ¬ toyWorld.Consistent (some true) false := by
  refine ⟨Or.inl rfl, Or.inr rfl, ?_⟩
  intro h; rcases h with h | h <;> simp at h

/-- A2 has a genuinely conditional decision and the exact enforcement theorem says it admits
iff the data is `true`. -/
example : served toyAuthorizer none true = true := by decide
example : served toyAuthorizer none false = false := by decide

theorem toyAuthorizer_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    served toyAuthorizer a d = decide (toyFull a d = .allow) :=
  enforcement_exact toyAuthorizer toyAuthorizer_lawful a d hc trivial

/-- a second member with a different name -/
def toySecondAuthorizer : Authorizer toyWorld := { toyAuthorizer with name := "toy2" }

theorem toySecondAuthorizer_lawful : Lawful (fun _ _ => True) toyFull toySecondAuthorizer := toyAuthorizer_lawful.rename "toy2"

theorem names_toyAuthorizer_toySecondAuthorizer : namesAreValid toyAuthorizer toySecondAuthorizer = true := by decide

/-- A-1 and A-4 on a concrete chain: the chain of two lawful members is lawful, and the
enforcer admits it exactly when `full` allows. -/
theorem chain_toyAuthorizer_lawful : Lawful (fun a d => True ∧ True) (chainFull toyFull toyFull) (chainOfTwo toyAuthorizer toySecondAuthorizer) :=
  chain_lawful toyAuthorizer toySecondAuthorizer toyAuthorizer_lawful toySecondAuthorizer_lawful names_toyAuthorizer_toySecondAuthorizer

theorem chain_toyAuthorizer_enforcement (a : Option Bool) (d : Bool) (hc : toyWorld.Consistent a d) :
    served (chainOfTwo toyAuthorizer toySecondAuthorizer) a d = decide (chainFull toyFull toyFull a d = .allow) :=
  chain_enforcement_exact toyAuthorizer toySecondAuthorizer toyAuthorizer_lawful toySecondAuthorizer_lawful names_toyAuthorizer_toySecondAuthorizer a d hc trivial trivial

/-- a chain of `alwaysNoOpinionAuthorizer` and `toyAuthorizer` (members of different shape) -/
def toyNeverAuthorizer : Authorizer toyWorld where
  name := "never"
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .unconditional .noOpinion
  evaluateConditions x _ := foldDown x

theorem toyNeverAuthorizer_lawful : Lawful (fun _ _ => True) (fun _ _ => Decision.noOpinion) toyNeverAuthorizer :=
  lawful_of_unconditional toyNeverAuthorizer (fun _ => .noOpinion) (fun _ => rfl) (fun _ => rfl) _ _ (fun _ _ _ => rfl)

theorem chain_toyNeverAuthorizer_toyAuthorizer_lawful :
    Lawful (fun _ _ => True ∧ True) (chainFull (fun _ _ => Decision.noOpinion) toyFull) (chainOfTwo toyNeverAuthorizer toyAuthorizer) :=
  chain_lawful toyNeverAuthorizer toyAuthorizer toyNeverAuthorizer_lawful toyAuthorizer_lawful (by decide)

/-- the n-member chain on the same instances -/
def toyMembers : List (Member toyWorld) :=
  [⟨toyAuthorizer, _, toyFull, toyAuthorizer_lawful⟩, ⟨toyNeverAuthorizer, _, _, toyNeverAuthorizer_lawful⟩]

example : Lawful (chainOfMembersDomain toyMembers) (chainOfMembersFull toyMembers) (chainOfMembers toyMembers) :=
  chainOfMembers_lawful toyMembers (by intro m hm; simp [toyMembers] at hm; rcases hm with rfl | rfl <;> decide)

end K8sAuthz
