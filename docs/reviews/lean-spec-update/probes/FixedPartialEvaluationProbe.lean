/-! Probe: the FIXED reference partial evaluation of a ConditionsMap (F-9), with
(1) refinement for every sound function, no error premise,
(2) the "decides early" theorem,
(3) the counterexample: error counts are not preserved,
(4) a three-variant function never leaves a residual map. Lean core only. -/
namespace Probe

inductive Decision | allow | deny | noOpinion deriving DecidableEq, Repr
inductive ConditionEvaluationResult | true | false | error | unevaluatable deriving DecidableEq, Repr
inductive BooleanOrError | true | false | error deriving DecidableEq, Repr

namespace ConditionEvaluationResult
def isTrue : ConditionEvaluationResult → Bool | .true => Bool.true | _ => Bool.false
def isError : ConditionEvaluationResult → Bool | .error => Bool.true | _ => Bool.false
def isUnevaluatable : ConditionEvaluationResult → Bool | .unevaluatable => Bool.true | _ => Bool.false
end ConditionEvaluationResult

namespace BooleanOrError
def isTrue : BooleanOrError → Bool | .true => Bool.true | _ => Bool.false
def isError : BooleanOrError → Bool | .error => Bool.true | _ => Bool.false
def toConditionEvaluationResult : BooleanOrError → ConditionEvaluationResult
  | .true => .true | .false => .false | .error => .error
end BooleanOrError

structure ConditionsMap (Condition : Type) where
  denyConditions : List Condition
  noOpinionConditions : List Condition
  allowConditions : List Condition

inductive ConditionsAwareDecision (Condition : Type) where
  | unconditional (d : Decision)
  | conditionsMap (m : ConditionsMap Condition)
  | union (inner : List (String × ConditionsAwareDecision Condition))

variable {Condition : Type}

/-- full evaluation: Deny > NoOpinion > Allow; within one effect true > error > false -/
def ConditionsMap.evaluate (f : Condition → BooleanOrError) (m : ConditionsMap Condition) : Decision :=
  if m.denyConditions.any (fun c => (f c).isTrue || (f c).isError) then .deny
  else if m.noOpinionConditions.any (fun c => (f c).isTrue || (f c).isError) then .noOpinion
  else if m.allowConditions.any (fun c => (f c).isTrue) then .allow
  else .noOpinion

/-- number of errors full evaluation reports next to its decision: the errors of the phase that
decided, and none when that phase had a true condition -/
def ConditionsMap.evaluateErrorCount (f : Condition → BooleanOrError) (m : ConditionsMap Condition) : Nat :=
  if m.denyConditions.any (fun c => (f c).isTrue) then 0
  else if m.denyConditions.any (fun c => (f c).isError) then m.denyConditions.countP (fun c => (f c).isError)
  else if m.noOpinionConditions.any (fun c => (f c).isTrue) then 0
  else if m.noOpinionConditions.any (fun c => (f c).isError) then m.noOpinionConditions.countP (fun c => (f c).isError)
  else if m.allowConditions.any (fun c => (f c).isTrue) then 0
  else m.allowConditions.countP (fun c => (f c).isError)

def ConditionsAwareDecision.ofConditionsMap (m : ConditionsMap Condition) : ConditionsAwareDecision Condition :=
  if m.denyConditions.isEmpty && m.allowConditions.isEmpty then .unconditional .noOpinion else .conditionsMap m

