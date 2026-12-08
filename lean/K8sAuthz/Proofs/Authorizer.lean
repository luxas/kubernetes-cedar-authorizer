import K8sAuthz.Spec.Authorizer
import K8sAuthz.Proofs.Evaluate

/-! # Proofs for `K8sAuthz.Spec.Authorizer` -/

namespace K8sAuthz

namespace ConditionsAwareDecision

variable {ConditionsData : Type}

theorem good_unconditional (decision : Decision) :
    (unconditional decision : ConditionsAwareDecision ConditionsData).good = true := rfl

theorem good_conditionsMap {m : ConditionsMap ConditionsData} (h : m.wellFormed = true) :
    (conditionsMap m).good = true := by
  simp only [good, wellFormed, h, isUnconditional, Bool.false_or, Bool.true_and, failureDecision,
    possibleDecisions, ConditionsMap.possibleDecisions]
  by_cases hD : m.denyConditions.isEmpty = true <;> simp [DecisionSet.has, hD]

/-- From `good`: a conditional decision's failure decision is one of its possible decisions. -/
theorem good_failureDecision {x : ConditionsAwareDecision ConditionsData} (h : x.good = true)
    (hu : x.isUnconditional = false) : x.possibleDecisions.has x.failureDecision = true := by
  simp [good, hu] at h; exact h.2

theorem possibleDecisions_unconditional_has (d e : Decision) :
    (unconditional d : ConditionsAwareDecision ConditionsData).possibleDecisions.has e = decide (d = e) := by
  simp [possibleDecisions, DecisionSet.has_singleton]

end ConditionsAwareDecision

open ConditionsAwareDecision

variable {W : World}

theorem guard_guarded : GuardGuarded := by
  intro W A
  refine ⟨?_, ?_, ?_⟩
  · intro x d hu hg
    simp only [guard, hu, Bool.false_eq_true, ite_false]
    split
    · assumption
    · exact good_failureDecision hg hu
  · intro x d hu
    simp [guard, hu]
  · intro x d h
    simp only [guard] at h
    split at h
    · exact absurd h (failureDecision_ne_allow x)
    · split at h
      · rename_i hp; rw [h] at hp; exact hp
      · exact absurd h (failureDecision_ne_allow x)

theorem guard_inert : GuardInert := by
  intro W Domain full refinements A hL a d hc hD x hx hu
  have hp := hL.fullPossible a d hc hD x hx
  have he := hL.exactEvaluate a d hc hD x hx hu
  simp [guard, hu, he, hp]

theorem guard_sound : GuardSound := by
  intro W full refinements A hS
  refine ⟨hS.issuedGood, hS.issued, hS.refinementsGood, hS.interpretationNone, hS.selfEvaluationAgrees,
    hS.authorizeNotMorePermissive, hS.allowSoundUnconditional, ?_, ?_⟩
  · intro a d hc x hx hu h
    have : A.evaluateConditions x d = .allow := by
      simp only [guard, hu, Bool.false_eq_true, ite_false] at h
      by_cases hp : x.possibleDecisions.has (A.evaluateConditions x d) = true
      · simpa [hp] using h
      · exact absurd (by simpa [hp] using h) (failureDecision_ne_allow x)
    exact hS.allowSoundEvaluate a d hc x hx hu this
  · intro a d hc hf x hx
    obtain ⟨h1, h2, h3⟩ := hS.denyFaithful a d hc hf x hx
    refine ⟨h1, h2, ?_⟩
    intro hu
    have he := h3 hu
    simp [guard, hu, he, DecisionSet.has, h1]

theorem guard_lawful : GuardLawful := by
  intro W Domain full refinements A hL
  refine ⟨guard_sound A hL.sound, hL.authorizeFoldDown, hL.fullPossible, hL.exactUnconditional, ?_⟩
  intro a d hc hD x hx hu
  rw [guard_inert A hL a d hc hD x hx hu]
  exact hL.exactEvaluate a d hc hD x hx hu

