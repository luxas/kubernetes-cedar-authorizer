import K8sAuthz.Legacy.Authorizer

/-!
# `K8sAuthz.Legacy.Chain`: the union authorizer (A-1)

Ported from the review-A sketch and adapted to `Sound` / `Lawful Domain`.
-/

namespace K8sAuthz

variable {ConditionsMap : Type}

/-! ## A-1: the two-member union authorizer -/

def buildUnion (ok : Bool) (u : ConditionsAwareDecision ConditionsMap) : ConditionsAwareDecision ConditionsMap :=
  if !ok then .unconditional (failureDecision u) else
  match (possibleDecisions u).theOnly with
  | some d => .unconditional d
  | none => u

def namesAreValid {W : World ConditionsMap} (A B : Authorizer W) : Bool :=
  A.name != "" && B.name != "" && A.name != B.name

/-- evaluation walk (`union.go:144-185`): leaves are returned as is; conditional children are routed
by name and clamped into their own PossibleDecisions. -/
def leaf (route : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) : ConditionsAwareDecision ConditionsMap → Decision
  | .unconditional d => d
  | c => let q := route n c; if (possibleDecisions c).has q then q else failureDecision c

def evaluateUnion (route : String → ConditionsAwareDecision ConditionsMap → Decision) : ConditionsAwareDecision ConditionsMap → Decision
  | .unionCons n c r =>
    let v := leaf route n c
    if v = .noOpinion then evaluateUnion route r else v
  | _ => .noOpinion

def route {W : World ConditionsMap} (A B : Authorizer W) (d : W.ConditionsData) (n : String) (c : ConditionsAwareDecision ConditionsMap) : Decision :=
  if n == A.name then A.evaluateConditions c d else if n == B.name then B.evaluateConditions c d else failureDecision c

def chainOfTwo {W : World ConditionsMap} (A B : Authorizer W) : Authorizer W where
  name := "chain"
  authorize a := if A.authorize a = .noOpinion then B.authorize a else A.authorize a
  conditionsAwareAuthorize a :=
    let xa := A.conditionsAwareAuthorize a
    if containsUnconditionalAllowOrDeny xa then buildUnion (namesAreValid A B) (ConditionsAwareDecision.unionCons A.name xa .emptyUnion)
    else buildUnion (namesAreValid A B) (ConditionsAwareDecision.unionCons A.name xa (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) .emptyUnion))
  evaluateConditions x d := match x with
    | .unionCons _ _ _ => evaluateUnion (route A B d) x
    | _ => failureDecision x                      -- non-union input: fail closed (`union.go:134-136`)

def chainFull {W : World ConditionsMap} (fA fB : W.Attributes → W.ConditionsData → Decision) : W.Attributes → W.ConditionsData → Decision :=
  fun a d => if fA a d = .noOpinion then fB a d else fA a d

/-! ### facts about good decisions -/

theorem fold_allow {x : ConditionsAwareDecision ConditionsMap} (h : foldDown x = .allow) : x = .unconditional .allow := by
  cases x with
  | unconditional d => simpa [foldDown] using h
  | conditionsMap hd ha id => exact absurd h (failureDecision_ne_allow _)
  | emptyUnion => exact absurd h (failureDecision_ne_allow _)
  | unionCons n c r => exact absurd h (failureDecision_ne_allow _)

theorem fold_deny {x : ConditionsAwareDecision ConditionsMap} (h : foldDown x = .deny) : (possibleDecisions x).deny = true := by
  cases x with
  | unconditional d => cases d <;> simp_all [foldDown, possibleDecisions, info, DecisionSet.singleton]
  | conditionsMap hd ha id => simp only [foldDown, failureDecision] at h; split at h <;> simp_all
  | emptyUnion => simp only [foldDown, failureDecision] at h; split at h <;> simp_all
  | unionCons n c r => simp only [foldDown, failureDecision] at h; split at h <;> simp_all

theorem noOpinionPossible_not_containsUnconditionalAllowOrDeny {x : ConditionsAwareDecision ConditionsMap} (h : (possibleDecisions x).noOpinion = true) (hu : isUnconditional x = false) : containsUnconditionalAllowOrDeny x = false := by
  cases x with
  | unconditional d => simp [isUnconditional] at hu
  | conditionsMap hd ha id => rfl
  | emptyUnion => rfl
  | unionCons n c r => simp [possibleDecisions, info, containsUnconditionalAllowOrDeny] at h ⊢; exact h

theorem fold_noOpinion {x : ConditionsAwareDecision ConditionsMap} (hg : good x = true) (h : foldDown x = .noOpinion) :
    (possibleDecisions x).deny = false ∧ containsUnconditionalAllowOrDeny x = false := by
  cases hu : isUnconditional x with
  | true =>
    cases x with
    | unconditional d => cases d <;> simp_all [foldDown, possibleDecisions, info, containsUnconditionalAllowOrDeny, DecisionSet.singleton]
    | conditionsMap _ _ _ => simp [isUnconditional] at hu
    | emptyUnion => simp [isUnconditional] at hu
    | unionCons _ _ _ => simp [isUnconditional] at hu
  | false =>
    have h1 : foldDown x = failureDecision x := by cases x <;> simp_all [isUnconditional, foldDown]
    rw [h1] at h
    have hd : (possibleDecisions x).deny = false := by
      unfold failureDecision at h; split at h <;> simp_all
    have hh := good_failureDecision hg hu
    rw [h] at hh
    exact ⟨hd, noOpinionPossible_not_containsUnconditionalAllowOrDeny hh hu⟩

theorem unconditional_facts {d : Decision} : possibleDecisions (ConditionsAwareDecision.unconditional (ConditionsMap := ConditionsMap) d) = DecisionSet.singleton d ∧ containsUnconditionalAllowOrDeny (ConditionsAwareDecision.unconditional (ConditionsMap := ConditionsMap) d) = (d != .noOpinion) := ⟨rfl, rfl⟩


