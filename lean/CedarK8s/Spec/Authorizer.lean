import CedarK8s.Adapter
import K8sAuthz.Spec.Hypotheses

/-!
# `CedarK8s.Spec.Authorizer`: Cedar as an `Authorizer` of the strengthened interface, for writes

Rust: `crates/core/src/cedar.rs` (stage 5b). Statements are `Prop`s next to the definitions they are
about; proofs are in `CedarK8s/Proofs/`, examples in `CedarK8s/Examples/`.

## Kubernetes semantics, not Cedar's skip-on-error

`fullDecision` is what the authorizer means: Deny if some `forbid` policy is satisfied **or errors**,
else Allow if some `permit` policy is satisfied, else NoOpinion. An erroring `permit` never allows.
Cedar's own `isAuthorized` skips an erroring policy; `fullDecision_le_isAuthorized` and
`fullDecision_eq_isAuthorized_of_no_erroring_forbid` say how the two relate.

## One partial evaluation, one interpretation

A condition is a self-contained residual policy (`conditionOf`). `conditionsAwareAuthorize` evaluates
all policies partially with Cedar (`residualPolicies`), turns the residuals that are not `false` into
a `ConditionsMap` (a `forbid` is a Deny condition, a `permit` an Allow condition), and applies the
spec's `ConditionsMap.partiallyEvaluate` with `staticConditionResult`: what Cedar's partial evaluation
already decided, `unevaluatable` for what is still open. Allow, Deny, NoOpinion or a smaller
`ConditionsMap` is whatever the spec's partial evaluation returns, and `staticConditionResult` agrees
with the interpretation (`conditionOutcome`) wherever it answers
(`staticConditionResult_agrees`). A condition that cannot be decoded, or was never encodable
(error node, size), means `error` in both, so an unencodable `forbid` denies and an unencodable
`permit` never allows.
-/

namespace CedarK8s

open K8sAuthz

/-- What the Cedar authorizer needs from the Kubernetes side, and nothing else: the **trusted gap**
of PLAN.md 3.3 (the object-JSON-to-record converter and the entity builder). `toPartial` is
`attrsToPartial` (what is known at authorization time), `toConcrete` is `dataToConcrete` (what the
`AuthorizationConditionsReview` carries).

Nothing is assumed about the two functions in the structure. What the theorems need of them is the
premise `Consistent a d` (`cedarWorld`): the concrete request and entities are valid for the schema
and refine the partial ones. That the builder produces such pairs for real requests is the **named
hypothesis** `K8sAuthz.ConsistencyEstablished (cedarWorld configuration)`; the request-level
statements `CedarEnforcementForward` and `CedarEnforcementExact` take it explicitly.
`Examples/EndToEnd.lean` evaluates it on a concrete schema and builder. -/
structure EntityBuilder where
  Attributes : Type
  ConditionsData : Type
  toPartial : Attributes → Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities
  toConcrete : ConditionsData → Cedar.Spec.Request × Cedar.Spec.Entities

/-- Two residual policies mean the same to the authorizer: the same id and effect, the same answer
of Cedar's partial evaluation (`true`, `false`, `error`, or still open), and the same outcome on every
concrete request. What a text form does not carry, such as the type annotations of a residual, is not
compared. -/
def SameResidualPolicy (residualPolicy decoded : Cedar.TPE.ResidualPolicy) : Prop :=
  decoded.id = residualPolicy.id ∧ decoded.effect = residualPolicy.effect ∧
  decoded.satisfied = residualPolicy.satisfied ∧ decoded.isFalse = residualPolicy.isFalse ∧
  decoded.hasError = residualPolicy.hasError ∧
  ∀ req es, Adapter.evaluationOutcome (decoded.residual.evaluate req es) =
    Adapter.evaluationOutcome (residualPolicy.residual.evaluate req es)

/-- **Named hypothesis** about the text form: what is encoded decodes to a residual policy that means
the same. Nothing is asked of a text that `encode` did not produce. -/
def CodecRoundTrip (encode : Cedar.TPE.ResidualPolicy → Option String)
    (decode : String → Option Cedar.TPE.ResidualPolicy) : Prop :=
  ∀ residualPolicy text, encode residualPolicy = some text →
    ∃ decoded, decode text = some decoded ∧ SameResidualPolicy residualPolicy decoded

