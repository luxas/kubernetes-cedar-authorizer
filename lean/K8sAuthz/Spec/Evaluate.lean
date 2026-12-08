import K8sAuthz.Spec.ConditionsAwareDecision

/-!
# `K8sAuthz.Spec.Evaluate`: partial evaluation of maps and decisions

Go: `pkg/authorization/authorizer/evaluate.go`.

`ConditionsMap.partiallyEvaluate` is the reference for `partiallyEvaluateConditionsMapInternal`
with one deliberate difference in the Allow effect (finding GO-1 in
`docs/reviews/lean-spec-update/FOLLOWUPS.md`). Go decides NoOpinion on an errored Allow condition
while another Allow condition is still unevaluatable; that condition may be true, and true beats
error, so the Allow is lost. Here an unevaluatable Allow condition takes precedence over an error,
and the errored conditions stay in the returned map as if unevaluated, so that their errors are
still reported later. With this rule partial evaluation is a refinement
(`ConditionsMap.PartiallyEvaluateRefines`); with Go's rule it is not.
-/

namespace K8sAuthz

variable {ConditionsData : Type}

namespace ConditionsMap

/-- Go `partiallyEvaluateConditionsMapInternal` (`evaluate.go:121`): the decision, and the number
of errors reported next to an unconditional result.

Deny > NoOpinion > Allow. For Deny and NoOpinion conditions: true > error > unevaluatable > false,
so an error decides at once. For Allow conditions: true > unevaluatable > error > false.
A map is returned when the deciding effect still has unevaluatable conditions: it keeps those
(and, for Allow, the errored ones) and the lists of the later effects.

The function is applied to a condition as given. Go asks the condition's own evaluate function
first; pass `effectiveConditionEvaluationResult maybeEvaluateConditionFunc data` for that. -/
def partiallyEvaluateWithErrorCount (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData) : ConditionsAwareDecision ConditionsData × Nat :=
  if m.denyConditions.any (fun c => (maybeEvaluateConditionFunc c).isTrue) then (.unconditional .deny, 0)
  else if m.denyConditions.any (fun c => (maybeEvaluateConditionFunc c).isError) then
    (.unconditional .deny, m.denyConditions.countP (fun c => (maybeEvaluateConditionFunc c).isError))
  else if m.denyConditions.any (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable) then
    (.ofConditionsMap ⟨m.denyConditions.filter (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable),
      m.noOpinionConditions, m.allowConditions⟩, 0)
  else if m.noOpinionConditions.any (fun c => (maybeEvaluateConditionFunc c).isTrue) then (.unconditional .noOpinion, 0)
  else if m.noOpinionConditions.any (fun c => (maybeEvaluateConditionFunc c).isError) then
    (.unconditional .noOpinion, m.noOpinionConditions.countP (fun c => (maybeEvaluateConditionFunc c).isError))
  else if m.noOpinionConditions.any (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable) then
    (.ofConditionsMap ⟨[], m.noOpinionConditions.filter (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable),
      m.allowConditions⟩, 0)
  else if m.allowConditions.any (fun c => (maybeEvaluateConditionFunc c).isTrue) then (.unconditional .allow, 0)
  else if m.allowConditions.any (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable) then
    (.ofConditionsMap ⟨[], [], m.allowConditions.filter
      (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable || (maybeEvaluateConditionFunc c).isError)⟩, 0)
  else (.unconditional .noOpinion, m.allowConditions.countP (fun c => (maybeEvaluateConditionFunc c).isError))

/-- The decision of `partiallyEvaluateWithErrorCount`. -/
def partiallyEvaluate (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData) : ConditionsAwareDecision ConditionsData :=
  (m.partiallyEvaluateWithErrorCount maybeEvaluateConditionFunc).1

