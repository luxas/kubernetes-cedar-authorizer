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

inductive ConditionsAwareDecision (ConditionsMap : Type) where
  | unconditional (d : Decision)
  | conditionsMap (hasDenyConditions hasAllowConditions : Bool) (conditionsMap : ConditionsMap)
  | union (inner : List (String × ConditionsAwareDecision ConditionsMap))
  deriving Repr

variable {ConditionsMap : Type}
open ConditionsAwareDecision

-- hand-written decidable equality (deriving fails on nested inductives in v4.36.0)
mutual
def decEqTree [DecidableEq ConditionsMap] : (x y : ConditionsAwareDecision ConditionsMap) → Decidable (x = y)
  | .unconditional a, .unconditional b => if h : a = b then isTrue (by rw [h]) else isFalse (by intro e; cases e; exact h rfl)
  | .conditionsMap a b c, .conditionsMap a' b' c' =>
    if h : a = a' ∧ b = b' ∧ c = c' then isTrue (by obtain ⟨h1, h2, h3⟩ := h; rw [h1, h2, h3])
    else isFalse (by intro e; cases e; exact h ⟨rfl, rfl, rfl⟩)
  | .union l, .union l' => match decEqList l l' with
    | isTrue h => isTrue (by rw [h])
    | isFalse h => isFalse (by intro e; cases e; exact h rfl)
  | .unconditional _, .conditionsMap .. => isFalse (by intro e; cases e)
  | .unconditional _, .union _ => isFalse (by intro e; cases e)
  | .conditionsMap .., .unconditional _ => isFalse (by intro e; cases e)
  | .conditionsMap .., .union _ => isFalse (by intro e; cases e)
  | .union _, .unconditional _ => isFalse (by intro e; cases e)
  | .union _, .conditionsMap .. => isFalse (by intro e; cases e)
def decEqList [DecidableEq ConditionsMap] : (x y : List (String × ConditionsAwareDecision ConditionsMap)) → Decidable (x = y)
  | [], [] => isTrue rfl
  | [], _ :: _ => isFalse (by intro e; cases e)
  | _ :: _, [] => isFalse (by intro e; cases e)
  | (n, c) :: r, (n', c') :: r' =>
    match decEqTree c c', decEqList r r' with
    | isTrue h1, isTrue h2 => if h : n = n' then isTrue (by rw [h, h1, h2]) else isFalse (by intro e; cases e; exact h rfl)
    | isFalse h1, _ => isFalse (by intro e; cases e; exact h1 rfl)
    | _, isFalse h2 => isFalse (by intro e; cases e; exact h2 rfl)
end
instance [DecidableEq ConditionsMap] : DecidableEq (ConditionsAwareDecision ConditionsMap) := decEqTree

mutual
def possibleDecisions : ConditionsAwareDecision ConditionsMap → DecisionSet
  | .unconditional d => DecisionSet.singleton d
  | .conditionsMap hd ha _ => ⟨ha, hd, true⟩
  | .union l =>
    let s := childrenPossibleDecisions l
    ⟨s.allow, s.deny, !containsUnconditionalAllowOrDenyList l⟩
def childrenPossibleDecisions : List (String × ConditionsAwareDecision ConditionsMap) → DecisionSet
  | [] => DecisionSet.empty
  | (_, c) :: r => (possibleDecisions c).union (childrenPossibleDecisions r)
def containsUnconditionalAllowOrDeny : ConditionsAwareDecision ConditionsMap → Bool
  | .unconditional d => d != .noOpinion
  | .conditionsMap .. => false
  | .union l => containsUnconditionalAllowOrDenyList l
def containsUnconditionalAllowOrDenyList : List (String × ConditionsAwareDecision ConditionsMap) → Bool
  | [] => false
  | (_, c) :: r => containsUnconditionalAllowOrDeny c || containsUnconditionalAllowOrDenyList r
end

mutual
def wellFormed : ConditionsAwareDecision ConditionsMap → Bool
  | .unconditional _ => true
  | .conditionsMap hd ha _ => hd || ha
  | .union l => wellFormedList l
def wellFormedList : List (String × ConditionsAwareDecision ConditionsMap) → Bool
  | [] => true
  | (_, c) :: r => wellFormed c && wellFormedList r
end

def clamp (hd ha : Bool) : Decision → Decision
  | .deny => if hd then .deny else .noOpinion
  | .allow => if ha then .allow else .noOpinion
  | .noOpinion => .noOpinion

mutual
def referenceSemantics (t : ConditionsMap → Decision) : ConditionsAwareDecision ConditionsMap → Decision
  | .unconditional d => d
  | .conditionsMap hd ha m => clamp hd ha (t m)
  | .union l => referenceSemanticsList t l