/-- Conditions without an evaluate function of their own satisfy the self-evaluation law. -/
theorem selfEvaluationAgrees_of_evaluate_none (A : Authorizer W)
    (h : ∀ a m, A.conditionsAwareAuthorize a = .conditionsMap m → ∀ c ∈ m.all, c.evaluate = none) :
    SelfEvaluationAgrees A := by
  intro a d m evaluateConditionFn _ hissued _ c hmem
  left
  simp [Condition.selfEvaluate, h a m hissued c hmem]

theorem Decision.eq_allow_of_rank {x y : Decision} (h : Decision.rank .allow ≤ x.rank) (hx : x.rank ≤ y.rank) :
    y = .allow := by
  cases x <;> cases y <;> simp_all [Decision.rank]

theorem Decision.eq_deny_of_rank {x y : Decision} (h : y.rank ≤ Decision.rank .deny) (hx : x.rank ≤ y.rank) :
    x = .deny := by
  cases x <;> cases y <;> simp_all [Decision.rank]

theorem sound_of_plain : SoundOfPlain := by
  intro W full A hgood hnounion hinone hself hauth huncond hmap heval
  -- what a refinement of such an authorizer looks like
  have key : ∀ a d, W.Consistent a d → ∀ x, plainRefinements A a d x →
      (∃ y, x = .unconditional y ∧ y.rank ≤ (full a d).rank ∧
        A.conditionsAwareAuthorize a = .unconditional y) ∨
      ∃ m f, A.conditionsAwareAuthorize a = .conditionsMap m ∧ A.interpretation d = some f ∧
        (m.evaluate f).rank ≤ (full a d).rank ∧
        (x = .unconditional (m.evaluate f) ∨
          ∃ refined, x = .conditionsMap refined ∧ refined.Refines f m) := by
    intro a d hc x hx
    unfold plainRefinements at hx
    cases h : A.conditionsAwareAuthorize a with
    | unconditional y =>
      rw [h] at hx
      exact Or.inl ⟨y, hx, huncond a d y hc h, rfl⟩
    | conditionsMap m =>
      obtain ⟨f, hf, hle⟩ := hmap a d m hc h
      rw [h] at hx
      simp only [hf] at hx
      exact Or.inr ⟨m, f, rfl, hf, hle, hx⟩
    | union inner => exact absurd h (hnounion a inner)
  have hissued : ∀ a d, W.Consistent a d → plainRefinements A a d (A.conditionsAwareAuthorize a) := by
    intro a d hc
    unfold plainRefinements
    cases h : A.conditionsAwareAuthorize a with
    | unconditional y => rfl
    | conditionsMap m =>
      obtain ⟨f, hf, _⟩ := hmap a d m hc h
      simp only [hf]
      have hw : m.wellFormed = true := by
        have := hgood a
        rw [h] at this
        simp [good, wellFormed] at this
        exact this.1
      exact Or.inr ⟨m, rfl, ConditionsMap.refines_refl f m hw⟩
    | union inner => exact absurd h (hnounion a inner)
  -- the evaluator on a conditional refinement is no more permissive than `full`
  have hevalLe : ∀ a d, W.Consistent a d → ∀ x, plainRefinements A a d x → x.isUnconditional = false →
      (A.evaluateConditions x d).rank ≤ (full a d).rank ∧
      ∃ refined f, x = .conditionsMap refined ∧ (refined.evaluate f).rank ≤ (full a d).rank ∧
        (A.evaluateConditions x d).rank ≤ (refined.evaluate f).rank := by
    intro a d hc x hx hu
    rcases key a d hc x hx with ⟨y, rfl, _⟩ | ⟨m, f, hcaa, hf, hle, rfl | ⟨refined, rfl, hr⟩⟩
    · simp [isUnconditional] at hu
    · simp [isUnconditional] at hu
    · have h1 := heval a d m f refined hc hcaa hf hr
      have h2 := h1
      rw [hr.2.2.2.2] at h2
      exact ⟨Nat.le_trans h2 hle, refined, f, rfl, by rw [hr.2.2.2.2]; exact hle, h1⟩
  refine ⟨hgood, hissued, ?_, hinone, hself, hauth, ?_, ?_, ?_⟩
  · intro a d hc x hx
    rcases key a d hc x hx with ⟨y, rfl, _⟩ | ⟨m, f, _, _, _, rfl | ⟨refined, rfl, hr⟩⟩
    · exact good_unconditional _
    · exact good_unconditional _
    · exact good_conditionsMap hr.2.2.2.1
  · intro a d hc hx
    rcases key a d hc _ hx with ⟨y, h, hle, _⟩ | ⟨m, f, _, _, hle, h | ⟨refined, h, _⟩⟩
    · injection h with h; subst h; exact Decision.eq_allow_of_rank (by simp [Decision.rank]) hle
    · injection h with h; rw [← h] at hle; exact Decision.eq_allow_of_rank (by simp [Decision.rank]) hle
    · cases h
  · intro a d hc x hx hu h
    have := (hevalLe a d hc x hx hu).1
    rw [h] at this
    exact Decision.eq_allow_of_rank (by simp [Decision.rank]) this
  · intro a d hc hf x hx
    have hfd : (full a d).rank = Decision.rank .deny := by rw [hf]
    rcases key a d hc x hx with ⟨y, rfl, hle, _⟩ | ⟨m, f, hcaa, hf', hle, rfl | ⟨refined, rfl, hr⟩⟩
    · have := Decision.eq_deny_of_rank (x := y) (y := full a d) (Nat.le_of_eq hfd) hle
      subst this
      exact ⟨by simp [possibleDecisions, DecisionSet.singleton], fun _ => rfl,
        fun hu => by simp [isUnconditional] at hu⟩
    · have := Decision.eq_deny_of_rank (x := m.evaluate f) (y := full a d) (Nat.le_of_eq hfd) hle
      rw [this]
      exact ⟨by simp [possibleDecisions, DecisionSet.singleton], fun _ => rfl,
        fun hu => by simp [isUnconditional] at hu⟩
    · have hf2 : (refined.evaluate f).rank ≤ (full a d).rank := by rw [hr.2.2.2.2]; exact hle
      have hd : refined.evaluate f = .deny := Decision.eq_deny_of_rank (Nat.le_of_eq hfd) hf2
      have hev : A.evaluateConditions (.conditionsMap refined) d = .deny := by
        have h3 := heval a d m f refined hc hcaa hf' hr
        rw [hd] at h3
        exact Decision.eq_deny_of_rank (by simp [Decision.rank]) h3
      refine ⟨?_, fun hu => by simp [isUnconditional] at hu, fun _ => hev⟩
      have := ConditionsMap.evaluate_mem_possibleDecisions f refined
      rw [hd] at this
      simpa [possibleDecisions, DecisionSet.has] using this

