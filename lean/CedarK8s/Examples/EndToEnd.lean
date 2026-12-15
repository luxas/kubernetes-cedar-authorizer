import CedarK8s.Spec

/-!
# `CedarK8s.Examples.EndToEnd`: the authorizer run on a real schema, with Cedar's partial evaluation

A schema, five policies and a builder for "create or update a Secret". Every check below is a
`#guard`: Lean **evaluates** the definitions of `CedarK8s/Spec` and Cedar's own
`isValidAndConsistent`, partial evaluation and evaluator, and the build fails if a result differs.
These are tests by evaluation, not kernel proofs: Cedar's functions are defined by well-founded
recursion, which the kernel does not unfold on closed terms (`Examples/NonVacuity.lean` has the
kernel-checked part). The file imports only `CedarK8s/Spec`, so the checks judge the definitions by
themselves, whatever the proofs say.

What they show, on requests where **`Consistent` holds** (so the theorems are not vacuous here):
the authorizer issues Allow, Deny, NoOpinion and a `ConditionsMap`; a `forbid` that errors gives Deny
at authorization time and at evaluation time; on that request Cedar's own `isAuthorized` says Allow
(it skips the erroring `forbid`); `Domain` holds on them; the data carries a placeholder action and the
verb of the attributes still decides; a request out of scope gets no opinion; data that cannot be
built fails closed.

The same cases are the conformance vectors of the Rust port (`conformance/cedar-authorizer/`).
-/

namespace CedarK8s.Examples.EndToEnd

open K8sAuthz
open Cedar.Spec (Policy Expr EntityType EntityUID Request Entities)
open Cedar.TPE (PartialRequest PartialEntities ResidualPolicy)
open Cedar.Validation (Schema)
open Cedar.Data (Map Set)

def UserEntityType : EntityType := ⟨"User", []⟩
def ActionEntityType : EntityType := ⟨"Action", []⟩
def SecretEntityType : EntityType := ⟨"Secret", []⟩
def createAction : EntityUID := ⟨ActionEntityType, "create"⟩
def updateAction : EntityUID := ⟨ActionEntityType, "update"⟩
/-- The action of the concrete request: the data does not say the verb. It is no action of the schema. -/
def placeholderAction : EntityUID := ⟨ActionEntityType, "@evaluate-conditions"⟩
def alice : EntityUID := ⟨UserEntityType, "alice"⟩
/-- The fixed reserved uid of the resource of a request (PLAN.md D-11). -/
def secret : EntityUID := ⟨SecretEntityType, "@conditional-request"⟩

/-- `entity User; entity Secret = { namespace: String, size: Long, public: Bool };`
`action create, update appliesTo { principal: [User], resource: [Secret] };` -/
def schema : Schema :=
  ⟨Map.make [(UserEntityType, .standard ⟨default, default, default⟩),
    (SecretEntityType, .standard ⟨default,
      Map.make [("namespace", .required .string), ("size", .required .int), ("public", .required (.bool .anyBool))],
      default⟩)],
   Map.make [(createAction, ⟨Set.singleton UserEntityType, Set.singleton SecretEntityType, default, default⟩),
     (updateAction, ⟨Set.singleton UserEntityType, Set.singleton SecretEntityType, default, default⟩)]⟩

/-- ```
permit (principal, action == Action::"create", resource) when { resource.public };
// false for size 0, true for size 1, an overflow error from size 2
forbid (principal, action == Action::"create", resource) when { 0 < resource.size * 4611686018427387904 };
forbid (principal, action == Action::"create", resource) when { resource.namespace == "kube-system" };
// false for size 0 and above, an underflow error below 0: a permit that errors
permit (principal, action == Action::"create", resource) when { 0 < resource.size - 9223372036854775807 - 1 };
permit (principal, action == Action::"update", resource) when { resource.size == 0 };
``` -/
def policies : List Policy := [
  ⟨"permit-public", .permit, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .getAttr (.var .resource) "public"⟩]⟩,
  ⟨"forbid-large", .forbid, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .binaryApp .less (.lit (.int 0))
      (.binaryApp .mul (.getAttr (.var .resource) "size") (.lit (.int 4611686018427387904)))⟩]⟩,
  ⟨"forbid-kube-system", .forbid, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "namespace") (.lit (.string "kube-system"))⟩]⟩,
  ⟨"permit-underflow", .permit, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .binaryApp .less (.lit (.int 0))
      (.binaryApp .sub (.binaryApp .sub (.getAttr (.var .resource) "size") (.lit (.int 9223372036854775807)))
        (.lit (.int 1)))⟩]⟩,
  ⟨"permit-update-empty", .permit, .principalScope .any, .actionScope (.eq updateAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "size") (.lit (.int 0))⟩]⟩ ]

