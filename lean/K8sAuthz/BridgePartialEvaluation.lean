import K8sAuthz.Bridge

/-!
# `K8sAuthz.BridgePartialEvaluation`: the mirror's partial evaluation is the specification's

The mirror's `partiallyEvaluateConditionsMapInternal` and `PartiallyEvaluateConditionsAwareDecision`
(Go `evaluate.go`) are compared with `K8sAuthz.ConditionsMap.partiallyEvaluate` and
`K8sAuthz.ConditionsAwareDecision.partiallyEvaluate`, through the translation of `K8sAuthz.Bridge`.

The translation of the mirror's result is the specification's result, for a well-formed map,
exactly when the map and the oracle are not in one case (`AllowErrorWithUnevaluatable`, finding
GO-1): the Allow conditions are reached, none of them is true, one errors and another is
unevaluatable. There the mirror, as today's Go, decides NoOpinion and the specification keeps a
conditions map. Errors of Deny and NoOpinion conditions are inside the equality: both sides decide
at once. For a decision the equality is proved under a sufficient condition: no map inside the
decision is in that case.

The mirror has no error count: it joins the error messages into one optional string. Outside the
excepted case it reports an error exactly when the specification's error count is not zero.
-/

namespace K8sAuthz.Bridge

theorem any_isTrue_eq_mirror (conditions : List authorizer.Condition) (p : authorizer.MaybeEvaluateConditionFunc) :
    conditions.any (fun c => (p c).IsTrue) = authorizer.anyT conditions p := rfl

theorem any_isError_eq_mirror (conditions : List authorizer.Condition) (p : authorizer.MaybeEvaluateConditionFunc) :
    conditions.any (fun c => (p c).IsError) = authorizer.anyE conditions p := rfl