def referenceSemanticsList (t : ConditionsMap → Decision) : List (String × ConditionsAwareDecision ConditionsMap) → Decision
  | [] => .noOpinion
  | (_, c) :: r => if referenceSemantics t c = .noOpinion then referenceSemanticsList t r else referenceSemantics t c
end

example : (ConditionsAwareDecision.union [("a", .unconditional .noOpinion), ("b", .conditionsMap false true (3 : Nat))])
    ≠ .union [] := by decide
example : referenceSemantics (fun (_ : Nat) => Decision.allow)
    (.union [("a", .unconditional .noOpinion), ("b", .conditionsMap false true 3)]) = .allow := by decide
example : possibleDecisions (ConditionsAwareDecision.union [("a", .unconditional .noOpinion), ("b", .conditionsMap false true (3 : Nat))])
    = ⟨true, false, true⟩ := by decide

-- one real proof by mutual structural recursion: the analogue of
-- containsUnconditionalAllowOrDeny_referenceSemantics
mutual
theorem cua_sem (t : ConditionsMap → Decision) : ∀ x : ConditionsAwareDecision ConditionsMap,
    containsUnconditionalAllowOrDeny x = true → referenceSemantics t x ≠ .noOpinion
  | .unconditional d => by cases d <;> simp [containsUnconditionalAllowOrDeny, referenceSemantics]
  | .conditionsMap .. => by simp [containsUnconditionalAllowOrDeny]
  | .union l => by
    simp only [containsUnconditionalAllowOrDeny, referenceSemantics]; exact cua_semList t l
theorem cua_semList (t : ConditionsMap → Decision) : ∀ l : List (String × ConditionsAwareDecision ConditionsMap),
    containsUnconditionalAllowOrDenyList l = true → referenceSemanticsList t l ≠ .noOpinion
  | [] => by simp [containsUnconditionalAllowOrDenyList]
  | (_, c) :: r => by
    intro h
    simp only [containsUnconditionalAllowOrDenyList, Bool.or_eq_true] at h
    simp only [referenceSemanticsList]
    by_cases hc : referenceSemantics t c = .noOpinion
    · simp only [hc, ite_true]
      rcases h with h | h
      · exact absurd hc (cua_sem t c h)
      · exact cua_semList t r h
    · simp [hc]
end

/-! ### cost 2: what `induction` says on the nested type -/
theorem demo_induction_fails (t : ConditionsMap → Decision) (x : ConditionsAwareDecision ConditionsMap) :
    containsUnconditionalAllowOrDeny x = true → referenceSemantics t x ≠ .noOpinion := by
  induction x with
  | unconditional d => sorry
  | conditionsMap hd ha m => sorry
  | union l => sorry

