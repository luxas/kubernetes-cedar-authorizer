import KcaAeneas.EvaluateConditions
import KcaAeneas.PartiallyEvaluate
import K8sAuthz.Proofs.Evaluate

/-!
# `KcaAeneas.Authorize`: the authorizer's entry points = `CedarK8s/Spec/Authorizer.lean`

`conditions_aware_authorize`, `authorize` and the functions between them. Besides `CedarBoundary`
(conditions), they pass through more of the Cedar adapter and the entity builder; each is a named
hypothesis below.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

/-! ## String literals -/

theorem toStr_val (s : String) (h) : (toStr s h).val = utf8Bytes s := by
  simp [toStr, Slice.from_val, utf8Bytes]

theorem stringFrom_toStr (s : String) (h) :
    alloc.string.String.Insts.CoreConvertFromShared0Str.from (toStr s h) = ok s := by
  have hex : ∃ t, utf8Bytes t = (toStr s h).val := ⟨s, (toStr_val s h).symm⟩
  simp only [alloc.string.String.Insts.CoreConvertFromShared0Str.from, dif_pos hex]
  rw [utf8Bytes_inj (hex.choose_spec.trans (toStr_val s h))]

theorem residualPolicyType_from :
    alloc.string.String.Insts.CoreConvertFromShared0Str.from authorizer.RESIDUAL_POLICY_TYPE =
      ok CedarK8s.residualPolicyType := by
  rw [authorizer.RESIDUAL_POLICY_TYPE, stringFrom_toStr]; rfl

theorem unencodableResidualPolicyType_from :
    alloc.string.String.Insts.CoreConvertFromShared0Str.from authorizer.UNENCODABLE_RESIDUAL_POLICY_TYPE =
      ok CedarK8s.unencodableResidualPolicyType := by
  rw [authorizer.UNENCODABLE_RESIDUAL_POLICY_TYPE, stringFrom_toStr]; rfl

variable (configuration : CedarK8s.CedarConfiguration)

/-! ## Named hypotheses -/

/-- **Named hypothesis (Cedar boundary)** about the residual policies of the adapter: a reading of a
Rust `ResidualPolicy` as Cedar's, agreeing on the fields the authorizer reads (id, effect, `false`),
under which `encode` is the Lean `encodeResidualPolicy` and `condition_id` the codec's `conditionId`.
Only the fields the Rust authorizer reads are asked to agree. -/
structure ResidualPolicyBoundaryOf (encode : cedar_adapter.ResidualPolicy → Result (Option String))
    (condition_id : Str → Result String) where
  residualPolicy : cedar_adapter.ResidualPolicy → Cedar.TPE.ResidualPolicy
  id_eq : ∀ r, (residualPolicy r).id = r.id
  effect_eq : ∀ r, (residualPolicy r).effect = toEffect r.effect
  isFalse_eq : ∀ r, (residualPolicy r).isFalse = r.is_false
  encode_eq : ∀ r, encode r = ok (CedarK8s.encodeResidualPolicy configuration (residualPolicy r))
  conditionId_eq : ∀ (id : String) (bytes : Str), bytes.val = utf8Bytes id →
    condition_id bytes = ok (configuration.codec.conditionId id)

/-- `ResidualPolicyBoundaryOf` for the opaque `encode` and `condition_id` of the extraction.
`KcaAeneas.NonVacuity` shows the clauses can be met together. -/
abbrev ResidualPolicyBoundary := ResidualPolicyBoundaryOf configuration cedar_adapter.encode authorizer.condition_id

/-- **Named hypothesis (Cedar boundary)**: `static_result` of a decoded residual policy is
`staticResult` of what it stands for. -/
def StaticResultBoundaryOf {Decoded : Type} (static_result : Decoded → Result decision.ConditionEvaluationResult)
    (decodedResidualPolicy : Decoded → Cedar.TPE.ResidualPolicy) : Prop :=
  ∀ d, toConditionEvaluationResult <$> static_result d = ok (CedarK8s.staticResult (decodedResidualPolicy d))

/-- `StaticResultBoundaryOf` for the opaque `static_result` of the extraction. -/
abbrev StaticResultBoundary (boundary : CedarBoundary configuration) : Prop :=
  StaticResultBoundaryOf cedar_adapter.DecodedResidualPolicy.static_result boundary.decodedResidualPolicy

/-! ## `condition_of`, `static_condition_result` -/

