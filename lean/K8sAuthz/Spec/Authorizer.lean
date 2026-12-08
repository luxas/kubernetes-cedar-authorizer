import K8sAuthz.Spec.Evaluate

/-!
# `K8sAuthz.Spec.Authorizer`: the authorizer and what it has to satisfy

Go: `pkg/authorization/authorizer/interfaces.go` (`Authorizer`).

An authorizer is a record of the three Go methods plus, for the spec only, what it means by the
conditions it issues. It is judged against three reference objects, none of which it contains:

* `full`: the decision it would make if it knew the data;
* `Domain`: the requests on which it is exact;
* `refinements`: the refined forms of its own decision that it has to evaluate correctly.

`Sound` holds on every consistent request, also where the authorizer fails closed. `Lawful` adds
exactness on `Domain`. An authorizer that defines its own conditions gets its refinements from its
interpretation (`plainRefinements`). A union and a webhook get theirs from the authorizers they
are built on (`K8sAuthz.Spec.Union`).

`refinements` is part of the claim: `Sound` and `Lawful` say nothing about a decision outside it
(`LawfulOfIssuedOnly`). What they say about a partially evaluated decision therefore needs
`PartialEvaluationSafe` for the same refinements; `PartialEvaluationExact` and
`PartialEvaluationAllowSound` put the two together. The interpretation enters only through
`plainRefinements`: an authorizer that defines its own conditions is judged with that set.

Go's `Decision` is an `int`; a value outside the three constants is not modelled.
-/

namespace K8sAuthz

/-- An instance: what an authorizer sees when it authorizes (`Attributes`), what conditions are
evaluated against later (`ConditionsData`), and when the two describe the same request. -/
structure World where
  Attributes : Type
  ConditionsData : Type
  /-- `ConditionsData` describes the request `Attributes` was derived from (`Attributes` may know less). -/
  Consistent : Attributes → ConditionsData → Prop

/-- Go `authorizer.Authorizer` (`interfaces.go:103-124`), and `interpretation`.

`interpretation` is what this authorizer means by a condition of a `ConditionsMap` it issues, with
the data applied: Go `evaluateConditionFn EvaluateConditionFunc`. It is `none` for an authorizer
that issues no `ConditionsMap` of its own, such as a union. An authorizer has no name: names
belong to the union (`union.NamedAuthorizer`). -/
structure Authorizer (W : World) where
  authorize : W.Attributes → Decision
  conditionsAwareAuthorize : W.Attributes → ConditionsAwareDecision W.ConditionsData
  evaluateConditions : ConditionsAwareDecision W.ConditionsData → W.ConditionsData → Decision
  interpretation : W.ConditionsData → Option (Condition W.ConditionsData → BooleanOrError)

/-- The refined forms of its own decision, for given attributes and data, that an authorizer has
to evaluate correctly. -/
abbrev Refinements (W : World) :=
  W.Attributes → W.ConditionsData → ConditionsAwareDecision W.ConditionsData → Prop

variable {W : World}

/-- `maybeEvaluateConditionFunc` agrees with the authorizer's interpretation on the conditions of
every `ConditionsMap` the authorizer issues: wherever it answers, it answers what the authorizer
means. -/
def AgreesWithInterpretation
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult)
    (A : Authorizer W) : Prop :=
  ∀ a d m evaluateConditionFn, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
    A.interpretation d = some evaluateConditionFn →
    ∀ c ∈ m.all, AgreesOn (maybeEvaluateConditionFunc d) evaluateConditionFn c

/-- **The law for a condition's own evaluate function**: a condition the authorizer returns may
supply one, and if it does, the function matches the authorizer's interpretation. It is a clause of
`Sound`. An authorizer whose conditions carry no evaluate function satisfies it trivially, and so
does a union, which has no interpretation: its children are held to it by their own members. -/
def SelfEvaluationAgrees (A : Authorizer W) : Prop :=
  AgreesWithInterpretation (fun d c => c.selfEvaluate d) A