theorem lawful_of_plain_on : LawfulOfPlainOn := by
  intro W Domain full A hgood hnounion hinone hself hauth huncond hmap heval hauthD huncondD hmapD hevalD
  have hS := sound_of_plain full A hgood hnounion hinone hself hauth huncond hmap heval
  -- what a refinement looks like, in the domain
  have key : ∀ a d, W.Consistent a d → Domain a d → ∀ x, plainRefinements A a d x →
      x = .unconditional (full a d) ∨
      ∃ m f refined, A.conditionsAwareAuthorize a = .conditionsMap m ∧ A.interpretation d = some f ∧
        x = .conditionsMap refined ∧ refined.Refines f m ∧ m.evaluate f = full a d := by
    intro a d hc hD x hx
    unfold plainRefinements at hx
    cases h : A.conditionsAwareAuthorize a with
    | unconditional y =>
      rw [h] at hx
      left
      rw [show x = unconditional y from hx, huncondD a d y hc hD h]
    | conditionsMap m =>
      obtain ⟨f, hf, _⟩ := hmap a d m hc h
      rw [h] at hx
      simp only [hf] at hx
      rcases hx with hx | ⟨refined, hx, hr⟩
      · left; rw [hx, hmapD a d m f hc hD h hf]
      · right; exact ⟨m, f, refined, rfl, hf, hx, hr, hmapD a d m f hc hD h hf⟩
    | union inner => exact absurd h (hnounion a inner)
  have hevalRefined : ∀ a d, W.Consistent a d → Domain a d → ∀ x, plainRefinements A a d x →
      x.isUnconditional = false → A.evaluateConditions x d = full a d := by
    intro a d hc hD x hx hu
    rcases key a d hc hD x hx with rfl | ⟨m, f, refined, hcaa, hf, rfl, hr, hfull⟩
    · simp [isUnconditional] at hu
    · rw [hevalD a d m f refined hc hD hcaa hf hr, hr.2.2.2.2, hfull]
  refine ⟨hS, hauthD, ?_, ?_, ?_⟩
  · intro a d hc hD x hx
    rcases key a d hc hD x hx with rfl | ⟨m, f, refined, _, _, rfl, hr, hfull⟩
    · simp [possibleDecisions_unconditional_has]
    · rw [← hfull, ← hr.2.2.2.2]
      exact ConditionsMap.evaluate_mem_possibleDecisions f refined
  · intro a d hc hD y hx
    rcases key a d hc hD _ hx with h | ⟨m, f, refined, _, _, h, _⟩
    · injection h
    · cases h
  · intro a d hc hD x hx hu; exact hevalRefined a d hc hD x hx hu