/-- The number of errors reported in the end, when what partial evaluation left is evaluated with
`evaluateConditionFn`. -/
def errorCountAfterPartialEvaluation (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (evaluateConditionFn : Condition ConditionsData → BooleanOrError) (m : ConditionsMap ConditionsData) : Nat :=
  match m.partiallyEvaluateWithErrorCount maybeEvaluateConditionFunc with
  | (.conditionsMap remaining, _) => remaining.evaluateErrorCount evaluateConditionFn
  | (_, errorCount) => errorCount

end ConditionsMap

/-- `maybeEvaluateConditionFunc` agrees with `evaluateConditionFn` on a condition: its answer is
unevaluatable, or it is the answer `evaluateConditionFn` gives. -/
def AgreesOn (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (evaluateConditionFn : Condition ConditionsData → BooleanOrError) (c : Condition ConditionsData) : Prop :=
  maybeEvaluateConditionFunc c = .unevaluatable ∨
  maybeEvaluateConditionFunc c = (evaluateConditionFn c).toConditionEvaluationResult

/-- Go `evalCond` (`evaluate.go:122-131`), with an `evaluateConditionFn`: the condition's own
evaluate function first, `evaluateConditionFn` only when that is unevaluatable. -/
def effectiveResult (evaluateConditionFn : Condition ConditionsData → BooleanOrError) (data : ConditionsData)
    (c : Condition ConditionsData) : BooleanOrError :=
  match c.selfEvaluate data with
  | .true => .true
  | .false => .false
  | .error => .error
  | .unevaluatable => evaluateConditionFn c

/-- Go `evalCond` (`evaluate.go:122-131`) with a `MaybeEvaluateConditionFunc`: the condition's own
evaluate function first, `maybeEvaluateConditionFunc` only when that is unevaluatable. This is the
function Go applies to each condition during partial evaluation: Go
`PartiallyEvaluateConditionsAwareDecision(ctx, decision, data, maybeEvaluateConditionFunc)` is
`decision.partiallyEvaluate (effectiveConditionEvaluationResult maybeEvaluateConditionFunc data)`.
A nil function in Go is `fun _ => .unevaluatable` here, which leaves the condition's own answer. -/
def effectiveConditionEvaluationResult
    (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult) (data : ConditionsData)
    (c : Condition ConditionsData) : ConditionEvaluationResult :=
  match c.selfEvaluate data with
  | .unevaluatable => maybeEvaluateConditionFunc c
  | result => result

/-- **`effectiveResult` is `effectiveConditionEvaluationResult` for a function that always
answers.** Proof: `effectiveResult_eq_effectiveConditionEvaluationResult`. -/
abbrev EffectiveResultIsEffectiveConditionEvaluationResult : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (data : ConditionsData) (c : Condition ConditionsData),
    (effectiveResult evaluateConditionFn data c).toConditionEvaluationResult =
      effectiveConditionEvaluationResult (fun c => (evaluateConditionFn c).toConditionEvaluationResult) data c

namespace ConditionsAwareDecision

mutual
/-- Go `PartiallyEvaluateConditionsAwareDecision` (`evaluate.go:235-282`): one function for every
map of the decision. Maps are evaluated in place. A union is rebuilt child by child: stop after a
child that contains an unconditional Allow or Deny; after the first child that stays conditional,
the remaining children are added unevaluated. The function is applied to a condition as given;
Go's call with data is `partiallyEvaluate (effectiveConditionEvaluationResult
maybeEvaluateConditionFunc data)`, which asks the condition's own evaluate function first. -/
def partiallyEvaluate (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult) :
    ConditionsAwareDecision ConditionsData → ConditionsAwareDecision ConditionsData
  | .unconditional decision => .unconditional decision
  | .conditionsMap m => m.partiallyEvaluate maybeEvaluateConditionFunc
  | .union inner => buildUnion (partiallyEvaluateChildren maybeEvaluateConditionFunc inner)
def partiallyEvaluateChildren (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult) :
    List (String × ConditionsAwareDecision ConditionsData) → List (String × ConditionsAwareDecision ConditionsData)
  | [] => []
  | (name, child) :: rest =>
    if (partiallyEvaluate maybeEvaluateConditionFunc child).containsUnconditionalAllowOrDeny then
      [(name, partiallyEvaluate maybeEvaluateConditionFunc child)]
    else if (partiallyEvaluate maybeEvaluateConditionFunc child).isUnconditional then
      (name, partiallyEvaluate maybeEvaluateConditionFunc child) :: partiallyEvaluateChildren maybeEvaluateConditionFunc rest
    else (name, partiallyEvaluate maybeEvaluateConditionFunc child) :: addUntilUnconditionalAllowOrDeny rest
end

end ConditionsAwareDecision

namespace ConditionsMap

/-- **Partial evaluation of a map is a refinement.** If the function agrees, wherever it answers,
with what the issuer says about the map's conditions, the result is the map's meaning, or a
refinement of the map. No premise about errors.
Proof: `ConditionsMap.partiallyEvaluate_refines`. -/
abbrev PartiallyEvaluateRefines : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (evaluateConditionFn : Condition ConditionsData → BooleanOrError) (m : ConditionsMap ConditionsData),
    (∀ c ∈ m.all, AgreesOn maybeEvaluateConditionFunc evaluateConditionFn c) →
    m.partiallyEvaluate maybeEvaluateConditionFunc = .unconditional (m.evaluate evaluateConditionFn) ∨
    ∃ refined, m.partiallyEvaluate maybeEvaluateConditionFunc = .conditionsMap refined ∧
      refined.Refines evaluateConditionFn m

/-- **Partial evaluation decides early.** A true or errored Deny condition gives an unconditional
Deny at once, whatever is still unevaluatable. So does a true or errored NoOpinion condition once
every Deny condition is false, and a true Allow condition once every Deny and NoOpinion condition
is false. Proof: `ConditionsMap.partiallyEvaluate_decides_early`. -/
abbrev PartiallyEvaluateDecidesEarly : Prop :=
  ∀ {ConditionsData : Type} (r : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData),
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError) = true →
      m.partiallyEvaluate r = .unconditional .deny) ∧
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.noOpinionConditions.any (fun c => (r c).isTrue || (r c).isError) = true →
      m.partiallyEvaluate r = .unconditional .noOpinion) ∧
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.noOpinionConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false →
      m.allowConditions.any (fun c => (r c).isTrue) = true →
      m.partiallyEvaluate r = .unconditional .allow)

/-- **What partial evaluation leaves is exactly the conditions that are still open.** When the
result is a map `remaining`, the deciding effect still has an unevaluatable condition and every
earlier effect is false: with the Deny effect undecided, `remaining` keeps the unevaluatable Deny
conditions and the NoOpinion and Allow lists whole; with the NoOpinion effect undecided (every Deny
condition false) it has no Deny conditions, the unevaluatable NoOpinion conditions and the Allow
list whole; with the Allow effect undecided (every Deny and NoOpinion condition false, no Allow
condition true) it has only the unevaluatable and the errored Allow conditions, the latter kept so
that their errors are reported later (GO-1, F-9). Proof: `ConditionsMap.partiallyEvaluate_residual`. -/
abbrev PartiallyEvaluateResidual : Prop :=
  ∀ {ConditionsData : Type} (r : Condition ConditionsData → ConditionEvaluationResult)
    (m remaining : ConditionsMap ConditionsData),
    m.partiallyEvaluate r = .conditionsMap remaining →
    (m.denyConditions.any (fun c => (r c).isTrue) = false ∧
      m.denyConditions.any (fun c => (r c).isError) = false ∧
      m.denyConditions.any (fun c => (r c).isUnevaluatable) = true ∧
      remaining = ⟨m.denyConditions.filter (fun c => (r c).isUnevaluatable),
        m.noOpinionConditions, m.allowConditions⟩) ∨
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false ∧
      m.noOpinionConditions.any (fun c => (r c).isTrue) = false ∧
      m.noOpinionConditions.any (fun c => (r c).isError) = false ∧
      m.noOpinionConditions.any (fun c => (r c).isUnevaluatable) = true ∧
      remaining = ⟨[], m.noOpinionConditions.filter (fun c => (r c).isUnevaluatable), m.allowConditions⟩) ∨
    (m.denyConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false ∧
      m.noOpinionConditions.any (fun c => (r c).isTrue || (r c).isError || (r c).isUnevaluatable) = false ∧
      m.allowConditions.any (fun c => (r c).isTrue) = false ∧
      m.allowConditions.any (fun c => (r c).isUnevaluatable) = true ∧
      remaining = ⟨[], [], m.allowConditions.filter (fun c => (r c).isUnevaluatable || (r c).isError)⟩)

/-- **The error count is kept in the Allow effect.** For a function that agrees with
`evaluateConditionFn`, when every Deny and NoOpinion condition is false under it, partial
evaluation followed by evaluation reports as many errors as full evaluation: the errored Allow
conditions stay in the residual (F-9). Proof:
`ConditionsMap.partiallyEvaluate_keeps_errorCount_in_allowEffect`. -/
abbrev PartiallyEvaluateKeepsErrorCountInAllowEffect : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (evaluateConditionFn : Condition ConditionsData → BooleanOrError) (m : ConditionsMap ConditionsData),
    (∀ c ∈ m.all, AgreesOn maybeEvaluateConditionFunc evaluateConditionFn c) →
    (∀ c ∈ m.denyConditions ++ m.noOpinionConditions,
      (evaluateConditionFn c).isTrue = false ∧ (evaluateConditionFn c).isError = false) →
    m.errorCountAfterPartialEvaluation maybeEvaluateConditionFunc evaluateConditionFn =
      m.evaluateErrorCount evaluateConditionFn

/-- **A total function reports the errors of full evaluation.** With a function that cannot answer
unevaluatable, the number of errors partial evaluation reports is `evaluateErrorCount`. With
`PartiallyEvaluateKeepsErrorCountInAllowEffect` this ties the three error counts together.
Proof: `ConditionsMap.partiallyEvaluate_booleanOrError_errorCount`. -/
abbrev PartiallyEvaluateBooleanOrErrorErrorCount : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData),
    (m.partiallyEvaluateWithErrorCount (fun c => (evaluateConditionFn c).toConditionEvaluationResult)).2 =
      m.evaluateErrorCount evaluateConditionFn

/-- **Partial evaluation does not always preserve the number of reported errors**: the price of
deciding early. There are a map, a function and what the issuer says, agreeing wherever the function
answers, such that both orders give the same decision but a different error count. The witness has
NoOpinion conditions `n1, n2`: `n1` fails, `n2` is true but unevaluatable for the function. Full
evaluation reports no error (true beats error); partial evaluation decides on the error and
reports one. Proof: `ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount`. -/
abbrev PartiallyEvaluateDoesNotPreserveErrorCount : Prop :=
  ∃ (m : ConditionsMap Unit) (maybeEvaluateConditionFunc : Condition Unit → ConditionEvaluationResult)
    (evaluateConditionFn : Condition Unit → BooleanOrError),
    (∀ c ∈ m.all, AgreesOn maybeEvaluateConditionFunc evaluateConditionFn c) ∧
    m.partiallyEvaluate maybeEvaluateConditionFunc = .unconditional (m.evaluate evaluateConditionFn) ∧
    m.errorCountAfterPartialEvaluation maybeEvaluateConditionFunc evaluateConditionFn ≠
      m.evaluateErrorCount evaluateConditionFn

/-- **A three-variant function leaves nothing conditional**: with a function that cannot answer
unevaluatable (Go `EvaluateConditionFunc`), partial evaluation returns the map's meaning. This is
why Go `ConditionsMap.Evaluate` can return a plain `Decision`.
Proof: `ConditionsMap.partiallyEvaluate_booleanOrError`. -/
abbrev PartiallyEvaluateBooleanOrError : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (m : ConditionsMap ConditionsData),
    m.partiallyEvaluate (fun c => (evaluateConditionFn c).toConditionEvaluationResult) =
      .unconditional (m.evaluate evaluateConditionFn)

end ConditionsMap

namespace ConditionsMap

/-- **Partial evaluation of a map keeps the possible decisions inside the map's.** Every possible
decision of the result is a possible decision of the map. No premise: an unconditional result is
a decision some condition of the map can give, and a map result keeps a subset of the conditions
of each effect. Proof: `ConditionsMap.partiallyEvaluate_possibleDecisions`. -/
abbrev PartiallyEvaluatePossibleDecisions : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData) (decision : Decision),
    (m.partiallyEvaluate maybeEvaluateConditionFunc).possibleDecisions.has decision = true →
    m.possibleDecisions.has decision = true

/-- **Partial evaluation of a map returns a good decision.** No premise, not even that the map is
well-formed. Proof: `ConditionsMap.partiallyEvaluate_good`. -/
abbrev PartiallyEvaluateGood : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData), (m.partiallyEvaluate maybeEvaluateConditionFunc).good = true

/-- **Partial evaluation of a map is idempotent**: evaluating the result again with the same
function changes nothing. No premise. Proof: `ConditionsMap.partiallyEvaluate_idempotent`. -/
abbrev PartiallyEvaluateIdempotent : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (m : ConditionsMap ConditionsData),
    (m.partiallyEvaluate maybeEvaluateConditionFunc).partiallyEvaluate maybeEvaluateConditionFunc =
      m.partiallyEvaluate maybeEvaluateConditionFunc

end ConditionsMap

namespace ConditionsAwareDecision

/-- **The possible decisions never grow** (KEP P-25). For a well-formed decision, every possible
decision of its partial evaluation is a possible decision of the decision, whatever the function.
The premise is needed twice: a union with an empty member name fails closed when it is rebuilt,
and so does a well-formed-looking union that has such a union as a child
(`partiallyEvaluate_possibleDecisions_needs_valid_names`,
`partiallyEvaluate_possibleDecisions_needs_wellFormed_children`). `good` is not needed.
Proof: `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions`. -/
abbrev PartiallyEvaluatePossibleDecisions : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (x : ConditionsAwareDecision ConditionsData), x.wellFormed = true → ∀ decision : Decision,
    (x.partiallyEvaluate maybeEvaluateConditionFunc).possibleDecisions.has decision = true →
    x.possibleDecisions.has decision = true

/-- **Partial evaluation keeps a decision good**: the result of a well-formed decision is good
(so a good decision stays good). Proof: `ConditionsAwareDecision.partiallyEvaluate_good`. -/
abbrev PartiallyEvaluateGood : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (x : ConditionsAwareDecision ConditionsData), x.wellFormed = true →
    (x.partiallyEvaluate maybeEvaluateConditionFunc).good = true

/-- **Partial evaluation of a decision is idempotent** (KEP P-31): evaluating the result again
with the same function changes nothing. No premise: an invalid union fails closed to an
unconditional decision, which is a fixed point. Proof:
`ConditionsAwareDecision.partiallyEvaluate_idempotent`. -/
abbrev PartiallyEvaluateIdempotent : Prop :=
  ∀ {ConditionsData : Type} (maybeEvaluateConditionFunc : Condition ConditionsData → ConditionEvaluationResult)
    (x : ConditionsAwareDecision ConditionsData),
    (x.partiallyEvaluate maybeEvaluateConditionFunc).partiallyEvaluate maybeEvaluateConditionFunc =
      x.partiallyEvaluate maybeEvaluateConditionFunc

/-- **A total function leaves nothing conditional** (KEP P-28, first half): with a function that
cannot answer unevaluatable, partial evaluation of any decision is unconditional. No premise: an
invalid union fails closed to an unconditional decision. The second half of P-28, that the result
equals full evaluation, is stated for maps (`ConditionsMap.PartiallyEvaluateBooleanOrError`) and for
authorizers (`PartialEvaluationExact`), not for a bare decision tree: the spec has no tree-level
reference semantics on purpose.
Proof: `ConditionsAwareDecision.partiallyEvaluate_booleanOrError`. -/
abbrev PartiallyEvaluateBooleanOrError : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (x : ConditionsAwareDecision ConditionsData),
    (x.partiallyEvaluate (fun c => (evaluateConditionFn c).toConditionEvaluationResult)).isUnconditional = true

end ConditionsAwareDecision

end K8sAuthz