theorem conditionOf_eq (residuals : ResidualPolicyBoundary configuration) (r : cedar_adapter.ResidualPolicy)
    (hid : IsRustString r.id) :
    toCondition <$> authorizer.condition_of r =
      ok (CedarK8s.conditionOf configuration (residuals.residualPolicy r)) := by
  obtain ⟨bytes, hderef, hbytes⟩ := deref_eq r.id hid
  simp only [authorizer.condition_of, residuals.encode_eq, Std.bind_ok, CedarK8s.conditionOf]
  cases CedarK8s.encodeResidualPolicy configuration (residuals.residualPolicy r) with
  | none =>
    simp only [hderef, Std.bind_ok, residuals.conditionId_eq r.id bytes hbytes,
      unencodableResidualPolicyType_from, alloc.string.String.new, alloc.string.String.Insts.CoreCloneClone.clone,
      map_ok, toCondition, residuals.id_eq]
  | some text =>
    simp only [hderef, Std.bind_ok, residuals.conditionId_eq r.id bytes hbytes, residualPolicyType_from,
      alloc.string.String.Insts.CoreCloneClone.clone, map_ok, toCondition, residuals.id_eq]

theorem staticConditionResult_eq (boundary : CedarBoundary configuration)
    (hstatic : StaticResultBoundary configuration boundary)
    (c : conditions_map.Condition) (hstring : IsRustString c.condition) :
    toConditionEvaluationResult <$> authorizer.static_condition_result c =
      ok (CedarK8s.staticConditionResult configuration (toCondition c)) := by
  obtain ⟨decoded, hdecoded, hdecodedTo⟩ := exists_of_map_eq_ok (decodeCondition_eq configuration boundary c hstring)
  simp only [authorizer.static_condition_result, hdecoded, Std.bind_ok, CedarK8s.staticConditionResult,
    ← hdecodedTo]
  cases decoded with
  | none => simp [toConditionEvaluationResult]
  | some d => simpa using hstatic d

/-! ## `conditions_map_of_residuals` -/

/-- Residuals that become Deny conditions, and those that become Allow conditions. -/
def deniesResidual (r : cedar_adapter.ResidualPolicy) : Bool :=
  !r.is_false && (match r.effect with | .Forbid => true | .Permit => false)
def allowsResidual (r : cedar_adapter.ResidualPolicy) : Bool :=
  !r.is_false && (match r.effect with | .Forbid => false | .Permit => true)