/-- **`Sound full refinements A`**: on every consistent request, `A` is never more permissive
than `full` and never loses a Deny of `full`. It may be stricter, for example when a remote call
fails and it fails closed. -/
structure Sound (full : W.Attributes → W.ConditionsData → Decision) (refinements : Refinements W)
    (A : Authorizer W) : Prop where
  /-- The decision the authorizer issues is good. -/
  issuedGood : ∀ a, (A.conditionsAwareAuthorize a).good = true
  /-- The decision the authorizer issues is one of its refinements. -/
  issued : ∀ a d, W.Consistent a d → refinements a d (A.conditionsAwareAuthorize a)
  /-- Every refinement is good. -/
  refinementsGood : ∀ a d, W.Consistent a d → ∀ x, refinements a d x → x.good = true
  /-- An authorizer that never issues a `ConditionsMap` has no interpretation. -/
  interpretationNone :
    (∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none
  /-- A condition of a `ConditionsMap` the authorizer issues that has its own evaluate function
  answers what the authorizer means, wherever it answers. -/
  selfEvaluationAgrees : SelfEvaluationAgrees A
  /-- A caller that does not ask for conditions gets nothing more permissive than the folded-down
  decision, and a Deny is preserved. -/
  authorizeNotMorePermissive : ∀ a,
    (A.authorize a).rank ≤ (A.conditionsAwareAuthorize a).foldDown.rank ∧
    ((A.conditionsAwareAuthorize a).foldDown = .deny → A.authorize a = .deny)
  /-- An unconditional Allow is an Allow of `full`. -/
  allowSoundUnconditional : ∀ a d, W.Consistent a d →
    refinements a d (.unconditional .allow) → full a d = .allow
  /-- Evaluating a refinement to Allow implies an Allow of `full`. -/
  allowSoundEvaluate : ∀ a d, W.Consistent a d → ∀ x, refinements a d x → x.isUnconditional = false →
    A.evaluateConditions x d = .allow → full a d = .allow
  /-- A Deny of `full` is visible in every refinement: Deny is possible, an unconditional
  refinement is Deny, and a conditional one evaluates to Deny. -/
  denyFaithful : ∀ a d, W.Consistent a d → full a d = .deny → ∀ x, refinements a d x →
    x.possibleDecisions.deny = true ∧
    (x.isUnconditional = true → x = .unconditional .deny) ∧
    (x.isUnconditional = false → A.evaluateConditions x d = .deny)

/-- **`Lawful Domain full refinements A`**: `Sound`, and exact on `Domain`. -/
structure Lawful (Domain : W.Attributes → W.ConditionsData → Prop)
    (full : W.Attributes → W.ConditionsData → Decision) (refinements : Refinements W)
    (A : Authorizer W) : Prop where
  sound : Sound full refinements A
  /-- A caller that does not ask for conditions gets the folded-down decision. -/
  authorizeFoldDown : ∀ a d, W.Consistent a d → Domain a d →
    A.authorize a = (A.conditionsAwareAuthorize a).foldDown
  /-- `full` is one of the possible decisions of every refinement. -/
  fullPossible : ∀ a d, W.Consistent a d → Domain a d → ∀ x, refinements a d x →
    x.possibleDecisions.has (full a d) = true
  /-- An unconditional refinement is `full`. -/
  exactUnconditional : ∀ a d, W.Consistent a d → Domain a d → ∀ decision,
    refinements a d (.unconditional decision) → decision = full a d
  /-- A conditional refinement evaluates to `full`. -/
  exactEvaluate : ∀ a d, W.Consistent a d → Domain a d → ∀ x, refinements a d x →
    x.isUnconditional = false → A.evaluateConditions x d = full a d

/-- Vacuity guard: if no request is consistent, the semantic clauses hold for every authorizer.
So `Consistent` must be shown non-empty on real requests (`K8sAuthz.Spec.Hypotheses`).
Proof: `lawful_of_empty_consistent`. -/
abbrev LawfulOfEmptyConsistent : Prop :=
  ∀ {W : World} (Domain : W.Attributes → W.ConditionsData → Prop)
    (full : W.Attributes → W.ConditionsData → Decision) (refinements : Refinements W) (A : Authorizer W),
    (∀ a d, ¬ W.Consistent a d) →
    (∀ a, (A.conditionsAwareAuthorize a).good = true) →
    ((∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none) →
    (∀ a, (A.authorize a).rank ≤ (A.conditionsAwareAuthorize a).foldDown.rank ∧
      ((A.conditionsAwareAuthorize a).foldDown = .deny → A.authorize a = .deny)) →
    Lawful Domain full refinements A

/-- **`refinements` is part of the claim.** `Lawful` for a set of refinements implies `Lawful` for
the issued decision alone, so the predicate says nothing about a refinement that is left out.
What it says about a partially evaluated decision depends on `PartialEvaluationSafe` for the same
set (`PartialEvaluationExact`). Proof: `lawful_of_issued_only`. -/
abbrev LawfulOfIssuedOnly : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W} (A : Authorizer W),
    Lawful Domain full refinements A →
    Lawful Domain full (fun a _ x => x = A.conditionsAwareAuthorize a) A

/-- **`Guarded A`**: `evaluateConditions` stays inside the possible decisions of its input and
fails closed on an unconditional input. -/
structure Guarded (A : Authorizer W) : Prop where
  conditionalInPossibleDecisions : ∀ (x : ConditionsAwareDecision W.ConditionsData) d,
    x.isUnconditional = false → x.good = true → x.possibleDecisions.has (A.evaluateConditions x d) = true
  unconditionalFailsClosed : ∀ (x : ConditionsAwareDecision W.ConditionsData) d,
    x.isUnconditional = true → A.evaluateConditions x d = x.failureDecision
  allowIsPossible : ∀ (x : ConditionsAwareDecision W.ConditionsData) d,
    A.evaluateConditions x d = .allow → x.possibleDecisions.has .allow = true

/-- The clamp the union applies to a member's evaluation (`union.go:163-164`): a result outside
the possible decisions becomes the failure decision. The enforcer has its own clamp, which returns
Deny instead of the failure decision (`conditionsenforcer.go:145-153`); for whether a request is
served the two are the same, since neither result is Allow. -/
def guard (A : Authorizer W) : Authorizer W :=
  { A with evaluateConditions := fun x d =>
      if x.isUnconditional then x.failureDecision
      else if x.possibleDecisions.has (A.evaluateConditions x d) then A.evaluateConditions x d
      else x.failureDecision }

/-- `guard A` is `Guarded`, for every `A`. Proof: `guard_guarded`. -/
abbrev GuardGuarded : Prop :=
  ∀ {W : World} (A : Authorizer W), Guarded (guard A)

/-- On a refinement of a lawful authorizer, in its domain, the guard changes nothing.
Proof: `guard_inert`. -/
abbrev GuardInert : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W} (A : Authorizer W),
    Lawful Domain full refinements A → ∀ a d, W.Consistent a d → Domain a d → ∀ x, refinements a d x →
    x.isUnconditional = false → (guard A).evaluateConditions x d = A.evaluateConditions x d

