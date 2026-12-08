/-! Toy model of ConditionsAwareDecision (Lean core only). Union = cons-list of (name, child). -/
namespace K8sAuthz

variable {ConditionsMap : Type}

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr

structure DecisionSet where
  allow : Bool
  deny : Bool
  noOpinion : Bool
  deriving DecidableEq, Repr

def DecisionSet.has (s : DecisionSet) : Decision → Bool | .allow => s.allow | .deny => s.deny | .noOpinion => s.noOpinion
def DecisionSet.singleton : Decision → DecisionSet
  | .allow => ⟨true, false, false⟩ | .deny => ⟨false, true, false⟩ | .noOpinion => ⟨false, false, true⟩
def DecisionSet.union (s t : DecisionSet) : DecisionSet := ⟨s.allow || t.allow, s.deny || t.deny, s.noOpinion || t.noOpinion⟩
def DecisionSet.empty : DecisionSet := ⟨false, false, false⟩
def DecisionSet.theOnly (s : DecisionSet) : Option Decision :=
  match s.allow, s.deny, s.noOpinion with
  | true, false, false => some .allow
  | false, true, false => some .deny
  | false, false, true => some .noOpinion
  | _, _, _ => none

inductive ConditionsAwareDecision (ConditionsMap : Type) where
  | unconditional (d : Decision)                          -- unconditional decision
  | conditionsMap (hasDenyConditions hasAllowConditions : Bool) (conditionsMap : ConditionsMap)  -- a ConditionsMap with Deny / Allow conditions
  | emptyUnion                                  -- empty union list
  | unionCons (authorizerName : String) (child : ConditionsAwareDecision ConditionsMap) (rest : ConditionsAwareDecision ConditionsMap) -- union = (name, child) :: rest
  deriving DecidableEq, Repr

structure Info where
  possibleDecisions  : DecisionSet      -- PossibleDecisions
  childrenPossibleDecisions : DecisionSet      -- union of the children's PossibleDecisions (list tails)
  containsUnconditionalAllowOrDeny : Bool    -- ContainsUnconditionalAllowOrDeny

def info : ConditionsAwareDecision ConditionsMap → Info
  | .unconditional d => ⟨DecisionSet.singleton d, DecisionSet.empty, d != .noOpinion⟩
  | .conditionsMap hd ha _ => ⟨⟨ha, hd, true⟩, DecisionSet.empty, false⟩
  | .emptyUnion => ⟨DecisionSet.singleton .noOpinion, DecisionSet.empty, false⟩
  | .unionCons _ c r =>
    let ic := info c
    let ir := info r
    let childrenPossibleDecisions := ic.possibleDecisions.union ir.childrenPossibleDecisions
    let containsUnconditionalAllowOrDeny := ic.containsUnconditionalAllowOrDeny || ir.containsUnconditionalAllowOrDeny
    ⟨⟨childrenPossibleDecisions.allow, childrenPossibleDecisions.deny, !containsUnconditionalAllowOrDeny⟩, childrenPossibleDecisions, containsUnconditionalAllowOrDeny⟩

def possibleDecisions (x : ConditionsAwareDecision ConditionsMap) : DecisionSet := (info x).possibleDecisions
def containsUnconditionalAllowOrDeny (x : ConditionsAwareDecision ConditionsMap) : Bool := (info x).containsUnconditionalAllowOrDeny
def isUnconditional : ConditionsAwareDecision ConditionsMap → Bool | .unconditional _ => true | _ => false
def failureDecision (x : ConditionsAwareDecision ConditionsMap) : Decision := if (possibleDecisions x).deny then .deny else .noOpinion
/-- the plan's `FoldDown` -/
def foldDown : ConditionsAwareDecision ConditionsMap → Decision | .unconditional d => d | x => failureDecision x