theorem buildUnion_fold (u : ConditionsAwareDecision ConditionsMap) (hu : isUnconditional u = false) :
    foldDown (buildUnion true u) =
      (if (possibleDecisions u).deny = true then .deny else if (possibleDecisions u).allow = true ∧ (possibleDecisions u).noOpinion = false then .allow else .noOpinion) := by
  have hfd : foldDown u = if (possibleDecisions u).deny = true then Decision.deny else Decision.noOpinion := by
    cases u <;> simp_all [isUnconditional, foldDown, failureDecision]
  unfold buildUnion
  simp only [Bool.not_true, Bool.false_eq_true, ite_false]
  revert hfd
  generalize possibleDecisions u = s
  rcases s with ⟨a, d, n⟩
  cases a <;> cases d <;> cases n <;> simp [DecisionSet.theOnly, foldDown]

theorem unionCons_isUnconditional (n : String) (c r : ConditionsAwareDecision ConditionsMap) : isUnconditional (ConditionsAwareDecision.unionCons n c r) = false := rfl

/-- The fold-down of a two-member chain is the first non-`NoOpinion` fold-down of the members.
Needs: members `good`, names ok. -/
theorem chain_foldDown {W : World ConditionsMap} (A B : Authorizer W) (hn : namesAreValid A B = true) (a : W.Attributes)
    (hA : good (A.conditionsAwareAuthorize a) = true) (hB : good (B.conditionsAwareAuthorize a) = true) :
    firstNonNoOpinion (foldDown (A.conditionsAwareAuthorize a)) (foldDown (B.conditionsAwareAuthorize a)) = foldDown ((chainOfTwo A B).conditionsAwareAuthorize a) := by
  simp only [chainOfTwo, hn, firstNonNoOpinion]
  generalize A.conditionsAwareAuthorize a = xa at *
  generalize B.conditionsAwareAuthorize a = xb at *
  have fa := fold_allow (x := xa)
  have da := fold_deny (x := xa)
  have na := fold_noOpinion hA (x := xa)
  have fb := fold_allow (x := xb)
  have db := fold_deny (x := xb)
  have nb := fold_noOpinion hB (x := xb)
  simp only [possibleDecisions, containsUnconditionalAllowOrDeny] at da na db nb
  by_cases cA : containsUnconditionalAllowOrDeny xa = true
  · simp only [cA, ite_true]
    rw [buildUnion_fold _ (unionCons_isUnconditional _ _ _)]
    cases hxa : foldDown xa with
    | allow =>
      have := fa hxa; subst this; simp [possibleDecisions, info, DecisionSet.union, DecisionSet.singleton, DecisionSet.empty]
    | deny =>
      have := da hxa
      simp [hxa, possibleDecisions, info, DecisionSet.union, DecisionSet.empty, this]
    | noOpinion => have := (na hxa).2; exact absurd cA (by simp [containsUnconditionalAllowOrDeny, this])
  · have cA' : (info xa).containsUnconditionalAllowOrDeny = false := by simpa [containsUnconditionalAllowOrDeny] using cA
    simp only [cA, Bool.false_eq_true, ite_false]
    rw [buildUnion_fold _ (unionCons_isUnconditional _ _ _)]
    cases hxa : foldDown xa with
    | allow => have := fa hxa; subst this; simp [containsUnconditionalAllowOrDeny, info] at cA'
    | deny =>
      have := da hxa
      simp [hxa, possibleDecisions, info, DecisionSet.union, DecisionSet.empty, this]
    | noOpinion =>
      have h1 := na hxa
      cases hxb : foldDown xb with
      | allow =>
        have := fb hxb; subst this
        simp [hxa, possibleDecisions, info, DecisionSet.union, DecisionSet.singleton, DecisionSet.empty, h1.1, cA']
      | deny =>
        have := db hxb
        simp [hxa, hxb, possibleDecisions, info, DecisionSet.union, DecisionSet.empty, this]
      | noOpinion =>
        have h3 := nb hxb
        simp [hxa, hxb, possibleDecisions, info, DecisionSet.union, DecisionSet.empty, h1.1, h3.1, h1.2, h3.2]


theorem containsUnconditionalAllowOrDeny_allow_or_deny : ∀ x : ConditionsAwareDecision ConditionsMap, wellFormed x = true → containsUnconditionalAllowOrDeny x = true → ((possibleDecisions x).allow || (possibleDecisions x).deny) = true := by
  intro x
  induction x with
  | unconditional d => intro _ h; cases d <;> simp_all [containsUnconditionalAllowOrDeny, info, possibleDecisions, DecisionSet.singleton]
  | conditionsMap hd ha id => intro _ h; simp [containsUnconditionalAllowOrDeny, info] at h
  | emptyUnion => intro _ h; simp [containsUnconditionalAllowOrDeny, info] at h
  | unionCons n c r ihc ihr =>
    intro hw h
    simp only [wellFormed, Bool.and_eq_true] at hw
    have e := possibleDecisions_list r hw.1.2
    simp only [containsUnconditionalAllowOrDeny, info, Bool.or_eq_true] at h
    simp only [possibleDecisions, info, DecisionSet.union]
    rcases h with h | h
    · have := ihc hw.1.1 h
      simp only [possibleDecisions, Bool.or_eq_true] at this
      rcases this with h1 | h1 <;> simp [h1]
    · have := ihr hw.2 h
      rw [e] at this
      simp only [Bool.or_eq_true] at this
      rcases this with h1 | h1 <;> simp [h1]

theorem possibleDecisions_noOpinion (x : ConditionsAwareDecision ConditionsMap) (hu : isUnconditional x = false) : (possibleDecisions x).noOpinion = !(containsUnconditionalAllowOrDeny x) := by
  cases x with
  | unconditional d => simp [isUnconditional] at hu
  | conditionsMap hd ha id => rfl
  | emptyUnion => rfl
  | unionCons n c r => simp [possibleDecisions, containsUnconditionalAllowOrDeny, info]

theorem failureDecision_mem_of_none (u : ConditionsAwareDecision ConditionsMap) (hw : wellFormed u = true) (hu : isUnconditional u = false)
    (hs : (possibleDecisions u).theOnly = none) : (possibleDecisions u).has (failureDecision u) = true := by
  have hne : ¬ (containsUnconditionalAllowOrDeny u = true ∧ (possibleDecisions u).allow = false ∧ (possibleDecisions u).deny = false) := by
    rintro ⟨h1, h2, h3⟩
    have := containsUnconditionalAllowOrDeny_allow_or_deny u hw h1; simp [h2, h3] at this
  have hn := possibleDecisions_noOpinion u hu
  unfold failureDecision
  revert hs hne hn
  generalize possibleDecisions u = s
  generalize containsUnconditionalAllowOrDeny u = c
  rcases s with ⟨a, d, n⟩
  cases a <;> cases d <;> cases n <;> cases c <;> simp [DecisionSet.theOnly, DecisionSet.has]

theorem wellFormed_buildUnion (ok : Bool) (u : ConditionsAwareDecision ConditionsMap) (hw : wellFormed u = true) : wellFormed (buildUnion ok u) = true := by
  unfold buildUnion
  split
  · rfl
  · split <;> first | rfl | exact hw

theorem good_buildUnion (u : ConditionsAwareDecision ConditionsMap) (hw : wellFormed u = true) (hu : isUnconditional u = false) : good (buildUnion true u) = true := by
  unfold buildUnion
  simp only [Bool.not_true, Bool.false_eq_true, ite_false]
  cases hs : (possibleDecisions u).theOnly with
  | some d => simp [good, wellFormed, isUnconditional]
  | none => simp only [good, hw, Bool.true_and]; simp [hu, failureDecision_mem_of_none u hw hu hs]

theorem chain_L1 {W : World ConditionsMap} (A B : Authorizer W) (hn : namesAreValid A B = true) (a : W.Attributes)
    (hA : good (A.conditionsAwareAuthorize a) = true) (hB : good (B.conditionsAwareAuthorize a) = true) :
    good ((chainOfTwo A B).conditionsAwareAuthorize a) = true := by
  have wA : wellFormed (A.conditionsAwareAuthorize a) = true := by simp [good] at hA; exact hA.1
  have wB : wellFormed (B.conditionsAwareAuthorize a) = true := by simp [good] at hB; exact hB.1
  simp only [chainOfTwo, hn]
  split
  · exact good_buildUnion (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) .emptyUnion) (by simp [wellFormed, isList, wA]) rfl
  · exact good_buildUnion (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) .emptyUnion))
      (by simp [wellFormed, isList, wA, wB]) rfl



