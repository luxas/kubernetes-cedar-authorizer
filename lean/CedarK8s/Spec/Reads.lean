import CedarK8s.Spec.Authorizer

/-!
# `CedarK8s.Spec.Reads`: what the Cedar authorizer owes a read

A read (`get`, `list`, `watch`, a non-resource request) is not classified conditional
(`conditionalRequestClassifier`, `config.go:299-326`): the filter calls `Authorize`, and no enforcement point
evaluates conditions for it. `conditionsAwareAuthorize` therefore gives it an unconditional decision. What partial
evaluation decides stays. What it leaves open (a `ConditionsMap`) is the question whether every object the selectors
can match is authorized, and it is answered by the oracle (`ReadOracle`, SymCC in Rust) through
`K8sAuthz.readDecision`; the oracle is trusted only through `OracleSound`.

`READS_PLAN.md` R-2: a read is `Sound` and not `Lawful`. `Sound` already says the two things a read needs, for every
object the read can return (every `d` with `Consistent a d`, which includes that the selection policy holds).
-/

namespace CedarK8s

open K8sAuthz

variable (configuration : CedarConfiguration)

/-- What the authorizer issued for a write, before reads existed: partial evaluation of the policies, then of the
conditions. A request out of scope gets no opinion, a failure of partial evaluation is a Deny. -/
def conditionsAwareAuthorizeForWrite (a : (cedarWorld configuration).Attributes) :
    ConditionsAwareDecision (cedarWorld configuration).ConditionsData :=
  match configuration.builder.toPartial a with
  | none => .unconditional .noOpinion
  | some partialInput =>
    match Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 with
    | .error _ => .unconditional .deny
    | .ok residualPolicies => issueFromResiduals configuration residualPolicies

/-- **Nothing changed for a write**: a request that is not a read gets what the authorizer issued before reads. -/
abbrev WriteIssuedUnchanged : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes),
    configuration.builder.isRead a = false →
    conditionsAwareAuthorize configuration a = conditionsAwareAuthorizeForWrite configuration a

/-- **A read gets no conditions**: the decision is unconditional, so no `ConditionsMap` and no `Union`, also for a
caller that asked for conditions. -/
abbrev ReadIsUnconditional : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes),
    configuration.builder.isRead a = true → (conditionsAwareAuthorize configuration a).isUnconditional = true

/-- **What partial evaluation decided stays**: a read whose partial evaluation is unconditional gets that decision,
and the oracle is not asked. -/
abbrev ReadOfUnconditionalIsItself : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (decision : Decision),
    readOfIssued configuration a (.unconditional decision) = decision

/-- **A read that is not decided by an unanswered query is never allowed**: if the answer to the `permit` query is
`noAnswer`, the decision of an open read is not Allow. -/
abbrev CedarReadNoAnswerNeverAllows : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (m : ConditionsMap (cedarWorld configuration).ConditionsData),
    (configuration.readOracle.permitAnswer a = .noAnswer ∨
      (configuration.readOracle.forbidAnswer a = .noAnswer ∧ m.denyConditions ≠ [])) →
    readOfIssued configuration a (.conditionsMap m) ≠ .allow

/-- **A `forbid` that may apply denies the read**: with a Deny condition left open and the `forbid` query not
holding (`fails` or `noAnswer`), an open read is Deny. -/
abbrev CedarReadOpenForbidIsDeny : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (m : ConditionsMap (cedarWorld configuration).ConditionsData),
    m.denyConditions ≠ [] → configuration.readOracle.forbidAnswer a ≠ .holds →
    readOfIssued configuration a (.conditionsMap m) = .deny

/-- **With no Deny condition left, nothing can deny the read**: an open read is never Deny, whatever the oracle
answers (so a solver failure is NoOpinion there, not Deny). -/
abbrev CedarReadNoOpenForbidNeverDenies : Prop :=
  ∀ (configuration : CedarConfiguration) (a : (cedarWorld configuration).Attributes)
    (m : ConditionsMap (cedarWorld configuration).ConditionsData),
    m.denyConditions = [] → readOfIssued configuration a (.conditionsMap m) ≠ .deny

/-- **An allowed read is allowed for every object it can return**: if the Cedar authorizer serves a read, `full` is
Allow on every object that is consistent with the request (the selection policy holds on it), whatever the oracle
answered, as long as the oracle is sound. -/
abbrev CedarReadServedIsSubset : Prop :=
  ∀ (configuration : CedarConfiguration), OracleSound configuration →
    ∀ a, servedRead (cedarAuthorizer configuration) a = true →
    ∀ d, (cedarWorld configuration).Consistent a d → full configuration a d = .allow

/-- **A denied object denies the read**: if `full` is Deny on some object the read can return, `authorize` is Deny. -/
abbrev CedarReadDenyIsVisible : Prop :=
  ∀ (configuration : CedarConfiguration), OracleSound configuration →
    ∀ a d, (cedarWorld configuration).Consistent a d → full configuration a d = .deny →
    (cedarAuthorizer configuration).authorize a = .deny

/-- **A union with a Cedar member serves a read only if every object is allowed**: the subset property of the union,
when the other members are `Sound`. -/
abbrev CedarUnionReadServedIsSubset : Prop :=
  ∀ (configuration : CedarConfiguration) (name : String) (others : List (UnionMember (cedarWorld configuration))),
    OracleSound configuration →
    namesAreValid ((cedarUnionMember configuration name :: others).map (·.authorizerName)) = true →
    (∀ member ∈ others, Sound member.full member.refinements member.authorizer) →
    ∀ a, servedRead (unionOfMembers (cedarUnionMember configuration name :: others)) a = true →
    ∀ d, (cedarWorld configuration).Consistent a d →
      unionFull (cedarUnionMember configuration name :: others) a d = .allow

/-- **A served Cedar read is allowed for every object the server returns**, under `OracleSound` and
`ReadConsistencyEstablished` (the builder's obligation: selection covers the selectors, the object converts, the
selection does not error on it). -/
abbrev CedarReadServedIsSubsetOfReturned : Prop :=
  ∀ (configuration : CedarConfiguration) (Request Object : Type)
    (attributesOf : Request → (cedarWorld configuration).Attributes) (returns : Request → Object → Prop)
    (dataOf : Request → Object → (cedarWorld configuration).ConditionsData),
    OracleSound configuration →
    ReadConsistencyEstablished (cedarWorld configuration) Request Object attributesOf returns dataOf →
    ∀ request, servedRead (cedarAuthorizer configuration) (attributesOf request) = true →
    ∀ object, returns request object →
      full configuration (attributesOf request) (dataOf request object) = .allow

/-- **A configuration with no read satisfies `OracleSound`**: the hypothesis constrains reads only. -/
abbrev OracleSoundOfNoReads : Prop :=
  ∀ configuration : CedarConfiguration, (∀ a, configuration.builder.isRead a = false) → OracleSound configuration

end CedarK8s