/-- The policies and one more that does not typecheck (`resource.missing`): Cedar's partial evaluation
fails for every request. -/
def policiesWithIllTyped : List Policy :=
  policies ++ [⟨"permit-ill-typed", .permit, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .getAttr (.var .resource) "missing"⟩]⟩]

/-- The `permit` policies alone. -/
def permitPolicies : List Policy := policies.filter (fun policy => policy.effect == .permit)

/-- What is known when the request is authorized: the verb, the namespace, and the object only if
`object` is set (`none` is a write whose body is not known yet). -/
structure Attributes where
  verb : String
  «namespace» : String
  object : Option (Int64 × Bool)

/-- What the `AuthorizationConditionsReview` carries: the namespace and the object, not the verb. -/
structure ConditionsData where
  «namespace» : String
  size : Int64
  «public» : Bool

/-- The action of a verb, if the schema has it. -/
def actionOf (verb : String) : Option EntityUID :=
  if verb = "create" then some createAction else if verb = "update" then some updateAction else none

def builder : EntityBuilder where
  isRead := fun _ => false
  selectionDefined := fun _ h => Bool.noConfusion h
  Attributes := Attributes
  ConditionsData := ConditionsData
  -- a verb that is no write of the schema is out of scope
  toPartial a :=
    (actionOf a.verb).map fun action =>
      ({ principal := ⟨UserEntityType, some "alice"⟩, action := action,
         resource := ⟨SecretEntityType, some "@conditional-request"⟩, context := some default },
       Map.make [(secret, ⟨some (Map.make [
          ("namespace", .value (.prim (.string a.namespace))),
          ("size", match a.object with | some (size, _) => .value (.prim (.int size)) | none => .unknown),
          ("public", match a.object with | some (_, «public») => .value (.prim (.bool «public»)) | none => .unknown)]),
         some default, some default⟩)])
  -- data without a namespace cannot be built; the request has the placeholder action
  toConcrete d :=
    if d.namespace = "" then none
    else some
      ({ principal := alice, action := placeholderAction, resource := secret, context := default },
       Map.make [(createAction, default), (updateAction, default), (alice, default),
         (secret, ⟨Map.make [("namespace", .prim (.string d.namespace)), ("size", .prim (.int d.size)),
           ("public", .prim (.bool d.public))], default, default⟩)])

/-- The text of a residual policy in the table codec: its id and its printed residual. -/
def textOf (r : ResidualPolicy) : String := r.id ++ " " ++ toString (repr r.residual)

/-- A codec that carries exactly the residual policies of a table. It stands in for the Cedar JSON
policy format; the law is proved, not assumed. -/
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

/-- The attributes the checks use. -/
def unknownObject (ns : String) : Attributes := ⟨"create", ns, none⟩
def knownObject (ns : String) (size : Int64) («public» : Bool) : Attributes := ⟨"create", ns, some (size, «public»)⟩
def updateUnknownObject (ns : String) : Attributes := ⟨"update", ns, none⟩
def updateKnownObject (ns : String) (size : Int64) («public» : Bool) : Attributes := ⟨"update", ns, some (size, «public»)⟩
/-- A read: out of scope. -/
def readRequest (ns : String) : Attributes := ⟨"get", ns, none⟩