theorem any_isUnevaluatable_eq (conditions : List authorizer.Condition) (p : authorizer.MaybeEvaluateConditionFunc) :
    conditions.any (fun c => (p c).IsUnevaluatable) = !(authorizer.unevOf conditions p).isEmpty := by
  by_cases h : authorizer.unevOf conditions p = []
  · have h' : conditions.any (fun c => (p c).IsUnevaluatable) = false := by
      simp only [List.any_eq_false]
      intro c hc hu
      have : c ∈ authorizer.unevOf conditions p := List.mem_filter.2 ⟨hc, hu⟩
      rw [h] at this; simp at this
    simp [h, h']
  · have h' : conditions.any (fun c => (p c).IsUnevaluatable) = true := by
      simp only [List.any_eq_true]
      obtain ⟨c, hc⟩ := List.exists_mem_of_ne_nil _ h
      exact ⟨c, (List.mem_filter.1 hc).1, (List.mem_filter.1 hc).2⟩
    simp only [h']
    cases hx : authorizer.unevOf conditions p with
    | nil => exact absurd hx h
    | cons => rfl

theorem filter_toCondition_unevaluatable (conditions : List authorizer.Condition)
    (p : authorizer.MaybeEvaluateConditionFunc) :
    (conditions.map toCondition).filter (fun c => (toMaybeEvaluateConditionFunc p c).isUnevaluatable) =
      (authorizer.unevOf conditions p).map toCondition := by
  rw [List.filter_map]
  simp [Function.comp_def, isUnevaluatable_toConditionEvaluationResult, authorizer.unevOf]

theorem isEmpty_map_toCondition (conditions : List authorizer.Condition) :
    (conditions.map toCondition).isEmpty = conditions.isEmpty := by
  cases conditions <;> rfl

theorem fst_ite {α β : Type} (condition : Prop) [Decidable condition] (a b : α × β) :
    (if condition then a else b).1 = if condition then a.1 else b.1 := by
  split <;> rfl

/-- The result of the mirror's partial evaluation of a map, translated, in the form the case
analysis of the proof needs. -/
theorem partiallyEvaluate_toConditionsMap_unfold (m : authorizer.ConditionsMap)
    (p : authorizer.MaybeEvaluateConditionFunc) :
    (toConditionsMap m).partiallyEvaluate (toMaybeEvaluateConditionFunc p) =
      if authorizer.anyT m.denyConditions p = true then .unconditional .deny
      else if authorizer.anyE m.denyConditions p = true then .unconditional .deny
      else if (!(authorizer.unevOf m.denyConditions p).isEmpty) = true then
        .ofConditionsMap ⟨(authorizer.unevOf m.denyConditions p).map toCondition,
          m.noOpinionConditions.map toCondition, m.allowConditions.map toCondition⟩
      else if authorizer.anyT m.noOpinionConditions p = true then .unconditional .noOpinion
      else if authorizer.anyE m.noOpinionConditions p = true then .unconditional .noOpinion
      else if (!(authorizer.unevOf m.noOpinionConditions p).isEmpty) = true then
        .ofConditionsMap ⟨[], (authorizer.unevOf m.noOpinionConditions p).map toCondition,
          m.allowConditions.map toCondition⟩
      else if authorizer.anyT m.allowConditions p = true then .unconditional .allow
      else if (!(authorizer.unevOf m.allowConditions p).isEmpty) = true then
        .ofConditionsMap ⟨[], [], (m.allowConditions.map toCondition).filter (fun c =>
          (toMaybeEvaluateConditionFunc p c).isUnevaluatable || (toMaybeEvaluateConditionFunc p c).isError)⟩
      else .unconditional .noOpinion := by
  simp only [ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, toConditionsMap,
    List.any_map, Function.comp_def, toMaybeEvaluateConditionFunc_toCondition, isTrue_toConditionEvaluationResult,
    isError_toConditionEvaluationResult, isUnevaluatable_toConditionEvaluationResult, any_isTrue_eq_mirror,
    any_isError_eq_mirror, any_isUnevaluatable_eq, filter_toCondition_unevaluatable, fst_ite]

theorem ofConditionsMap_toConditionsMap_of_deny {D N A : List authorizer.Condition} (h : D ≠ []) :
    ConditionsAwareDecision.ofConditionsMap ⟨D.map toCondition, N.map toCondition, A.map toCondition⟩ =
      .conditionsMap (toConditionsMap ⟨D, N, A⟩) := by
  have : (D.map toCondition).isEmpty = false := by
    rw [isEmpty_map_toCondition]; cases D <;> simp_all
  simp [ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, this, toConditionsMap]

theorem ofConditionsMap_toConditionsMap_of_allow {D N A : List authorizer.Condition} (h : A ≠ []) :
    ConditionsAwareDecision.ofConditionsMap ⟨D.map toCondition, N.map toCondition, A.map toCondition⟩ =
      .conditionsMap (toConditionsMap ⟨D, N, A⟩) := by
  have : (A.map toCondition).isEmpty = false := by
    rw [isEmpty_map_toCondition]; cases A <;> simp_all
  simp [ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, this, toConditionsMap]

theorem ofConditionsMap_toConditionsMap_noOpinionOnly {N : List authorizer.Condition} :
    ConditionsAwareDecision.ofConditionsMap (ConditionsData := authorizer.ConditionsData)
      ⟨[], N.map toCondition, []⟩ = .unconditional .noOpinion := by
  simp [ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed]

theorem filter_unevaluatable_or_error (conditions : List authorizer.Condition)
    (p : authorizer.MaybeEvaluateConditionFunc) (hp : authorizer.anyE conditions p = false) :
    (conditions.map toCondition).filter (fun c =>
      (toMaybeEvaluateConditionFunc p c).isUnevaluatable || (toMaybeEvaluateConditionFunc p c).isError) =
      (authorizer.unevOf conditions p).map toCondition := by
  rw [List.filter_map]
  simp only [authorizer.unevOf]
  congr 1
  apply List.filter_congr
  intro c hc
  have hnoError : (p c).IsError = false := by
    simp only [authorizer.anyE, List.any_eq_false] at hp
    simpa using hp c hc
  simp [isUnevaluatable_toConditionEvaluationResult, isError_toConditionEvaluationResult, hnoError]

/-- The one case in which today's Go and the specification differ (finding GO-1): no Deny or
NoOpinion condition is true, errored or unevaluatable, so the Allow conditions are reached; none
of them is true; one errors; and one is unevaluatable. -/
def AllowErrorWithUnevaluatable (m : authorizer.ConditionsMap) (p : authorizer.MaybeEvaluateConditionFunc) : Prop :=
  authorizer.allF m.denyConditions p ∧ authorizer.allF m.noOpinionConditions p ∧
  authorizer.anyT m.allowConditions p = false ∧ authorizer.anyE m.allowConditions p = true ∧
  authorizer.unevOf m.allowConditions p ≠ []

/-- **T5.** For a well-formed map and any oracle outside the case `AllowErrorWithUnevaluatable`,
the translation of the mirror's `partiallyEvaluateConditionsMapInternal` is the specification's
`ConditionsMap.partiallyEvaluate`. Errors of Deny and NoOpinion conditions are covered: both sides
decide at once. Inside that case the two differ
(`partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`). -/
theorem partiallyEvaluateConditionsMapInternal_toConditionsMap {m : authorizer.ConditionsMap}
    (hm : m.WF) {p : authorizer.MaybeEvaluateConditionFunc} (hp : ¬ AllowErrorWithUnevaluatable m p) :
    toConditionsAwareDecision (authorizer.partiallyEvaluateConditionsMapInternal m p) =
      (toConditionsMap m).partiallyEvaluate (toMaybeEvaluateConditionFunc p) := by
  obtain ⟨D, N, A⟩ := m
  rw [partiallyEvaluate_toConditionsMap_unfold]
  have hlen : N.length ≤ authorizer.MaxConditionsPerMap := by
    have := hm.2.1; simp [authorizer.ConditionsMap.Length] at this; omega
  rcases authorizer.pmap_cases D N A p with ⟨h, r, h'⟩ | ⟨h1, h, e, h'⟩ | ⟨h1, h2, h3, h'⟩ | ⟨hD, h, r, h'⟩
    | ⟨hD, h1, h, e, h'⟩ | ⟨hD, h1, h2, h3, h'⟩ | ⟨hD, hN, h, r, h'⟩ | ⟨hD, hN, h1, h, e, h'⟩
    | ⟨hD, hN, h1, h2, h3, h'⟩ | ⟨hD, hN, hA, h'⟩
  · simp only [authorizer.pmap] at h'
    rw [h', h]; rfl
  · simp only [authorizer.pmap] at h'
    rw [h', h1, h]; rfl
  · simp only [authorizer.pmap] at h'
    rw [h', authorizer.mkMap_sub hm (authorizer.unevOf_sublist D p) (List.Sublist.refl _) (List.Sublist.refl _)
      (Or.inl h3)]
    have hne : (!(authorizer.unevOf D p).isEmpty) = true := by cases hx : authorizer.unevOf D p <;> simp_all
    simp only [h1, h2, hne]
    simp [ofConditionsMap_toConditionsMap_of_deny h3, toConditionsMap]
    rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    rw [h']
    simp [d1, d2, d3, h]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    rw [h']
    simp [d1, d2, d3, h1, h]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    have hne : (!(authorizer.unevOf N p).isEmpty) = true := by cases hx : authorizer.unevOf N p <;> simp_all
    by_cases hA : A = []
    · subst hA
      rw [h', authorizer.P_14_mkMap_noOpinion_only_skips_validation _ h3
        (Nat.le_trans (authorizer.unevOf_sublist N p).length_le hlen)]
      simp [d1, d2, d3, h1, h2, hne, ofConditionsMap_toConditionsMap_noOpinionOnly]
      rfl
    · rw [h', authorizer.mkMap_sub hm (List.nil_sublist _) (authorizer.unevOf_sublist N p) (List.Sublist.refl _)
        (Or.inr hA)]
      have key := ofConditionsMap_toConditionsMap_of_allow (D := []) (N := authorizer.unevOf N p) hA
      simp only [List.map_nil] at key
      simp only [d1, d2, d3, h1, h2, hne, key]
      simp [toConditionsMap]
      rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, h]; rfl
  · simp only [authorizer.pmap] at h'
    have hDN := And.intro hD hN
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    have hnone : authorizer.unevOf A p = [] := by
      cases hx : authorizer.unevOf A p with
      | nil => rfl
      | cons c rest => exact absurd ⟨hDN.1, hDN.2, h1, h, by rw [hx]; exact List.cons_ne_nil c rest⟩ hp
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, h1, hnone]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    have hne : (!(authorizer.unevOf A p).isEmpty) = true := by cases hx : authorizer.unevOf A p <;> simp_all
    rw [h', authorizer.mkMap_sub hm (List.nil_sublist _) (List.nil_sublist _) (authorizer.unevOf_sublist A p)
      (Or.inr h3)]
    have key := ofConditionsMap_toConditionsMap_of_allow (D := []) (N := []) h3
    simp only [List.map_nil] at key
    simp only [d1, d2, d3, n1, n2, n3, h1, hne, filter_unevaluatable_or_error _ p h2, key]
    simp [toConditionsMap]
    rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    obtain ⟨a1, a2, a3⟩ := hA
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, a1, a3]; rfl

/-- In the case `AllowErrorWithUnevaluatable` the mirror and the specification differ: the mirror
decides an unconditional NoOpinion, the specification keeps a conditions map. With T5 this makes
the case exact for a well-formed map. -/
theorem partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable {m : authorizer.ConditionsMap}
    {p : authorizer.MaybeEvaluateConditionFunc} (h : AllowErrorWithUnevaluatable m p) :
    toConditionsAwareDecision (authorizer.partiallyEvaluateConditionsMapInternal m p) ≠
      (toConditionsMap m).partiallyEvaluate (toMaybeEvaluateConditionFunc p) := by
  obtain ⟨D, N, A⟩ := m
  obtain ⟨hD, hN, hT, hE, hU⟩ := h
  have hD' := hD
  have hN' := hN
  obtain ⟨d1, d2, d3⟩ := hD'
  obtain ⟨n1, n2, n3⟩ := hN'
  have hne : (!(authorizer.unevOf A p).isEmpty) = true := by cases hx : authorizer.unevOf A p <;> simp_all
  have hmirror : ∃ e, authorizer.partiallyEvaluateConditionsMapInternal ⟨D, N, A⟩ p =
      .noOpinion authorizer.evaluationErrorsReason (some e) := by
    rcases authorizer.pmap_cases D N A p with ⟨h, -⟩ | ⟨-, h, -⟩ | ⟨-, -, h, -⟩ | ⟨-, h, -⟩
      | ⟨-, -, h, -⟩ | ⟨-, -, -, h, -⟩ | ⟨-, -, h, -⟩ | ⟨-, -, -, -, e, h'⟩
      | ⟨-, -, -, h, -⟩ | ⟨-, -, hA, -⟩
    · rw [d1] at h; cases h
    · rw [d2] at h; cases h
    · exact absurd d3 h
    · rw [n1] at h; cases h
    · rw [n2] at h; cases h
    · exact absurd n3 h
    · rw [hT] at h; cases h
    · exact ⟨e, h'⟩
    · rw [hE] at h; cases h
    · have := hA.2.1; rw [hE] at this; cases this
  obtain ⟨e, hmirror⟩ := hmirror
  rw [hmirror, partiallyEvaluate_toConditionsMap_unfold]
  simp only [d1, d2, d3, n1, n2, n3, hT, hne, Bool.false_eq_true, ↓reduceIte, List.isEmpty_nil, Bool.not_true]
  have hfilter : ((A.map toCondition).filter (fun c =>
      (toMaybeEvaluateConditionFunc p c).isUnevaluatable || (toMaybeEvaluateConditionFunc p c).isError)).isEmpty =
      false := by
    obtain ⟨c, hc⟩ := List.exists_mem_of_ne_nil _ hU
    have hmem : toCondition c ∈ (A.map toCondition).filter (fun c =>
        (toMaybeEvaluateConditionFunc p c).isUnevaluatable || (toMaybeEvaluateConditionFunc p c).isError) := by
      refine List.mem_filter.2 ⟨List.mem_map_of_mem (List.mem_filter.1 hc).1, ?_⟩
      have := (List.mem_filter.1 hc).2
      simp [isUnevaluatable_toConditionEvaluationResult, this]
    cases hx : (A.map toCondition).filter (fun c =>
        (toMaybeEvaluateConditionFunc p c).isUnevaluatable || (toMaybeEvaluateConditionFunc p c).isError) with
    | nil => rw [hx] at hmem; cases hmem
    | cons _ _ => rfl
  simp [toConditionsAwareDecision, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, hfilter]

/-- **T7.** The recorded divergence from Go (finding GO-1). Take two valid Allow conditions with
distinct IDs, `a1` errored and `a2` unevaluatable. The mirror, as Go, decides an unconditional
NoOpinion, because the error wins over the unevaluatable condition. The specification keeps a
conditions map, since `a2` may still be true. The validity of the two conditions is a hypothesis
because the mirror's `IsDomainPrefixedKey` is opaque. -/
theorem partiallyEvaluate_diverges_with_errors (a1 a2 : authorizer.Condition) (e : authorizer.Err)
    (h1 : a1.valid = true) (h2 : a2.valid = true) (hid : a1.ID ≠ a2.ID) :
    ∃ (m : authorizer.ConditionsMap) (p : authorizer.MaybeEvaluateConditionFunc), m.WF ∧
      toConditionsAwareDecision (authorizer.partiallyEvaluateConditionsMapInternal m p) ≠
        (toConditionsMap m).partiallyEvaluate (toMaybeEvaluateConditionFunc p) := by
  have hne : a2 ≠ a1 := fun h => hid (by rw [h])
  have hne' : a1 ≠ a2 := fun h => hne h.symm
  refine ⟨⟨[], [], [a1, a2]⟩, authorizer.cexP a1 a2 e, ?_, ?_⟩
  · have := (authorizer.P_27_counterexample a1 a2 e hid).1 h1 h2
    cases this with
    | conditionsMap _ hm => exact hm
  · obtain ⟨err, h⟩ := authorizer.pmap_A_E (A := [a1, a2]) (p := authorizer.cexP a1 a2 e)
      (by simp [authorizer.anyT, authorizer.cexP, hne, authorizer.ConditionEvaluationResult.IsTrue])
      (by simp [authorizer.anyE, authorizer.cexP, authorizer.ConditionEvaluationResult.IsError])
    simp only [authorizer.pmap] at h
    rw [h, partiallyEvaluate_toConditionsMap_unfold]
    simp [authorizer.anyT, authorizer.anyE, authorizer.unevOf, authorizer.cexP, hne,
      authorizer.ConditionEvaluationResult.IsTrue, authorizer.ConditionEvaluationResult.IsError,
      authorizer.ConditionEvaluationResult.IsUnevaluatable, toConditionsAwareDecision,
      ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, toConditionEvaluationResult,
      ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable]

/-! ### Whether an error is reported -/

theorem snd_ite {α β : Type} (condition : Prop) [Decidable condition] (a b : α × β) :
    (if condition then a else b).2 = if condition then a.2 else b.2 := by
  split <;> rfl

theorem countP_isError_pos (conditions : List authorizer.Condition) (p : authorizer.MaybeEvaluateConditionFunc) :
    decide (0 < (conditions.map toCondition).countP (fun c => (toMaybeEvaluateConditionFunc p c).isError)) =
      authorizer.anyE conditions p := by
  rw [List.countP_map]
  by_cases h : authorizer.anyE conditions p = true
  · rw [h, decide_eq_true_eq, List.countP_pos_iff]
    simpa [authorizer.anyE, isError_toConditionEvaluationResult] using h
  · have h' : authorizer.anyE conditions p = false := by simpa using h
    rw [h', decide_eq_false_iff_not, Nat.not_lt, Nat.le_zero, List.countP_eq_zero]
    simpa [authorizer.anyE, isError_toConditionEvaluationResult] using h'

/-- Whether the specification's partial evaluation of a translated map reports an error, in the
form the case analysis of the proof needs. -/
theorem errorCount_toConditionsMap_unfold (m : authorizer.ConditionsMap)
    (p : authorizer.MaybeEvaluateConditionFunc) :
    decide (0 < ((toConditionsMap m).partiallyEvaluateWithErrorCount (toMaybeEvaluateConditionFunc p)).2) =
      if authorizer.anyT m.denyConditions p = true then false
      else if authorizer.anyE m.denyConditions p = true then true
      else if (!(authorizer.unevOf m.denyConditions p).isEmpty) = true then false
      else if authorizer.anyT m.noOpinionConditions p = true then false
      else if authorizer.anyE m.noOpinionConditions p = true then true
      else if (!(authorizer.unevOf m.noOpinionConditions p).isEmpty) = true then false
      else if authorizer.anyT m.allowConditions p = true then false
      else if (!(authorizer.unevOf m.allowConditions p).isEmpty) = true then false
      else authorizer.anyE m.allowConditions p := by
  simp only [ConditionsMap.partiallyEvaluateWithErrorCount, toConditionsMap,
    List.any_map, Function.comp_def, toMaybeEvaluateConditionFunc_toCondition, isTrue_toConditionEvaluationResult,
    isError_toConditionEvaluationResult, isUnevaluatable_toConditionEvaluationResult, any_isTrue_eq_mirror,
    any_isError_eq_mirror, any_isUnevaluatable_eq, snd_ite]
  repeat' split
  all_goals first
    | rfl
    | (rw [← countP_isError_pos]; simp [toMaybeEvaluateConditionFunc])
    | simp_all [← countP_isError_pos]

/-- **T8.** For a well-formed map, the mirror reports an error next to the result of
`partiallyEvaluateConditionsMapInternal` exactly when the specification's
`ConditionsMap.partiallyEvaluateWithErrorCount` counts at least one, with the same exception as
T5. The mirror has no error count: it joins the messages into one optional string
(`utilerrors.NewAggregate`), so only the presence of an error is compared. -/
theorem error_partiallyEvaluateConditionsMapInternal {m : authorizer.ConditionsMap}
    (hm : m.WF) {p : authorizer.MaybeEvaluateConditionFunc} (hp : ¬ AllowErrorWithUnevaluatable m p) :
    (authorizer.partiallyEvaluateConditionsMapInternal m p).Error.isSome =
      decide (0 < ((toConditionsMap m).partiallyEvaluateWithErrorCount (toMaybeEvaluateConditionFunc p)).2) := by
  obtain ⟨D, N, A⟩ := m
  rw [errorCount_toConditionsMap_unfold]
  have hlen : N.length ≤ authorizer.MaxConditionsPerMap := by
    have := hm.2.1; simp [authorizer.ConditionsMap.Length] at this; omega
  rcases authorizer.pmap_cases D N A p with ⟨h, r, h'⟩ | ⟨h1, h, e, h'⟩ | ⟨h1, h2, h3, h'⟩ | ⟨hD, h, r, h'⟩
    | ⟨hD, h1, h, e, h'⟩ | ⟨hD, h1, h2, h3, h'⟩ | ⟨hD, hN, h, r, h'⟩ | ⟨hD, hN, h1, h, e, h'⟩
    | ⟨hD, hN, h1, h2, h3, h'⟩ | ⟨hD, hN, hA, h'⟩
  · simp only [authorizer.pmap] at h'
    rw [h', h]; rfl
  · simp only [authorizer.pmap] at h'
    rw [h', h1, h]; rfl
  · simp only [authorizer.pmap] at h'
    rw [h', authorizer.mkMap_sub hm (authorizer.unevOf_sublist D p) (List.Sublist.refl _) (List.Sublist.refl _)
      (Or.inl h3)]
    have hne : (!(authorizer.unevOf D p).isEmpty) = true := by cases hx : authorizer.unevOf D p <;> simp_all
    simp only [h1, h2, hne]
    rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    rw [h']
    simp [d1, d2, d3, h]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    rw [h']
    simp [d1, d2, d3, h1, h]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    have hne : (!(authorizer.unevOf N p).isEmpty) = true := by cases hx : authorizer.unevOf N p <;> simp_all
    by_cases hA : A = []
    · subst hA
      rw [h', authorizer.P_14_mkMap_noOpinion_only_skips_validation _ h3
        (Nat.le_trans (authorizer.unevOf_sublist N p).length_le hlen)]
      simp [d1, d2, d3, h1, h2, hne]
      rfl
    · rw [h', authorizer.mkMap_sub hm (List.nil_sublist _) (authorizer.unevOf_sublist N p) (List.Sublist.refl _)
        (Or.inr hA)]
      simp [d1, d2, d3, h1, h2, hne]
      rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, h]; rfl
  · simp only [authorizer.pmap] at h'
    have hDN := And.intro hD hN
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    have hnone : authorizer.unevOf A p = [] := by
      cases hx : authorizer.unevOf A p with
      | nil => rfl
      | cons c rest => exact absurd ⟨hDN.1, hDN.2, h1, h, by rw [hx]; exact List.cons_ne_nil c rest⟩ hp
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, h1, hnone, h]; rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    have hne : (!(authorizer.unevOf A p).isEmpty) = true := by cases hx : authorizer.unevOf A p <;> simp_all
    rw [h', authorizer.mkMap_sub hm (List.nil_sublist _) (List.nil_sublist _) (authorizer.unevOf_sublist A p)
      (Or.inr h3)]
    simp [d1, d2, d3, n1, n2, n3, h1, hne]
    rfl
  · simp only [authorizer.pmap] at h'
    obtain ⟨d1, d2, d3⟩ := hD
    obtain ⟨n1, n2, n3⟩ := hN
    obtain ⟨a1, a2, a3⟩ := hA
    rw [h']
    simp [d1, d2, d3, n1, n2, n3, a1, a2, a3]; rfl

/-! ### Partial evaluation of a decision -/

theorem toConditionsAwareDecisionChildren_append (first second : List (String × authorizer.ConditionsAwareDecision)) :
    toConditionsAwareDecisionChildren (first ++ second) =
      toConditionsAwareDecisionChildren first ++ toConditionsAwareDecisionChildren second := by
  simp [toConditionsAwareDecisionChildren_map]

theorem toConditionsAwareDecision_conditionsFromParts (decision : authorizer.Decision) (reason : String)
    (error : Option authorizer.Err) :
    toConditionsAwareDecision (authorizer.ConditionsAwareDecisionFromParts decision reason error) =
      .unconditional (toDecision decision) := by
  cases decision <;> rfl

/-- Once the builder holds an unconditional Allow or Deny, `loopB` adds nothing. -/
theorem mirrorLoop_inner_of_contains (p : authorizer.MaybeEvaluateConditionFunc) :
    ∀ (l : List (String × authorizer.ConditionsAwareDecision)) (u : authorizer.ConditionsAwareDecisionUnion)
      (collectTail : Bool), u.containsUnconditionalAllowOrDeny = true →
      (authorizer.loopB p l u collectTail).inner = u.inner
  | [], u, collectTail, _ => rfl
  | (name, child) :: rest, u, collectTail, hu => by
    have hadd : (u.Add name child).inner = u.inner := by rw [authorizer.Add_inner]; simp [hu]
    have haddEvaluated : ∀ evaluated, (u.Add name evaluated).inner = u.inner := by
      intro evaluated; rw [authorizer.Add_inner]; simp [hu]
    have hflag : ∀ evaluated, (u.Add name evaluated).containsUnconditionalAllowOrDeny = true := by
      intro evaluated; rw [authorizer.Add_flag]; simp [hu]
    cases collectTail
    · simp only [authorizer.loopB, Bool.false_eq_true, ↓reduceIte]
      split
      · exact haddEvaluated _
      · rw [mirrorLoop_inner_of_contains p rest _ _ (hflag _), haddEvaluated]
    · simp only [authorizer.loopB, ↓reduceIte]
      rw [mirrorLoop_inner_of_contains p rest _ _ (hflag _), hadd]

/-- The children the mirror's loop collects are, translated, the children the specification keeps. -/
theorem mirrorLoop_inner (p : authorizer.MaybeEvaluateConditionFunc) :
    ∀ (l : List (String × authorizer.ConditionsAwareDecision)),
      (∀ x ∈ l, toConditionsAwareDecision (authorizer.peval x.2 p) =
        (toConditionsAwareDecision x.2).partiallyEvaluate (toMaybeEvaluateConditionFunc p)) →
      ∀ (u : authorizer.ConditionsAwareDecisionUnion) (collectTail : Bool),
        u.containsUnconditionalAllowOrDeny = false →
        toConditionsAwareDecisionChildren (authorizer.loopB p l u collectTail).inner =
          toConditionsAwareDecisionChildren u.inner ++
            (if collectTail = true then
              ConditionsAwareDecision.addUntilUnconditionalAllowOrDeny (toConditionsAwareDecisionChildren l)
            else ConditionsAwareDecision.partiallyEvaluateChildren (toMaybeEvaluateConditionFunc p)
              (toConditionsAwareDecisionChildren l))
  | [], _, u, collectTail, _ => by
    cases collectTail <;> simp [authorizer.loopB, toConditionsAwareDecisionChildren,
      ConditionsAwareDecision.addUntilUnconditionalAllowOrDeny, ConditionsAwareDecision.partiallyEvaluateChildren]
  | (name, child) :: rest, ih, u, collectTail, hu => by
    have ihRest : ∀ x ∈ rest, toConditionsAwareDecision (authorizer.peval x.2 p) =
        (toConditionsAwareDecision x.2).partiallyEvaluate (toMaybeEvaluateConditionFunc p) :=
      fun x hx => ih x (by simp [hx])
    have ihChild := ih (name, child) (by simp)
    have hadd : ∀ d, (u.Add name d).inner = u.inner ++ [(name, d)] := by
      intro d; rw [authorizer.Add_inner]; simp [hu]
    have hflag : ∀ d, (u.Add name d).containsUnconditionalAllowOrDeny = d.ContainsUnconditionalAllowOrDeny := by
      intro d; rw [authorizer.Add_flag]; simp [hu]
    cases collectTail
    · simp only [authorizer.loopB, Bool.false_eq_true, ↓reduceIte, toConditionsAwareDecisionChildren,
        ConditionsAwareDecision.partiallyEvaluateChildren]
      have hcontains := (possibleDecisions_toConditionsAwareDecision (authorizer.peval child p)).2
      have hunconditional := isUnconditional_toConditionsAwareDecision (authorizer.peval child p)
      rw [ihChild] at hcontains hunconditional
      by_cases hc : (authorizer.peval child p).ContainsUnconditionalAllowOrDeny = true
      · have hc' : (ConditionsAwareDecision.partiallyEvaluate (toMaybeEvaluateConditionFunc p)
            (toConditionsAwareDecision child)).containsUnconditionalAllowOrDeny = true := by rw [hcontains]; exact hc
        simp only [hc, hc', ↓reduceIte]
        rw [hadd, toConditionsAwareDecisionChildren_append]
        simp [toConditionsAwareDecisionChildren, ihChild]
      · have hc0 : (authorizer.peval child p).ContainsUnconditionalAllowOrDeny = false := by
          simpa using hc
        have hc' : (ConditionsAwareDecision.partiallyEvaluate (toMaybeEvaluateConditionFunc p)
            (toConditionsAwareDecision child)).containsUnconditionalAllowOrDeny = false := by rw [hcontains]; exact hc0
        simp only [hc0, hc', Bool.false_eq_true, ↓reduceIte]
        have hu' : (u.Add name (authorizer.peval child p)).containsUnconditionalAllowOrDeny = false := by
          rw [hflag]; exact hc0
        rw [mirrorLoop_inner p rest ihRest _ _ hu', hadd, toConditionsAwareDecisionChildren_append]
        cases hx : (authorizer.peval child p).IsUnconditional
        · have hx' : (ConditionsAwareDecision.partiallyEvaluate (toMaybeEvaluateConditionFunc p)
              (toConditionsAwareDecision child)).isUnconditional = false := by rw [hunconditional]; exact hx
          simp [hx', toConditionsAwareDecisionChildren, ihChild, List.append_assoc]
        · have hx' : (ConditionsAwareDecision.partiallyEvaluate (toMaybeEvaluateConditionFunc p)
              (toConditionsAwareDecision child)).isUnconditional = true := by rw [hunconditional]; exact hx
          simp [hx', toConditionsAwareDecisionChildren, ihChild, List.append_assoc]
    · simp only [authorizer.loopB, ↓reduceIte, toConditionsAwareDecisionChildren,
        ConditionsAwareDecision.addUntilUnconditionalAllowOrDeny]
      have hcontains := (possibleDecisions_toConditionsAwareDecision child).2
      by_cases hc : child.ContainsUnconditionalAllowOrDeny = true
      · have hc' : (toConditionsAwareDecision child).containsUnconditionalAllowOrDeny = true := by rw [hcontains]; exact hc
        simp only [hc', ↓reduceIte]
        rw [mirrorLoop_inner_of_contains p rest _ _ (by rw [hflag]; exact hc), hadd, toConditionsAwareDecisionChildren_append]
        simp [toConditionsAwareDecisionChildren]
      · have hc0 : child.ContainsUnconditionalAllowOrDeny = false := by simpa using hc
        have hc' : (toConditionsAwareDecision child).containsUnconditionalAllowOrDeny = false := by rw [hcontains]; exact hc0
        simp only [hc', Bool.false_eq_true, ↓reduceIte]
        rw [mirrorLoop_inner p rest ihRest _ _ (by rw [hflag]; exact hc0), hadd, toConditionsAwareDecisionChildren_append]
        simp [toConditionsAwareDecisionChildren, List.append_assoc]

/-- The mirror's rebuilt union, translated, is the specification's `buildUnion` of the evaluated
children. The mirror's names are valid and distinct, and the children satisfy the equation. -/
theorem partiallyEvaluate_union_toConditionsAwareDecision (p : authorizer.MaybeEvaluateConditionFunc)
    (l : List (String × authorizer.ConditionsAwareDecision))
    (hnames : ∀ x ∈ l, x.1.length ≠ 0 ∧ authorizer.IsDNS1123Subdomain x.1 = true)
    (hnodup : (l.map Prod.fst).Nodup)
    (ih : ∀ x ∈ l, toConditionsAwareDecision (authorizer.peval x.2 p) =
      (toConditionsAwareDecision x.2).partiallyEvaluate (toMaybeEvaluateConditionFunc p)) :
    toConditionsAwareDecision (authorizer.peval (.union l) p) =
      (toConditionsAwareDecision (.union l)).partiallyEvaluate (toMaybeEvaluateConditionFunc p) := by
  have hempty : (({} : authorizer.ConditionsAwareDecisionUnion)).containsUnconditionalAllowOrDeny = false := rfl
  have hinner := mirrorLoop_inner p l ih {} false hempty
  simp only [Bool.false_eq_true, ↓reduceIte] at hinner
  have hinner' : toConditionsAwareDecisionChildren (authorizer.loopB p l {} false).inner =
      ConditionsAwareDecision.partiallyEvaluateChildren (toMaybeEvaluateConditionFunc p)
        (toConditionsAwareDecisionChildren l) := by
    rw [hinner]; rfl
  have herrs : (authorizer.loopB p l {} false).errs = [] :=
    authorizer.loopB_errs p l {} false rfl hnodup hnames (by simp)
  have hreach : authorizer.ConditionsAwareDecisionUnion.Reachable (fun _ => True) (authorizer.loopB p l {} false) :=
    authorizer.loopB_reachable p l {} false .empty (fun _ _ => ⟨trivial, trivial⟩)
  have hnamesValid : namesAreValid (toConditionsAwareDecisionChildren l |>.map (·.1)) = true := by
    rw [toConditionsAwareDecisionChildren_names]
    exact namesAreValid_of_nodup _ (fun n hn' => by
      obtain ⟨x, hx, rfl⟩ := List.mem_map.1 hn'; exact (hnames x hx).1) hnodup
  have hvalid : namesAreValid ((toConditionsAwareDecisionChildren (authorizer.loopB p l {} false).inner).map (·.1)) = true := by
    rw [hinner']
    exact namesAreValid_of_prefix (ConditionsAwareDecision.partiallyEvaluateChildren_names _ _) hnamesValid
  have hset : (ConditionsAwareDecision.union (toConditionsAwareDecisionChildren (authorizer.loopB p l {} false).inner)).possibleDecisions =
      toDecisionSet (authorizer.loopB p l {} false).PossibleDecisions := by
    rw [hreach.PD_eq]
    exact (possibleDecisions_toConditionsAwareDecision (.union (authorizer.loopB p l {} false).inner)).1
  rw [authorizer.peval_union', authorizer.ConditionsAwareDecisionUnion.ToDecision]
  simp only [toConditionsAwareDecision, ConditionsAwareDecision.partiallyEvaluate, ← hinner']
  simp only [herrs, List.length_nil, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
  rcases ConditionsAwareDecision.buildUnion_cases _ hvalid with ⟨y, hy, hb⟩ | ⟨hy, hb⟩
  · rw [hb]
    rw [hset] at hy
    cases hm : (authorizer.loopB p l {} false).PossibleDecisions.theOnly with
    | some only =>
      have := (toDecisionSet_theOnly _ only).1 hm
      rw [this] at hy
      cases hy
      exact toConditionsAwareDecision_conditionsFromParts _ _ _
    | none =>
      have := (toDecisionSet_theOnly_none _).1 hm
      rw [this] at hy; cases hy
  · rw [hb]
    rw [hset] at hy
    have hm := (toDecisionSet_theOnly_none _).2 hy
    simp only [hm]
    rfl

/-- No conditions map inside the decision is in the case `AllowErrorWithUnevaluatable` under `p`.
Sufficient for the decision-level equality, not necessary: it also constrains the children of a
union that partial evaluation never reaches. -/
inductive NoAllowErrorWithUnevaluatable (p : authorizer.MaybeEvaluateConditionFunc) :
    authorizer.ConditionsAwareDecision → Prop
  | deny (reason : String) (error : Option authorizer.Err) : NoAllowErrorWithUnevaluatable p (.deny reason error)
  | allow (reason : String) (error : Option authorizer.Err) : NoAllowErrorWithUnevaluatable p (.allow reason error)
  | noOpinion (reason : String) (error : Option authorizer.Err) :
      NoAllowErrorWithUnevaluatable p (.noOpinion reason error)
  | conditionsMap (m : authorizer.ConditionsMap) :
      ¬ AllowErrorWithUnevaluatable m p → NoAllowErrorWithUnevaluatable p (.conditionsMap m)
  | union (inner : List (String × authorizer.ConditionsAwareDecision)) :
      (∀ child ∈ inner, NoAllowErrorWithUnevaluatable p child.2) →
      NoAllowErrorWithUnevaluatable p (.union inner)

/-- An oracle that returns no error satisfies `NoAllowErrorWithUnevaluatable` on every decision. -/
theorem noAllowErrorWithUnevaluatable_of_noError {p : authorizer.MaybeEvaluateConditionFunc}
    (hp : ∀ c, (p c).IsError = false) (d : authorizer.ConditionsAwareDecision) :
    NoAllowErrorWithUnevaluatable p d := by
  induction d using authorizer.CAD_induct with
  | hdeny r e => exact .deny r e
  | hallow r e => exact .allow r e
  | hnoOp r e => exact .noOpinion r e
  | hmap m =>
    refine .conditionsMap m (fun h => ?_)
    have herror := h.2.2.2.1
    rw [authorizer.anyE_eq_false_of_noErr hp] at herror
    cases herror
  | hunion l ih => exact .union l ih

/-- **T6.** For a well-formed decision, the translation of the mirror's
`PartiallyEvaluateConditionsAwareDecision` is the specification's
`ConditionsAwareDecision.partiallyEvaluate`, for every oracle under which no map inside the
decision is in the case `AllowErrorWithUnevaluatable`. -/
theorem partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision
    {d : authorizer.ConditionsAwareDecision} (hw : authorizer.ConditionsAwareDecision.WF d)
    {p : authorizer.MaybeEvaluateConditionFunc} (hp : NoAllowErrorWithUnevaluatable p d) :
    toConditionsAwareDecision (authorizer.PartiallyEvaluateConditionsAwareDecision d p) =
      (toConditionsAwareDecision d).partiallyEvaluate (toMaybeEvaluateConditionFunc p) := by
  induction d using authorizer.CAD_induct with
  | hdeny r e => rfl
  | hallow r e => rfl
  | hnoOp r e => rfl
  | hmap m =>
    cases hw with
    | conditionsMap _ hm =>
      cases hp with
      | conditionsMap _ hallow => exact partiallyEvaluateConditionsMapInternal_toConditionsMap hm hallow
  | hunion l ih =>
    cases hw with
    | union _ _ hnames hnodup hchildren _ _ =>
      cases hp with
      | union _ hinner =>
        exact partiallyEvaluate_union_toConditionsAwareDecision p l hnames hnodup
          (fun x hx => ih x hx (hchildren x hx) (hinner x hx))

/-- T6 for an oracle that returns no error. -/
theorem partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision_of_noError
    {d : authorizer.ConditionsAwareDecision} (hw : authorizer.ConditionsAwareDecision.WF d)
    {p : authorizer.MaybeEvaluateConditionFunc} (hp : ∀ c, (p c).IsError = false) :
    toConditionsAwareDecision (authorizer.PartiallyEvaluateConditionsAwareDecision d p) =
      (toConditionsAwareDecision d).partiallyEvaluate (toMaybeEvaluateConditionFunc p) :=
  partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision hw (noAllowErrorWithUnevaluatable_of_noError hp d)

/-- For a total oracle, the function the specification's partial evaluation is given is the one
its full evaluation is given, read as a `ConditionEvaluationResult`. -/
theorem toMaybeEvaluateConditionFunc_of_total {o : authorizer.MaybeEvaluateConditionFunc} (ho : o.Total) :
    toMaybeEvaluateConditionFunc o = fun c => (toEvaluateConditionFunc o c).toConditionEvaluationResult := by
  funext c
  simp only [toMaybeEvaluateConditionFunc, toEvaluateConditionFunc]
  have := ho (fromCondition c)
  revert this
  cases o (fromCondition c) <;> intro h <;> first | rfl | exact absurd rfl h

/-- **T9.** For a well-formed map and a total oracle, the mirror reports an error next to the
result of evaluating the whole map exactly when the specification's `ConditionsMap.evaluateErrorCount`
is not zero. With `evaluate_toConditionsMap` (the decision) this bridges full evaluation of a map,
decision and error presence. -/
theorem error_evaluate_toConditionsMap {m : authorizer.ConditionsMap} (hm : m.WF)
    {o : authorizer.MaybeEvaluateConditionFunc} (ho : o.Total) :
    (authorizer.partiallyEvaluateConditionsMapInternal m o).Error.isSome =
      decide (0 < (toConditionsMap m).evaluateErrorCount (toEvaluateConditionFunc o)) := by
  have hp : ¬ AllowErrorWithUnevaluatable m o := fun h => h.2.2.2.2 (authorizer.unevOf_total ho _)
  rw [error_partiallyEvaluateConditionsMapInternal hm hp, toMaybeEvaluateConditionFunc_of_total ho,
    ConditionsMap.partiallyEvaluate_booleanOrError_errorCount]

end K8sAuthz.Bridge
