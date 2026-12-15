import CedarK8s.Adapter
import K8sAuthz.Spec.Hypotheses
import K8sAuthz.Spec.Reads

/-!
# `CedarK8s.Spec.Authorizer`: Cedar as an `Authorizer` of the strengthened interface, for writes

Rust: `crates/core/src/authorizer.rs`, with `cedar_adapter.rs` for the codec (stage 5b). Statements are `Prop`s next to the definitions they are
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

## What the data does not say

The data conditions are evaluated against (`AuthorizationConditionsReview`) carries the admission
operation, not the verb. So the concrete request the builder derives from it has a placeholder action
(`EntityBuilder.toConcrete`), and everything that speaks of "the concrete request" puts the action of
the attributes back (`Adapter.withAction`): `Consistent`, `full`. Conditions are evaluated with the
placeholder. That is the same, because a residual policy that reads the action is not encodable
(`encodeResidualPolicy`), and one that does not read it evaluates the same under every action
(`Adapter.evaluate_withAction`).

The builder can also say no: `toPartial a = none` is a request outside what the schema describes
(a read, a resource the schema does not have), for which the authorizer has no opinion;
`toConcrete d = none` is data it cannot turn into a request, for which every condition is an error.
-/

namespace CedarK8s

open K8sAuthz

/-- What the Cedar authorizer needs from the Kubernetes side, and nothing else: the **trusted gap**
of PLAN.md 3.3 (the object-JSON-to-record converter and the entity builder).

* `toPartial` is `attrsToPartial`: what is known at authorization time. `none`: the request is outside
  what the schema describes (not a write, a resource the schema does not have). The authorizer then has
  no opinion, and the theorems say nothing about the request (`Consistent` is false).
* `toConcrete` is `dataToConcrete`: what the `AuthorizationConditionsReview` carries. The data does not
  say the verb, so the request it returns has a **placeholder action**. `none`: the data cannot be
  turned into a request and entities; every condition is then an error.