def residualsOf (policyList : List Policy) (a : Attributes) : List ResidualPolicy :=
  match builder.toPartial a with
  | none => []
  | some partialInput =>
    match Adapter.residualPolicies schema policyList partialInput.1 partialInput.2 with
    | .ok residualPolicies => residualPolicies
    | .error _ => []

/-- The attributes whose residual policies the table codec carries. -/
def tableAttributes : List Attributes :=
  [unknownObject "default", unknownObject "kube-system", knownObject "default" 0 true,
   knownObject "default" 0 false, knownObject "default" 2 true, knownObject "default" (-1) true,
   knownObject "default" (-1) false, updateUnknownObject "default", updateKnownObject "default" 0 false,
   updateKnownObject "default" 1 true]

/-- Every residual policy Cedar produces for `tableAttributes` is in the table. -/
def table (policyList : List Policy) : List ResidualPolicy :=
  tableAttributes.flatMap (residualsOf policyList)

def configurationWith (policyList : List Policy) (conditionLimit : Nat) : CedarConfiguration where
  schema := schema
  policies := policyList
  builder := builder
  codec := tableCodec (table policyList)
  conditionLimit := conditionLimit

def configuration (conditionLimit : Nat := 128) : CedarConfiguration := configurationWith policies conditionLimit

/-- `Consistent`, computed. -/
def consistent (a : Attributes) (d : ConditionsData) : Bool :=
  match builder.toPartial a, builder.toConcrete d with
  | some partialInput, some concreteInput =>
    match Adapter.isValidAndConsistent schema (Adapter.withAction concreteInput.1 partialInput.1.action)
        concreteInput.2 partialInput.1 partialInput.2 with
    | .ok () => true
    | .error _ => false
  | _, _ => false

theorem consistent_iff (a : Attributes) (d : ConditionsData) (conditionLimit : Nat) :
    consistent a d = true ↔ (cedarWorld (configuration conditionLimit)).Consistent a d := by
  unfold consistent cedarWorld configuration configurationWith
  simp only [show builder.isRead a = false from rfl, Bool.false_eq_true, false_implies, and_true]
  split
  · split <;> simp_all
  · simp_all

/-- `Domain`, computed. -/
def inDomain (conditionLimit : Nat) (a : Attributes) : Bool :=
  match builder.toPartial a with
  | none => false
  | some partialInput =>
    match Adapter.residualPolicies schema policies partialInput.1 partialInput.2 with
    | .ok residualPolicies =>
      residualPolicies.all (fun r => r.isFalse || r.hasError ||
        (encodeResidualPolicy (configuration conditionLimit) r).isSome) &&
      decide ((conditionsMapOfResiduals (configuration conditionLimit) residualPolicies).all.length ≤ conditionLimit)
    | .error _ => false

theorem domain_of_inDomain (conditionLimit : Nat) (a : Attributes) (d : ConditionsData)
    (h : inDomain conditionLimit a = true) : Domain (configuration conditionLimit) a d := by
  unfold inDomain at h
  split at h
  · cases h
  · rename_i partialInput hpartial
    split at h
    · rename_i residualPolicies hresiduals
      simp only [Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true, decide_eq_true_eq] at h
      refine ⟨rfl, partialInput, residualPolicies, hpartial, hresiduals, fun r hr hfalse => ?_, h.2⟩
      rcases h.1 r hr with (hf | he) | henc
      · rw [hfalse] at hf; cases hf
      · exact Or.inl he
      · exact Or.inr henc
    · cases h

/-- The shape of a decision, for comparison. -/
def shape (x : ConditionsAwareDecision ConditionsData) : String :=
  match x with
  | .unconditional .allow => "Allow"
  | .unconditional .deny => "Deny"
  | .unconditional .noOpinion => "NoOpinion"
  | .conditionsMap m =>
    s!"ConditionsMap(deny={m.denyConditions.map (·.description)}, allow={m.allowConditions.map (·.description)})"
  | .union _ => "Union"

def issued (a : Attributes) (conditionLimit : Nat := 128) : ConditionsAwareDecision ConditionsData :=
  conditionsAwareAuthorize (configuration conditionLimit) a

