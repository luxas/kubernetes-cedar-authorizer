import CedarK8s.Spec

/-!
# `CedarK8s.Examples.Reads`: the Cedar authorizer answers reads

A schema with `Secret = { namespace: String, tier: String }`, the actions `list` and `get`, and a builder whose
reads are `isRead`. A read has a selector: the tiers the objects it returns may have (`none`: no selector). The
object is unknown when the read is authorized, so the policies about it stay open and the **oracle** decides
whether every selected object is authorized. Here the oracle is a stand-in that enumerates the tiers `a`, `b`,
`restricted` and evaluates the policies on each (a finite model of what the solver proves); the Rust port asks SymCC.
Every check is a `#guard`: Lean evaluates the definitions of `CedarK8s/Spec` and Cedar's own partial evaluator.

What they show: subset holds (Allow); subset fails by one object (NoOpinion); a `forbid` overlaps the selection
(Deny); a selector that excludes the forbidden tier removes the overlap (Allow); no selector (the whole scope is
judged); an oracle with no answer never allows (Deny with a `forbid` open, NoOpinion without); partial evaluation
that already decides needs no oracle; a read gets no conditions; and that the oracle must be sound: a wrong oracle
makes the authorizer allow a read that `full` denies for a selected object.
-/

namespace CedarK8s.Examples.Reads

open K8sAuthz
open Cedar.Spec (Policy Expr EntityType EntityUID Request Entities)
open Cedar.TPE (PartialRequest PartialEntities ResidualPolicy)
open Cedar.Validation (Schema)
open Cedar.Data (Map Set)

def UserEntityType : EntityType := ⟨"User", []⟩
def ActionEntityType : EntityType := ⟨"Action", []⟩
def SecretEntityType : EntityType := ⟨"Secret", []⟩
def listAction : EntityUID := ⟨ActionEntityType, "list"⟩
def getAction : EntityUID := ⟨ActionEntityType, "get"⟩
def placeholderAction : EntityUID := ⟨ActionEntityType, "@evaluate-conditions"⟩
def alice : EntityUID := ⟨UserEntityType, "alice"⟩
def secret : EntityUID := ⟨SecretEntityType, "@conditional-request"⟩

def schema : Schema :=
  ⟨Map.make [(UserEntityType, .standard ⟨default, default, default⟩),
    (SecretEntityType, .standard ⟨default,
      Map.make [("namespace", .required .string), ("tier", .required .string)], default⟩)],
   Map.make [(listAction, ⟨Set.singleton UserEntityType, Set.singleton SecretEntityType, default, default⟩),
     (getAction, ⟨Set.singleton UserEntityType, Set.singleton SecretEntityType, default, default⟩)]⟩

/-- ```
permit (principal, action == Action::"list", resource) when { resource.tier == "a" };
permit (principal, action == Action::"list", resource) when { resource.tier == "b" && resource.namespace == "dev" };
forbid (principal, action == Action::"list", resource) when { resource.tier == "restricted" };
forbid (principal, action == Action::"list", resource) when { resource.namespace == "kube-system" };
``` -/
def policies : List Policy := [
  ⟨"permit-a", .permit, .principalScope .any, .actionScope (.eq listAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "tier") (.lit (.string "a"))⟩]⟩,
  ⟨"permit-b-in-dev", .permit, .principalScope .any, .actionScope (.eq listAction), .resourceScope .any,
    [⟨.when, .and (.binaryApp .eq (.getAttr (.var .resource) "tier") (.lit (.string "b")))
      (.binaryApp .eq (.getAttr (.var .resource) "namespace") (.lit (.string "dev")))⟩]⟩,
  ⟨"forbid-restricted", .forbid, .principalScope .any, .actionScope (.eq listAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "tier") (.lit (.string "restricted"))⟩]⟩,
  ⟨"forbid-kube-system", .forbid, .principalScope .any, .actionScope (.eq listAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "namespace") (.lit (.string "kube-system"))⟩]⟩ ]

/-- What is known when a read is authorized: the verb, the namespace, and the selector: the tiers the objects it
returns may have (`none`: no selector). -/
structure Attributes where
  verb : String
  «namespace» : String
  tiers : Option (List String)