Nothing else is assumed about the two functions in the structure. What the theorems need of them is
the premise `Consistent a d` (`cedarWorld`): both succeed, and the concrete request, with the action of
the attributes, and the entities are valid for the schema and refine the partial ones. That the builder
produces such pairs for real requests is the **named hypothesis**
`K8sAuthz.ConsistencyEstablished (cedarWorld configuration)`; the request-level statements
`CedarEnforcementForward` and `CedarEnforcementExact` take it explicitly.
`Examples/EndToEnd.lean` evaluates it on a concrete schema and builder. -/
structure EntityBuilder where
  Attributes : Type
  ConditionsData : Type
  toPartial : Attributes → Option (Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
  toConcrete : ConditionsData → Option (Cedar.Spec.Request × Cedar.Spec.Entities)
  /-- The request is a read (`get`, `list`, `watch`, or a non-resource request): the conditions-aware filter does
  not classify it conditional (`conditionalRequestClassifier`, `config.go:299-326`: false for every verb outside
  `admissionVerbs`), so the authorizer is asked `Authorize` and no enforcement point evaluates conditions. Its decision
  is unconditional. Marking a request `isRead` that the classifier marks conditional gives a stricter answer (unconditional),
and leaving a read unmarked makes it take the write path, whose conditions the filter folds fail-closed for a caller
that did not ask for them (`UnawareFailClosed`): both are safe. A request the classifier does not mark for another reason (a write on a resource excluded from
  admission) is not `isRead`: it keeps the write path, and a caller that did not opt in gets the fold of its conditions
  (`UnawareFailClosed`), as before. -/
  isRead : Attributes → Bool := fun _ => false
  /-- For a read, the selection policy: the Cedar policy whose `when` clause holds exactly for the objects the
  request can return (selectors, version and scope). `none` for a write. See `READS_PLAN.md` R-5. -/
  selection : Attributes → Option Cedar.Spec.Policy := fun _ => none
  /-- A read has a selection policy. Without one no object is consistent with the request (`Consistent` asks the selection
  to hold), and every statement about "every consistent object" would be empty. -/
  selectionDefined : ∀ a, isRead a = true → (selection a).isSome = true

/-- The answers of the solver to the two queries about the objects a read can return (`K8sAuthz.QueryAnswer`):
that no `forbid` is true or errors on any of them, and that some `permit` is true on every one of them. The
default answers nothing, which never allows a read. -/
structure ReadOracle (Attributes : Type) where
  forbidAnswer : Attributes → QueryAnswer
  permitAnswer : Attributes → QueryAnswer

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
  readOracle : ReadOracle builder.Attributes := ⟨fun _ => .noAnswer, fun _ => .noAnswer⟩

variable (configuration : CedarConfiguration)

/-- `Consistent a d`: the builder succeeds on both, and Cedar's own checked relation holds between the
concrete request (with the action of the attributes) and entities of `d` and the partial ones of `a`.
It implies `RequestAndEntitiesRefine` and is what Cedar's theorems take. -/
def cedarWorld : World where
  Attributes := configuration.builder.Attributes
  ConditionsData := configuration.builder.ConditionsData
  Consistent a d :=
    match configuration.builder.toPartial a, configuration.builder.toConcrete d with
    | some partialInput, some concreteInput =>
      Adapter.isValidAndConsistent configuration.schema
        (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
        partialInput.1 partialInput.2 = .ok () ∧
      (configuration.builder.isRead a = true → ∃ policy, configuration.builder.selection a = some policy ∧
        (Adapter.evaluationOutcome (Cedar.Spec.evaluate policy.toExpr
          (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2)).isTrue = true)
    | _, _ => False

/-- Condition type of an encoded residual policy. -/
def residualPolicyType : String := "kubernetes.cedarpolicy.com/residual-policy"

/-- Condition type of a residual policy that could not be encoded; it carries no text. -/
def unencodableResidualPolicyType : String := "kubernetes.cedarpolicy.com/unencodable-residual-policy"

/-- The text of a residual policy, if it can be a condition: it does not read the action (conditions are
evaluated with a placeholder action) and the codec can carry it. -/
def encodeResidualPolicy (residualPolicy : Cedar.TPE.ResidualPolicy) : Option String :=
  if Adapter.mentionsAction residualPolicy.residual then none else configuration.codec.encode residualPolicy

/-- The condition of a residual policy: self-contained (no in-process evaluator). -/
def conditionOf (residualPolicy : Cedar.TPE.ResidualPolicy) : Condition (cedarWorld configuration).ConditionsData :=
  match encodeResidualPolicy configuration residualPolicy with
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
concrete request (with its placeholder action) and entities: `true`, `false`, or an error. It is an
error if the condition carries no residual policy, or if the data cannot be built. -/
def conditionOutcome (d : (cedarWorld configuration).ConditionsData)
    (c : Condition (cedarWorld configuration).ConditionsData) : BooleanOrError :=
  match configuration.builder.toConcrete d, decodeCondition configuration c with
  | some concreteInput, some residualPolicy =>
    Adapter.evaluationOutcome (residualPolicy.residual.evaluate concreteInput.1 concreteInput.2)
  | _, _ => .error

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

/-- The decision for a read that partial evaluation left open (a `ConditionsMap`; the condition limit applies to a read as to a
write: a map over it is already the failure decision, which costs availability for large policy sets and is fail-closed): the table of
`K8sAuthz.readDecision` on the two answers of the oracle. With no Deny condition left there is no `forbid` that
could apply, so the first answer is `holds` without a query. Anything else partial evaluation decided is
unconditional and stays (`foldDown` of an unconditional decision is itself). -/
def readOfIssued (a : (cedarWorld configuration).Attributes)
    (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData) : Decision :=
  match x with
  | .conditionsMap m =>
    readDecision (if m.denyConditions.isEmpty then .holds else configuration.readOracle.forbidAnswer a)
      (configuration.readOracle.permitAnswer a)
  | x => x.foldDown

/-- Partially evaluate the policies, then the conditions: the decision the authorizer issues. A request
out of scope gets no opinion. A failure of Cedar's partial evaluation is a Deny: it is not known which
`forbid` it hides. **A read gets no conditions**: what partial evaluation leaves open is answered by the
subset check (`readOfIssued`), so the decision is unconditional. -/
def conditionsAwareAuthorize (a : (cedarWorld configuration).Attributes) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  match configuration.builder.toPartial a with
  | none => .unconditional .noOpinion
  | some partialInput =>
    match Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 with
    | .error _ => .unconditional .deny
    | .ok residualPolicies =>
      if configuration.builder.isRead a = true then
        .unconditional (readOfIssued configuration a (issueFromResiduals configuration residualPolicies))
      else issueFromResiduals configuration residualPolicies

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

/-- `full` of the authorizer: `fullDecision` of its policies on the concrete request of the data, with the
action of the attributes, and the entities of the data. Where the builder says no (outside `Consistent`)
it is NoOpinion. -/
def full (a : (cedarWorld configuration).Attributes) (d : (cedarWorld configuration).ConditionsData) : Decision :=
  match configuration.builder.toPartial a, configuration.builder.toConcrete d with
  | some partialInput, some concreteInput =>
    fullDecision configuration.policies (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
  | _, _ => .noOpinion

/-- **The oracle is sound** (named hypothesis, see `READS_PLAN.md` 3.2). When the oracle says `holds` for a read, the
property holds for **every object the read can return** (every `d` with `Consistent a d`): for the first query no
`forbid` is true or errors (`full` is not Deny), for the second some `permit` is true (`full` is Allow or Deny). Its
justification is Cedar's SymCC soundness (`verifyAlwaysMatches_is_sound`, `verifyImplies_is_sound`) together with the
trust in the solver that no theorem covers. A configuration with no read satisfies it
(`oracleSound_of_no_reads`). -/
def OracleSound : Prop :=
  ∀ a : (cedarWorld configuration).Attributes, configuration.builder.isRead a = true →
    (configuration.readOracle.forbidAnswer a = .holds →
      ∀ d, (cedarWorld configuration).Consistent a d → full configuration a d ≠ .deny) ∧
    (configuration.readOracle.permitAnswer a = .holds →
      ∀ d, (cedarWorld configuration).Consistent a d → full configuration a d = .allow ∨ full configuration a d = .deny)

/-- **`Domain`**: the request is in scope, Cedar's partial evaluation succeeds, every residual policy that
is neither `false` nor exactly `error` is encodable (also one that is `true`: its condition is in the
map), and the conditions fit the limit. A residual that is exactly `error` needs no encoding: its
condition means `error` either way. Off the domain the authorizer fails closed.
**A read is in no domain**: `full` of a read varies with the object, and an unconditional decision cannot equal it for
every object (`READS_PLAN.md` R-2); a read is `Sound`, not `Lawful`. The write statements `CedarAuthorizerLawful`,
`CedarEnforcementExact` and `CedarUnionLawful` still take `OracleSound`, because `Lawful` contains `Sound`, which now
covers reads; a configuration with no read satisfies it (`OracleSoundOfNoReads`). -/
def Domain (a : (cedarWorld configuration).Attributes) (_d : (cedarWorld configuration).ConditionsData) : Prop :=
  configuration.builder.isRead a = false ∧ ∃ partialInput residualPolicies,
    configuration.builder.toPartial a = some partialInput ∧
    Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 =
      .ok residualPolicies ∧
    (∀ r ∈ residualPolicies, r.isFalse = false →
      r.hasError = true ∨ (encodeResidualPolicy configuration r).isSome = true) ∧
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
      (encodeResidualPolicy configuration residualPolicy).isSome = true) ∧
    (encodeResidualPolicy configuration residualPolicy = none →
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
  ∀ configuration : CedarConfiguration, OracleSound configuration →
    Sound (full configuration) (plainRefinements (cedarAuthorizer configuration)) (cedarAuthorizer configuration)

/-- **The authorizer is `Lawful` on its `Domain`**. -/
abbrev CedarAuthorizerLawful : Prop :=
  ∀ configuration : CedarConfiguration, OracleSound configuration →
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
    OracleSound configuration →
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
    OracleSound configuration →
    (cedarWorld configuration).Consistent a d →
    (partiallyEvaluated configuration a = .unconditional .allow → full configuration a d = .allow) ∧
    ((partiallyEvaluated configuration a).isUnconditional = false →
      (cedarAuthorizer configuration).evaluateConditions (partiallyEvaluated configuration a) d = .allow →
      full configuration a d = .allow)

/-- **A `forbid` that errors, or is true, when Cedar partially evaluates it is an unconditional Deny**,
whatever else is undecided: the authorizer fails closed at authorization time. -/
abbrev ErroringForbidIsDenyAtAuthorization : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (partialInput : Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities)
    (residualPolicies : List Cedar.TPE.ResidualPolicy),
    configuration.builder.toPartial a = some partialInput →
    Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 =
      .ok residualPolicies →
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
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (partialInput : Cedar.TPE.PartialRequest × Cedar.TPE.PartialEntities) (error : Cedar.TPE.Error),
    configuration.builder.toPartial a = some partialInput →
    Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 =
      .error error →
    conditionsAwareAuthorize configuration a = .unconditional .deny

/-- **A request out of scope gets no opinion**, and nothing else: no conditions, no Deny. -/
abbrev OutOfScopeIsNoOpinion : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes),
    configuration.builder.toPartial a = none →
    conditionsAwareAuthorize configuration a = .unconditional .noOpinion

/-- **Data that cannot be built fails closed**: every decision evaluates to its failure decision, which
is Deny if it has a Deny condition and never Allow. -/
abbrev UnbuildableDataFailsClosed : Prop :=
  ∀ (configuration : CedarConfiguration) (x : ConditionsAwareDecision (cedarWorld configuration).ConditionsData)
    (d : (cedarWorld configuration).ConditionsData),
    configuration.builder.toConcrete d = none →
    evaluateConditions configuration x d = x.failureDecision

/-- **Conditions do not depend on the action**: the interpretation of the condition of a residual policy
is what the residual evaluates to on the concrete request with any action put in place of the
placeholder, if the residual policy is encodable. -/
abbrev ConditionOutcomeIndependentOfAction : Prop :=
  ∀ (configuration : CedarConfiguration) (d : (cedarWorld configuration).ConditionsData)
    (concreteInput : Cedar.Spec.Request × Cedar.Spec.Entities) (action : Cedar.Spec.EntityUID)
    (residualPolicy : Cedar.TPE.ResidualPolicy),
    configuration.builder.toConcrete d = some concreteInput →
    (encodeResidualPolicy configuration residualPolicy).isSome = true →
    conditionOutcome configuration d (conditionOf configuration residualPolicy) =
      Adapter.evaluationOutcome
        (residualPolicy.residual.evaluate (Adapter.withAction concreteInput.1 action) concreteInput.2)

/-- **Whatever the API server admits, the policies allow** (Kubernetes semantics), for every request, if
the builder establishes consistency: also where the authorizer fails closed. `served` is the spec's
model of the authorization filter and the conditions enforcer. -/
abbrev CedarEnforcementForward : Prop :=
  ∀ (configuration : CedarConfiguration) (Request : Type)
    (attributesOf : Request → (cedarWorld configuration).Attributes)
    (conditionsDataOf : Request → (cedarWorld configuration).ConditionsData),
    OracleSound configuration →
    ConsistencyEstablished (cedarWorld configuration) Request attributesOf conditionsDataOf →
    ∀ request, served (cedarAuthorizer configuration) (attributesOf request) (conditionsDataOf request) = true →
      full configuration (attributesOf request) (conditionsDataOf request) = .allow

/-- **A write is admitted exactly when the policies allow it**, for every request in the domain, if the
builder establishes consistency. -/
abbrev CedarEnforcementExact : Prop :=
  ∀ (configuration : CedarConfiguration) (Request : Type)
    (attributesOf : Request → (cedarWorld configuration).Attributes)
    (conditionsDataOf : Request → (cedarWorld configuration).ConditionsData),
    OracleSound configuration →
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
    OracleSound configuration →
    namesAreValid ((cedarUnionMember configuration name :: others).map (·.authorizerName)) = true →
    (∀ member ∈ others, Sound member.full member.refinements member.authorizer) →
    Sound (unionFull (cedarUnionMember configuration name :: others)) (unionRefinements (cedarUnionMember configuration name :: others))
      (unionOfMembers (cedarUnionMember configuration name :: others))

/-- **A union with a Cedar member is `Lawful`**, on the domain where every member is exact. -/
abbrev CedarUnionLawful : Prop :=
  ∀ (configuration : CedarConfiguration) (name : String) (others : List (UnionMember (cedarWorld configuration))),
    OracleSound configuration →
    namesAreValid ((cedarUnionMember configuration name :: others).map (·.authorizerName)) = true →
    (∀ member ∈ others, Lawful member.Domain member.full member.refinements member.authorizer) →
    Lawful (unionDomain (cedarUnionMember configuration name :: others)) (unionFull (cedarUnionMember configuration name :: others))
      (unionRefinements (cedarUnionMember configuration name :: others)) (unionOfMembers (cedarUnionMember configuration name :: others))

end CedarK8s