/-- The guard preserves `Sound`. Proof: `guard_sound`. -/
abbrev GuardSound : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → Sound full refinements (guard A)

/-- The guard preserves `Lawful`. Proof: `guard_lawful`. -/
abbrev GuardLawful : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W} (A : Authorizer W),
    Lawful Domain full refinements A → Lawful Domain full refinements (guard A)

/-- Partially evaluating the authorizer's decision with `maybeEvaluateConditionFunc` gives a
refinement it accepts, so it is safe to hand the result back to its `evaluateConditions`. The
function is applied to a condition as given. For what Go does, which asks the condition's own
evaluate function first, take `fun d => effectiveConditionEvaluationResult (f d) d`. -/
def PartialEvaluationSafe
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult)
    (refinements : Refinements W) (A : Authorizer W) : Prop :=
  ∀ a d, W.Consistent a d →
    refinements a d ((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d))

/-- **Evaluating a partially evaluated decision gives `full`.** For a `Lawful` authorizer and a
function that is safe for the same refinements, in the domain: if partial evaluation leaves an
unconditional decision it is `full`, and otherwise the authorizer evaluates what is left to `full`.
Proof: `partialEvaluation_exact`. -/
abbrev PartialEvaluationExact : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W} (A : Authorizer W)
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    Lawful Domain full refinements A → PartialEvaluationSafe maybeEvaluateConditionFunc refinements A →
    ∀ a d, W.Consistent a d → Domain a d →
    (∀ decision, (A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d) =
        .unconditional decision → decision = full a d) ∧
    (((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d)).isUnconditional = false →
      A.evaluateConditions ((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d)) d =
        full a d)