/-- The text form of a residual policy in a `Condition` (Cedar JSON policy format in Rust).
`encode` is `none` for a residual it cannot carry: an error node inside it (T-4), a size over the
limit of one condition. `roundTrip` is the hypothesis `CodecRoundTrip`. -/
structure ResidualCodec where
  encode : Cedar.TPE.ResidualPolicy → Option String
  decode : String → Option Cedar.TPE.ResidualPolicy
  /-- `kubernetes.cedarpolicy.com/p-<digest of the policy id>`; injectivity is a load-time check. -/
  conditionId : Cedar.Spec.PolicyID → String
  roundTrip : CodecRoundTrip encode decode

/-- Everything that configures the authorizer. `conditionLimit` is the greatest number of conditions
of one `ConditionsMap` (128 in Kubernetes). -/
structure CedarConfiguration where
  schema : Cedar.Validation.Schema
  policies : List Cedar.Spec.Policy
  builder : EntityBuilder
  codec : ResidualCodec
  conditionLimit : Nat

variable (configuration : CedarConfiguration)

/-- `Consistent a d`: Cedar's own checked relation between the concrete request and entities of `d`
and the partial ones of `a`. It implies `RequestAndEntitiesRefine` and is what Cedar's theorems take. -/
def cedarWorld : World where
  Attributes := configuration.builder.Attributes
  ConditionsData := configuration.builder.ConditionsData
  Consistent a d :=
    Adapter.isValidAndConsistent configuration.schema
      (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 = .ok ()

/-- Condition type of an encoded residual policy. -/
def residualPolicyType : String := "kubernetes.cedarpolicy.com/residual-policy"

/-- Condition type of a residual policy that could not be encoded; it carries no text. -/
def unencodableResidualPolicyType : String := "kubernetes.cedarpolicy.com/unencodable-residual-policy"

/-- The condition of a residual policy: self-contained (no in-process evaluator). -/
def conditionOf (residualPolicy : Cedar.TPE.ResidualPolicy) : Condition (cedarWorld configuration).ConditionsData :=
  match configuration.codec.encode residualPolicy with
  | some text =>
    { id := configuration.codec.conditionId residualPolicy.id, type := residualPolicyType,
      condition := text, description := residualPolicy.id }
  | none =>
    { id := configuration.codec.conditionId residualPolicy.id, type := unencodableResidualPolicyType,
      condition := "", description := residualPolicy.id }

/-- The residual policy a condition carries, if it carries one. -/
def decodeCondition (c : Condition (cedarWorld configuration).ConditionsData) : Option Cedar.TPE.ResidualPolicy :=
  if c.type = residualPolicyType then configuration.codec.decode c.condition else none

/-- **The interpretation of a condition** for concrete data: the residual policy evaluated on the
concrete request and entities (`true`, `false`, or an error); `error` if the condition carries none. -/
def conditionOutcome (d : (cedarWorld configuration).ConditionsData)
    (c : Condition (cedarWorld configuration).ConditionsData) : BooleanOrError :=
  match decodeCondition configuration c with
  | some residualPolicy =>
    Adapter.evaluationOutcome (residualPolicy.residual.evaluate
      (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2)
  | none => .error

/-- What Cedar's partial evaluation has already decided about a residual policy. -/
def staticResult (residualPolicy : Cedar.TPE.ResidualPolicy) : ConditionEvaluationResult :=
  if residualPolicy.satisfied then .true
  else if residualPolicy.isFalse then .false
  else if residualPolicy.hasError then .error
  else .unevaluatable

/-- Go `maybeEvaluateConditionFunc` of this authorizer: independent of the data, since it only reads
what partial evaluation decided. -/
def staticConditionResult (c : Condition (cedarWorld configuration).ConditionsData) : ConditionEvaluationResult :=
  match decodeCondition configuration c with
  | some residualPolicy => staticResult residualPolicy
  | none => .error

/-- The conditions of the residual policies that are not `false`: `forbid` into Deny, `permit` into
Allow. A residual that is `false` never applies and takes no place. -/
def conditionsMapOfResiduals (residualPolicies : List Cedar.TPE.ResidualPolicy) :
    ConditionsMap (cedarWorld configuration).ConditionsData :=
  let kept := residualPolicies.filter (fun r => !r.isFalse)
  { denyConditions := (kept.filter (fun r => r.effect == .forbid)).map (conditionOf configuration)
    noOpinionConditions := []
    allowConditions := (kept.filter (fun r => r.effect == .permit)).map (conditionOf configuration) }

/-- A map over the limit of conditions fails closed to its `FailureDecision`; anything else stays. -/
def limitConditions (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  match x with
  | .conditionsMap m => if m.all.length ≤ configuration.conditionLimit then x else .unconditional x.failureDecision
  | _ => x

/-- The decision issued for the residual policies Cedar's partial evaluation produced: the spec's
partial evaluation of their conditions, limited to the condition limit. -/
def issueFromResiduals (residualPolicies : List Cedar.TPE.ResidualPolicy) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  limitConditions configuration
    ((conditionsMapOfResiduals configuration residualPolicies).partiallyEvaluate (staticConditionResult configuration))

/-- Partially evaluate the policies, then the conditions: the decision the authorizer issues. A
failure of Cedar's partial evaluation is a Deny: it is not known which `forbid` it hides. -/
def conditionsAwareAuthorize (a : (cedarWorld configuration).Attributes) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  match Adapter.residualPolicies configuration.schema configuration.policies
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 with
  | .error _ => .unconditional .deny
  | .ok residualPolicies => issueFromResiduals configuration residualPolicies

/-- Evaluate the conditions of a decision on concrete data: a map is folded under the interpretation
(a Deny condition that is true or errors denies); anything else is no decision of this authorizer
and fails closed. No policy store is read: the conditions are self-contained. -/
def evaluateConditions (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData)
    (d : (cedarWorld configuration).ConditionsData) : Decision :=
  match x with
  | .conditionsMap m => m.evaluate (conditionOutcome configuration d)
  | x => x.failureDecision

open Classical in
/-- The authorizer. `interpretation` exists exactly when it can issue a `ConditionsMap`. -/
noncomputable def cedarAuthorizer : Authorizer (cedarWorld configuration) where
  authorize a := (conditionsAwareAuthorize configuration a).foldDown
  conditionsAwareAuthorize := conditionsAwareAuthorize configuration
  evaluateConditions := evaluateConditions configuration
  interpretation d :=
    if ∃ a m, conditionsAwareAuthorize configuration a = .conditionsMap m
    then some (conditionOutcome configuration d) else none

/-! ## The reference: Kubernetes semantics -/

/-- What one policy comes to on a concrete request: true, false or an error. -/
def policyOutcome (policy : Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) :
    BooleanOrError :=
  Adapter.evaluationOutcome (Cedar.Spec.evaluate policy.toExpr req es)

/-- **`full`**: Deny if some `forbid` is satisfied or errors; else Allow if some `permit` is satisfied;
else NoOpinion. -/
def fullDecision (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) :
    Decision :=
  if policies.any (fun p => p.effect == .forbid &&
      ((policyOutcome p req es).isTrue || (policyOutcome p req es).isError)) then .deny
  else if policies.any (fun p => p.effect == .permit && (policyOutcome p req es).isTrue) then .allow
  else .noOpinion

/-- `full` of the authorizer: `fullDecision` of its policies on the concrete request and entities of the data. -/
def full (a : (cedarWorld configuration).Attributes) (d : (cedarWorld configuration).ConditionsData) : Decision :=
  fullDecision configuration.policies (configuration.builder.toConcrete d).1 (configuration.builder.toConcrete d).2

/-- **`Domain`**: Cedar's partial evaluation succeeds, every residual policy that is neither `false` nor
exactly `error` is encodable (also one that is `true`: its condition is in the map), and the conditions
fit the limit. A residual that is exactly `error` needs no encoding: its condition means `error` either
way. Off the domain the authorizer fails closed. -/
def Domain (a : (cedarWorld configuration).Attributes) (_d : (cedarWorld configuration).ConditionsData) : Prop :=
  ∃ residualPolicies,
    Adapter.residualPolicies configuration.schema configuration.policies
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 = .ok residualPolicies ∧
    (∀ r ∈ residualPolicies, r.isFalse = false → r.hasError = true ∨ (configuration.codec.encode r).isSome = true) ∧
    (conditionsMapOfResiduals configuration residualPolicies).all.length ≤ configuration.conditionLimit

/-! ## Statements -/

/-- **What a condition carries**: the condition id of the policy, the policy id as its description, and
no in-process evaluator (it is evaluated only by `evaluateConditions`). Its type says whether the
residual policy was encodable; if it was not, the condition carries no text. -/
abbrev ConditionOfCarriesPolicy : Prop :=
  ∀ (configuration : CedarConfiguration) (residualPolicy : Cedar.TPE.ResidualPolicy),
    (conditionOf configuration residualPolicy).id = configuration.codec.conditionId residualPolicy.id ∧
    (conditionOf configuration residualPolicy).description = residualPolicy.id ∧
    (conditionOf configuration residualPolicy).evaluate = none ∧
    ((conditionOf configuration residualPolicy).type = residualPolicyType ↔
      (configuration.codec.encode residualPolicy).isSome = true) ∧
    (configuration.codec.encode residualPolicy = none →
      (conditionOf configuration residualPolicy).type = unencodableResidualPolicyType ∧
      (conditionOf configuration residualPolicy).condition = "")

/-- **`full` is never more permissive than Cedar's `isAuthorized`**: an Allow of `full` is an Allow
of Cedar, and a Deny of Cedar that comes from a satisfied `forbid` is a Deny of `full`. -/
abbrev FullNotMorePermissiveThanIsAuthorized : Prop :=
  ∀ (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities),
    (fullDecision policies req es = .allow →
      (Cedar.Spec.isAuthorized req es policies).decision = .allow) ∧
    (¬ (Cedar.Spec.satisfiedPolicies .forbid policies req es).isEmpty →
      fullDecision policies req es = .deny)

/-- **`full` is Cedar's `isAuthorized` when no `forbid` errors**: it allows exactly what Cedar allows,
denies exactly what a satisfied `forbid` denies, and is NoOpinion where Cedar denies for lack of a
`permit`. Where a `forbid` errors, Cedar skips it and `full` denies. -/
abbrev FullEqIsAuthorizedWithoutErroringForbid : Prop :=
  ∀ (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities),
    (∀ p ∈ policies, p.effect = .forbid → Cedar.Spec.hasError p req es = false) →
    (fullDecision policies req es = .allow ↔ (Cedar.Spec.isAuthorized req es policies).decision = .allow) ∧
    (fullDecision policies req es = .deny ↔
      ¬ (Cedar.Spec.satisfiedPolicies .forbid policies req es).isEmpty)

/-- **The authorizer is `Sound`** on every consistent request, whatever fails closed. -/
abbrev CedarAuthorizerSound : Prop :=
  ∀ configuration : CedarConfiguration,
    Sound (full configuration) (plainRefinements (cedarAuthorizer configuration)) (cedarAuthorizer configuration)

/-- **The authorizer is `Lawful` on its `Domain`**. -/
abbrev CedarAuthorizerLawful : Prop :=
  ∀ configuration : CedarConfiguration,
    Lawful (Domain configuration) (full configuration) (plainRefinements (cedarAuthorizer configuration))
      (cedarAuthorizer configuration)

/-- **The authorizer is `Guarded`**: no wrapper is needed. -/
abbrev CedarAuthorizerGuarded : Prop :=
  ∀ configuration : CedarConfiguration, Guarded (cedarAuthorizer configuration)

/-- **The function used for partial evaluation agrees with the interpretation** wherever it answers,
so the decision the authorizer issues, the partial evaluation of its conditions, and the evaluation
of conditions mean the same. -/
abbrev StaticConditionResultAgrees : Prop :=
  ∀ configuration : CedarConfiguration,
    AgreesWithInterpretation (fun _ => staticConditionResult configuration) (cedarAuthorizer configuration)

/-- **The law for a condition's own evaluate function** holds: no condition the authorizer issues
carries one, so there is nothing that could disagree with the interpretation. -/
abbrev CedarSelfEvaluationAgrees : Prop :=
  ∀ configuration : CedarConfiguration, SelfEvaluationAgrees (cedarAuthorizer configuration)

/-- **Partial evaluation of a decision the authorizer issued is safe** (`PartialEvaluationSafe`). -/
abbrev CedarPartialEvaluationSafe : Prop :=
  ∀ configuration : CedarConfiguration,
    PartialEvaluationSafe (fun _ => staticConditionResult configuration)
      (plainRefinements (cedarAuthorizer configuration)) (cedarAuthorizer configuration)

/-- The decision the authorizer issued, partially evaluated again with what Cedar decided. -/
def partiallyEvaluated (a : (cedarWorld configuration).Attributes) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  (conditionsAwareAuthorize configuration a).partiallyEvaluate (staticConditionResult configuration)

/-- **Evaluating a partially evaluated decision gives `full`**, on the domain: what is left is
unconditional and `full`, or the authorizer evaluates it to `full`. -/
abbrev CedarPartialEvaluationExact : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (d : (cedarWorld configuration).ConditionsData),
    (cedarWorld configuration).Consistent a d → Domain configuration a d →
    (∀ decision, partiallyEvaluated configuration a = .unconditional decision →
      decision = full configuration a d) ∧
    ((partiallyEvaluated configuration a).isUnconditional = false →
      (cedarAuthorizer configuration).evaluateConditions (partiallyEvaluated configuration a) d =
        full configuration a d)

/-- **Allowing is sound after partial evaluation**: what is left allows only what `full` allows. -/
abbrev CedarPartialEvaluationAllowSound : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (d : (cedarWorld configuration).ConditionsData),
    (cedarWorld configuration).Consistent a d →
    (partiallyEvaluated configuration a = .unconditional .allow → full configuration a d = .allow) ∧
    ((partiallyEvaluated configuration a).isUnconditional = false →
      (cedarAuthorizer configuration).evaluateConditions (partiallyEvaluated configuration a) d = .allow →
      full configuration a d = .allow)

/-- **A `forbid` that errors, or is true, when Cedar partially evaluates it is an unconditional Deny**,
whatever else is undecided: the authorizer fails closed at authorization time. -/
abbrev ErroringForbidIsDenyAtAuthorization : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (residualPolicies : List Cedar.TPE.ResidualPolicy),
    Adapter.residualPolicies configuration.schema configuration.policies
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 = .ok residualPolicies →
    (∃ r ∈ residualPolicies, r.effect = .forbid ∧ (r.hasError = true ∨ r.satisfied = true)) →
    conditionsAwareAuthorize configuration a = .unconditional .deny

/-- **A Deny condition that errors denies**, when conditions are evaluated: at evaluation time the
authorizer fails closed too. A condition that is no residual policy it can decode errors. -/
abbrev ErroringDenyConditionIsDenyAtEvaluation : Prop :=
  ∀ (configuration : CedarConfiguration) (m : ConditionsMap (cedarWorld configuration).ConditionsData)
    (d : (cedarWorld configuration).ConditionsData) (c : Condition (cedarWorld configuration).ConditionsData),
    c ∈ m.denyConditions → (conditionOutcome configuration d c).isError = true →
    (cedarAuthorizer configuration).evaluateConditions (.conditionsMap m) d = .deny

/-- **A failure of Cedar's partial evaluation is a Deny.** -/
abbrev PartialEvaluationFailureIsDeny : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes) (error : Cedar.TPE.Error),
    Adapter.residualPolicies configuration.schema configuration.policies
      (configuration.builder.toPartial a).1 (configuration.builder.toPartial a).2 = .error error →
    conditionsAwareAuthorize configuration a = .unconditional .deny

/-- **Whatever the API server admits, the policies allow** (Kubernetes semantics), for every request, if
the builder establishes consistency: also where the authorizer fails closed. `served` is the spec's
model of the authorization filter and the conditions enforcer. -/
abbrev CedarEnforcementForward : Prop :=
  ∀ (configuration : CedarConfiguration) (Request : Type)
    (attributesOf : Request → (cedarWorld configuration).Attributes)
    (conditionsDataOf : Request → (cedarWorld configuration).ConditionsData),
    ConsistencyEstablished (cedarWorld configuration) Request attributesOf conditionsDataOf →
    ∀ request, served (cedarAuthorizer configuration) (attributesOf request) (conditionsDataOf request) = true →
      full configuration (attributesOf request) (conditionsDataOf request) = .allow

/-- **A write is admitted exactly when the policies allow it**, for every request in the domain, if the
builder establishes consistency. -/
abbrev CedarEnforcementExact : Prop :=
  ∀ (configuration : CedarConfiguration) (Request : Type)
    (attributesOf : Request → (cedarWorld configuration).Attributes)
    (conditionsDataOf : Request → (cedarWorld configuration).ConditionsData),
    ConsistencyEstablished (cedarWorld configuration) Request attributesOf conditionsDataOf →
    ∀ request, Domain configuration (attributesOf request) (conditionsDataOf request) →
      served (cedarAuthorizer configuration) (attributesOf request) (conditionsDataOf request) =
        decide (full configuration (attributesOf request) (conditionsDataOf request) = .allow)

/-- The Cedar authorizer as a member of a union, judged by its own `full`, `Domain` and refinements. -/
noncomputable def cedarUnionMember (name : String) : UnionMember (cedarWorld configuration) where
  authorizerName := name
  authorizer := cedarAuthorizer configuration
  Domain := Domain configuration
  full := full configuration
  refinements := plainRefinements (cedarAuthorizer configuration)

/-- **The union member is the Cedar authorizer under the given name**, judged by the `full`, `Domain`
and refinements of this file. -/
abbrev CedarUnionMemberIs : Prop :=
  ∀ (configuration : CedarConfiguration) (name : String),
    (cedarUnionMember configuration name).authorizerName = name ∧
    (cedarUnionMember configuration name).namedAuthorizer = ⟨name, cedarAuthorizer configuration⟩ ∧
    (cedarUnionMember configuration name).Domain = Domain configuration ∧
    (cedarUnionMember configuration name).full = full configuration ∧
    (cedarUnionMember configuration name).refinements = plainRefinements (cedarAuthorizer configuration)

/-- **A union with a Cedar member is `Sound`**, when its other members are and the names are valid. -/
abbrev CedarUnionSound : Prop :=
  ∀ (configuration : CedarConfiguration) (name : String) (others : List (UnionMember (cedarWorld configuration))),
    namesAreValid ((cedarUnionMember configuration name :: others).map (·.authorizerName)) = true →
    (∀ member ∈ others, Sound member.full member.refinements member.authorizer) →
    Sound (unionFull (cedarUnionMember configuration name :: others)) (unionRefinements (cedarUnionMember configuration name :: others))
      (unionOfMembers (cedarUnionMember configuration name :: others))

/-- **A union with a Cedar member is `Lawful`**, on the domain where every member is exact. -/
abbrev CedarUnionLawful : Prop :=
  ∀ (configuration : CedarConfiguration) (name : String) (others : List (UnionMember (cedarWorld configuration))),
    namesAreValid ((cedarUnionMember configuration name :: others).map (·.authorizerName)) = true →
    (∀ member ∈ others, Lawful member.Domain member.full member.refinements member.authorizer) →
    Lawful (unionDomain (cedarUnionMember configuration name :: others)) (unionFull (cedarUnionMember configuration name :: others))
      (unionRefinements (cedarUnionMember configuration name :: others)) (unionOfMembers (cedarUnionMember configuration name :: others))

end CedarK8s