theorem conditionsMapOfResidualsLoop_unfold (it : core.slice.iter.Iter cedar_adapter.ResidualPolicy)
    (deny allow : alloc.vec.Vec conditions_map.Condition) :
    authorizer.conditions_map_of_residuals_loop it deny allow =
      Std.bind (authorizer.conditions_map_of_residuals_loop.body it deny allow) (fun r =>
        match r with
        | ControlFlow.cont (it', deny', allow') => authorizer.conditions_map_of_residuals_loop it' deny' allow'
        | ControlFlow.done y => ok y) := by
  rw [authorizer.conditions_map_of_residuals_loop, Std.loop]
  simp only [Std.uncurry_apply_pair]
  congr 1
  funext r
  rcases r with ⟨it', deny', allow'⟩ | y
  · simp only [authorizer.conditions_map_of_residuals_loop, Std.uncurry_apply_pair]
  · rfl

theorem conditionsMapOfResidualsLoop_eq (s : Slice cedar_adapter.ResidualPolicy)
    (co : cedar_adapter.ResidualPolicy → conditions_map.Condition)
    (hco : ∀ r ∈ s.val, authorizer.condition_of r = ok (co r)) :
    ∀ (l : List cedar_adapter.ResidualPolicy) (i : Nat) (deny allow : alloc.vec.Vec conditions_map.Condition),
      s.val.drop i = l → deny.val.length + allow.val.length ≤ i →
      ∃ deny' allow', authorizer.conditions_map_of_residuals_loop ⟨s, i⟩ deny allow = ok (deny', allow') ∧
        deny'.val = deny.val ++ (l.filter deniesResidual).map co ∧
        allow'.val = allow.val ++ (l.filter allowsResidual).map co := by
  intro l
  induction l with
  | nil =>
    intro i deny allow hdrop _
    have hge : s.val.length ≤ i := List.drop_eq_nil_iff.mp hdrop
    refine ⟨deny, allow, ?_, by simp, by simp⟩
    rw [conditionsMapOfResidualsLoop_unfold]
    have : ¬ i < s.length := by simp [Slice.length]; omega
    simp [authorizer.conditions_map_of_residuals_loop.body, core.slice.iter.IteratorSliceIter.next, this]
  | cons r rest ih =>
    intro i deny allow hdrop hlen
    have hlt : i < s.val.length := by
      by_contra hge
      rw [List.drop_eq_nil_of_le (by omega)] at hdrop
      cases hdrop
    have hget : s.val[i] = r := by
      have := congrArg List.head? hdrop
      simp [List.head?_drop, List.getElem?_eq_getElem hlt] at this
      exact this
    have hrest : s.val.drop (i + 1) = rest := by
      have := congrArg List.tail hdrop
      simpa [List.tail_drop] using this
    have hmem : r ∈ s.val := hget ▸ List.getElem_mem hlt
    have hmax : deny.val.length + allow.val.length + 1 ≤ Usize.max := by
      have := s.property; omega
    rw [conditionsMapOfResidualsLoop_unfold]
    have hnext : core.slice.iter.IteratorSliceIter.next (⟨s, i⟩ : core.slice.iter.Iter cedar_adapter.ResidualPolicy) =
        ok (some r, ⟨s, i + 1⟩) := by
      simp [core.slice.iter.IteratorSliceIter.next, hlt, ← hget]
      rfl
    simp only [authorizer.conditions_map_of_residuals_loop.body, hnext, Std.bind_ok, Std.uncurry_apply_pair]
    by_cases hfalse : r.is_false = true
    · simp only [hfalse, ite_true, Std.bind_ok]
      obtain ⟨deny', allow', h, hd, ha⟩ := ih (i + 1) deny allow hrest (by omega)
      exact ⟨deny', allow', h, by simp [hd, deniesResidual, hfalse], by simp [ha, allowsResidual, hfalse]⟩
    · simp only [hfalse, Bool.false_eq_true, ite_false]
      cases he : r.effect with
      | Permit =>
        have hp : alloc.vec.Vec.push allow (co r) =
            ok (alloc.vec.Vec.from (allow.val ++ [co r]) (by simp; omega)) := by
          simp only [alloc.vec.Vec.push]; rw [dif_pos (by simp; omega)]; simp
        simp only [hco r hmem, Std.bind_ok, hp]
        obtain ⟨deny', allow', h, hd, ha⟩ := ih (i + 1) deny (alloc.vec.Vec.from (allow.val ++ [co r]) (by simp; omega))
          hrest (by simp; omega)
        exact ⟨deny', allow', h, by simp [hd, deniesResidual, hfalse, he],
          by simp [ha, allowsResidual, hfalse, he]⟩
      | Forbid =>
        have hp : alloc.vec.Vec.push deny (co r) =
            ok (alloc.vec.Vec.from (deny.val ++ [co r]) (by simp; omega)) := by
          simp only [alloc.vec.Vec.push]; rw [dif_pos (by simp; omega)]; simp
        simp only [hco r hmem, Std.bind_ok, hp]
        obtain ⟨deny', allow', h, hd, ha⟩ := ih (i + 1) (alloc.vec.Vec.from (deny.val ++ [co r]) (by simp; omega)) allow
          hrest (by simp; omega)
        exact ⟨deny', allow', h, by simp [hd, deniesResidual, hfalse, he],
          by simp [ha, allowsResidual, hfalse, he]⟩

theorem conditionsMapOfResiduals_eq (residuals : ResidualPolicyBoundary configuration)
    (s : Slice cedar_adapter.ResidualPolicy) (hid : ∀ r ∈ s.val, IsRustString r.id) :
    ∃ m, authorizer.conditions_map_of_residuals s = ok m ∧
      toConditionsMap m = CedarK8s.conditionsMapOfResiduals configuration (s.val.map residuals.residualPolicy) ∧
      m.deny_conditions.val.length + m.no_opinion_conditions.val.length + m.allow_conditions.val.length ≤
        s.val.length := by
  classical
  have hco := fun r (h : r ∈ s.val) => exists_of_map_eq_ok (conditionOf_eq configuration residuals r (hid r h))
  let co : cedar_adapter.ResidualPolicy → conditions_map.Condition := fun r =>
    if h : r ∈ s.val then (hco r h).choose else ⟨"", "", "", ""⟩
  have hcoOk : ∀ r ∈ s.val, authorizer.condition_of r = ok (co r) := fun r h => by
    simp only [co, dif_pos h]; exact (hco r h).choose_spec.1
  have hcoTo : ∀ r ∈ s.val, toCondition (co r) = CedarK8s.conditionOf configuration (residuals.residualPolicy r) :=
    fun r h => by simp only [co, dif_pos h]; exact (hco r h).choose_spec.2
  obtain ⟨deny, allow, hloop, hd, ha⟩ :=
    conditionsMapOfResidualsLoop_eq s co hcoOk s.val 0 (alloc.vec.Vec.new _) (alloc.vec.Vec.new _) (by simp) (by simp)
  refine ⟨⟨deny, alloc.vec.Vec.new _, allow⟩, ?_, ?_, ?_⟩
  · simp [authorizer.conditions_map_of_residuals, SharedSlice.Insts.CoreIterTraitsCollectIntoIteratorSharedIter.into_iter,
      hloop]
  · have key : ∀ (p : cedar_adapter.ResidualPolicy → Bool) (q : Cedar.TPE.ResidualPolicy → Bool),
        (∀ r, q (residuals.residualPolicy r) = p r) →
        ((s.val.filter p).map co).map toCondition =
          ((s.val.map residuals.residualPolicy).filter q).map (CedarK8s.conditionOf configuration) := by
      intro p q hq
      rw [List.filter_map, List.map_map, List.map_map]
      have hf : s.val.filter (q ∘ residuals.residualPolicy) = s.val.filter p :=
        List.filter_congr (fun r _ => by simp [Function.comp_def, hq])
      rw [hf]
      exact List.map_congr_left (fun r hr => by simp [hcoTo r (List.mem_of_mem_filter hr)])
    have hnew : (alloc.vec.Vec.new conditions_map.Condition).val = [] := rfl
    simp only [toConditionsMap, CedarK8s.conditionsMapOfResiduals, hd, ha, hnew, List.nil_append, List.filter_filter,
      List.map_nil]
    congr 1
    · apply key
      intro r
      rw [residuals.effect_eq, residuals.isFalse_eq]
      unfold deniesResidual
      cases r.is_false <;> cases r.effect <;> rfl
    · apply key
      intro r
      rw [residuals.effect_eq, residuals.isFalse_eq]
      unfold allowsResidual
      cases r.is_false <;> cases r.effect <;> rfl
  · have hnew : (alloc.vec.Vec.new conditions_map.Condition).val = [] := rfl
    simp only [hd, ha, hnew, List.nil_append, List.length_map]
    have h1 := List.length_filter_le deniesResidual s.val
    have h2 : (s.val.filter deniesResidual).length + (s.val.filter allowsResidual).length ≤ s.val.length := by
      have : ∀ l : List cedar_adapter.ResidualPolicy,
          (l.filter deniesResidual).length + (l.filter allowsResidual).length ≤ l.length := by
        intro l
        induction l with
        | nil => simp
        | cons r rest ih =>
          simp only [List.filter_cons, List.length_cons]
          cases hf : r.is_false <;> cases he : r.effect <;>
            simp [deniesResidual, allowsResidual, hf, he] <;> omega
      exact this s.val
    simp; omega

/-! ## `limit_conditions` -/

theorem limitConditions_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (hlimit : self.condition_limit.val = configuration.conditionLimit)
    (x : conditions_aware_decision.ConditionsAwareDecision)
    (hsum : ∀ m, x = .ConditionsMap m →
      m.deny_conditions.val.length + m.no_opinion_conditions.val.length + m.allow_conditions.val.length ≤ Usize.max) :
    toConditionsAwareDecision (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) <$>
        authorizer.CedarConfiguration.limit_conditions builderInst self x =
      ok (CedarK8s.limitConditions configuration (toConditionsAwareDecision x)) := by
  cases x with
  | Unconditional d =>
    simp [authorizer.CedarConfiguration.limit_conditions, toConditionsAwareDecision, CedarK8s.limitConditions]
  | Union inner =>
    rcases inner with ⟨⟨n, l, hbound⟩⟩
    simp [authorizer.CedarConfiguration.limit_conditions, toConditionsAwareDecision, CedarK8s.limitConditions]
  | ConditionsMap m =>
    have hs := hsum m rfl
    have hm := UScalar.max_USize_eq
    obtain ⟨i2, hi2, hi2v⟩ := exists_ok_of_spec (UScalar.add_spec (ty := .Usize)
      (x := alloc.vec.Vec.len m.deny_conditions) (y := alloc.vec.Vec.len m.no_opinion_conditions)
      (by simp [alloc.vec.Vec.len]; omega))
    obtain ⟨i4, hi4, hi4v⟩ := exists_ok_of_spec (UScalar.add_spec (ty := .Usize)
      (x := i2) (y := alloc.vec.Vec.len m.allow_conditions) (by simp [alloc.vec.Vec.len] at hi2v ⊢; omega))
    have hle : (i4 ≤ self.condition_limit) ↔
        (toConditionsMap (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) m).all.length ≤
          configuration.conditionLimit := by
      simp [alloc.vec.Vec.len] at hi2v hi4v
      simp [K8sAuthz.ConditionsMap.all, toConditionsMap, ← hlimit, UScalar.le_equiv, hi4v, hi2v, Nat.add_assoc]
    have hf := failureDecision_eq (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData)
      (.ConditionsMap m)
    obtain ⟨d, hd, hdTo⟩ := exists_of_map_eq_ok hf
    simp only [authorizer.CedarConfiguration.limit_conditions, hi2, hi4, Std.bind_ok, CedarK8s.limitConditions,
      toConditionsAwareDecision]
    by_cases h : i4 ≤ self.condition_limit
    · simp [h, hle.mp h, toConditionsAwareDecision]
    · simp only [h, ite_false, hd, Std.bind_ok, map_ok, if_neg (fun h' => h (hle.mpr h'))]
      simp [toConditionsAwareDecision, hdTo]