/-! ### Exactness (L3, L4) -/

theorem referenceSemantics_buildUnion (t : ConditionsMap → Decision) (u : ConditionsAwareDecision ConditionsMap) (hw : wellFormed u = true) : referenceSemantics t (buildUnion true u) = referenceSemantics t u := by
  unfold buildUnion
  simp only [Bool.not_true, Bool.false_eq_true, ite_false]
  cases hs : (possibleDecisions u).theOnly with
  | none => rfl
  | some d =>
    have := theOnly_has hs (referenceSemantics_mem t u hw)
    simp [referenceSemantics, this]

theorem chain_L3 {W : World ConditionsMap} (A B : Authorizer W) (fA fB : W.Attributes → W.ConditionsData → Decision)
    (hn : namesAreValid A B = true) (a : W.Attributes) (d : W.ConditionsData)
    (hA : good (A.conditionsAwareAuthorize a) = true) (hB : good (B.conditionsAwareAuthorize a) = true)
    (h3A : fA a d = referenceSemantics (W.truth d) (A.conditionsAwareAuthorize a)) (h3B : fB a d = referenceSemantics (W.truth d) (B.conditionsAwareAuthorize a)) :
    chainFull fA fB a d = referenceSemantics (W.truth d) ((chainOfTwo A B).conditionsAwareAuthorize a) := by
  have wA : wellFormed (A.conditionsAwareAuthorize a) = true := good_wellFormed hA
  have wB : wellFormed (B.conditionsAwareAuthorize a) = true := good_wellFormed hB
  have hcc : (chainOfTwo A B).conditionsAwareAuthorize a =
      (if containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true then buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion)
       else buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion))) := by
    simp [chainOfTwo, hn]
  rw [hcc]
  by_cases hcu : containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true
  · rw [if_pos hcu, referenceSemantics_buildUnion _ _ (by simp [wellFormed, isList, wA])]
    have := containsUnconditionalAllowOrDeny_referenceSemantics (W.truth d) _ wA hcu
    have h' : fA a d ≠ .noOpinion := by rw [h3A]; exact this
    simp only [chainFull, h', ite_false, h3A, referenceSemantics]
    simp [this]
  · rw [if_neg hcu, referenceSemantics_buildUnion _ _ (by simp [wellFormed, isList, wA, wB])]
    simp only [chainFull, h3A, h3B]
    by_cases h : referenceSemantics (W.truth d) (A.conditionsAwareAuthorize a) = .noOpinion <;> by_cases h' : referenceSemantics (W.truth d) (B.conditionsAwareAuthorize a) = .noOpinion <;>
      simp [referenceSemantics, h, h']

theorem theOnly_mem {s : DecisionSet} {d : Decision} (h : s.theOnly = some d) : s.has d = true := by
  rcases s with ⟨a, b, c⟩
  cases a <;> cases b <;> cases c <;> cases d <;> simp_all [DecisionSet.theOnly, DecisionSet.has]

theorem steps_unconditional {o : ConditionsMap → Decision} {d : Decision} {y : ConditionsAwareDecision ConditionsMap} (h : Steps o (.unconditional d) y) : y = .unconditional d := by
  cases h with
  | refl => rfl
  | cons s _ => cases s with
    | normalize hu _ => simp [isUnconditional] at hu

theorem step_containsUnconditionalAllowOrDeny {o : ConditionsMap → Decision} {x y : ConditionsAwareDecision ConditionsMap} (h : Step o x y) : containsUnconditionalAllowOrDeny x = true → containsUnconditionalAllowOrDeny y = true := by
  induction h with
  | resolve => intro h; simp [containsUnconditionalAllowOrDeny, info] at h
  | shrink => intro h; simp [containsUnconditionalAllowOrDeny, info] at h
  | head hs ih =>
    intro h
    simp only [containsUnconditionalAllowOrDeny, info, Bool.or_eq_true] at h ⊢
    rcases h with h | h
    · exact Or.inl (ih (by simpa [containsUnconditionalAllowOrDeny] using h))
    · exact Or.inr h
  | tail hs hl ih =>
    intro h
    simp only [containsUnconditionalAllowOrDeny, info, Bool.or_eq_true] at h ⊢
    rcases h with h | h
    · exact Or.inl h
    · exact Or.inr (ih (by simpa [containsUnconditionalAllowOrDeny] using h))
  | truncate hc =>
    intro h
    simp only [containsUnconditionalAllowOrDeny, info, Bool.or_eq_true] at h ⊢
    exact Or.inl (by simpa [containsUnconditionalAllowOrDeny] using hc)
  | normalize hu ho =>
    intro h
    rename_i x d
    have hn := possibleDecisions_noOpinion x hu
    rw [h] at hn
    have := theOnly_mem ho
    simp only [Bool.not_true] at hn
    cases d <;> simp_all [containsUnconditionalAllowOrDeny, info, DecisionSet.has]

theorem steps_containsUnconditionalAllowOrDeny {o : ConditionsMap → Decision} {x y : ConditionsAwareDecision ConditionsMap} (h : Steps o x y) : containsUnconditionalAllowOrDeny x = true → containsUnconditionalAllowOrDeny y = true := by
  induction h with
  | refl => exact id
  | cons s _ ih => exact fun h => ih (step_containsUnconditionalAllowOrDeny s h)

theorem step_emptyUnion_not_list {o : ConditionsMap → Decision} {y : ConditionsAwareDecision ConditionsMap} (h : Step o .emptyUnion y) : isList y = false := by
  cases h with
  | normalize hu ho => rfl

theorem steps_emptyUnion {o : ConditionsMap → Decision} {y : ConditionsAwareDecision ConditionsMap} (h : Steps o .emptyUnion y) (hl : isList y = true) : y = .emptyUnion := by
  cases h with
  | refl => rfl
  | cons s rest =>
    have := step_emptyUnion_not_list s
    cases s with
    | normalize hu ho =>
      have := steps_unconditional rest
      subst this; simp [isList] at hl

/-- Inversion of refinement for a union cons cell. After a `truncate` the tail is `emptyUnion` and the
head still contains an unconditional Allow/Deny. -/
theorem steps_unionCons {o : ConditionsMap → Decision} {x z : ConditionsAwareDecision ConditionsMap} (h : Steps o x z) :
    ∀ n c r, x = .unionCons n c r → isList r = true →
    (∃ c' r', z = .unionCons n c' r' ∧ Steps o c c' ∧ isList r' = true ∧
      (Steps o r r' ∨ (r' = .emptyUnion ∧ containsUnconditionalAllowOrDeny c' = true))) ∨ ∃ d, z = .unconditional d := by
  induction h with
  | refl x =>
    intro n c r hx hl; subst hx
    exact Or.inl ⟨c, r, rfl, Steps.refl _, hl, Or.inl (Steps.refl _)⟩
  | cons s rest ih =>
    intro n c r hx hl; subst hx
    cases s with
    | head hs =>
      rcases ih n _ r rfl hl with ⟨c', r', hz, h1, h2, h3⟩ | h
      · exact Or.inl ⟨c', r', hz, Steps.cons hs h1, h2, h3⟩
      · exact Or.inr h
    | tail hs hl' =>
      rename_i r1
      rcases ih n c r1 rfl hl' with ⟨c', r', hz, h1, h2, h3 | ⟨h3, h4⟩⟩ | h
      · exact Or.inl ⟨c', r', hz, h1, h2, Or.inl (Steps.cons hs h3)⟩
      · exact Or.inl ⟨c', r', hz, h1, h2, Or.inr ⟨h3, h4⟩⟩
      · exact Or.inr h
    | truncate hc =>
      rcases ih n c .emptyUnion rfl rfl with ⟨c', r', hz, h1, h2, h3 | ⟨h3, h4⟩⟩ | h
      · have := steps_emptyUnion h3 h2
        exact Or.inl ⟨c', r', hz, h1, h2, Or.inr ⟨this, steps_containsUnconditionalAllowOrDeny h1 hc⟩⟩
      · exact Or.inl ⟨c', r', hz, h1, h2, Or.inr ⟨h3, h4⟩⟩
      · exact Or.inr h
    | normalize hu ho =>
      exact Or.inr ⟨_, steps_unconditional rest⟩

theorem leaf_eq {W : World ConditionsMap} {Domain : W.Attributes → W.ConditionsData → Prop} {fQ : W.Attributes → W.ConditionsData → Decision}
    (Q : Authorizer W) (hL : Lawful Domain fQ Q)
    (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d) (hD : Domain a d)
    (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String)
    (hrt : ∀ c, rt n c = Q.evaluateConditions c d) (c : ConditionsAwareDecision ConditionsMap) (hr : Steps (W.truth d) (Q.conditionsAwareAuthorize a) c) :
    leaf rt n c = fQ a d := by
  have hwf : wellFormed (Q.conditionsAwareAuthorize a) = true := good_wellFormed (hL.sound.S1 a)
  obtain ⟨hwc, hsc⟩ := refines_referenceSemantics hr hwf
  have h3 := hL.L3 a d hc hD
  cases c with
  | unconditional dd => simp [leaf, referenceSemantics] at hsc ⊢; rw [h3]; exact hsc
  | conditionsMap hd ha m | emptyUnion | unionCons _ _ _ =>
    all_goals
      first
      | (have h4 := hL.L4 a d hc hD _ rfl hr
         have hm := referenceSemantics_mem (W.truth d) _ hwc
         rw [hsc, ← h3] at hm
         simp only [leaf, hrt, h4, hm, ite_true])

theorem buildUnion_cases (u : ConditionsAwareDecision ConditionsMap) : buildUnion true u = u ∨ ∃ d, buildUnion true u = .unconditional d := by
  unfold buildUnion
  simp only [Bool.not_true, Bool.false_eq_true, ite_false]
  cases (possibleDecisions u).theOnly with
  | none => exact Or.inl rfl
  | some d => exact Or.inr ⟨d, rfl⟩

theorem evaluateUnion_one (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (t : ConditionsMap → Decision) (n : String) (c : ConditionsAwareDecision ConditionsMap)
    (h : leaf rt n c = referenceSemantics t c) : evaluateUnion rt (.unionCons n c .emptyUnion) = referenceSemantics t (.unionCons n c .emptyUnion) := by
  simp [evaluateUnion, referenceSemantics, h]

theorem evaluateUnion_two (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (t : ConditionsMap → Decision) (n1 n2 : String) (c1 c2 : ConditionsAwareDecision ConditionsMap)
    (h1 : leaf rt n1 c1 = referenceSemantics t c1) (h2 : leaf rt n2 c2 = referenceSemantics t c2) :
    evaluateUnion rt (.unionCons n1 c1 (.unionCons n2 c2 .emptyUnion)) = referenceSemantics t (.unionCons n1 c1 (.unionCons n2 c2 .emptyUnion)) := by
  simp [evaluateUnion, referenceSemantics, h1, h2]

/-- Shape of every conditional refinement of a two-member chain decision. -/
theorem chain_refine_shape {W : World ConditionsMap} (A B : Authorizer W) (hn : namesAreValid A B = true)
    (a : W.Attributes) (d : W.ConditionsData) (x : ConditionsAwareDecision ConditionsMap) (hx : isUnconditional x = false)
    (hr : Refines (W.truth d) x ((chainOfTwo A B).conditionsAwareAuthorize a)) :
    (∃ c1, x = .unionCons A.name c1 .emptyUnion ∧ Steps (W.truth d) (A.conditionsAwareAuthorize a) c1 ∧ containsUnconditionalAllowOrDeny c1 = true) ∨
    (∃ c1 c2, x = .unionCons A.name c1 (.unionCons B.name c2 .emptyUnion) ∧ Steps (W.truth d) (A.conditionsAwareAuthorize a) c1 ∧
        Steps (W.truth d) (B.conditionsAwareAuthorize a) c2) := by
  have hcc : (chainOfTwo A B).conditionsAwareAuthorize a =
      (if containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true then buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion)
       else buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion))) := by
    simp [chainOfTwo, hn]
  unfold Refines at hr
  rw [hcc] at hr
  by_cases hcu : containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true
  · rw [if_pos hcu] at hr
    rcases buildUnion_cases (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion) with hb | ⟨dd, hb⟩
    · rw [hb] at hr
      rcases steps_unionCons hr A.name _ _ rfl rfl with ⟨c1, r', hz, h1, h2, h3 | ⟨h3, h4⟩⟩ | ⟨dd, hz⟩
      · have := steps_emptyUnion h3 h2; subst this; subst hz; exact Or.inl ⟨c1, rfl, h1, steps_containsUnconditionalAllowOrDeny h1 hcu⟩
      · subst h3; subst hz; exact Or.inl ⟨c1, rfl, h1, h4⟩
      · subst hz; simp [isUnconditional] at hx
    · rw [hb] at hr; have := steps_unconditional hr; subst this; simp [isUnconditional] at hx
  · rw [if_neg hcu] at hr
    rcases buildUnion_cases (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion)) with hb | ⟨dd, hb⟩
    · rw [hb] at hr
      rcases steps_unionCons hr A.name _ _ rfl (by simp [isList]) with ⟨c1, r', hz, h1, h2, h3 | ⟨h3, h4⟩⟩ | ⟨dd, hz⟩
      · rcases steps_unionCons h3 B.name _ _ rfl rfl with ⟨c2, r'', hz2, h5, h6, h7 | ⟨h7, h8⟩⟩ | ⟨dd, hz2⟩
        · have := steps_emptyUnion h7 h6; subst this; subst hz2; subst hz
          exact Or.inr ⟨c1, c2, rfl, h1, h5⟩
        · subst h7; subst hz2; subst hz; exact Or.inr ⟨c1, c2, rfl, h1, h5⟩
        · rw [hz2] at h2; simp [isList] at h2
      · subst h3; subst hz; exact Or.inl ⟨c1, rfl, h1, h4⟩
      · subst hz; simp [isUnconditional] at hx
    · rw [hb] at hr; have := steps_unconditional hr; subst this; simp [isUnconditional] at hx

theorem chain_L4 {W : World ConditionsMap} {domainA domainB : W.Attributes → W.ConditionsData → Prop} (A B : Authorizer W)
    (fA fB : W.Attributes → W.ConditionsData → Decision)
    (hLA : Lawful domainA fA A) (hLB : Lawful domainB fB B)
    (hn : namesAreValid A B = true) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (hDA : domainA a d) (hDB : domainB a d)
    (x : ConditionsAwareDecision ConditionsMap) (hx : isUnconditional x = false)
    (hr : Refines (W.truth d) x ((chainOfTwo A B).conditionsAwareAuthorize a)) :
    (chainOfTwo A B).evaluateConditions x d = chainFull fA fB a d := by
  have hA := hLA.sound.S1 a
  have hB := hLB.sound.S1 a
  have hn' := hn
  simp only [namesAreValid, Bool.and_eq_true, bne_iff_ne, ne_eq, decide_eq_true_eq] at hn'
  have hAB : (B.name == A.name) = false := by
    simp only [beq_eq_false_iff_ne, ne_eq]; exact fun h => hn'.2 h.symm
  have hrtA : ∀ c, route A B d A.name c = A.evaluateConditions c d := by intro c; simp [route]
  have hrtB : ∀ c, route A B d B.name c = B.evaluateConditions c d := by intro c; simp [route, hAB]
  have wch : wellFormed ((chainOfTwo A B).conditionsAwareAuthorize a) = true := good_wellFormed (chain_L1 A B hn a hA hB)
  obtain ⟨_, hsz⟩ := refines_referenceSemantics hr wch
  have h3 := chain_L3 A B fA fB hn a d hA hB (hLA.L3 a d hc hDA) (hLB.L3 a d hc hDB)
  have hev : ∀ n c r, (chainOfTwo A B).evaluateConditions (.unionCons n c r) d = evaluateUnion (route A B d) (.unionCons n c r) :=
    fun _ _ _ => rfl
  rcases chain_refine_shape A B hn a d x hx hr with ⟨c1, hz, h1, _⟩ | ⟨c1, c2, hz, h1, h2⟩
  · subst hz
    rw [hev, evaluateUnion_one _ (W.truth d) _ _ ?_, hsz, h3]
    have e1 := leaf_eq A hLA a d hc hDA (route A B d) A.name hrtA c1 h1
    rw [e1, hLA.L3 a d hc hDA, (refines_referenceSemantics h1 (good_wellFormed hA)).2]
  · subst hz
    rw [hev, evaluateUnion_two _ (W.truth d) _ _ _ _ ?_ ?_, hsz, h3]
    · have e1 := leaf_eq A hLA a d hc hDA (route A B d) A.name hrtA c1 h1
      rw [e1, hLA.L3 a d hc hDA, (refines_referenceSemantics h1 (good_wellFormed hA)).2]
    · have e2 := leaf_eq B hLB a d hc hDB (route A B d) B.name hrtB c2 h2
      rw [e2, hLB.L3 a d hc hDB, (refines_referenceSemantics h2 (good_wellFormed hB)).2]

/-! ### Soundness of the chain -/

/-- Decision-level core of A-9: if each member is Allow-sound and Deny-faithful (`r` is what
the member returns, `f` the reference), the first-non-NoOpinion fold is Allow-sound. -/
theorem chain_sound_of_deny_faithful (rA rB fA fB : Decision)
    (sA : rA = .allow → fA = .allow) (sB : rB = .allow → fB = .allow)
    (dA : fA = .deny → rA = .deny)
    (h : firstNonNoOpinion rA rB = .allow) : firstNonNoOpinion fA fB = .allow := by
  revert sA sB dA h
  cases rA <;> cases rB <;> cases fA <;> cases fB <;> decide

/-- Deny direction of the same fold. -/
theorem chain_deny_of_deny_faithful (rA rB fA fB : Decision)
    (sA : rA = .allow → fA = .allow)
    (dA : fA = .deny → rA = .deny) (dB : fB = .deny → rB = .deny)
    (h : firstNonNoOpinion fA fB = .deny) : firstNonNoOpinion rA rB = .deny := by
  revert sA dA dB h
  cases rA <;> cases rB <;> cases fA <;> cases fB <;> decide

/-- Negative: a member that fails closed to `NoOpinion` where `full = Deny` (never Allow
wrongly) makes the chain serve what the reference denies (review C4). -/
theorem fail_closed_to_noOpinion_is_fail_open :
    ∃ rA rB fA fB : Decision,
      (rA = .allow → fA = .allow) ∧ (rB = .allow → fB = .allow) ∧
      firstNonNoOpinion rA rB = .allow ∧ firstNonNoOpinion fA fB ≠ .allow :=
  ⟨.noOpinion, .allow, .deny, .allow, by decide, by decide, by decide, by decide⟩

/-- Order-level: the one-sided fold-down clause S2 is preserved by `firstNonNoOpinion`. -/
theorem firstNonNoOpinion_S2 (rA rB fA fB : Decision)
    (a1 : rA.rank ≤ fA.rank) (a2 : fA = .deny → rA = .deny)
    (b1 : rB.rank ≤ fB.rank) (b2 : fB = .deny → rB = .deny) :
    (firstNonNoOpinion rA rB).rank ≤ (firstNonNoOpinion fA fB).rank ∧ (firstNonNoOpinion fA fB = .deny → firstNonNoOpinion rA rB = .deny) := by
  revert a1 a2 b1 b2
  cases rA <;> cases rB <;> cases fA <;> cases fB <;> decide

theorem chain_referenceSemantics {W : World ConditionsMap} (A B : Authorizer W) (hn : namesAreValid A B = true) (a : W.Attributes)
    (t : ConditionsMap → Decision) (hA : good (A.conditionsAwareAuthorize a) = true) (hB : good (B.conditionsAwareAuthorize a) = true) :
    referenceSemantics t ((chainOfTwo A B).conditionsAwareAuthorize a) = firstNonNoOpinion (referenceSemantics t (A.conditionsAwareAuthorize a)) (referenceSemantics t (B.conditionsAwareAuthorize a)) := by
  have wA : wellFormed (A.conditionsAwareAuthorize a) = true := good_wellFormed hA
  have wB : wellFormed (B.conditionsAwareAuthorize a) = true := good_wellFormed hB
  have hcc : (chainOfTwo A B).conditionsAwareAuthorize a =
      (if containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true then buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion)
       else buildUnion true (ConditionsAwareDecision.unionCons A.name (A.conditionsAwareAuthorize a) (ConditionsAwareDecision.unionCons B.name (B.conditionsAwareAuthorize a) ConditionsAwareDecision.emptyUnion))) := by
    simp [chainOfTwo, hn]
  rw [hcc]
  by_cases hcu : containsUnconditionalAllowOrDeny (A.conditionsAwareAuthorize a) = true
  · rw [if_pos hcu, referenceSemantics_buildUnion _ _ (by simp [wellFormed, isList, wA])]
    have := containsUnconditionalAllowOrDeny_referenceSemantics t _ wA hcu
    simp [referenceSemantics, firstNonNoOpinion, this]
  · rw [if_neg hcu, referenceSemantics_buildUnion _ _ (by simp [wellFormed, isList, wA, wB])]
    by_cases h : referenceSemantics t (A.conditionsAwareAuthorize a) = .noOpinion <;> by_cases h' : referenceSemantics t (B.conditionsAwareAuthorize a) = .noOpinion <;>
      simp [referenceSemantics, firstNonNoOpinion, h, h']

theorem leaf_unconditional (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (d : Decision) : leaf rt n (.unconditional d) = d := rfl

theorem leaf_conditionsMap (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (c : ConditionsAwareDecision ConditionsMap) (hu : isUnconditional c = false) :
    leaf rt n c = if (possibleDecisions c).has (rt n c) = true then rt n c else failureDecision c := by
  cases c <;> simp_all [leaf, isUnconditional]

/-- Leaf facts for a member that is `Sound`: its walk value on a refinement `c`. -/
theorem leaf_allow {W : World ConditionsMap} {full : W.Attributes → W.ConditionsData → Decision} (Q : Authorizer W)
    (hS : Sound full Q) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (hrt : ∀ c, rt n c = Q.evaluateConditions c d)
    (c : ConditionsAwareDecision ConditionsMap) (hr : Steps (W.truth d) (Q.conditionsAwareAuthorize a) c) :
    leaf rt n c = .allow → full a d = .allow := by
  obtain ⟨hwc, hsc⟩ := refines_referenceSemantics hr (good_wellFormed (hS.S1 a))
  intro h
  cases hu : isUnconditional c with
  | true =>
    cases c with
    | unconditional dd =>
      simp only [leaf_unconditional] at h; simp only [referenceSemantics] at hsc
      exact hS.S3 a d hc (by rw [← hsc]; exact h)
    | conditionsMap _ _ _ | emptyUnion | unionCons _ _ _ => simp [isUnconditional] at hu
  | false =>
    rw [leaf_conditionsMap rt n c hu, hrt] at h
    by_cases hp : (possibleDecisions c).has (Q.evaluateConditions c d) = true
    · rw [if_pos hp] at h
      exact hS.S3e a d hc c hu hr h
    · rw [if_neg hp] at h
      exact absurd h (failureDecision_ne_allow c)

theorem leaf_deny {W : World ConditionsMap} {full : W.Attributes → W.ConditionsData → Decision} (Q : Authorizer W)
    (hS : Sound full Q) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (hrt : ∀ c, rt n c = Q.evaluateConditions c d)
    (c : ConditionsAwareDecision ConditionsMap) (hr : Steps (W.truth d) (Q.conditionsAwareAuthorize a) c) :
    full a d = .deny → leaf rt n c = .deny := by
  obtain ⟨hwc, hsc⟩ := refines_referenceSemantics hr (good_wellFormed (hS.S1 a))
  intro hf
  have h4 := hS.S4 a d hc hf
  cases hu : isUnconditional c with
  | true =>
    cases c with
    | unconditional dd => simp only [referenceSemantics] at hsc; rw [leaf_unconditional, hsc]; exact h4
    | conditionsMap _ _ _ | emptyUnion | unionCons _ _ _ => simp [isUnconditional] at hu
  | false =>
    have hm := referenceSemantics_mem (W.truth d) c hwc
    rw [hsc, h4] at hm
    have h1 := hS.S4e a d hc c hu hr hf
    rw [leaf_conditionsMap rt n c hu, hrt, h1]
    simp [hm]

/-- With a head that still contains an unconditional Allow/Deny, the walk value is `Deny` as
soon as the reference value is Deny and the routed evaluation is not Allow. -/
theorem leaf_deny_of_containsUnconditionalAllowOrDeny (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (t : ConditionsMap → Decision)
    (c : ConditionsAwareDecision ConditionsMap) (hw : wellFormed c = true) (hcu : containsUnconditionalAllowOrDeny c = true) (hsd : referenceSemantics t c = .deny)
    (hna : isUnconditional c = false → rt n c ≠ .allow) : leaf rt n c = .deny := by
  have hm := referenceSemantics_mem t c hw
  rw [hsd] at hm
  cases hu : isUnconditional c with
  | true =>
    cases c with
    | unconditional dd => simp only [referenceSemantics] at hsd; rw [leaf_unconditional, hsd]
    | conditionsMap _ _ _ | emptyUnion | unionCons _ _ _ => simp [isUnconditional] at hu
  | false =>
    have hna := hna hu
    have hn0 : (possibleDecisions c).noOpinion = false := by rw [possibleDecisions_noOpinion c hu, hcu]; rfl
    rw [leaf_conditionsMap rt n c hu]
    by_cases hp : (possibleDecisions c).has (rt n c) = true
    · simp only [hp, ite_true]
      revert hp hna hn0
      generalize rt n c = q
      generalize possibleDecisions c = s
      rcases s with ⟨x, y, z⟩
      cases q <;> simp [DecisionSet.has]
    · have hm' : (possibleDecisions c).deny = true := hm
      rw [if_neg hp]; unfold failureDecision; simp [hm']

theorem chainFull_eq {W : World ConditionsMap} (fA fB : W.Attributes → W.ConditionsData → Decision) (a : W.Attributes) (d : W.ConditionsData) :
    chainFull fA fB a d = firstNonNoOpinion (fA a d) (fB a d) := rfl

theorem route_A {W : World ConditionsMap} (A B : Authorizer W) (d : W.ConditionsData) (c : ConditionsAwareDecision ConditionsMap) :
    route A B d A.name c = A.evaluateConditions c d := by simp [route]

theorem route_B {W : World ConditionsMap} (A B : Authorizer W) (hn : namesAreValid A B = true) (d : W.ConditionsData)
    (c : ConditionsAwareDecision ConditionsMap) : route A B d B.name c = B.evaluateConditions c d := by
  have hn' := hn
  simp only [namesAreValid, Bool.and_eq_true, bne_iff_ne, ne_eq, decide_eq_true_eq] at hn'
  have hAB : (B.name == A.name) = false := by
    simp only [beq_eq_false_iff_ne, ne_eq]; exact fun h => hn'.2 h.symm
  simp [route, hAB]

theorem evaluateUnion_one_leaf (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n : String) (c : ConditionsAwareDecision ConditionsMap) :
    evaluateUnion rt (.unionCons n c .emptyUnion) = leaf rt n c := by
  by_cases h : leaf rt n c = .noOpinion <;> simp [evaluateUnion, h]

theorem evaluateUnion_two_first (rt : String → ConditionsAwareDecision ConditionsMap → Decision) (n1 n2 : String) (c1 c2 : ConditionsAwareDecision ConditionsMap) :
    evaluateUnion rt (.unionCons n1 c1 (.unionCons n2 c2 .emptyUnion)) = firstNonNoOpinion (leaf rt n1 c1) (leaf rt n2 c2) := by
  by_cases h : leaf rt n1 c1 = .noOpinion <;> by_cases h' : leaf rt n2 c2 = .noOpinion <;>
    simp [evaluateUnion, firstNonNoOpinion, h, h']

/-- **A-1 (Sound part)**: the two-member chain is `Sound` w.r.t. `chainFull` when both members
are `Sound` and the names are valid. -/
theorem chain_sound {W : World ConditionsMap} {fA fB : W.Attributes → W.ConditionsData → Decision} (A B : Authorizer W)
    (hSA : Sound fA A) (hSB : Sound fB B) (hn : namesAreValid A B = true) :
    Sound (chainFull fA fB) (chainOfTwo A B) := by
  have hev : ∀ n c r d, (chainOfTwo A B).evaluateConditions (.unionCons n c r) d = evaluateUnion (route A B d) (.unionCons n c r) :=
    fun _ _ _ _ => rfl
  refine ⟨fun a => chain_L1 A B hn a (hSA.S1 a) (hSB.S1 a), ?_, ?_, ?_, ?_, ?_⟩
  · intro a
    have h := chain_foldDown A B hn a (hSA.S1 a) (hSB.S1 a)
    have hA := hSA.S2 a
    have hB := hSB.S2 a
    have := firstNonNoOpinion_S2 _ _ _ _ hA.1 hA.2 hB.1 hB.2
    rw [h] at this
    exact this
  · intro a d hc h
    rw [chainFull_eq]
    rw [chain_referenceSemantics A B hn a _ (hSA.S1 a) (hSB.S1 a)] at h
    exact chain_sound_of_deny_faithful _ _ _ _ (hSA.S3 a d hc)
      (hSB.S3 a d hc) (fun hf => hSA.S4 a d hc hf) h
  · intro a d hc x hx hr h
    rw [chainFull_eq]
    rcases chain_refine_shape A B hn a d x hx hr with ⟨c1, hz, h1, _⟩ | ⟨c1, c2, hz, h1, h2⟩
    · subst hz
      rw [hev, evaluateUnion_one_leaf] at h
      have := leaf_allow A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1 h
      rw [this]; simp [firstNonNoOpinion]
    · subst hz
      rw [hev, evaluateUnion_two_first] at h
      exact chain_sound_of_deny_faithful _ _ _ _
        (leaf_allow A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1)
        (leaf_allow B hSB a d hc (route A B d) B.name (route_B A B hn d) c2 h2)
        (leaf_deny A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1) h
  · intro a d hc hf
    rw [chain_referenceSemantics A B hn a _ (hSA.S1 a) (hSB.S1 a)]
    rw [chainFull_eq] at hf
    exact chain_deny_of_deny_faithful _ _ _ _ (hSA.S3 a d hc) (fun h => hSA.S4 a d hc h)
      (fun h => hSB.S4 a d hc h) hf
  · intro a d hc x hx hr hf
    rw [chainFull_eq] at hf
    rcases chain_refine_shape A B hn a d x hx hr with ⟨c1, hz, h1, hcua⟩ | ⟨c1, c2, hz, h1, h2⟩
    · subst hz
      rw [hev, evaluateUnion_one_leaf]
      by_cases hfa : fA a d = .deny
      · exact leaf_deny A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1 hfa
      · have hfa' : fA a d = .noOpinion := by
          revert hf hfa; cases fA a d <;> simp [firstNonNoOpinion]
        obtain ⟨hw1, hs1⟩ := refines_referenceSemantics h1 (good_wellFormed (hSA.S1 a))
        have hne := containsUnconditionalAllowOrDeny_referenceSemantics (W.truth d) c1 hw1 hcua
        have hna : referenceSemantics (W.truth d) c1 ≠ .allow := fun h => by
          have := hSA.S3 a d hc (by rw [← hs1]; exact h)
          rw [hfa'] at this; exact absurd this (by decide)
        have hsd : referenceSemantics (W.truth d) c1 = .deny := by
          revert hne hna; cases referenceSemantics (W.truth d) c1 <;> simp
        refine leaf_deny_of_containsUnconditionalAllowOrDeny (route A B d) A.name (W.truth d) c1 hw1 hcua hsd ?_
        intro hu h
        rw [route_A] at h
        have := hSA.S3e a d hc c1 hu h1 h
        rw [hfa'] at this; exact absurd this (by decide)
    · subst hz
      rw [hev, evaluateUnion_two_first]
      exact chain_deny_of_deny_faithful _ _ _ _
        (leaf_allow A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1)
        (leaf_deny A hSA a d hc (route A B d) A.name (route_A A B d) c1 h1)
        (leaf_deny B hSB a d hc (route A B d) B.name (route_B A B hn d) c2 h2) hf

/-- **A-1 (`chain_lawful`)**: if both members are `Lawful` and names are valid and distinct,
the union authorizer is `Lawful` with `full_chain = firstNonNoOpinion (members.map full)`,
on the domain where both members are in their domain. -/
theorem chain_lawful {W : World ConditionsMap} {domainA domainB : W.Attributes → W.ConditionsData → Prop}
    {fA fB : W.Attributes → W.ConditionsData → Decision} (A B : Authorizer W)
    (hLA : Lawful domainA fA A) (hLB : Lawful domainB fB B) (hn : namesAreValid A B = true) :
    Lawful (fun a d => domainA a d ∧ domainB a d) (chainFull fA fB) (chainOfTwo A B) where
  sound := chain_sound A B hLA.sound hLB.sound hn
  L2 a d hc hD := by
    have h := chain_foldDown A B hn a (hLA.sound.S1 a) (hLB.sound.S1 a)
    show firstNonNoOpinion (A.authorize a) (B.authorize a) = _
    rw [hLA.L2 a d hc hD.1, hLB.L2 a d hc hD.2, h]
  L3 a d hc hD := chain_L3 A B fA fB hn a d (hLA.sound.S1 a) (hLB.sound.S1 a)
    (hLA.L3 a d hc hD.1) (hLB.L3 a d hc hD.2)
  L4 a d hc hD x hx hr := chain_L4 A B fA fB hLA hLB hn a d hc hD.1 hD.2 x hx hr

end K8sAuthz