def evaluated (a : Attributes) (d : ConditionsData) : Decision :=
  evaluateConditions (configuration) (issued a) d

/-- `full` for the attributes and the data. -/
def fullOn (a : Attributes) (d : ConditionsData) : Decision := full (configuration) a d

/-- Cedar's own `isAuthorized` on the concrete request with the action of the attributes. -/
def cedarOn (a : Attributes) (d : ConditionsData) : Option Cedar.Spec.Decision :=
  match builder.toPartial a, builder.toConcrete d with
  | some partialInput, some concreteInput =>
    some (Cedar.Spec.isAuthorized (Adapter.withAction concreteInput.1 partialInput.1.action) concreteInput.2
      policies).decision
  | _, _ => none

/-! ## `Consistent` holds on real requests, and fails on a request that does not match -/

#guard consistent (unknownObject "default") ⟨"default", 0, true⟩
#guard consistent (unknownObject "default") ⟨"default", 1, true⟩
#guard consistent (unknownObject "default") ⟨"default", 2, true⟩
#guard consistent (unknownObject "default") ⟨"default", 0, false⟩
#guard consistent (unknownObject "kube-system") ⟨"kube-system", 0, true⟩
#guard consistent (knownObject "default" 0 true) ⟨"default", 0, true⟩
#guard consistent (knownObject "default" 0 false) ⟨"default", 0, false⟩
#guard consistent (knownObject "default" 2 true) ⟨"default", 2, true⟩
#guard consistent (updateUnknownObject "default") ⟨"default", 0, false⟩
#guard consistent (updateKnownObject "default" 1 true) ⟨"default", 1, true⟩
-- the data is for another namespace, or another object, than the attributes said
#guard !consistent (unknownObject "default") ⟨"kube-system", 0, true⟩
#guard !consistent (knownObject "default" 0 true) ⟨"default", 1, true⟩
-- out of scope, or data that cannot be built: never consistent
#guard !consistent (readRequest "default") ⟨"default", 0, true⟩
#guard !consistent (unknownObject "") ⟨"", 0, true⟩

/-! ## The decision issued: Allow, Deny, NoOpinion, a `ConditionsMap` -/

-- the object is unknown: the three policies about it stay conditions; the namespace forbid is false and gone
#guard shape (issued (unknownObject "default")) =
  "ConditionsMap(deny=[forbid-large], allow=[permit-public, permit-underflow])"
-- a forbid that is true on what is known: Deny, whatever is unknown
#guard shape (issued (unknownObject "kube-system")) = "Deny"
-- everything known: a permit is true and no forbid
#guard shape (issued (knownObject "default" 0 true)) = "Allow"
-- everything known: no permit is true
#guard shape (issued (knownObject "default" 0 false)) = "NoOpinion"
-- **a forbid that errors at authorization time** (overflow): Deny, although a permit is true
#guard shape (issued (knownObject "default" 2 true)) = "Deny"
-- **a permit that errors at authorization time** never allows; next to a true permit it takes nothing away
#guard shape (issued (knownObject "default" (-1) false)) = "NoOpinion"
#guard shape (issued (knownObject "default" (-1) true)) = "Allow"
-- the limit of conditions: three conditions fit a limit of three; over it the decision fails closed to Deny,
-- since a forbid is open
#guard shape (issued (unknownObject "default") 3) =
  "ConditionsMap(deny=[forbid-large], allow=[permit-public, permit-underflow])"
#guard shape (issued (unknownObject "default") 2) = "Deny"
-- over the limit with only `permit` policies: NoOpinion, the failure decision of a map without Deny conditions
#guard shape (conditionsAwareAuthorize (configurationWith permitPolicies 128) (unknownObject "default")) =
  "ConditionsMap(deny=[], allow=[permit-public, permit-underflow])"