/-- FIXED partial evaluation, with the number of errors reported next to an unconditional result.
Deny and NoOpinion conditions: true > error > unevaluatable > false (decide early on an error).
Allow conditions: true > unevaluatable > error > false, and errored conditions stay in the
residual map as if unevaluated. -/
def ConditionsMap.partiallyEvaluateWithErrorCount (r : Condition → ConditionEvaluationResult)
    (m : ConditionsMap Condition) : ConditionsAwareDecision Condition × Nat :=
  if m.denyConditions.any (fun c => (r c).isTrue) then (.unconditional .deny, 0)
  else if m.denyConditions.any (fun c => (r c).isError) then
    (.unconditional .deny, m.denyConditions.countP (fun c => (r c).isError))
  else if m.denyConditions.any (fun c => (r c).isUnevaluatable) then
    (.ofConditionsMap ⟨m.denyConditions.filter (fun c => (r c).isUnevaluatable), m.noOpinionConditions, m.allowConditions⟩, 0)
  else if m.noOpinionConditions.any (fun c => (r c).isTrue) then (.unconditional .noOpinion, 0)
  else if m.noOpinionConditions.any (fun c => (r c).isError) then
    (.unconditional .noOpinion, m.noOpinionConditions.countP (fun c => (r c).isError))
  else if m.noOpinionConditions.any (fun c => (r c).isUnevaluatable) then
    (.ofConditionsMap ⟨[], m.noOpinionConditions.filter (fun c => (r c).isUnevaluatable), m.allowConditions⟩, 0)
  else if m.allowConditions.any (fun c => (r c).isTrue) then (.unconditional .allow, 0)
  else if m.allowConditions.any (fun c => (r c).isUnevaluatable) then
    (.ofConditionsMap ⟨[], [], m.allowConditions.filter (fun c => (r c).isUnevaluatable || (r c).isError)⟩, 0)
  else (.unconditional .noOpinion, m.allowConditions.countP (fun c => (r c).isError))

def ConditionsMap.partiallyEvaluate (r : Condition → ConditionEvaluationResult)
    (m : ConditionsMap Condition) : ConditionsAwareDecision Condition :=
  (m.partiallyEvaluateWithErrorCount r).1

/-- evaluate what is left of a map-level result -/
def evaluateRemaining (f : Condition → BooleanOrError) : ConditionsAwareDecision Condition → Decision
  | .unconditional d => d
  | .conditionsMap m => m.evaluate f
  | .union _ => .noOpinion

def errorCountRemaining (f : Condition → BooleanOrError) : ConditionsAwareDecision Condition × Nat → Nat
  | (.conditionsMap m, _) => m.evaluateErrorCount f
  | (_, n) => n

/-- `r` is sound for `f`: every answer other than unevaluatable is `f`'s answer -/
def Sound (r : Condition → ConditionEvaluationResult) (f : Condition → BooleanOrError) : Prop :=
  ∀ c, r c = .unevaluatable ∨ r c = (f c).toConditionEvaluationResult

/-! ### list facts -/

theorem any_congr_filter (l : List Condition) (keep g : Condition → Bool)
    (h : ∀ c ∈ l, keep c = false → g c = false) : l.any g = (l.filter keep).any g := by
  induction l with
  | nil => rfl
  | cons c r ih =>
    have ih' := ih (fun x hx => h x (by simp [hx]))
    by_cases hk : keep c = true
    · simp [List.filter, hk, ih']
    · have hk' : keep c = false := by simpa using hk
      simp [List.filter, hk', h c (by simp) hk', ih']

theorem any_false_of (l : List Condition) (g : Condition → Bool) (h : ∀ c ∈ l, g c = false) : l.any g = false := by
  induction l with
  | nil => rfl
  | cons c r ih => simp [h c (by simp), ih (fun x hx => h x (by simp [hx]))]

theorem any_true_of {l : List Condition} {g g' : Condition → Bool} (h : ∀ c, g c = true → g' c = true)
    (hg : l.any g = true) : l.any g' = true := by
  simp only [List.any_eq_true] at hg ⊢
  obtain ⟨c, hc, hgc⟩ := hg
  exact ⟨c, hc, h c hgc⟩

theorem evaluateRemaining_ofConditionsMap (f : Condition → BooleanOrError) (m : ConditionsMap Condition) :
    evaluateRemaining f (.ofConditionsMap m) = m.evaluate f := by
  obtain ⟨D, N, A⟩ := m
  unfold ConditionsAwareDecision.ofConditionsMap
  split
  · rename_i h
    simp only [Bool.and_eq_true, List.isEmpty_iff] at h
    obtain ⟨rfl, rfl⟩ := h
    simp [evaluateRemaining, ConditionsMap.evaluate]
  · rfl

/-! ### pointwise consequences of soundness -/
section
variable {r : Condition → ConditionEvaluationResult} {f : Condition → BooleanOrError} (hs : Sound r f)
include hs

theorem sound_true (c : Condition) (h : (r c).isTrue = true) : (f c).isTrue = true := by
  rcases hs c with e | e <;> rw [e] at h
  · cases h
  · cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue, BooleanOrError.isTrue]

theorem sound_error (c : Condition) (h : (r c).isError = true) : (f c).isError = true := by
  rcases hs c with e | e <;> rw [e] at h
  · cases h
  · cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isError, BooleanOrError.isError]