/-- builder invariants (the plan's L1 `wellFormed`) -/
def isList : ConditionsAwareDecision ConditionsMap → Bool | .emptyUnion => true | .unionCons _ _ r => isList r | _ => false
def wellFormed : ConditionsAwareDecision ConditionsMap → Bool
  | .unconditional _ => true
  | .conditionsMap hd ha _ => hd || ha
  | .emptyUnion => true
  | .unionCons _ c r => wellFormed c && isList r && wellFormed r

def clamp (hd ha : Bool) : Decision → Decision
  | .deny => if hd then .deny else .noOpinion
  | .allow => if ha then .allow else .noOpinion
  | .noOpinion => .noOpinion

/-- reference semantics of a tree under a (total) oracle on condition ids -/
def referenceSemantics (t : ConditionsMap → Decision) : ConditionsAwareDecision ConditionsMap → Decision
  | .unconditional d => d
  | .conditionsMap hd ha m => clamp hd ha (t m)
  | .emptyUnion => .noOpinion
  | .unionCons _ c r => if referenceSemantics t c = .noOpinion then referenceSemantics t r else referenceSemantics t c

theorem has_singleton (d e : Decision) : (DecisionSet.singleton d).has e = decide (d = e) := by
  cases d <;> cases e <;> rfl

theorem containsUnconditionalAllowOrDeny_referenceSemantics (t : ConditionsMap → Decision) : ∀ x : ConditionsAwareDecision ConditionsMap, wellFormed x = true → containsUnconditionalAllowOrDeny x = true → referenceSemantics t x ≠ .noOpinion := by
  intro x
  induction x with
  | unconditional d => intro _ h; cases d <;> simp [containsUnconditionalAllowOrDeny, info] at h ⊢ <;> simp [referenceSemantics]
  | conditionsMap hd ha m => intro _ h; simp [containsUnconditionalAllowOrDeny, info] at h
  | emptyUnion => intro _ h; simp [containsUnconditionalAllowOrDeny, info] at h
  | unionCons n c r ihc ihr =>
    intro hw h
    simp [wellFormed] at hw
    simp [containsUnconditionalAllowOrDeny, info] at h
    simp only [referenceSemantics]
    by_cases hc : referenceSemantics t c = .noOpinion
    · simp [hc]
      rcases h with h | h
      · exact absurd hc (ihc hw.1.1 (by simpa [containsUnconditionalAllowOrDeny] using h))
      · exact ihr hw.2 (by simpa [containsUnconditionalAllowOrDeny] using h)
    · simp [hc]

theorem possibleDecisions_list : ∀ r : ConditionsAwareDecision ConditionsMap, isList r = true →
    possibleDecisions r = ⟨(info r).childrenPossibleDecisions.allow, (info r).childrenPossibleDecisions.deny, !(info r).containsUnconditionalAllowOrDeny⟩ := by
  intro r
  induction r with
  | unconditional d => intro h; simp [isList] at h
  | conditionsMap _ _ _ => intro h; simp [isList] at h
  | emptyUnion => intro _; simp [possibleDecisions, info, DecisionSet.singleton, DecisionSet.empty]
  | unionCons n c r _ ihr => intro _; simp [possibleDecisions, info]

/-- P-37 soundness of PossibleDecisions (for well-formed trees) -/
theorem referenceSemantics_mem (t : ConditionsMap → Decision) : ∀ x : ConditionsAwareDecision ConditionsMap, wellFormed x = true → (possibleDecisions x).has (referenceSemantics t x) = true := by
  intro x
  induction x with
  | unconditional d => intro _; cases d <;> simp [possibleDecisions, info, referenceSemantics, DecisionSet.has, DecisionSet.singleton]
  | conditionsMap hd ha m =>
    intro hw; simp [wellFormed] at hw
    cases h : t m <;> cases hd <;> cases ha <;> simp_all [possibleDecisions, info, referenceSemantics, clamp, DecisionSet.has]
  | emptyUnion => intro _; simp [possibleDecisions, info, referenceSemantics, DecisionSet.has, DecisionSet.singleton]
  | unionCons n c r ihc ihr =>
    intro hw
    simp only [wellFormed, Bool.and_eq_true] at hw
    have h1 := ihc hw.1.1
    have h2 := ihr hw.2
    have e := possibleDecisions_list r hw.1.2
    by_cases hc : referenceSemantics t c = .noOpinion
    · have hnc : containsUnconditionalAllowOrDeny c = false := by
        cases h : containsUnconditionalAllowOrDeny c
        · rfl
        · exact absurd hc (containsUnconditionalAllowOrDeny_referenceSemantics t c hw.1.1 h)
      have hsem : referenceSemantics t (ConditionsAwareDecision.unionCons n c r) = referenceSemantics t r := by simp [referenceSemantics, hc]
      rw [hsem]
      rw [e] at h2
      have hc' : (info c).containsUnconditionalAllowOrDeny = false := hnc
      simp only [possibleDecisions, info, hc', Bool.false_or]
      generalize referenceSemantics t r = v at h2 ⊢
      cases v <;> simp_all [DecisionSet.has, DecisionSet.union]
    · have hsem : referenceSemantics t (ConditionsAwareDecision.unionCons n c r) = referenceSemantics t c := by simp [referenceSemantics, hc]
      rw [hsem]
      simp only [possibleDecisions, info]
      generalize hv : referenceSemantics t c = v at h1 hc ⊢
      cases v <;> simp_all [DecisionSet.has, DecisionSet.union, possibleDecisions]


/-! ## Partial evaluation as agreeing steps; `Refines` -/

theorem theOnly_has {s : DecisionSet} {d e : Decision} (h : s.theOnly = some d) (he : s.has e = true) : e = d := by
  rcases s with ⟨a, b, c⟩
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> simp_all [DecisionSet.theOnly, DecisionSet.has]

inductive Step (o : ConditionsMap → Decision) : ConditionsAwareDecision ConditionsMap → ConditionsAwareDecision ConditionsMap → Prop
  /-- a map is fully evaluated under the oracle -/
  | resolve (hd ha : Bool) (m : ConditionsMap) : Step o (.conditionsMap hd ha m) (.unconditional (clamp hd ha (o m)))
  /-- a map is replaced by a smaller map with the same reference value (Go: the unevaluated
  conditions are re-wrapped by `ConditionsAwareDecisionConditionsMap`; its possible effects
  can only shrink) -/
  | shrink (hd ha : Bool) (m : ConditionsMap) (hd' ha' : Bool) (m' : ConditionsMap) :
      (hd' || ha') = true → (hd' = true → hd = true) → (ha' = true → ha = true) →
      clamp hd' ha' (o m') = clamp hd ha (o m) →
      Step o (.conditionsMap hd ha m) (.conditionsMap hd' ha' m')
  /-- the tail of a union after a child that contains an unconditional Allow/Deny is dropped
  (Go: `chain.ToDecision()` right after `Add` of such a child) -/
  | truncate {n c r} : containsUnconditionalAllowOrDeny c = true → Step o (.unionCons n c r) (.unionCons n c .emptyUnion)
  | head {n c c' r} : Step o c c' → Step o (.unionCons n c r) (.unionCons n c' r)
  | tail {n c r r'} : Step o r r' → isList r' = true → Step o (.unionCons n c r) (.unionCons n c r')
  | normalize {x d} : isUnconditional x = false → (possibleDecisions x).theOnly = some d → Step o x (.unconditional d)

inductive Steps (o : ConditionsMap → Decision) : ConditionsAwareDecision ConditionsMap → ConditionsAwareDecision ConditionsMap → Prop
  | refl (x) : Steps o x x
  | cons {x y z} : Step o x y → Steps o y z → Steps o x z

/-- `Refines o x y`: `x` is obtained from `y` by agreeing partial evaluation under oracle `o`.
Reflexive-transitive by construction. -/
def Refines (o : ConditionsMap → Decision) (x y : ConditionsAwareDecision ConditionsMap) : Prop := Steps o y x

theorem Steps.trans {o : ConditionsMap → Decision} {x y z : ConditionsAwareDecision ConditionsMap} (h1 : Steps o x y) (h2 : Steps o y z) : Steps o x z := by
  induction h1 with
  | refl _ => exact h2
  | cons s _ ih => exact .cons s (ih h2)

/-- **A-3 (transitivity part): refining a refinement is a refinement.** Trivial: it is transitivity. -/
theorem refinement_closed {o : ConditionsMap → Decision} {x y z : ConditionsAwareDecision ConditionsMap} (h1 : Refines o x y) (h2 : Refines o y z) : Refines o x z :=
  Steps.trans h2 h1

theorem step_referenceSemantics {o : ConditionsMap → Decision} {x y : ConditionsAwareDecision ConditionsMap} (h : Step o x y) :
    wellFormed x = true → wellFormed y = true ∧ referenceSemantics o y = referenceSemantics o x := by
  induction h with
  | resolve hd ha m => intro _; simp [wellFormed, referenceSemantics]
  | shrink hd ha m hd' ha' m' h1 _ _ h4 => intro _; exact ⟨by simpa [wellFormed] using h1, by simp [referenceSemantics, h4]⟩
  | truncate hc =>
    intro hw
    rename_i n c r
    simp only [wellFormed, Bool.and_eq_true] at hw
    refine ⟨by simp [wellFormed, isList, hw.1.1], ?_⟩
    have := containsUnconditionalAllowOrDeny_referenceSemantics o c hw.1.1 hc
    simp [referenceSemantics, this]
  | head hs ih =>
    intro hw
    simp only [wellFormed, Bool.and_eq_true] at hw
    obtain ⟨h1, h2⟩ := ih hw.1.1
    simp only [wellFormed, Bool.and_eq_true]
    refine ⟨⟨⟨h1, hw.1.2⟩, hw.2⟩, ?_⟩
    simp [referenceSemantics, h2]
  | tail hs hl ih =>
    intro hw
    simp only [wellFormed, Bool.and_eq_true] at hw
    obtain ⟨h1, h2⟩ := ih hw.2
    simp only [wellFormed, Bool.and_eq_true]
    refine ⟨⟨⟨hw.1.1, hl⟩, h1⟩, ?_⟩
    simp [referenceSemantics, h2]
  | normalize hu ho =>
    intro hw
    rename_i x d
    refine ⟨rfl, ?_⟩
    exact (theOnly_has ho (referenceSemantics_mem o x hw)).symm

/-- **P-27 / P-28 in the toy:** refinement preserves `referenceSemantics` and `wellFormed`. -/
theorem refines_referenceSemantics {o : ConditionsMap → Decision} {x y : ConditionsAwareDecision ConditionsMap} (h : Refines o x y) :
    wellFormed y = true → wellFormed x = true ∧ referenceSemantics o x = referenceSemantics o y := by
  unfold Refines at h
  induction h with
  | refl _ => intro hw; exact ⟨hw, rfl⟩
  | cons s _ ih =>
    intro hw
    obtain ⟨h1, h2⟩ := step_referenceSemantics s hw
    obtain ⟨h3, h4⟩ := ih h1
    exact ⟨h3, h4.trans h2⟩



/-! ## Small facts about decisions and `good` -/

/-- Order `Deny < NoOpinion < Allow` (PLAN 3.1, clause S2). -/
def Decision.rank : Decision → Nat | .deny => 0 | .noOpinion => 1 | .allow => 2

/-- First non-`NoOpinion` of two decisions (the union fold). -/
def firstNonNoOpinion (x y : Decision) : Decision := if x = .noOpinion then y else x

/-- `good x`: `wellFormed x` together with `FailureDecision x ∈ PossibleDecisions x` for conditional `x`
(PLAN 3.1; mirror `P_44_needs_child_WF`). -/
def good (x : ConditionsAwareDecision ConditionsMap) : Bool := wellFormed x && (isUnconditional x || (possibleDecisions x).has (failureDecision x))

theorem good_failureDecision {x : ConditionsAwareDecision ConditionsMap} (h : good x = true) (hu : isUnconditional x = false) : (possibleDecisions x).has (failureDecision x) = true := by
  simp [good, hu] at h; exact h.2

theorem failureDecision_ne_allow (x : ConditionsAwareDecision ConditionsMap) : failureDecision x ≠ .allow := by
  unfold failureDecision; split <;> simp

theorem good_wellFormed {x : ConditionsAwareDecision ConditionsMap} (h : good x = true) : wellFormed x = true := by
  simp [good] at h; exact h.1

end K8sAuthz
