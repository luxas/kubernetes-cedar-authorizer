import K8sAuthz.Legacy.Enforcement

/-!
# `K8sAuthz.Legacy.Negative`: the plan's old definitions and the negative theorems

The first draft of PLAN 3.1 (`LawfulPlan`, `GuardedPlan`) is kept here, verbatim, so the
review-A findings stay machine-checked:

* `plan_lawful_guarded_clash`, `alwaysNoOpinionAuthorizer_not_both`: the plan's `Lawful` and `Guarded` contradict
  each other (A-8 (i) was false as written).
* `L4_literal_false`: L4 read as "any oracle agreeing with `full` at the root" is false.
* `G1_needs_good`: G1 "for all x" is false for every clamp.
* `chain_needs_valid_names`, `chain_needs_good_members`: A-1 needs `NamesAreValid` and `good`.
* `union_evaluateConditions_unconditional_is_failureDecision`: L4 at unconditional input is false for the real union.
* (`fail_closed_to_noOpinion_is_fail_open` is in `Chain.lean`.)
-/

namespace K8sAuthz

open K8sAuthz

/-- PLAN section 3.1, L1-L5 as written. `Refines` is quantified over "an oracle that agrees with
`full`", read literally as `referenceSemantics o (conditionsAwareAuthorize a) = full a d`. -/
structure LawfulPlan {W : World Nat} (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W) : Prop where
  L1 : ∀ a, wellFormed (A.conditionsAwareAuthorize a) = true
  L2 : ∀ a, A.authorize a = foldDown (A.conditionsAwareAuthorize a)
  L3 : ∀ a d, W.Consistent a d → (possibleDecisions (A.conditionsAwareAuthorize a)).has (full a d) = true
  L4 : ∀ a d, W.Consistent a d → ∀ o, referenceSemantics o (A.conditionsAwareAuthorize a) = full a d →
         ∀ x, Refines o x (A.conditionsAwareAuthorize a) → A.evaluateConditions x d = full a d
  L5 : ∀ a d, W.Consistent a d → isUnconditional (A.conditionsAwareAuthorize a) = true → foldDown (A.conditionsAwareAuthorize a) = full a d

/-- PLAN G1, G2 as written (unconditional input -> Deny). -/
structure GuardedPlan {W : World Nat} (A : Authorizer W) : Prop where
  G1c : ∀ x d, isUnconditional x = false → (possibleDecisions x).has (A.evaluateConditions x d) = true
  G1u : ∀ x d, isUnconditional x = true → A.evaluateConditions x d = .deny
  G2  : ∀ x d, A.evaluateConditions x d = .allow → (possibleDecisions x).has .allow = true

/-- **FINDING 1.** `LawfulPlan` (via L4 at the reflexive refinement `x = conditionsAwareAuthorize a`) and `GuardedPlan`
(G1 unconditional clause) contradict each other as soon as some consistent `(a,d)` has an
unconditional non-Deny `full`. In particular A-8 (i) "always-NoOpinion is Lawful and Guarded"
is false. -/
theorem plan_lawful_guarded_clash {W : World Nat} (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W)
    (hL : LawfulPlan full A) (hG : GuardedPlan A) (a : W.Attributes) (d : W.ConditionsData)
    (hc : W.Consistent a d) (hu : isUnconditional (A.conditionsAwareAuthorize a) = true) : full a d = .deny := by
  have h5 := hL.L5 a d hc hu
  have hsem : referenceSemantics (fun _ => full a d) (A.conditionsAwareAuthorize a) = full a d := by
    revert hu h5; generalize A.conditionsAwareAuthorize a = x
    cases x <;> simp [isUnconditional, foldDown, referenceSemantics]
  have h4 := hL.L4 a d hc (fun _ => full a d) hsem (A.conditionsAwareAuthorize a) (Steps.refl _)
  rw [hG.G1u (A.conditionsAwareAuthorize a) d hu] at h4
  exact h4.symm

/-- counterexample world for A-8(i): one attribute, one datum, full = NoOpinion. -/
def alwaysNoOpinionWorld : World Nat where
  Attributes := Unit
  ConditionsData := Unit
  Consistent _ _ := True
  truth _ _ := .noOpinion

def alwaysNoOpinionFull : alwaysNoOpinionWorld.Attributes → alwaysNoOpinionWorld.ConditionsData → Decision := fun _ _ => .noOpinion

def alwaysNoOpinionAuthorizer : Authorizer alwaysNoOpinionWorld where
  name := "never"
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .unconditional .noOpinion
  evaluateConditions x _ := foldDown x

theorem alwaysNoOpinionAuthorizer_not_both : ¬ (LawfulPlan alwaysNoOpinionFull alwaysNoOpinionAuthorizer ∧ GuardedPlan alwaysNoOpinionAuthorizer) := by
  intro ⟨hL, hG⟩
  have := plan_lawful_guarded_clash alwaysNoOpinionFull alwaysNoOpinionAuthorizer hL hG () () trivial rfl
  exact absurd this (by decide)

