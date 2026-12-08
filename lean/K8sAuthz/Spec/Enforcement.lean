import K8sAuthz.Spec.Union

/-!
# `K8sAuthz.Spec.Enforcement`: what the API server admits

Go: `pkg/endpoints/filters/authorization.go` (the filter) and
`pkg/admission/plugin/authorizer/conditionsenforcer/conditionsenforcer.go` (the enforcer).

`served` models the two for one classified write: the filter lets the request through only if
Allow is possible; an unconditional Allow is admitted; a conditional decision is evaluated by the
authorizer that issued it, through the clamp.
-/

namespace K8sAuthz

variable {W : World}

/-- Whether a write with attributes `a` and data `d` is admitted. -/
def served (A : Authorizer W) (a : W.Attributes) (d : W.ConditionsData) : Bool :=
  if (A.conditionsAwareAuthorize a).possibleDecisions.has .allow = false then false
  else if (A.conditionsAwareAuthorize a).isUnconditional then (A.conditionsAwareAuthorize a).foldDown == .allow
  else (guard A).evaluateConditions (A.conditionsAwareAuthorize a) d == .allow

/-- Whether a write is admitted when one authorizer issued the decision and another evaluates it
(after a reload the two can differ). The filter and the unconditional case read the issuer's
decision; a conditional decision is evaluated by the evaluator, through the clamp. -/
def servedWith (issuer evaluator : Authorizer W) (a : W.Attributes) (d : W.ConditionsData) : Bool :=
  if (issuer.conditionsAwareAuthorize a).possibleDecisions.has .allow = false then false
  else if (issuer.conditionsAwareAuthorize a).isUnconditional then
    (issuer.conditionsAwareAuthorize a).foldDown == .allow
  else (guard evaluator).evaluateConditions (issuer.conditionsAwareAuthorize a) d == .allow

/-- `servedWith` with one authorizer for both roles is `served`. Proof: `servedWith_self`. -/
abbrev ServedWithSelf : Prop :=
  ∀ {W : World} (A : Authorizer W), servedWith A A = served A

/-- **An unconditional issued decision does not depend on the evaluator**: `servedWith` is
`served` of the issuer. Proof: `servedWith_of_unconditional`. -/
abbrev ServedWithUnconditional : Prop :=
  ∀ {W : World} (issuer evaluator : Authorizer W) (a : W.Attributes) (d : W.ConditionsData),
    (issuer.conditionsAwareAuthorize a).isUnconditional = true →
    servedWith issuer evaluator a d = served issuer a d

/-- **`servedWith` depends on the evaluator only through its `evaluateConditions`.**
Proof: `servedWith_of_evaluateConditions`. -/
abbrev ServedWithDependsOnEvaluateConditionsOnly : Prop :=
  ∀ {W : World} (issuer evaluator evaluator' : Authorizer W),
    evaluator.evaluateConditions = evaluator'.evaluateConditions → servedWith issuer evaluator = servedWith issuer evaluator'

/-- **Whatever the evaluator, a write is admitted only if Allow is a possible decision of the
issued decision**: the filter on the possible decisions survives a wrong evaluator. Proof: `servedWith_needs_allow_possible`. -/
abbrev ServedWithNeedsAllowPossible : Prop :=
  ∀ {W : World} (issuer evaluator : Authorizer W) (a : W.Attributes) (d : W.ConditionsData),
    servedWith issuer evaluator a d = true →
    (issuer.conditionsAwareAuthorize a).possibleDecisions.has .allow = true

/-- **Whatever is admitted is allowed**, for a `Sound` authorizer: also where it fails closed.
Proof: `enforcement_forward`. -/
abbrev EnforcementForward : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → ∀ a d, W.Consistent a d →
    served A a d = true → full a d = .allow

/-- **A write is admitted exactly when it is allowed**, for a `Lawful` authorizer in its domain,
per admission invocation. Further hypotheses of the request-level statement are in
`K8sAuthz.Spec.Hypotheses`. Proof: `enforcement_exact`. -/
abbrev EnforcementExact : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W} (A : Authorizer W),
    Lawful Domain full refinements A → ∀ a d, W.Consistent a d → Domain a d →
    served A a d = decide (full a d = .allow)

/-- `EnforcementForward` for a union of `Sound` members. Proof: `union_enforcement_forward`. -/
abbrev UnionEnforcementForward : Prop :=
  ∀ {W : World} (members : List (UnionMember W)),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Sound member.full member.refinements member.authorizer) →
    ∀ a d, W.Consistent a d → served (unionOfMembers members) a d = true → unionFull members a d = .allow

/-- `EnforcementExact` for a union of `Lawful` members. Proof: `union_enforcement_exact`. -/
abbrev UnionEnforcementExact : Prop :=
  ∀ {W : World} (members : List (UnionMember W)),
    namesAreValid (members.map (·.authorizerName)) = true →
    (∀ member ∈ members, Lawful member.Domain member.full member.refinements member.authorizer) →
    ∀ a d, W.Consistent a d → unionDomain members a d →
    served (unionOfMembers members) a d = decide (unionFull members a d = .allow)

/-- **A caller that does not ask for conditions never turns a conditional decision into an
Allow**: if `authorize` says Allow, the decision is an unconditional Allow.
Proof: `unaware_fail_closed`. -/
abbrev UnawareFailClosed : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → ∀ a, A.authorize a = .allow →
    A.conditionsAwareAuthorize a = .unconditional .allow

/-- An Allow given to a caller that does not ask for conditions is an Allow of `full`.
Proof: `unaware_allow_is_full`. -/
abbrev UnawareAllowIsFull : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → ∀ a d, W.Consistent a d → A.authorize a = .allow →
    full a d = .allow

end K8sAuthz