/-- **A partially evaluated decision allows only what `full` allows**, for a `Sound` authorizer
and a function that is safe for the same refinements, on every consistent request.
Proof: `partialEvaluation_allowSound`. -/
abbrev PartialEvaluationAllowSound : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W)
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    Sound full refinements A → PartialEvaluationSafe maybeEvaluateConditionFunc refinements A →
    ∀ a d, W.Consistent a d →
    ((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d) = .unconditional .allow →
      full a d = .allow) ∧
    (((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d)).isUnconditional = false →
      A.evaluateConditions ((A.conditionsAwareAuthorize a).partiallyEvaluate (maybeEvaluateConditionFunc d)) d =
        .allow → full a d = .allow)

/-! ## Authorizers that define their own conditions -/

/-- The refinements of an authorizer that defines its own conditions. They come from its
interpretation, and only for a `ConditionsMap`: the map's meaning, and every refinement of the
map. An unconditional decision has only itself. A union decision has none: its meaning comes from
the authorizers that issued its children, not from this authorizer. -/
def plainRefinements (A : Authorizer W) : Refinements W := fun a d x =>
  match A.conditionsAwareAuthorize a with
  | .unconditional decision => x = .unconditional decision
  | .conditionsMap m =>
    match A.interpretation d with
    | some evaluateConditionFn =>
      x = .unconditional (m.evaluate evaluateConditionFn) ∨
      ∃ refined, x = .conditionsMap refined ∧ refined.Refines evaluateConditionFn m
    | none => False
  | .union _ => False