/-- One object the read may return. -/
structure ConditionsData where
  «namespace» : String
  tier : String

def actionOf (verb : String) : Option EntityUID :=
  if verb = "list" then some listAction else if verb = "get" then some getAction else none

/-- The objects the selector can match, as a Cedar condition on the resource. -/
def selectionPolicy (a : Attributes) : Policy :=
  ⟨"selected", .permit, .principalScope .any, .actionScope .any, .resourceScope .any,
    [⟨.when, match a.tiers with
      | none => .lit (.bool true)
      | some tiers => .binaryApp .contains (.set (tiers.map (fun t => .lit (.string t))))
          (.getAttr (.var .resource) "tier")⟩]⟩

def builder : EntityBuilder where
  Attributes := Attributes
  ConditionsData := ConditionsData
  toPartial a :=
    (actionOf a.verb).map fun action =>
      ({ principal := ⟨UserEntityType, some "alice"⟩, action := action,
         resource := ⟨SecretEntityType, some "@conditional-request"⟩, context := some default },
       Map.make [(secret, ⟨some (Map.make [("namespace", .value (.prim (.string a.namespace))), ("tier", .unknown)]),
         some default, some default⟩)])
  toConcrete d :=
    some ({ principal := alice, action := placeholderAction, resource := secret, context := default },
      Map.make [(listAction, default), (getAction, default), (alice, default),
        (secret, ⟨Map.make [("namespace", .prim (.string d.namespace)), ("tier", .prim (.string d.tier))],
          default, default⟩)])
  isRead _ := true
  selection a := some (selectionPolicy a)
  selectionDefined _ _ := rfl

def textOf (r : ResidualPolicy) : String := r.id ++ " " ++ toString (repr r.residual)

def tableCodec (table : List ResidualPolicy) : ResidualCodec where
  encode r := if table.find? (fun t => textOf t == textOf r) = some r then some (textOf r) else none
  decode text := table.find? (fun t => textOf t == text)
  conditionId id := "kubernetes.cedarpolicy.com/p-" ++ id
  roundTrip := by
    intro r text h
    simp only at h
    split at h
    · rename_i hfound
      cases h
      exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩
    · cases h

def residualsOf (a : Attributes) : List ResidualPolicy :=
  match builder.toPartial a with
  | none => []
  | some partialInput =>
    match Adapter.residualPolicies schema policies partialInput.1 partialInput.2 with
    | .ok residualPolicies => residualPolicies
    | .error _ => []

def tableAttributes : List Attributes :=
  [⟨"list", "dev", none⟩, ⟨"list", "dev", some ["a"]⟩, ⟨"list", "kube-system", none⟩, ⟨"list", "prod", none⟩,
   ⟨"get", "dev", none⟩]

def table : List ResidualPolicy := tableAttributes.flatMap residualsOf

/-- The tiers of the finite model of the stored objects. -/
def tiers : List String := ["a", "b", "restricted"]

/-- The tiers a read can return in the model. -/
def selected (a : Attributes) : List String :=
  match a.tiers with
  | none => tiers
  | some selector => tiers.filter (fun t => selector.contains t)