theorem lawful_of_plain : LawfulOfPlain := by
  intro W Domain full A hgood hauth hnounion hinone hself huncond hmap heval
  have hfold : ∀ a d m f, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      A.interpretation d = some f → full a d = m.evaluate f := by
    intro a d m f hc h hf
    obtain ⟨f', hf', hfull⟩ := hmap a d m hc h
    rw [hf] at hf'
    cases hf'
    exact hfull
  refine lawful_of_plain_on Domain full A hgood hnounion hinone hself
    (fun a => by rw [hauth a]; exact ⟨Nat.le_refl _, id⟩)
    (fun a d decision hc h => Nat.le_of_eq (by rw [huncond a d decision hc h]))
    (fun a d m hc h => by
      obtain ⟨f, hf, hfull⟩ := hmap a d m hc h
      exact ⟨f, hf, Nat.le_of_eq (by rw [hfull])⟩)
    (fun a d m f refined hc h hf hr => Nat.le_of_eq (by rw [heval d f refined hf]))
    (fun a d _ _ => hauth a)
    (fun a d decision hc _ h => (huncond a d decision hc h).symm)
    (fun a d m f hc _ h hf => (hfold a d m f hc h hf).symm)
    (fun a d m f refined hc _ h hf hr => heval d f refined hf)

theorem unaware_evaluateConditions : UnawareEvaluateConditions := fun _ _ _ => rfl

theorem lawful_of_unaware : LawfulOfUnaware := by
  intro W authorize
  refine lawful_of_plain_on _ _ (unaware authorize) (fun _ => rfl) (fun _ _ h => by cases h)
    (fun _ _ => rfl) (selfEvaluationAgrees_of_evaluate_none _ (fun _ _ h => by cases h))
    (fun _ => ⟨Nat.le_refl _, id⟩) ?_ (fun _ _ _ _ h => by cases h) (fun _ _ _ _ _ _ _ h => by cases h)
    (fun _ _ _ _ => rfl) ?_ (fun _ _ _ _ _ _ _ h => by cases h) (fun _ _ _ _ _ _ _ _ h => by cases h)
  · intro a d decision _ h
    injection h with h
    rw [← h]
    exact Nat.le_refl _
  · intro a d decision _ _ h
    injection h with h
    exact h.symm

theorem conditionsMap_means_fold : ConditionsMapMeansFold := by
  intro W Domain full A hL a d m f hc hD hcaa hf
  have hx : plainRefinements A a d (.unconditional (m.evaluate f)) := by
    unfold plainRefinements
    rw [hcaa]
    simp [hf]
  exact (hL.exactUnconditional a d hc hD _ hx).symm

theorem plain_partialEvaluationSafe : PlainPartialEvaluationSafe := by
  intro W A fn hnounion hsome hagree a d hc
  unfold plainRefinements
  cases h : A.conditionsAwareAuthorize a with
  | unconditional y => simp [ConditionsAwareDecision.partiallyEvaluate]
  | conditionsMap m =>
    obtain ⟨f, hf⟩ := hsome a d m hc h
    simp only [hf, ConditionsAwareDecision.partiallyEvaluate]
    exact ConditionsMap.partiallyEvaluate_refines (fn d) f m (hagree a d m f hc h hf)
  | union inner => exact absurd h (hnounion a inner)

