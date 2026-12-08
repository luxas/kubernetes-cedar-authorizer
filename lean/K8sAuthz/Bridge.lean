import K8sAuthz.Proofs.Enforcement
import authorizer.evaluate_properties

/-!
# `K8sAuthz.Bridge`: the specification instantiated with the mirror's real types

The specification in `K8sAuthz.Spec` is generic in `ConditionsData`. Here it is instantiated at
`authorizer.ConditionsData` and connected to the hand transliteration of the Go code, the mirror in
`authorizer`. `toConditionsAwareDecision` translates a mirror decision into the specification's
decision. Reason and error texts are dropped, authorizer names are kept, and a translated condition
has no function of its own (`evaluate := none`).

This file proves, for every mirror decision `d`:

* the specification's `possibleDecisions` and `containsUnconditionalAllowOrDeny` of the translation
  are the mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny` of `d`;
* the failure decision and the unconditional-ness of the translation are those of `d`;
* a well-formed mirror decision translates to a `good` specification decision;
* for a total oracle, the decision the mirror computes by evaluating a whole map is the decision
  `ConditionsMap.evaluate` of the specification gives.

`K8sAuthz.BridgePartialEvaluation` relates the two partial evaluations.
-/

namespace K8sAuthz.Bridge

def toDecision : authorizer.Decision → K8sAuthz.Decision
  | .Deny => .deny
  | .Allow => .allow
  | .NoOpinion => .noOpinion

def toDecisionSet (s : authorizer.DecisionSet) : K8sAuthz.DecisionSet := ⟨s.allow, s.deny, s.noOpinion⟩

/-- A mirror condition as a specification condition: the four strings are copied and the
condition has no evaluate function of its own. -/
def toCondition (c : authorizer.Condition) : K8sAuthz.Condition authorizer.ConditionsData :=
  { id := c.ID, type := c.CondType, condition := c.Condition, description := c.Description, evaluate := none }

/-- The four strings of a specification condition as a mirror condition. -/
def fromCondition (c : K8sAuthz.Condition authorizer.ConditionsData) : authorizer.Condition :=
  { ID := c.id, CondType := c.type, Condition := c.condition, Description := c.description }

def toConditionsMap (m : authorizer.ConditionsMap) : K8sAuthz.ConditionsMap authorizer.ConditionsData :=
  { denyConditions := m.denyConditions.map toCondition
    noOpinionConditions := m.noOpinionConditions.map toCondition
    allowConditions := m.allowConditions.map toCondition }

mutual
def toConditionsAwareDecision : authorizer.ConditionsAwareDecision →
    K8sAuthz.ConditionsAwareDecision authorizer.ConditionsData
  | .deny _ _ => .unconditional .deny
  | .allow _ _ => .unconditional .allow
  | .noOpinion _ _ => .unconditional .noOpinion
  | .conditionsMap m => .conditionsMap (toConditionsMap m)
  | .union l => .union (toConditionsAwareDecisionChildren l)
def toConditionsAwareDecisionChildren : List (String × authorizer.ConditionsAwareDecision) →
    List (String × K8sAuthz.ConditionsAwareDecision authorizer.ConditionsData)
  | [] => []
  | (name, child) :: rest => (name, toConditionsAwareDecision child) :: toConditionsAwareDecisionChildren rest
end

def toConditionEvaluationResult : authorizer.ConditionEvaluationResult → K8sAuthz.ConditionEvaluationResult
  | .true_ => .true
  | .false_ => .false
  | .error _ => .error
  | .unevaluatable => .unevaluatable

/-- The function the specification's partial evaluation takes, from the mirror's oracle. -/
def toMaybeEvaluateConditionFunc (p : authorizer.MaybeEvaluateConditionFunc) :
    K8sAuthz.Condition authorizer.ConditionsData → K8sAuthz.ConditionEvaluationResult :=
  fun c => toConditionEvaluationResult (p (fromCondition c))

/-- The function the specification's full evaluation takes, from a total mirror oracle. -/
def toEvaluateConditionFunc (o : authorizer.MaybeEvaluateConditionFunc) :
    K8sAuthz.Condition authorizer.ConditionsData → K8sAuthz.BooleanOrError :=
  fun c => match o (fromCondition c) with
    | .true_ => .true
    | .false_ => .false
    | _ => .error

@[simp] theorem fromCondition_toCondition (c : authorizer.Condition) : fromCondition (toCondition c) = c := rfl

theorem toDecisionSet_has (s : authorizer.DecisionSet) (y : authorizer.Decision) :
    (toDecisionSet s).has (toDecision y) = s.Has y := by
  cases y <;> rfl

theorem toDecisionSet_theOnly (s : authorizer.DecisionSet) (x : authorizer.Decision) :
    s.theOnly = some x ↔ (toDecisionSet s).theOnly = some (toDecision x) := by
  obtain ⟨d, a, n⟩ := s
  cases x <;> cases d <;> cases a <;> cases n <;>
    simp [authorizer.DecisionSet.theOnly, authorizer.DecisionSet.Len, toDecisionSet,
      K8sAuthz.DecisionSet.theOnly, toDecision]

theorem toDecisionSet_theOnly_none (s : authorizer.DecisionSet) :
    s.theOnly = none ↔ (toDecisionSet s).theOnly = none := by
  obtain ⟨d, a, n⟩ := s
  cases d <;> cases a <;> cases n <;>
    simp [authorizer.DecisionSet.theOnly, authorizer.DecisionSet.Len, toDecisionSet,
      K8sAuthz.DecisionSet.theOnly]

theorem toConditionsAwareDecisionChildren_map (l : List (String × authorizer.ConditionsAwareDecision)) :
    toConditionsAwareDecisionChildren l = l.map (fun x => (x.1, toConditionsAwareDecision x.2)) := by
  induction l with
  | nil => rfl
  | cons p r ih => obtain ⟨n, c⟩ := p; simp [toConditionsAwareDecisionChildren, ih]

theorem toConditionsAwareDecisionChildren_names (l : List (String × authorizer.ConditionsAwareDecision)) :
    (toConditionsAwareDecisionChildren l).map (·.1) = l.map (·.1) := by
  rw [toConditionsAwareDecisionChildren_map]; simp [List.map_map, Function.comp_def]

theorem possibleDecisions_toConditionsAwareDecisionChildren (l : List (String × authorizer.ConditionsAwareDecision))
    (h : ∀ x ∈ l, (toConditionsAwareDecision x.2).possibleDecisions = toDecisionSet x.2.PossibleDecisions ∧
          (toConditionsAwareDecision x.2).containsUnconditionalAllowOrDeny = x.2.ContainsUnconditionalAllowOrDeny) :
    ConditionsAwareDecision.childrenPossibleDecisions (toConditionsAwareDecisionChildren l) =
        toDecisionSet (authorizer.ConditionsAwareDecision.PossibleDecisions.subPD l) ∧
    ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny (toConditionsAwareDecisionChildren l) =
        authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go l := by
  induction l with
  | nil =>
    simp [toConditionsAwareDecisionChildren, ConditionsAwareDecision.childrenPossibleDecisions,
      ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny, toDecisionSet,
      K8sAuthz.DecisionSet.empty, authorizer.ConditionsAwareDecision.PossibleDecisions.subPD,
      authorizer.DecisionSet.empty, authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go]
  | cons p r ihr =>
    obtain ⟨n, c⟩ := p
    have hc := h (n, c) (by simp)
    have hr := ihr (fun x hx => h x (by simp [hx]))
    simp only [toConditionsAwareDecisionChildren, ConditionsAwareDecision.childrenPossibleDecisions,
      ConditionsAwareDecision.childrenContainUnconditionalAllowOrDeny, hr.1, hr.2, hc.1, hc.2,
      authorizer.ConditionsAwareDecision.PossibleDecisions.subPD,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go]
    simp [K8sAuthz.DecisionSet.union, toDecisionSet, authorizer.DecisionSet.union]

/-- **T1.** The specification's `possibleDecisions` and `containsUnconditionalAllowOrDeny` of the
translation are the mirror's `PossibleDecisions` and `ContainsUnconditionalAllowOrDeny`, for every
decision. -/
theorem possibleDecisions_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) :
    (toConditionsAwareDecision d).possibleDecisions = toDecisionSet d.PossibleDecisions ∧
    (toConditionsAwareDecision d).containsUnconditionalAllowOrDeny = d.ContainsUnconditionalAllowOrDeny := by
  induction d using authorizer.CAD_induct with
  | hdeny r e =>
    simp [toConditionsAwareDecision, ConditionsAwareDecision.possibleDecisions,
      ConditionsAwareDecision.containsUnconditionalAllowOrDeny, toDecisionSet, K8sAuthz.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.PossibleDecisions, authorizer.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hallow r e =>
    simp [toConditionsAwareDecision, ConditionsAwareDecision.possibleDecisions,
      ConditionsAwareDecision.containsUnconditionalAllowOrDeny, toDecisionSet, K8sAuthz.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.PossibleDecisions, authorizer.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hnoOp r e =>
    simp [toConditionsAwareDecision, ConditionsAwareDecision.possibleDecisions,
      ConditionsAwareDecision.containsUnconditionalAllowOrDeny, toDecisionSet, K8sAuthz.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.PossibleDecisions, authorizer.DecisionSet.singleton,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
  | hmap m =>
    refine ⟨?_, by simp [toConditionsAwareDecision, ConditionsAwareDecision.containsUnconditionalAllowOrDeny,
      authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]⟩
    simp only [toConditionsAwareDecision, ConditionsAwareDecision.possibleDecisions,
      ConditionsMap.possibleDecisions, toConditionsMap, toDecisionSet,
      authorizer.ConditionsAwareDecision.PossibleDecisions, authorizer.ConditionsMap.PossibleDecisions,
      authorizer.DecisionSet.singleton, authorizer.DecisionSet.Insert]
    cases h1 : m.allowConditions <;> cases h2 : m.denyConditions <;> simp
  | hunion l ih =>
    have hk := possibleDecisions_toConditionsAwareDecisionChildren l ih
    refine ⟨?_, ?_⟩
    · simp only [toConditionsAwareDecision, ConditionsAwareDecision.possibleDecisions, hk.1, hk.2,
        authorizer.ConditionsAwareDecision.PossibleDecisions]
      cases hg : authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny.go l <;>
        simp [toDecisionSet, authorizer.DecisionSet.union, authorizer.DecisionSet.singleton,
          authorizer.DecisionSet.Delete]
    · simp only [toConditionsAwareDecision, ConditionsAwareDecision.containsUnconditionalAllowOrDeny,
        authorizer.ConditionsAwareDecision.ContainsUnconditionalAllowOrDeny]
      exact hk.2

/-- **T2.** The failure decision of the translation is the translation of the mirror's failure
decision. -/
theorem failureDecision_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) :
    (toConditionsAwareDecision d).failureDecision = toDecision d.FailureDecision := by
  unfold ConditionsAwareDecision.failureDecision authorizer.ConditionsAwareDecision.FailureDecision
  rw [(possibleDecisions_toConditionsAwareDecision d).1]
  by_cases hd : d.PossibleDecisions.deny = true <;> simp [toDecisionSet, authorizer.DecisionSet.Has, hd, toDecision]

/-- **T2.** The translation is unconditional exactly when the mirror's decision is. -/
theorem isUnconditional_toConditionsAwareDecision (d : authorizer.ConditionsAwareDecision) :
    (toConditionsAwareDecision d).isUnconditional = d.IsUnconditional := by
  cases d <;> rfl

theorem wellFormed_toConditionsAwareDecisionChildren (l : List (String × authorizer.ConditionsAwareDecision))
    (h : ∀ x ∈ l, (toConditionsAwareDecision x.2).wellFormed = true) :
    ConditionsAwareDecision.childrenWellFormed (toConditionsAwareDecisionChildren l) = true := by
  induction l with
  | nil => rfl
  | cons p r ih =>
    obtain ⟨n, c⟩ := p
    simp [toConditionsAwareDecisionChildren, ConditionsAwareDecision.childrenWellFormed, h (n, c) (by simp),
      ih (fun x hx => h x (by simp [hx]))]

/-- The mirror's valid, non-empty and duplicate-free names are the specification's `namesAreValid`. -/
theorem namesAreValid_of_nodup : ∀ (names : List String),
    (∀ n ∈ names, n.length ≠ 0) → names.Nodup → namesAreValid names = true
  | [], _, _ => rfl
  | n :: rest, hl, hn => by
    simp only [List.nodup_cons] at hn
    have h1 : n.length ≠ 0 := hl n (by simp)
    have h2 : n ≠ "" := fun h => h1 (by simp [h])
    simp [namesAreValid, h2, hn.1, namesAreValid_of_nodup rest (fun x hx => hl x (by simp [hx])) hn.2]

theorem wellFormed_toConditionsAwareDecision {d : authorizer.ConditionsAwareDecision}
    (hw : authorizer.ConditionsAwareDecision.WF d) : (toConditionsAwareDecision d).wellFormed = true := by
  induction hw with
  | deny => rfl
  | allow => rfl
  | noOpinion => rfl
  | conditionsMap m hm =>
    obtain ⟨_, _, h3, _⟩ := hm
    simp only [toConditionsAwareDecision, ConditionsAwareDecision.wellFormed, ConditionsMap.wellFormed, toConditionsMap]
    rcases h3 with h | h <;> simp [h]
  | union l _ hv hn hc _ _ ih =>
    simp only [toConditionsAwareDecision, ConditionsAwareDecision.wellFormed, Bool.and_eq_true]
    refine ⟨?_, wellFormed_toConditionsAwareDecisionChildren l ih⟩
    rw [toConditionsAwareDecisionChildren_names]
    exact namesAreValid_of_nodup _ (fun n hn' => by
      obtain ⟨x, hx, rfl⟩ := List.mem_map.1 hn'; exact (hv x hx).1) hn

/-- **T3.** A well-formed mirror decision translates to a `good` specification decision. -/
theorem good_toConditionsAwareDecision {d : authorizer.ConditionsAwareDecision}
    (hw : authorizer.ConditionsAwareDecision.WF d) : (toConditionsAwareDecision d).good = true := by
  have hwf := wellFormed_toConditionsAwareDecision hw
  unfold ConditionsAwareDecision.good
  rw [hwf, Bool.true_and, isUnconditional_toConditionsAwareDecision]
  cases hu : d.IsUnconditional with
  | true => rfl
  | false =>
    have hna : d.IsAllow = false := by
      cases d <;> simp_all [authorizer.ConditionsAwareDecision.IsUnconditional,
        authorizer.ConditionsAwareDecision.IsAllow, authorizer.ConditionsAwareDecision.IsDeny,
        authorizer.ConditionsAwareDecision.IsNoOpinion]
    have h := authorizer.ConditionsAwareDecision.P_6_failureDecision_mem_WF hw hna
    rw [failureDecision_toConditionsAwareDecision, (possibleDecisions_toConditionsAwareDecision d).1]
    simpa [toDecisionSet_has] using h

theorem isTrue_toConditionEvaluationResult (x : authorizer.ConditionEvaluationResult) :
    (toConditionEvaluationResult x).isTrue = x.IsTrue := by
  cases x <;> rfl

theorem isError_toConditionEvaluationResult (x : authorizer.ConditionEvaluationResult) :
    (toConditionEvaluationResult x).isError = x.IsError := by
  cases x <;> rfl

theorem isUnevaluatable_toConditionEvaluationResult (x : authorizer.ConditionEvaluationResult) :
    (toConditionEvaluationResult x).isUnevaluatable = x.IsUnevaluatable := by
  cases x <;> rfl

@[simp] theorem toMaybeEvaluateConditionFunc_toCondition (p : authorizer.MaybeEvaluateConditionFunc)
    (c : authorizer.Condition) :
    toMaybeEvaluateConditionFunc p (toCondition c) = toConditionEvaluationResult (p c) := rfl

theorem toDecision_ite (a b c : Bool) :
    toDecision (if a = true then .Deny else if b = true then .NoOpinion else if c = true then .Allow else .NoOpinion) =
      (if a = true then .deny else if b = true then .noOpinion else if c = true then .allow else .noOpinion) := by
  cases a <;> cases b <;> cases c <;> rfl

/-- **T4.** For a total oracle, the decision of the mirror's evaluation of a whole map is the
specification's `ConditionsMap.evaluate`. -/
theorem evaluate_toConditionsMap (m : authorizer.ConditionsMap) {o : authorizer.MaybeEvaluateConditionFunc}
    (ho : o.Total) :
    ∃ decision, (authorizer.partiallyEvaluateConditionsMapInternal m o).dec? = some decision ∧
      toDecision decision = (toConditionsMap m).evaluate (toEvaluateConditionFunc o) := by
  refine ⟨authorizer.decSpec m o, authorizer.pmap_total m ho, ?_⟩
  have keyError : ∀ c : authorizer.Condition,
      (toEvaluateConditionFunc o (toCondition c)).isError = (o c).IsError := by
    intro c
    have := ho c
    simp only [toEvaluateConditionFunc, fromCondition_toCondition]
    revert this; cases o c <;> simp [authorizer.ConditionEvaluationResult.IsError, BooleanOrError.isError]
  have keyTrue : ∀ c : authorizer.Condition,
      (toEvaluateConditionFunc o (toCondition c)).isTrue = (o c).IsTrue := by
    intro c
    simp only [toEvaluateConditionFunc, fromCondition_toCondition]
    cases o c <;> simp [authorizer.ConditionEvaluationResult.IsTrue, BooleanOrError.isTrue]
  simp only [ConditionsMap.evaluate, toConditionsMap, List.any_map, Function.comp_def, keyError, keyTrue,
    authorizer.decSpec, authorizer.anyT, authorizer.anyE, any_or]
  exact toDecision_ite _ _ _

end K8sAuthz.Bridge