/-- a condition `r` answers false for is false -/
theorem sound_false (c : Condition) (h1 : (r c).isTrue = false) (h2 : (r c).isError = false)
    (h3 : (r c).isUnevaluatable = false) : (f c).isTrue = false ∧ (f c).isError = false := by
  rcases hs c with e | e
  · rw [e] at h3; cases h3
  · rw [e] at h1 h2
    cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue,
      ConditionEvaluationResult.isError, BooleanOrError.isTrue, BooleanOrError.isError]
end

theorem any_or (l : List Condition) (g h : Condition → Bool) :
    l.any (fun c => g c || h c) = (l.any g || l.any h) := by
  induction l with
  | nil => rfl
  | cons c r ih => simp only [List.any, ih]; cases g c <;> cases h c <;> cases r.any g <;> cases r.any h <;> rfl

theorem all_false_of_any {l : List Condition} {g : Condition → Bool} (h : l.any g = false) : ∀ c ∈ l, g c = false := by
  intro c hc
  cases hg : g c
  · rfl
  · have : l.any g = true := List.any_eq_true.mpr ⟨c, hc, hg⟩
    rw [h] at this; cases this

/-- **(1) Refinement, map level, no error premise**: partial evaluation with a sound function,
then full evaluation of what is left, gives the decision of full evaluation. -/
theorem ConditionsMap.partiallyEvaluate_refines {r : Condition → ConditionEvaluationResult}
    {f : Condition → BooleanOrError} (hs : Sound r f) (m : ConditionsMap Condition) :
    evaluateRemaining f (m.partiallyEvaluate r) = m.evaluate f := by
  obtain ⟨D, N, A⟩ := m
  have dec : ∀ c, ((f c).isTrue || (f c).isError) = true ↔ (f c).isTrue = true ∨ (f c).isError = true := by
    intro c; simp
  unfold ConditionsMap.partiallyEvaluate ConditionsMap.partiallyEvaluateWithErrorCount
  simp only
  -- Deny phase
  by_cases hDt : D.any (fun c => (r c).isTrue) = true
  · have : D.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c h => by simp [sound_true hs c h]) hDt
    simp [hDt, evaluateRemaining, ConditionsMap.evaluate, this]
  have hDt' : D.any (fun c => (r c).isTrue) = false := by simpa using hDt
  by_cases hDe : D.any (fun c => (r c).isError) = true
  · have : D.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c h => by simp [sound_error hs c h]) hDe
    simp [hDt', hDe, evaluateRemaining, ConditionsMap.evaluate, this]
  have hDe' : D.any (fun c => (r c).isError) = false := by simpa using hDe
  by_cases hDu : D.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu, Bool.false_eq_true, ite_false, ite_true, evaluateRemaining_ofConditionsMap]
    have e : D.any (fun c => (f c).isTrue || (f c).isError) =
        (D.filter (fun c => (r c).isUnevaluatable)).any (fun c => (f c).isTrue || (f c).isError) :=
      any_congr_filter D _ _ (fun c hc hk => by
        have := sound_false hs c (all_false_of_any hDt' c hc) (all_false_of_any hDe' c hc) hk
        simp [this.1, this.2])
    simp [ConditionsMap.evaluate, e]
  have hDu' : D.any (fun c => (r c).isUnevaluatable) = false := by simpa using hDu
  have hD : D.any (fun c => (f c).isTrue || (f c).isError) = false :=
    any_false_of D _ (fun c hc => by
      have := sound_false hs c (all_false_of_any hDt' c hc) (all_false_of_any hDe' c hc) (all_false_of_any hDu' c hc)
      simp [this.1, this.2])
  -- NoOpinion phase
  by_cases hNt : N.any (fun c => (r c).isTrue) = true
  · have : N.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c h => by simp [sound_true hs c h]) hNt
    simp [hDt', hDe', hDu', hNt, evaluateRemaining, ConditionsMap.evaluate, hD, this]
  have hNt' : N.any (fun c => (r c).isTrue) = false := by simpa using hNt
  by_cases hNe : N.any (fun c => (r c).isError) = true
  · have : N.any (fun c => (f c).isTrue || (f c).isError) = true :=
      any_true_of (fun c h => by simp [sound_error hs c h]) hNe
    simp [hDt', hDe', hDu', hNt', hNe, evaluateRemaining, ConditionsMap.evaluate, hD, this]
  have hNe' : N.any (fun c => (r c).isError) = false := by simpa using hNe
  by_cases hNu : N.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu', hNt', hNe', hNu, Bool.false_eq_true, ite_false, ite_true,
      evaluateRemaining_ofConditionsMap]
    have e : N.any (fun c => (f c).isTrue || (f c).isError) =
        (N.filter (fun c => (r c).isUnevaluatable)).any (fun c => (f c).isTrue || (f c).isError) :=
      any_congr_filter N _ _ (fun c hc hk => by
        have := sound_false hs c (all_false_of_any hNt' c hc) (all_false_of_any hNe' c hc) hk
        simp [this.1, this.2])
    simp [ConditionsMap.evaluate, hD, e]
  have hNu' : N.any (fun c => (r c).isUnevaluatable) = false := by simpa using hNu
  have hN : N.any (fun c => (f c).isTrue || (f c).isError) = false :=
    any_false_of N _ (fun c hc => by
      have := sound_false hs c (all_false_of_any hNt' c hc) (all_false_of_any hNe' c hc) (all_false_of_any hNu' c hc)
      simp [this.1, this.2])
  -- Allow phase (the fixed order)
  by_cases hAt : A.any (fun c => (r c).isTrue) = true
  · have : A.any (fun c => (f c).isTrue) = true := any_true_of (fun c h => sound_true hs c h) hAt
    simp [hDt', hDe', hDu', hNt', hNe', hNu', hAt, evaluateRemaining, ConditionsMap.evaluate, hD, hN, this]
  have hAt' : A.any (fun c => (r c).isTrue) = false := by simpa using hAt
  by_cases hAu : A.any (fun c => (r c).isUnevaluatable) = true
  · simp only [hDt', hDe', hDu', hNt', hNe', hNu', hAt', hAu, Bool.false_eq_true, ite_false, ite_true,
      evaluateRemaining_ofConditionsMap]
    have e : A.any (fun c => (f c).isTrue) =
        (A.filter (fun c => (r c).isUnevaluatable || (r c).isError)).any (fun c => (f c).isTrue) :=
      any_congr_filter A _ _ (fun c hc hk => by
        simp only [Bool.or_eq_false_iff] at hk
        exact (sound_false hs c (all_false_of_any hAt' c hc) hk.2 hk.1).1)
    simp [ConditionsMap.evaluate, hD, hN, e]
  have hAu' : A.any (fun c => (r c).isUnevaluatable) = false := by simpa using hAu
  have hA : A.any (fun c => (f c).isTrue) = false :=
    any_false_of A _ (fun c hc => by
      rcases hs c with e | e
      · have := all_false_of_any hAu' c hc; rw [e] at this; cases this
      · have h1 := all_false_of_any hAt' c hc
        rw [e] at h1
        cases hf : f c <;> simp_all [BooleanOrError.toConditionEvaluationResult, ConditionEvaluationResult.isTrue, BooleanOrError.isTrue])
  simp [hDt', hDe', hDu', hNt', hNe', hNu', hAt', hAu', evaluateRemaining, ConditionsMap.evaluate, hD, hN, hA]

/-- **(2) Decides early**: a true or errored Deny condition gives an unconditional Deny at once,
whatever is still unevaluatable; likewise NoOpinion once every Deny condition is false; and a true
Allow condition once every Deny and NoOpinion condition is false. -/
theorem ConditionsMap.partiallyEvaluate_decides_early (r : Condition → ConditionEvaluationResult)
    (m : ConditionsMap Condition) :
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError) = true →
      m.partiallyEvaluate r = .unconditional .deny) ∧
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.noOpinionConditions.any (fun c => (r c).isTrue || (r c).isError) = true →
      m.partiallyEvaluate r = .unconditional .noOpinion) ∧
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.noOpinionConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.allowConditions.any (fun c => (r c).isTrue) = true →
      m.partiallyEvaluate r = .unconditional .allow) := by
  obtain ⟨D, N, A⟩ := m
  simp only [any_or, Bool.or_eq_true, Bool.or_eq_false_iff]
  unfold ConditionsMap.partiallyEvaluate ConditionsMap.partiallyEvaluateWithErrorCount
  refine ⟨?_, ?_, ?_⟩
  · intro h
    rcases h with h | h
    · simp [h]
    · cases ht : D.any (fun c => (r c).isTrue) <;> simp [ht, h]
  · rintro ⟨⟨h1, h2⟩, h3⟩ h
    rcases h with h | h
    · simp [h1, h2, h3, h]
    · cases ht : N.any (fun c => (r c).isTrue) <;> simp [h1, h2, h3, ht, h]
  · rintro ⟨⟨h1, h2⟩, h3⟩ ⟨⟨h4, h5⟩, h6⟩ h
    simp [h1, h2, h3, h4, h5, h6, h]