/-- **FINDING 2.** `L4` with "any oracle agreeing with `full` at the root" is false for an authorizer
that evaluates with the *true* semantics of its conditions: two allow-conditions, truth (T,F), a
fake oracle (F,T) agrees at the root, refinement under the fake oracle then evaluates to NoOpinion. -/
def twoConditionsWorld : World Nat where
  Attributes := Unit
  ConditionsData := Unit
  Consistent _ _ := True
  truth _ id := if id = 1 then .allow else .noOpinion

def twoConditionsFull : twoConditionsWorld.Attributes → twoConditionsWorld.ConditionsData → Decision := fun _ _ => .allow

def twoConditionsDecision : ConditionsAwareDecision Nat := .unionCons "a" (.conditionsMap false true 1) (.unionCons "b" (.conditionsMap false true 2) .emptyUnion)

def twoConditionsAuthorizer : Authorizer twoConditionsWorld where
  name := "two"
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := twoConditionsDecision
  evaluateConditions x d := referenceSemantics (twoConditionsWorld.truth d) x          -- the natural, truthful evaluator

theorem L4_literal_false : ¬ (∀ o, referenceSemantics o twoConditionsDecision = twoConditionsFull () () →
    ∀ x, Refines o x twoConditionsDecision → twoConditionsAuthorizer.evaluateConditions x () = twoConditionsFull () ()) := by
  intro h
  let o : Nat → Decision := fun id => if id = 1 then .noOpinion else .allow
  have hs : referenceSemantics o twoConditionsDecision = twoConditionsFull () () := by decide
  let x : ConditionsAwareDecision Nat := .unionCons "a" (.unconditional .noOpinion) (.unionCons "b" (.conditionsMap false true 2) .emptyUnion)
  have hr : Refines o x twoConditionsDecision :=
    Steps.cons (Step.head (Step.resolve false true 1)) (Steps.refl _)
  have := h o hs x hr
  revert this; decide

/-- **FINDING 4**: G1 as written ("for all x") is false for every possible clamp: a union with an
unconditional Allow leaf has PossibleDecisions = {Allow}, but its FailureDecision is NoOpinion. -/
theorem G1_needs_good : ∃ x : ConditionsAwareDecision Nat, wellFormed x = true ∧ isUnconditional x = false ∧ (possibleDecisions x).has (failureDecision x) = false :=
  ⟨.unionCons "p" (.unconditional .allow) .emptyUnion, by decide, by decide, by decide⟩

/-! ## Counterexamples to the plan's A-1 as written -/

section counterexamples
def unconditionalWorld : World Nat where
  Attributes := Unit
  ConditionsData := Unit
  Consistent _ _ := True
  truth _ _ := .noOpinion

def makeAuthorizer (nm : String) (au : Decision) (x : ConditionsAwareDecision Nat) : Authorizer unconditionalWorld :=
  { name := nm, authorize := fun _ => au, conditionsAwareAuthorize := fun _ => x, evaluateConditions := fun x _ => foldDown x }

/-- names: an empty (or non-DNS-1123) member name makes the builder fail closed, so `Authorize`
(which does not look at names) and `FoldDown (ConditionsAwareAuthorize)` disagree. -/
theorem chain_needs_valid_names :
    namesAreValid (makeAuthorizer "" .allow (.unconditional .allow)) (makeAuthorizer "b" .noOpinion (.unconditional .noOpinion)) = false ∧
    (chainOfTwo (makeAuthorizer "" .allow (.unconditional .allow)) (makeAuthorizer "b" .noOpinion (.unconditional .noOpinion))).authorize () ≠
      foldDown ((chainOfTwo (makeAuthorizer "" .allow (.unconditional .allow)) (makeAuthorizer "b" .noOpinion (.unconditional .noOpinion))).conditionsAwareAuthorize ()) := by
  decide

/-- members must be `good`: a union with an unconditional Allow leaf has PossibleDecisions = {Allow} but
FailureDecision NoOpinion (P_44_needs_child_WF). Then the chain's `Authorize` (consults B) and
its `ConditionsAwareAuthorize` (stops at A, because A contains an unconditional Allow) disagree. -/
theorem chain_needs_good_members :
    let A := makeAuthorizer "a" .noOpinion (.unionCons "p" (.unconditional .allow) .emptyUnion)     -- wellFormed, not good; its own L2 holds
    let B := makeAuthorizer "b" .deny (.unconditional .deny)
    namesAreValid A B = true ∧ (chainOfTwo A B).authorize () ≠ foldDown ((chainOfTwo A B).conditionsAwareAuthorize ()) := by
  decide

/-- the shipped union / webhook `EvaluateConditions` return `FailureDecision` for unconditional
input, so the plan's L4 (which includes the reflexive case `x = conditionsAwareAuthorize a` when it is unconditional)
fails for the real union: `evaluateConditions (Allow) = NoOpinion`. -/
theorem union_evaluateConditions_unconditional_is_failureDecision :
    (chainOfTwo (makeAuthorizer "a" .allow (.unconditional .allow)) (makeAuthorizer "b" .noOpinion (.unconditional .noOpinion))).evaluateConditions (.unconditional .allow) () = .noOpinion := by
  decide
end counterexamples


end K8sAuthz