theorem effectiveConditionEvaluationResult_agreesWithInterpretation :
    EffectiveConditionEvaluationResultAgreesWithInterpretation := by
  intro W A maybeEvaluateConditionFunc hself hmaybe a d m evaluateConditionFn hc hissued hinterpretation c hmem
  rcases hself a d m evaluateConditionFn hc hissued hinterpretation c hmem with hown | hown
  · have hfallback := hmaybe a d m evaluateConditionFn hc hissued hinterpretation c hmem
    simp only at hown
    simpa [AgreesOn, effectiveConditionEvaluationResult, hown] using hfallback
  · right
    simp only at hown
    simp only [effectiveConditionEvaluationResult, hown]
    cases evaluateConditionFn c <;> rfl

theorem effectiveResult_eq_interpretation : EffectiveResultIsInterpretation := by
  intro ConditionsData f data c h
  unfold effectiveResult
  rcases h with e | e
  · simp only at e; simp [e]
  · simp only at e
    rw [e]
    cases f c <;> rfl

theorem lawful_of_empty_consistent : LawfulOfEmptyConsistent := by
  intro W Domain full refinements A hE hgood hinone hauth
  exact ⟨⟨hgood, fun a d hc => absurd hc (hE a d), fun a d hc => absurd hc (hE a d), hinone,
    fun a d _ _ hc => absurd hc (hE a d), hauth,
    fun a d hc => absurd hc (hE a d), fun a d hc => absurd hc (hE a d), fun a d hc => absurd hc (hE a d)⟩,
    fun a d hc => absurd hc (hE a d), fun a d hc => absurd hc (hE a d), fun a d hc => absurd hc (hE a d),
    fun a d hc => absurd hc (hE a d)⟩

theorem lawful_of_issued_only : LawfulOfIssuedOnly := by
  intro W Domain full refinements A hL
  have hS := hL.sound
  refine ⟨⟨hS.issuedGood, fun _ _ _ => rfl, ?_, hS.interpretationNone, hS.selfEvaluationAgrees,
    hS.authorizeNotMorePermissive, ?_, ?_, ?_⟩,
    hL.authorizeFoldDown, ?_, ?_, ?_⟩
  · intro a d _ x hx
    subst hx
    exact hS.issuedGood a
  · intro a d hc hx
    exact hS.allowSoundUnconditional a d hc (hx ▸ hS.issued a d hc)
  · intro a d hc x hx
    subst hx
    exact hS.allowSoundEvaluate a d hc _ (hS.issued a d hc)
  · intro a d hc hfull x hx
    subst hx
    exact hS.denyFaithful a d hc hfull _ (hS.issued a d hc)
  · intro a d hc hD x hx
    subst hx
    exact hL.fullPossible a d hc hD _ (hS.issued a d hc)
  · intro a d hc hD decision hx
    exact hL.exactUnconditional a d hc hD decision (hx ▸ hS.issued a d hc)
  · intro a d hc hD x hx
    subst hx
    exact hL.exactEvaluate a d hc hD _ (hS.issued a d hc)

theorem partialEvaluation_exact : PartialEvaluationExact := by
  intro W Domain full refinements A fn hL hsafe a d hc hD
  have hr := hsafe a d hc
  refine ⟨fun decision h => ?_, fun h => hL.exactEvaluate a d hc hD _ hr h⟩
  rw [h] at hr
  exact hL.exactUnconditional a d hc hD decision hr

theorem partialEvaluation_allowSound : PartialEvaluationAllowSound := by
  intro W full refinements A fn hS hsafe a d hc
  have hr := hsafe a d hc
  refine ⟨fun h => ?_, fun h => hS.allowSoundEvaluate a d hc _ hr h⟩
  rw [h] at hr
  exact hS.allowSoundUnconditional a d hc hr

end K8sAuthz