/-- **(3) Error counts are not preserved**: the price of deciding early. NoOpinion conditions
`[1, 2]`: condition 1 errors, condition 2 is true but unevaluatable for the partial function.
Full evaluation reports NoOpinion with no error (true beats error); partial evaluation decides
NoOpinion on the error and reports one. The decisions agree, the error counts do not. -/
theorem ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount :
    ∃ (m : ConditionsMap Nat) (r : Nat → ConditionEvaluationResult) (f : Nat → BooleanOrError),
      (∀ c ∈ [0, 1, 2], r c = .unevaluatable ∨ r c = (f c).toConditionEvaluationResult) ∧
      evaluateRemaining f (m.partiallyEvaluate r) = m.evaluate f ∧
      errorCountRemaining f (m.partiallyEvaluateWithErrorCount r) ≠ m.evaluateErrorCount f :=
  ⟨⟨[0], [1, 2], []⟩,
   fun c => if c = 1 then .error else if c = 2 then .unevaluatable else .false,
   fun c => if c = 1 then .error else if c = 2 then .true else .false,
   by decide, by decide, by decide⟩

/-- **(4)** a three-variant function never leaves a residual map. -/
theorem ConditionsMap.partiallyEvaluate_booleanOrError (f : Condition → BooleanOrError) (m : ConditionsMap Condition) :
    m.partiallyEvaluate (fun c => (f c).toConditionEvaluationResult) = .unconditional (m.evaluate f) := by
  have hs : Sound (fun c => (f c).toConditionEvaluationResult) f := fun c => Or.inr rfl
  have hu : ∀ l : List Condition, l.any (fun c => ((f c).toConditionEvaluationResult).isUnevaluatable) = false :=
    fun l => any_false_of l _ (fun c _ => by cases f c <;> rfl)
  have h := ConditionsMap.partiallyEvaluate_refines hs m
  obtain ⟨D, N, A⟩ := m
  unfold ConditionsMap.partiallyEvaluate ConditionsMap.partiallyEvaluateWithErrorCount at h ⊢
  simp only [hu, Bool.false_eq_true, ite_false] at h ⊢
  (repeat' split) <;> simp_all [evaluateRemaining]

#print axioms ConditionsMap.partiallyEvaluate_refines
#print axioms ConditionsMap.partiallyEvaluate_decides_early
#print axioms ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount
#print axioms ConditionsMap.partiallyEvaluate_booleanOrError
end Probe