#guard shape (conditionsAwareAuthorize (configurationWith permitPolicies 1) (unknownObject "default")) = "NoOpinion"
-- **Cedar's partial evaluation fails** (a policy does not typecheck): Deny, for a request that is otherwise allowed
#guard residualsOf policies (knownObject "default" 0 true) != []
#guard residualsOf policiesWithIllTyped (knownObject "default" 0 true) == []
#guard shape (conditionsAwareAuthorize (configurationWith policiesWithIllTyped 128) (knownObject "default" 0 true)) = "Deny"
-- a residual policy that is `false` takes no place in the map
#guard (conditionsMapOfResiduals (configuration) (residualsOf policies (knownObject "default" 0 false))).all.length = 0
-- **the verb decides**: the same namespace and object under `update`
#guard shape (issued (updateUnknownObject "default")) = "ConditionsMap(deny=[], allow=[permit-update-empty])"
#guard shape (issued (updateKnownObject "default" 0 false)) = "Allow"
#guard shape (issued (updateKnownObject "default" 1 true)) = "NoOpinion"
-- **out of scope** (a read): no opinion, and not a Deny, even where a forbid would be true
#guard shape (issued (readRequest "default")) = "NoOpinion"
#guard shape (issued (readRequest "kube-system")) = "NoOpinion"

/-! ## What the conditions carry -/

#guard residualPolicyType = "kubernetes.cedarpolicy.com/residual-policy"
#guard unencodableResidualPolicyType = "kubernetes.cedarpolicy.com/unencodable-residual-policy"

/-- The conditions of the map issued when the object is unknown. -/
def issuedConditions : List (Condition ConditionsData) :=
  match issued (unknownObject "default") with
  | .conditionsMap m => m.all
  | _ => []

#guard issuedConditions.map (·.id) = ["kubernetes.cedarpolicy.com/p-forbid-large",
  "kubernetes.cedarpolicy.com/p-permit-public", "kubernetes.cedarpolicy.com/p-permit-underflow"]
#guard issuedConditions.map (·.description) = ["forbid-large", "permit-public", "permit-underflow"]
#guard issuedConditions.all (fun c => c.type == residualPolicyType && c.evaluate.isNone && c.condition != "")

/-- A residual policy that is not in the table: the codec cannot carry it. -/
def unencodable : ResidualPolicy := ⟨"not-in-the-table", .forbid, .error (.bool .anyBool)⟩

#guard (conditionOf (configuration) unencodable).type = unencodableResidualPolicyType
#guard (conditionOf (configuration) unencodable).condition = ""
#guard (conditionOf (configuration) unencodable).evaluate.isNone
-- a condition that is no residual policy this authorizer can decode means `error`, in both functions
#guard conditionOutcome (configuration) ⟨"default", 0, true⟩ (conditionOf (configuration) unencodable) = .error
#guard staticConditionResult (configuration) (conditionOf (configuration) unencodable) = .error
#guard conditionOutcome (configuration) ⟨"default", 0, true⟩ { id := "other", type := "example.com/other" } = .error
#guard staticConditionResult (configuration) { id := "other", type := "example.com/other" } = .error
-- the text of an issued condition under another type is not read
#guard issuedConditions.all (fun c =>
  conditionOutcome (configuration) ⟨"default", 0, true⟩ { c with type := "example.com/other" } == .error)

/-! ## The action: conditions are evaluated with a placeholder

No residual policy Cedar produces here reads the action, so each is encodable as far as the action
goes. A residual policy that does read it is not encodable, whatever the codec carries. -/

#guard tableAttributes.all (fun a => (residualsOf policies a).all (fun r => !Adapter.mentionsAction r.residual))

/-- A residual policy that reads the action: `action == Action::"create"`. -/
def readsAction : ResidualPolicy :=
  ⟨"reads-action", .permit, .binaryApp .eq (.var .action (.entity ActionEntityType))
    (.val (.prim (.entityUID createAction)) (.entity ActionEntityType)) (.bool .anyBool)⟩

#guard Adapter.mentionsAction readsAction.residual
-- the codec of this configuration carries it, and it is still not encodable
#guard ((tableCodec [readsAction]).encode readsAction).isSome
#guard (encodeResidualPolicy { configuration with codec := tableCodec [readsAction] } readsAction).isNone
#guard (conditionOf { configuration with codec := tableCodec [readsAction] } readsAction).type =
  unencodableResidualPolicyType