/-! ## `issue_from_residuals` -/

/-- The texts of the conditions of residual policies are Rust strings: the policy ids and the encoded
texts have at most `usize::MAX` bytes. -/
def ResidualStrings (residuals : ResidualPolicyBoundary configuration) (rs : List cedar_adapter.ResidualPolicy) : Prop :=
  ∀ r ∈ rs, IsRustString r.id ∧
    ∀ text, CedarK8s.encodeResidualPolicy configuration (residuals.residualPolicy r) = some text → IsRustString text

theorem conditionOf_condition_isRustString (residuals : ResidualPolicyBoundary configuration)
    (r : Cedar.TPE.ResidualPolicy)
    (h : ∀ text, CedarK8s.encodeResidualPolicy configuration r = some text → IsRustString text) :
    IsRustString (CedarK8s.conditionOf configuration r).condition := by
  unfold CedarK8s.conditionOf
  cases hc : CedarK8s.encodeResidualPolicy configuration r with
  | some text => exact h text hc
  | none => simp [IsRustString, utf8Bytes]

theorem issueFromResiduals_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (hlimit : self.condition_limit.val = configuration.conditionLimit)
    (boundary : CedarBoundary configuration) (hstatic : StaticResultBoundary configuration boundary)
    (residuals : ResidualPolicyBoundary configuration)
    (s : Slice cedar_adapter.ResidualPolicy) (hstrings : ResidualStrings configuration residuals s.val) :
    toConditionsAwareDecision (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) <$>
        authorizer.CedarConfiguration.issue_from_residuals builderInst self s =
      ok (CedarK8s.issueFromResiduals configuration (s.val.map residuals.residualPolicy)) := by
  obtain ⟨cm, hcm, hcmTo, hcmLen⟩ :=
    conditionsMapOfResiduals_eq configuration residuals s (fun r h => (hstrings r h).1)
  -- every condition of the map is the condition of one of the residuals, so its text is a Rust string
  have hcond : ∀ c ∈ cm.deny_conditions.val ++ cm.no_opinion_conditions.val ++ cm.allow_conditions.val,
      IsRustString c.condition := by
    intro c hc
    have hmem : toCondition (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) c ∈
        (toConditionsMap (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) cm).all := by
      simp only [K8sAuthz.ConditionsMap.all, toConditionsMap, List.mem_append, List.mem_map] at hc ⊢
      rcases hc with (hc | hc) | hc
      · exact Or.inl (Or.inl ⟨c, hc, rfl⟩)
      · exact Or.inl (Or.inr ⟨c, hc, rfl⟩)
      · exact Or.inr ⟨c, hc, rfl⟩
    rw [hcmTo] at hmem
    simp only [K8sAuthz.ConditionsMap.all, CedarK8s.conditionsMapOfResiduals, List.mem_append, List.mem_map,
      List.mem_filter, List.not_mem_nil, or_false] at hmem
    have hstr : ∀ r' ∈ s.val.map residuals.residualPolicy,
        IsRustString (CedarK8s.conditionOf configuration r').condition := by
      intro r' hr'
      obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hr'
      exact conditionOf_condition_isRustString configuration residuals _ (hstrings r hr).2
    have hc' : c.condition = (toCondition (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) c).condition := rfl
    rw [hc']
    rcases hmem with ⟨r', ⟨⟨hr', _⟩, _⟩, heq⟩ | ⟨r', ⟨⟨hr', _⟩, _⟩, heq⟩ <;> (rw [← heq]; exact hstr r' (List.mem_map.mpr hr'))
  have hpe := conditionsMap_partiallyEvaluate_eq (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData)
    (authorizer.CedarConfiguration.issue_from_residuals.closure.Insts.CoreOpsFunctionFnTupleShared2ConditionConditionEvaluationResult
      builderInst) () (CedarK8s.staticConditionResult configuration) cm (fun c hc => by
        obtain ⟨v, hv, hvTo⟩ := exists_of_map_eq_ok
          (staticConditionResult_eq configuration boundary hstatic c (hcond c hc))
        exact ⟨v, by simpa [authorizer.CedarConfiguration.issue_from_residuals.closure.Insts.CoreOpsFunctionFnTupleShared2ConditionConditionEvaluationResult,
          authorizer.CedarConfiguration.issue_from_residuals.closure.Insts.CoreOpsFunctionFnTupleShared2ConditionConditionEvaluationResult.call] using hv, hvTo⟩)
  obtain ⟨cad, hcad, hcadTo⟩ := exists_of_map_eq_ok hpe
  rw [hcmTo] at hcadTo
  -- the residual map of partial evaluation is no longer than the map: the sum does not overflow
  have hsum : ∀ m, cad = .ConditionsMap m →
      m.deny_conditions.val.length + m.no_opinion_conditions.val.length + m.allow_conditions.val.length ≤
        Usize.max := by
    intro m hm
    rw [hm] at hcadTo
    have hres := K8sAuthz.ConditionsMap.partiallyEvaluate_residual (CedarK8s.staticConditionResult configuration)
      (CedarK8s.conditionsMapOfResiduals configuration (s.val.map residuals.residualPolicy))
      (toConditionsMap m) (by rw [← hcadTo]; rfl)
    have e1 := congrArg (fun x => x.denyConditions.length) hcmTo
    have e2 := congrArg (fun x => x.noOpinionConditions.length) hcmTo
    have e3 := congrArg (fun x => x.allowConditions.length) hcmTo
    simp only [toConditionsMap, List.length_map] at e1 e2 e3
    have hlenD : m.deny_conditions.val.length ≤ cm.deny_conditions.val.length ∧
        m.no_opinion_conditions.val.length ≤ cm.no_opinion_conditions.val.length ∧
        m.allow_conditions.val.length ≤ cm.allow_conditions.val.length := by
      rcases hres with ⟨-, -, -, hr⟩ | ⟨-, -, -, -, hr⟩ | ⟨-, -, -, -, hr⟩ <;>
        have f1 := congrArg (fun x => x.denyConditions.length) hr <;>
        have f2 := congrArg (fun x => x.noOpinionConditions.length) hr <;>
        have f3 := congrArg (fun x => x.allowConditions.length) hr <;>
        simp only [toConditionsMap, List.length_map, List.length_nil] at f1 f2 f3 <;>
        refine ⟨?_, ?_, ?_⟩ <;>
        first
        | omega
        | (rw [f1, e1]; exact List.length_filter_le _ _)
        | (rw [f2, e2]; exact List.length_filter_le _ _)
        | (rw [f3, e3]; exact List.length_filter_le _ _)
    have := s.property
    omega
  have hl := limitConditions_eq configuration builderInst self hlimit cad hsum
  simp only [authorizer.CedarConfiguration.issue_from_residuals, hcm, Std.bind_ok, hcad, hl,
    CedarK8s.issueFromResiduals, hcadTo]

/-! ## `conditions_aware_authorize`, `authorize` -/

/-- What `residual_policies` returned stands for what `Adapter.residualPolicies` returns: the same
residuals in order (read through `ResidualPolicyBoundary`), or both fail. -/
def ResidualPoliciesCorrespond (residuals : ResidualPolicyBoundary configuration)
    (rust : core.result.Result (alloc.vec.Vec cedar_adapter.ResidualPolicy) cedar_adapter.AdapterError)
    (spec : Except Cedar.TPE.Error (List Cedar.TPE.ResidualPolicy)) : Prop :=
  match rust, spec with
  | .Ok v, .ok rs => rs = v.val.map residuals.residualPolicy ∧ ResidualStrings configuration residuals v.val
  | .Err _, .error _ => True
  | _, _ => False

/-- **Named hypothesis (Cedar boundary and builder)** for one request: what `to_partial` returns for
the Rust attributes stands for what the Lean builder's `toPartial` returns for `a`, and Cedar's partial
evaluation through the adapter (`residual_policies`) stands for `Adapter.residualPolicies`. A Rust
`Failed` is, as `authorizer.rs` documents, a partial request that Cedar's partial evaluation rejects. -/
def PartialBoundary {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (residuals : ResidualPolicyBoundary configuration)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (attributes : Attributes) (a : (CedarK8s.cedarWorld configuration).Attributes) : Prop :=
  ∃ tp, builderInst.to_partial self.builder attributes = ok tp ∧
    match tp with
    | .OutOfScope => configuration.builder.toPartial a = none
    | .Built pi => configuration.builder.toPartial a = some (partialInput pi) ∧
        ∃ r, cedar_adapter.residual_policies self.schema self.policies pi = ok r ∧
          ResidualPoliciesCorrespond configuration residuals r
            (CedarK8s.Adapter.residualPolicies configuration.schema configuration.policies
              (partialInput pi).1 (partialInput pi).2)
    | .Failed _ => ∃ p e, configuration.builder.toPartial a = some p ∧
        CedarK8s.Adapter.residualPolicies configuration.schema configuration.policies p.1 p.2 = .error e

/-- **`conditions_aware_authorize` is `conditionsAwareAuthorize`**. -/
theorem conditionsAwareAuthorize_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (hlimit : self.condition_limit.val = configuration.conditionLimit)
    (boundary : CedarBoundary configuration) (hstatic : StaticResultBoundary configuration boundary)
    (residuals : ResidualPolicyBoundary configuration)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (attributes : Attributes) (a : (CedarK8s.cedarWorld configuration).Attributes)
    (hpartial : PartialBoundary configuration builderInst self residuals partialInput attributes a) :
    toConditionsAwareDecision (ConditionsData := (CedarK8s.cedarWorld configuration).ConditionsData) <$>
        authorizer.CedarConfiguration.conditions_aware_authorize builderInst self attributes =
      ok (CedarK8s.conditionsAwareAuthorize configuration a) := by
  obtain ⟨tp, htp, hcorr⟩ := hpartial
  simp only [authorizer.CedarConfiguration.conditions_aware_authorize, htp, Std.bind_ok,
    CedarK8s.conditionsAwareAuthorize]
  cases tp with
  | OutOfScope =>
    simp only at hcorr
    simp [hcorr, toConditionsAwareDecision, toDecision]
  | Failed msg =>
    obtain ⟨p, e, hp, he⟩ := hcorr
    simp [hp, he, toConditionsAwareDecision, toDecision]
  | Built pi =>
    obtain ⟨hp, r, hr, hrc⟩ := hcorr
    simp only [hp, hr, Std.bind_ok]
    cases hspec : CedarK8s.Adapter.residualPolicies configuration.schema configuration.policies
        (partialInput pi).1 (partialInput pi).2 with
    | error e =>
      rw [hspec] at hrc
      cases r with
      | Ok v => simp [ResidualPoliciesCorrespond] at hrc
      | Err _ => simp [toConditionsAwareDecision, toDecision]
    | ok rs =>
      rw [hspec] at hrc
      cases r with
      | Err _ => simp [ResidualPoliciesCorrespond] at hrc
      | Ok v =>
        obtain ⟨hrs, hstr⟩ := hrc
        simp only
        rw [hrs, ← vec_deref_val v]
        exact issueFromResiduals_eq configuration builderInst self hlimit boundary hstatic residuals _
          (by rw [vec_deref_val]; exact hstr)

/-- **`authorize` is the Cedar authorizer's `authorize`**: the fold-down of the conditions-aware decision. -/
theorem authorize_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (hlimit : self.condition_limit.val = configuration.conditionLimit)
    (boundary : CedarBoundary configuration) (hstatic : StaticResultBoundary configuration boundary)
    (residuals : ResidualPolicyBoundary configuration)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (attributes : Attributes) (a : (CedarK8s.cedarWorld configuration).Attributes)
    (hpartial : PartialBoundary configuration builderInst self residuals partialInput attributes a) :
    toDecision <$> authorizer.CedarConfiguration.authorize builderInst self attributes =
      ok ((CedarK8s.cedarAuthorizer configuration).authorize a) := by
  obtain ⟨cad, hcad, hcadTo⟩ := exists_of_map_eq_ok
    (conditionsAwareAuthorize_eq configuration builderInst self hlimit boundary hstatic residuals partialInput
      attributes a hpartial)
  simp only [authorizer.CedarConfiguration.authorize, hcad, Std.bind_ok, CedarK8s.cedarAuthorizer, ← hcadTo]
  exact foldDown_eq cad

/-! ## `full` -/

/-- **Named hypothesis (builder, adapter)** for `full` on one request and its data. `to_partial` gives
`OutOfScope` or `Built`: on `Failed` the Rust `full` is NoOpinion while the Lean `full` of the
documented reading of `Failed` (a partial request that Cedar rejects) evaluates the policies, so the
two are not claimed equal there (finding F-1 of the report). -/
def FullBoundary {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (concreteInput : cedar_adapter.ConcreteInput → Cedar.Spec.Request × Cedar.Spec.Entities)
    (uid : cedar_adapter.Uid → Cedar.Spec.EntityUID)
    (attributes : Attributes) (data : ConditionsData)
    (a : (CedarK8s.cedarWorld configuration).Attributes) (d : (CedarK8s.cedarWorld configuration).ConditionsData) :
    Prop :=
  ∃ o, builderInst.to_concrete self.builder data = ok o ∧ o.map concreteInput = configuration.builder.toConcrete d ∧
  ∃ tp, builderInst.to_partial self.builder attributes = ok tp ∧
    match tp with
    | .OutOfScope => configuration.builder.toPartial a = none
    | .Built pi => configuration.builder.toPartial a = some (partialInput pi) ∧
        ∃ u, cedar_adapter.PartialInput.action pi = ok u ∧ uid u = (partialInput pi).1.action ∧
          ∀ ci, o = some ci → ∃ v, cedar_adapter.Policies.outcomes self.policies ci u = ok v ∧
            OutcomesOfPolicies v.val configuration.policies
              (CedarK8s.Adapter.withAction (concreteInput ci).1 (uid u)) (concreteInput ci).2
    | .Failed _ => False

/-- **`full` is the Lean `full`** (the Kubernetes reading of the policies), outside `Failed`. -/
theorem full_eq {Builder Attributes ConditionsData : Type}
    (builderInst : authorizer.EntityBuilder Builder Attributes ConditionsData)
    (self : authorizer.CedarConfiguration Builder Attributes ConditionsData)
    (partialInput : cedar_adapter.PartialInput → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (concreteInput : cedar_adapter.ConcreteInput → Cedar.Spec.Request × Cedar.Spec.Entities)
    (uid : cedar_adapter.Uid → Cedar.Spec.EntityUID)
    (attributes : Attributes) (data : ConditionsData)
    (a : (CedarK8s.cedarWorld configuration).Attributes) (d : (CedarK8s.cedarWorld configuration).ConditionsData)
    (hfull : FullBoundary configuration builderInst self partialInput concreteInput uid attributes data a d) :
    toDecision <$> authorizer.CedarConfiguration.full builderInst self attributes data =
      ok (CedarK8s.full configuration a d) := by
  obtain ⟨o, ho, hoTo, tp, htp, hcorr⟩ := hfull
  simp only [authorizer.CedarConfiguration.full, htp, ho, Std.bind_ok, CedarK8s.full, ← hoTo]
  cases tp with
  | OutOfScope =>
    simp only at hcorr
    simp [hcorr, toDecision]
  | Failed _ => exact hcorr.elim
  | Built pi =>
    obtain ⟨hp, u, hu, huid, hout⟩ := hcorr
    simp only [hp]
    cases o with
    | none => simp [toDecision]
    | some ci =>
      obtain ⟨v, hv, hvo⟩ := hout ci rfl
      simp only [hu, Std.bind_ok, hv, Option.map_some]
      rw [← huid]
      simpa [vec_deref_val] using fullDecision_eq (alloc.vec.Vec.deref v) configuration.policies _ _
        (by rw [vec_deref_val]; exact hvo)

end KcaAeneas