/-! custom induction principle, written once (same shape as the mirror's `CAD_induct`) -/
section
variable {motive : ConditionsAwareDecision ConditionsMap → Prop}
  (hunconditional : ∀ d, motive (.unconditional d))
  (hconditionsMap : ∀ hd ha m, motive (.conditionsMap hd ha m))
  (hunion : ∀ l, (∀ p ∈ l, motive p.2) → motive (.union l))
include hunconditional hconditionsMap hunion
mutual
theorem ConditionsAwareDecision.induct : ∀ x, motive x
  | .unconditional d => hunconditional d
  | .conditionsMap hd ha m => hconditionsMap hd ha m
  | .union l => hunion l (ConditionsAwareDecision.induct_list l)
theorem ConditionsAwareDecision.induct_list :
    ∀ l : List (String × ConditionsAwareDecision ConditionsMap), ∀ p ∈ l, motive p.2
  | [] => by simp
  | (_, c) :: rest => by
    intro p hp
    simp only [List.mem_cons] at hp
    rcases hp with rfl | hp
    · exact ConditionsAwareDecision.induct c
    · exact ConditionsAwareDecision.induct_list rest p hp
end
end

/-- a list-level fact, by ordinary list induction -/
theorem cua_semList' (t : ConditionsMap → Decision) (l : List (String × ConditionsAwareDecision ConditionsMap))
    (ih : ∀ p ∈ l, containsUnconditionalAllowOrDeny p.2 = true → referenceSemantics t p.2 ≠ .noOpinion) :
    containsUnconditionalAllowOrDenyList l = true → referenceSemanticsList t l ≠ .noOpinion := by
  induction l with
  | nil => simp [containsUnconditionalAllowOrDenyList]
  | cons p r ihr =>
    obtain ⟨n, c⟩ := p
    intro h
    simp only [containsUnconditionalAllowOrDenyList, Bool.or_eq_true] at h
    simp only [referenceSemanticsList]
    by_cases hc : referenceSemantics t c = .noOpinion
    · simp only [hc, ite_true]
      rcases h with h | h
      · exact absurd hc (ih (n, c) (by simp) h)
      · exact ihr (fun p hp => ih p (by simp [hp])) h
    · simp [hc]

/-- the same lemma as `cua_sem`, using the custom principle -/
theorem cua_sem' (t : ConditionsMap → Decision) (x : ConditionsAwareDecision ConditionsMap) :
    containsUnconditionalAllowOrDeny x = true → referenceSemantics t x ≠ .noOpinion := by
  induction x using ConditionsAwareDecision.induct with
  | hunconditional d => cases d <;> simp [containsUnconditionalAllowOrDeny, referenceSemantics]
  | hconditionsMap hd ha m => simp [containsUnconditionalAllowOrDeny]
  | hunion l ih =>
    simp only [containsUnconditionalAllowOrDeny, referenceSemantics]
    exact cua_semList' t l ih

/-! ### cost 3: `Step` over a list -/
def DecisionSet.theOnly (s : DecisionSet) : Option Decision :=
  match s.allow, s.deny, s.noOpinion with
  | true, false, false => some .allow
  | false, true, false => some .deny
  | false, false, true => some .noOpinion
  | _, _, _ => none
def isUnconditional : ConditionsAwareDecision ConditionsMap → Bool | .unconditional _ => true | _ => false

mutual
inductive Step (o : ConditionsMap → Decision) :
    ConditionsAwareDecision ConditionsMap → ConditionsAwareDecision ConditionsMap → Prop
  | resolve (hd ha : Bool) (m : ConditionsMap) : Step o (.conditionsMap hd ha m) (.unconditional (clamp hd ha (o m)))
  | shrink (hd ha : Bool) (m : ConditionsMap) (hd' ha' : Bool) (m' : ConditionsMap) :
      (hd' || ha') = true → (hd' = true → hd = true) → (ha' = true → ha = true) →
      clamp hd' ha' (o m') = clamp hd ha (o m) →
      Step o (.conditionsMap hd ha m) (.conditionsMap hd' ha' m')
  | union {l l'} : StepList o l l' → Step o (.union l) (.union l')
  | normalize {x d} : isUnconditional x = false → (possibleDecisions x).theOnly = some d → Step o x (.unconditional d)
inductive StepList (o : ConditionsMap → Decision) :
    List (String × ConditionsAwareDecision ConditionsMap) → List (String × ConditionsAwareDecision ConditionsMap) → Prop
  | truncate {n c rest} : containsUnconditionalAllowOrDeny c = true → StepList o ((n, c) :: rest) [(n, c)]
  | head {n c c' rest} : Step o c c' → StepList o ((n, c) :: rest) ((n, c') :: rest)
  | tail {p rest rest'} : StepList o rest rest' → StepList o (p :: rest) (p :: rest')
end

/-- the semantic half of `step_referenceSemantics`. `hmem` stands in for `referenceSemantics_mem`
(not re-proved in this probe); it is only used by the `normalize` case. -/
theorem theOnly_has {s : DecisionSet} {d e : Decision} (h : s.theOnly = some d) (he : s.has e = true) : e = d := by
  rcases s with ⟨a, b, c⟩
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> simp_all [DecisionSet.theOnly, DecisionSet.has]

mutual
theorem step_sem {o : ConditionsMap → Decision}
    (hmem : ∀ x : ConditionsAwareDecision ConditionsMap, (possibleDecisions x).has (referenceSemantics o x) = true) :
    ∀ {x y : ConditionsAwareDecision ConditionsMap}, Step o x y → referenceSemantics o y = referenceSemantics o x
  | _, _, .resolve hd ha m => by simp [referenceSemantics]
  | _, _, .shrink hd ha m hd' ha' m' _ _ _ h4 => by simp [referenceSemantics, h4]
  | _, _, .union hl => by simp only [referenceSemantics]; exact stepList_sem hmem hl
  | x, _, .normalize _ ho => by
    simp only [referenceSemantics]; exact (theOnly_has ho (hmem x)).symm
theorem stepList_sem {o : ConditionsMap → Decision}
    (hmem : ∀ x : ConditionsAwareDecision ConditionsMap, (possibleDecisions x).has (referenceSemantics o x) = true) :
    ∀ {l l' : List (String × ConditionsAwareDecision ConditionsMap)}, StepList o l l' →
      referenceSemanticsList o l' = referenceSemanticsList o l
  | _, _, .truncate hc => by
    have := cua_sem o _ hc
    simp [referenceSemanticsList, this]
  | _, _, .head hs => by simp [referenceSemanticsList, step_sem hmem hs]
  | _, _, .tail hl => by simp [referenceSemanticsList, stepList_sem hmem hl]
end
#print axioms step_sem
#print axioms cua_sem'
