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
