import K8sAuthz.Spec.Reads
import K8sAuthz.Proofs.Enforcement

/-! # Proofs for `K8sAuthz.Spec.Selectors` and `K8sAuthz.Spec.Reads` -/

namespace K8sAuthz

open ConditionsAwareDecision

theorem selectors_only_narrow : SelectorsOnlyNarrow :=
  ⟨fun _ _ _ hsub hall requirement hmem => hall requirement (hsub requirement hmem),
   fun _ _ _ hsub hall requirement hmem => hall requirement (hsub requirement hmem)⟩

theorem exactMatch_is_named : ExactMatchIsNamed := by
  intro requirements field value fields
  induction requirements with
  | nil => intro h; simp [requiresExactMatch] at h
  | cons requirement rest ih =>
    intro h hall
    have hrest : FieldSelectorRequirement.AllMatch rest fields :=
      fun r hr => hall r (List.mem_cons_of_mem _ hr)
    obtain ⟨key, operator, values⟩ := requirement
    cases operator <;> simp only [requiresExactMatch] at h <;> try exact ih h hrest
    cases values with
    | nil => exact ih h hrest
    | cons v tail =>
      cases tail with
      | nil =>
        by_cases hk : key = field
        · simp only [hk, ite_true, Option.some.injEq] at h
          have hm := hall ⟨key, .FieldSelectorOpIn, [v]⟩ (List.mem_cons_self ..)
          simp only [FieldSelectorRequirement.Matches, List.mem_singleton] at hm
          rw [← hk, hm, h]
        · simp only [hk, ite_false] at h
          exact ih h hrest
      | cons _ _ => exact ih h hrest

theorem selectionOfKeptRequirements_coversAll : SelectionOfKeptRequirementsCoversAll := by
  intro Object labelsOf fieldsOf labelRequirements keptLabelRequirements fieldRequirements keptFieldRequirements selected
    hlabels hfields hcover object hl hf
  obtain ⟨hnarrowLabels, hnarrowFields⟩ := selectors_only_narrow
  exact hcover object (hnarrowLabels _ _ _ hlabels hl) (hnarrowFields _ _ _ hfields hf)

theorem read_served_isSubset : ReadServedIsSubset := by
  intro W full refinements A hS a hserved d hc
  have h : A.authorize a = .allow := by simpa [servedRead] using hserved
  exact unaware_allow_is_full A hS a d hc h

theorem read_served_isSubsetOfReturned : ReadServedIsSubsetOfReturned := by
  intro W full refinements A Request Object attributesOf returns dataOf hS hE request hserved object hreturned
  exact read_served_isSubset A hS (attributesOf request) hserved _ (hE request object hreturned)

theorem read_deny_isVisible : ReadDenyIsVisible := by
  intro W full refinements A hS a d hc hfull
  have hi := hS.issued a d hc
  obtain ⟨hdeny, huncond, _⟩ := hS.denyFaithful a d hc hfull _ hi
  obtain ⟨_, hfold⟩ := hS.authorizeNotMorePermissive a
  apply hfold
  cases hx : A.conditionsAwareAuthorize a with
  | unconditional y =>
    rw [hx] at huncond
    have := huncond rfl
    injection this with h
    first | done | simp [foldDown, h]
  | conditionsMap m =>
    rw [hx] at hdeny
    simp only [foldDown, failureDecision]
    simp [hdeny]
  | union l =>
    rw [hx] at hdeny
    simp only [foldDown, failureDecision]
    simp [hdeny]

theorem readDecision_allow_iff : ReadDecisionAllowIff := by
  intro forbid permit
  unfold readDecision
  by_cases h1 : forbid = .holds <;> by_cases h2 : permit = .holds <;> simp [h1, h2]

theorem readDecision_noAnswer_neverAllows : ReadDecisionNoAnswerNeverAllows := by
  intro forbid permit h hallow
  have := (readDecision_allow_iff forbid permit).mp hallow
  rcases h with h | h <;> simp [h] at this

theorem readDecision_deny_of_forbid : ReadDecisionDenyOfForbid := by
  intro forbid permit h
  simp [readDecision, h]

theorem readDecision_noOpinion_iff : ReadDecisionNoOpinionIff := by
  intro forbid permit
  unfold readDecision
  by_cases h1 : forbid = .holds <;> by_cases h2 : permit = .holds <;> simp [h1, h2]

end K8sAuthz