/-- **Recipe for an authorizer that defines its own conditions.** It is `Lawful`, with the
refinements its interpretation gives, if: its decisions are good and never a union; `authorize` is
the folded-down decision; its conditions' own evaluate functions agree with its interpretation;
an unconditional decision is `full`; a map means `full` under its interpretation; and it evaluates
a map by folding it under its interpretation.
Proof: `lawful_of_plain`. -/
abbrev LawfulOfPlain : Prop :=
  ∀ {W : World} (Domain : W.Attributes → W.ConditionsData → Prop)
    (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W),
    (∀ a, (A.conditionsAwareAuthorize a).good = true) →
    (∀ a, A.authorize a = (A.conditionsAwareAuthorize a).foldDown) →
    (∀ a inner, A.conditionsAwareAuthorize a ≠ .union inner) →
    ((∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none) →
    SelfEvaluationAgrees A →
    (∀ a d decision, W.Consistent a d → A.conditionsAwareAuthorize a = .unconditional decision →
      full a d = decision) →
    (∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      ∃ evaluateConditionFn, A.interpretation d = some evaluateConditionFn ∧
        full a d = m.evaluate evaluateConditionFn) →
    (∀ d evaluateConditionFn m, A.interpretation d = some evaluateConditionFn →
      A.evaluateConditions (.conditionsMap m) d = m.evaluate evaluateConditionFn) →
    Lawful Domain full (plainRefinements A) A

/-- **Recipe for an authorizer that defines its own conditions, `Sound` everywhere.** It is `Sound`,
with the refinements its interpretation gives, if: its decisions are good and never a union;
`authorize` is no more permissive than the folded-down decision and keeps a Deny; its conditions'
own evaluate functions agree with its interpretation; an unconditional decision is no more
permissive than `full`; a map has an interpretation whose fold is no more permissive than `full`;
and the evaluator is no more permissive than the fold on every refinement of an issued map. It
needs no `Domain`: it describes an authorizer that is exact only on a domain and fails closed
elsewhere. Proof: `sound_of_plain`. -/
abbrev SoundOfPlain : Prop :=
  ∀ {W : World} (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W),
    (∀ a, (A.conditionsAwareAuthorize a).good = true) →
    (∀ a inner, A.conditionsAwareAuthorize a ≠ .union inner) →
    ((∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none) →
    SelfEvaluationAgrees A →
    (∀ a, (A.authorize a).rank ≤ (A.conditionsAwareAuthorize a).foldDown.rank ∧
      ((A.conditionsAwareAuthorize a).foldDown = .deny → A.authorize a = .deny)) →
    (∀ a d decision, W.Consistent a d → A.conditionsAwareAuthorize a = .unconditional decision →
      decision.rank ≤ (full a d).rank) →
    (∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      ∃ evaluateConditionFn, A.interpretation d = some evaluateConditionFn ∧
        (m.evaluate evaluateConditionFn).rank ≤ (full a d).rank) →
    (∀ a d m evaluateConditionFn refined, W.Consistent a d →
      A.conditionsAwareAuthorize a = .conditionsMap m →
      A.interpretation d = some evaluateConditionFn → refined.Refines evaluateConditionFn m →
      (A.evaluateConditions (.conditionsMap refined) d).rank ≤ (refined.evaluate evaluateConditionFn).rank) →
    Sound full (plainRefinements A) A

/-- **Recipe for an authorizer that defines its own conditions, `Lawful` on a domain.** The
premises of `SoundOfPlain`, and on `Domain` (and consistent requests): `authorize` is the
folded-down decision; an unconditional decision is `full`; the fold of an issued map under its
interpretation is `full`; the evaluator returns the fold on every refinement of the issued map.
Outside `Domain` the authorizer may fail closed. Proof: `lawful_of_plain_on`. -/
abbrev LawfulOfPlainOn : Prop :=
  ∀ {W : World} (Domain : W.Attributes → W.ConditionsData → Prop)
    (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W),
    (∀ a, (A.conditionsAwareAuthorize a).good = true) →
    (∀ a inner, A.conditionsAwareAuthorize a ≠ .union inner) →
    ((∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none) →
    SelfEvaluationAgrees A →
    (∀ a, (A.authorize a).rank ≤ (A.conditionsAwareAuthorize a).foldDown.rank ∧
      ((A.conditionsAwareAuthorize a).foldDown = .deny → A.authorize a = .deny)) →
    (∀ a d decision, W.Consistent a d → A.conditionsAwareAuthorize a = .unconditional decision →
      decision.rank ≤ (full a d).rank) →
    (∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      ∃ evaluateConditionFn, A.interpretation d = some evaluateConditionFn ∧
        (m.evaluate evaluateConditionFn).rank ≤ (full a d).rank) →
    (∀ a d m evaluateConditionFn refined, W.Consistent a d →
      A.conditionsAwareAuthorize a = .conditionsMap m →
      A.interpretation d = some evaluateConditionFn → refined.Refines evaluateConditionFn m →
      (A.evaluateConditions (.conditionsMap refined) d).rank ≤ (refined.evaluate evaluateConditionFn).rank) →
    (∀ a d, W.Consistent a d → Domain a d →
      A.authorize a = (A.conditionsAwareAuthorize a).foldDown) →
    (∀ a d decision, W.Consistent a d → Domain a d → A.conditionsAwareAuthorize a = .unconditional decision →
      decision = full a d) →
    (∀ a d m evaluateConditionFn, W.Consistent a d → Domain a d →
      A.conditionsAwareAuthorize a = .conditionsMap m → A.interpretation d = some evaluateConditionFn →
      m.evaluate evaluateConditionFn = full a d) →
    (∀ a d m evaluateConditionFn refined, W.Consistent a d → Domain a d →
      A.conditionsAwareAuthorize a = .conditionsMap m → A.interpretation d = some evaluateConditionFn →
      refined.Refines evaluateConditionFn m →
      A.evaluateConditions (.conditionsMap refined) d = refined.evaluate evaluateConditionFn) →
    Lawful Domain full (plainRefinements A) A

/-- An authorizer that does not understand conditions, lifted as Go does with `AuthorizerFunc`
(`interfaces.go:133-145`): its conditions-aware decision is its `Decision`, unconditional, it has
no interpretation, and its `EvaluateConditions` returns Deny for every input. -/
def unaware (authorize : W.Attributes → Decision) : Authorizer W where
  authorize := authorize
  conditionsAwareAuthorize a := .unconditional (authorize a)
  evaluateConditions _ _ := .deny
  interpretation _ := none

/-- **An authorizer that does not understand conditions evaluates every decision to Deny**
(Go `AuthorizerFunc`, `interfaces.go:133-145`). Proof: `unaware_evaluateConditions`. -/
abbrev UnawareEvaluateConditions : Prop :=
  ∀ {W : World} (authorize : W.Attributes → Decision) (x : ConditionsAwareDecision W.ConditionsData)
    (d : W.ConditionsData), (unaware authorize).evaluateConditions x d = .deny

/-- **An authorizer that does not understand conditions is `Lawful`**, for the decision it makes,
on every request. Proof: `lawful_of_unaware`. -/
abbrev LawfulOfUnaware : Prop :=
  ∀ {W : World} (authorize : W.Attributes → Decision),
    Lawful (fun _ _ => True) (fun a _ => authorize a) (plainRefinements (unaware authorize))
      (unaware authorize)

/-- **A `ConditionsMap` means the fold under its issuer's interpretation.** For a lawful
authorizer that defines its own conditions, `full` on a map decision is `ConditionsMap.evaluate`
under the authorizer's interpretation. Proof: `conditionsMap_means_fold`. -/
abbrev ConditionsMapMeansFold : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} (A : Authorizer W),
    Lawful Domain full (plainRefinements A) A → ∀ a d m evaluateConditionFn, W.Consistent a d → Domain a d →
    A.conditionsAwareAuthorize a = .conditionsMap m → A.interpretation d = some evaluateConditionFn →
    full a d = m.evaluate evaluateConditionFn

/-- **Partial evaluation with a function that agrees with the interpretation is safe**, for an
authorizer that defines its own conditions. Proof: `plain_partialEvaluationSafe`. -/
abbrev PlainPartialEvaluationSafe : Prop :=
  ∀ {W : World} (A : Authorizer W)
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    (∀ a inner, A.conditionsAwareAuthorize a ≠ .union inner) →
    (∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
      ∃ evaluateConditionFn, A.interpretation d = some evaluateConditionFn) →
    AgreesWithInterpretation maybeEvaluateConditionFunc A →
    PartialEvaluationSafe maybeEvaluateConditionFunc (plainRefinements A) A

/-- **Go's partial evaluation asks the condition first, and that keeps agreement.** Go applies
`effectiveConditionEvaluationResult` to each condition: the condition's own evaluate function, and
`maybeEvaluateConditionFunc` only when that is unevaluatable. If the conditions' own functions
agree with the authorizer's interpretation (`Sound.selfEvaluationAgrees`) and
`maybeEvaluateConditionFunc` does, then so does the function Go applies. So the statements about
a function that agrees with the interpretation (`PlainPartialEvaluationSafe`,
`UnionOfPlainPartialEvaluationSafe`) cover Go's call.
Proof: `effectiveConditionEvaluationResult_agreesWithInterpretation`. -/
abbrev EffectiveConditionEvaluationResultAgreesWithInterpretation : Prop :=
  ∀ {W : World} (A : Authorizer W)
    (maybeEvaluateConditionFunc : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult),
    SelfEvaluationAgrees A → AgreesWithInterpretation maybeEvaluateConditionFunc A →
    AgreesWithInterpretation
      (fun d => effectiveConditionEvaluationResult (maybeEvaluateConditionFunc d) d) A

/-- **Self-evaluation cannot change an outcome.** If a condition's own evaluate function agrees
with what the issuer means, Go's "condition first, function second" evaluation of the condition
is what the issuer means. Proof: `effectiveResult_eq_interpretation`. -/
abbrev EffectiveResultIsInterpretation : Prop :=
  ∀ {ConditionsData : Type} (evaluateConditionFn : Condition ConditionsData → BooleanOrError)
    (data : ConditionsData) (c : Condition ConditionsData),
    AgreesOn (fun c => c.selfEvaluate data) evaluateConditionFn c →
    effectiveResult evaluateConditionFn data c = evaluateConditionFn c

end K8sAuthz