/-! ## Evaluating the conditions of the `ConditionsMap`, against `full` and against Cedar -/

#guard evaluated (unknownObject "default") ⟨"default", 0, true⟩ = .allow
#guard evaluated (unknownObject "default") ⟨"default", 1, true⟩ = .deny
#guard evaluated (unknownObject "default") ⟨"default", 0, false⟩ = .noOpinion
-- **a forbid that errors when its condition is evaluated**: Deny
#guard evaluated (unknownObject "default") ⟨"default", 2, true⟩ = .deny
-- **a permit that errors when its condition is evaluated** never allows, and takes nothing from a true permit
#guard evaluated (unknownObject "default") ⟨"default", -1, false⟩ = .noOpinion
#guard evaluated (unknownObject "default") ⟨"default", -1, true⟩ = .allow
-- the conditions issued for `update`, on the same data
#guard evaluated (updateUnknownObject "default") ⟨"default", 0, false⟩ = .allow
#guard evaluated (updateUnknownObject "default") ⟨"default", 1, true⟩ = .noOpinion
-- a decision that is not a map is not evaluated: it fails closed, never to Allow
#guard evaluateConditions (configuration) (.unconditional .allow) ⟨"default", 0, true⟩ = .noOpinion
#guard evaluateConditions (configuration) (.unconditional .deny) ⟨"default", 0, true⟩ = .deny
#guard evaluateConditions (configuration) (.union [("cedar", issued (unknownObject "default"))])
  ⟨"default", 0, true⟩ = .deny
-- **data that cannot be built** (no namespace): the failure decision. Deny with a Deny condition, NoOpinion
-- for a map with Allow conditions only, never Allow
#guard evaluated (unknownObject "default") ⟨"", 0, true⟩ = .deny
#guard evaluated (updateUnknownObject "default") ⟨"", 0, false⟩ = .noOpinion

-- `full` on the same data: it depends on the verb of the attributes, which the data does not carry
#guard fullOn (unknownObject "default") ⟨"default", 0, true⟩ = .allow
#guard fullOn (unknownObject "default") ⟨"default", 1, true⟩ = .deny
#guard fullOn (unknownObject "default") ⟨"default", 0, false⟩ = .noOpinion
#guard fullOn (unknownObject "default") ⟨"default", 2, true⟩ = .deny
#guard fullOn (unknownObject "kube-system") ⟨"kube-system", 0, true⟩ = .deny
#guard fullOn (unknownObject "default") ⟨"default", -1, false⟩ = .noOpinion
#guard fullOn (unknownObject "default") ⟨"default", -1, true⟩ = .allow
#guard fullOn (updateUnknownObject "default") ⟨"default", 0, false⟩ = .allow
#guard fullOn (updateUnknownObject "default") ⟨"default", 1, true⟩ = .noOpinion

-- Cedar's `isAuthorized` skips the erroring forbid and allows; `full` and the authorizer deny
#guard cedarOn (unknownObject "default") ⟨"default", 2, true⟩ = some .allow
#guard cedarOn (unknownObject "default") ⟨"default", 0, true⟩ = some .allow
#guard cedarOn (unknownObject "default") ⟨"default", 1, true⟩ = some .deny
#guard cedarOn (unknownObject "default") ⟨"default", 0, false⟩ = some .deny

/-! ## `Domain` holds on these requests, and not over the limit or out of scope -/

#guard inDomain 128 (unknownObject "default")
#guard inDomain 128 (unknownObject "kube-system")
#guard inDomain 128 (knownObject "default" 0 true)
#guard inDomain 128 (knownObject "default" 0 false)
#guard inDomain 128 (knownObject "default" 2 true)
#guard inDomain 128 (knownObject "default" (-1) false)
#guard inDomain 128 (updateUnknownObject "default")
#guard inDomain 3 (unknownObject "default")
#guard !inDomain 2 (unknownObject "default")
#guard !inDomain 128 (readRequest "default")

end CedarK8s.Examples.EndToEnd