/-- `fullDecision` on one object of the model, with the action of the attributes. -/
def fullOnObject (a : Attributes) (t : String) : Decision :=
  match builder.toPartial a, builder.toConcrete ⟨a.«namespace», t⟩ with
  | some partialInput, some concreteInput =>
    fullDecision policies (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
  | _, _ => .noOpinion

/-- The stand-in for the solver: the queries answered by enumerating the model. -/
def modelOracle : ReadOracle Attributes where
  forbidAnswer a := if (selected a).all (fun t => fullOnObject a t != .deny) then .holds else .fails
  permitAnswer a := if (selected a).all (fun t => fullOnObject a t != .noOpinion) then .holds else .fails

/-- An oracle that is wrong: it says both queries hold. -/
def wrongOracle : ReadOracle Attributes where
  forbidAnswer _ := .holds
  permitAnswer _ := .holds

def configurationWith (oracle : ReadOracle Attributes) : CedarConfiguration where
  schema := schema
  policies := policies
  builder := builder
  codec := tableCodec table
  conditionLimit := 128
  readOracle := oracle

def configuration : CedarConfiguration := configurationWith modelOracle

/-- An oracle that never answers (the default of a configuration). -/
def silentOracle : ReadOracle Attributes where
  forbidAnswer _ := .noAnswer
  permitAnswer _ := .noAnswer

def silentConfiguration : CedarConfiguration := configurationWith silentOracle

def shape (x : ConditionsAwareDecision ConditionsData) : String :=
  match x with
  | .unconditional .allow => "Allow"
  | .unconditional .deny => "Deny"
  | .unconditional .noOpinion => "NoOpinion"
  | .conditionsMap _ => "ConditionsMap"
  | .union _ => "Union"

def issued (oracle : ReadOracle Attributes) (a : Attributes) :=
  conditionsAwareAuthorize (configurationWith oracle) a

/-- `Consistent`, computed: the builder succeeds, Cedar's relation holds and, for a read, the selection holds. -/
def consistent (a : Attributes) (d : ConditionsData) : Bool :=
  match builder.toPartial a, builder.toConcrete d with
  | some partialInput, some concreteInput =>
    match Adapter.isValidAndConsistent schema (Adapter.withAction concreteInput.1 partialInput.1.action)
        concreteInput.2 partialInput.1 partialInput.2 with
    | .ok () =>
      (Adapter.evaluationOutcome (Cedar.Spec.evaluate (selectionPolicy a).toExpr
        (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2)).isTrue
    | .error _ => false
  | _, _ => false

/-- The computed `consistent` is the `Consistent` of the spec (`cedarWorld`), so the guards below are about the real definition,
selection conjunct included. -/
theorem consistent_iff (a : Attributes) (d : ConditionsData) :
    consistent a d = true ↔ (cedarWorld configuration).Consistent a d := by
  unfold consistent cedarWorld configuration configurationWith
  cases hp : builder.toPartial a with
  | none => simp [hp]
  | some partialInput =>
    cases hc : builder.toConcrete d with
    | none => simp [hp, hc]
    | some concreteInput =>
      simp only [hp, hc]
      cases hv : Adapter.isValidAndConsistent schema (Adapter.withAction concreteInput.1 partialInput.1.action)
          concreteInput.2 partialInput.1 partialInput.2 with
      | error e => simp
      | ok u =>
        cases u
        simp [builder, selectionPolicy]

/-- **`OracleSound` has an instance for a configuration with reads**: the oracle that never answers satisfies it (no answer is
never `holds`). The model oracle is a probe of the guards below, not an instance: it enumerates three tiers while `Consistent`
admits any tier. -/
theorem oracleSound_of_silent : OracleSound silentConfiguration := by
  intro a _
  refine ⟨fun h => ?_, fun h => ?_⟩ <;> simp [silentConfiguration, configurationWith, silentOracle] at h

/-! ## `Consistent`: an object is one the read can return only if the selector matches it -/

#guard consistent ⟨"list", "dev", some ["a"]⟩ ⟨"dev", "a"⟩
#guard !consistent ⟨"list", "dev", some ["a"]⟩ ⟨"dev", "b"⟩
#guard consistent ⟨"list", "dev", some ["a", "b"]⟩ ⟨"dev", "b"⟩
#guard consistent ⟨"list", "dev", none⟩ ⟨"dev", "restricted"⟩
-- the namespace of the object is the namespace of the request
#guard !consistent ⟨"list", "dev", none⟩ ⟨"prod", "a"⟩
-- a verb the schema has no action for is out of scope
#guard !consistent ⟨"delete", "dev", none⟩ ⟨"dev", "a"⟩

/-! ## The decision: always unconditional -/

-- subset holds: every object of tier `a` is allowed
#guard shape (issued modelOracle ⟨"list", "dev", some ["a"]⟩) = "Allow"
-- tiers `a` and `b` are both allowed in `dev`
#guard shape (issued modelOracle ⟨"list", "dev", some ["a", "b"]⟩) = "Allow"
-- **subset fails by one object**: in `prod` tier `b` is not allowed, no forbid applies: NoOpinion
#guard shape (issued modelOracle ⟨"list", "prod", some ["a", "b"]⟩) = "NoOpinion"
-- a selector that can return the restricted tier overlaps a `forbid`: Deny
#guard shape (issued modelOracle ⟨"list", "dev", some ["a", "restricted"]⟩) = "Deny"
-- no selector: the whole scope is judged, and the restricted tier is in it
#guard shape (issued modelOracle ⟨"list", "dev", none⟩) = "Deny"
-- a selector that excludes the forbidden tier removes the overlap: `["a", "b"]` above is Allow, `none` is Deny
-- partial evaluation decides alone (the namespace is known): no oracle needed, so the silent oracle gives the same
#guard shape (issued modelOracle ⟨"list", "kube-system", none⟩) = "Deny"
#guard shape (issued silentOracle ⟨"list", "kube-system", none⟩) = "Deny"
-- a `get` has no policy about it: nothing is open, NoOpinion
#guard shape (issued modelOracle ⟨"get", "dev", none⟩) = "NoOpinion"
-- out of scope: no opinion
#guard shape (issued modelOracle ⟨"delete", "dev", none⟩) = "NoOpinion"
-- **an oracle with no answer never allows**: Deny with a `forbid` open, never Allow
#guard shape (issued silentOracle ⟨"list", "dev", some ["a"]⟩) = "Deny"
#guard shape (issued silentOracle ⟨"list", "dev", none⟩) = "Deny"
-- no read gets a ConditionsMap
#guard [⟨"list", "dev", none⟩, ⟨"list", "dev", some ["a"]⟩, ⟨"list", "prod", some ["a", "b"]⟩,
    ⟨"list", "kube-system", none⟩, ⟨"get", "dev", none⟩].all (fun a =>
      (issued modelOracle a).isUnconditional && (issued silentOracle a).isUnconditional)

/-! ## A read is served only if every object it can return is allowed (the subset property, computed) -/

/-- `full` on one object, through the definitions of the spec. -/
def fullOn (a : Attributes) (d : ConditionsData) : Decision := full configuration a d

def served (oracle : ReadOracle Attributes) (a : Attributes) : Bool := (issued oracle a).foldDown == .allow

/-- On every object of the model that `Consistent` accepts, a served read is allowed by `full`. -/
def subsetHolds (oracle : ReadOracle Attributes) (a : Attributes) : Bool :=
  !served oracle a ||
    tiers.all (fun t => !consistent a ⟨a.«namespace», t⟩ || fullOn a ⟨a.«namespace», t⟩ == .allow)

def probes : List Attributes :=
  [⟨"list", "dev", none⟩, ⟨"list", "dev", some ["a"]⟩, ⟨"list", "dev", some ["a", "b"]⟩,
   ⟨"list", "dev", some ["b", "restricted"]⟩, ⟨"list", "prod", some ["a", "b"]⟩, ⟨"list", "prod", some ["a"]⟩,
   ⟨"list", "kube-system", some ["a"]⟩, ⟨"get", "dev", none⟩]

#guard probes.all (fun a => subsetHolds modelOracle a)
#guard probes.all (fun a => subsetHolds silentOracle a)
-- non-vacuous: some probe is served, and some is not
#guard probes.any (fun a => served modelOracle a) && probes.any (fun a => !served modelOracle a)

/-- **A denied object denies the read**: if `full` is Deny on a consistent object, the read is Deny. -/
def denyIsVisible (oracle : ReadOracle Attributes) (a : Attributes) : Bool :=
  tiers.all (fun t => !consistent a ⟨a.«namespace», t⟩ || fullOn a ⟨a.«namespace», t⟩ != .deny ||
    (issued oracle a).foldDown == .deny)

#guard probes.all (fun a => denyIsVisible modelOracle a)

-- **The oracle must be sound**: with the wrong oracle the authorizer serves a read that `full` denies for a
-- selected object. So `OracleSound` is not a formality.
#guard served wrongOracle ⟨"list", "dev", none⟩
#guard !subsetHolds wrongOracle ⟨"list", "dev", none⟩

end CedarK8s.Examples.Reads
