import CedarK8s.Spec

/-!
# `CedarK8s.Examples.EndToEnd`: the authorizer run on a real schema, with Cedar's partial evaluation

A schema, three policies and a builder for "create a Secret". Every check below is a `#guard`: Lean
**evaluates** the definitions of `CedarK8s/Spec` and Cedar's own `isValidAndConsistent`, partial
evaluation and evaluator, and the build fails if a result differs. These are tests by evaluation, not
kernel proofs: Cedar's functions are defined by well-founded recursion, which the kernel does not
unfold on closed terms (`Examples/NonVacuity.lean` has the kernel-checked part). The file imports
only `CedarK8s/Spec`, so the checks judge the definitions by themselves, whatever the proofs say.

What they show, on requests where **`Consistent` holds** (so the theorems are not vacuous here):
the authorizer issues Allow, Deny, NoOpinion and a `ConditionsMap`; a `forbid` that errors gives Deny
at authorization time and at evaluation time; on that request Cedar's own `isAuthorized` says Allow
(it skips the erroring `forbid`); and `Domain` holds on them.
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
def alice : EntityUID := ⟨UserEntityType, "alice"⟩
/-- The fixed reserved uid of the resource of a request (PLAN.md D-11). -/
def secret : EntityUID := ⟨SecretEntityType, "@conditional-request"⟩

/-- `entity User; entity Secret = { namespace: String, size: Long, public: Bool };`
`action create appliesTo { principal: [User], resource: [Secret] };` -/
def schema : Schema :=
  ⟨Map.make [(UserEntityType, .standard ⟨default, default, default⟩),
    (SecretEntityType, .standard ⟨default,
      Map.make [("namespace", .required .string), ("size", .required .int), ("public", .required (.bool .anyBool))],
      default⟩)],
   Map.make [(createAction, ⟨Set.singleton UserEntityType, Set.singleton SecretEntityType, default, default⟩)]⟩

/-- ```
permit (principal, action == Action::"create", resource) when { resource.public };
// false for size 0, true for size 1, an overflow error from size 2
forbid (principal, action == Action::"create", resource) when { 0 < resource.size * 4611686018427387904 };
forbid (principal, action == Action::"create", resource) when { resource.namespace == "kube-system" };
``` -/
def policies : List Policy := [
  ⟨"permit-public", .permit, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .getAttr (.var .resource) "public"⟩]⟩,
  ⟨"forbid-large", .forbid, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .binaryApp .less (.lit (.int 0))
      (.binaryApp .mul (.getAttr (.var .resource) "size") (.lit (.int 4611686018427387904)))⟩]⟩,
  ⟨"forbid-kube-system", .forbid, .principalScope .any, .actionScope (.eq createAction), .resourceScope .any,
    [⟨.when, .binaryApp .eq (.getAttr (.var .resource) "namespace") (.lit (.string "kube-system"))⟩]⟩ ]

/-- What is known when the request is authorized: the namespace, and the object only if `object` is set
(`none` is a create whose body is not known yet). -/
structure Attributes where
  «namespace» : String
  object : Option (Int64 × Bool)

/-- What the `AuthorizationConditionsReview` carries: the namespace and the object. -/
structure ConditionsData where
  «namespace» : String
  size : Int64
  «public» : Bool

def builder : EntityBuilder where
  Attributes := Attributes
  ConditionsData := ConditionsData
  toPartial a :=
    ({ principal := ⟨UserEntityType, some "alice"⟩, action := createAction,
       resource := ⟨SecretEntityType, some "@conditional-request"⟩, context := some default },
     Map.make [(secret, ⟨some (Map.make [
        ("namespace", .value (.prim (.string a.namespace))),
        ("size", match a.object with | some (size, _) => .value (.prim (.int size)) | none => .unknown),
        ("public", match a.object with | some (_, «public») => .value (.prim (.bool «public»)) | none => .unknown)]),
       some default, some default⟩)])
  toConcrete d :=
    ({ principal := alice, action := createAction, resource := secret, context := default },
     Map.make [(createAction, default), (alice, default),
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
  decode_encode := by
    intro r text h
    split at h
    · rename_i hfound
      cases h
      exact hfound
    · cases h

/-- The attributes the checks use. -/
def unknownObject (ns : String) : Attributes := ⟨ns, none⟩
def knownObject (ns : String) (size : Int64) («public» : Bool) : Attributes := ⟨ns, some (size, «public»)⟩

def residualsOf (a : Attributes) : List ResidualPolicy :=
  match Adapter.residualPolicies schema policies (builder.toPartial a).1 (builder.toPartial a).2 with
  | .ok residualPolicies => residualPolicies
  | .error _ => []

/-- Every residual policy Cedar produces for the attributes below is in the table. -/
def table : List ResidualPolicy :=
  [unknownObject "default", unknownObject "kube-system", knownObject "default" 0 true,
   knownObject "default" 0 false, knownObject "default" 2 true].flatMap residualsOf

def configuration (conditionLimit : Nat := 128) : CedarConfiguration where
  schema := schema
  policies := policies
  builder := builder
  codec := tableCodec table
  conditionLimit := conditionLimit

/-- `Consistent`, computed. -/
def consistent (a : Attributes) (d : ConditionsData) : Bool :=
  match Adapter.isValidAndConsistent schema (builder.toConcrete d).1 (builder.toConcrete d).2
      (builder.toPartial a).1 (builder.toPartial a).2 with
  | .ok () => true
  | .error _ => false

theorem consistent_iff (a : Attributes) (d : ConditionsData) (conditionLimit : Nat) :
    consistent a d = true ↔ (cedarWorld (configuration conditionLimit)).Consistent a d := by
  unfold consistent cedarWorld configuration
  simp only
  split <;> simp_all

/-- `Domain`, computed. -/
def inDomain (conditionLimit : Nat) (a : Attributes) : Bool :=
  match Adapter.residualPolicies schema policies (builder.toPartial a).1 (builder.toPartial a).2 with
  | .ok residualPolicies =>
    residualPolicies.all (fun r => r.isFalse || r.hasError || ((configuration conditionLimit).codec.encode r).isSome) &&
    decide ((conditionsMapOfResiduals (configuration conditionLimit) residualPolicies).all.length ≤ conditionLimit)
  | .error _ => false

theorem domain_of_inDomain (conditionLimit : Nat) (a : Attributes) (d : ConditionsData)
    (h : inDomain conditionLimit a = true) : Domain (configuration conditionLimit) a d := by
  unfold inDomain at h
  split at h
  · rename_i residualPolicies hresiduals
    simp only [Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true, decide_eq_true_eq] at h
    refine ⟨residualPolicies, hresiduals, fun r hr hfalse => ?_, h.2⟩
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

def fullOn (d : ConditionsData) : Decision :=
  fullDecision policies (builder.toConcrete d).1 (builder.toConcrete d).2

def cedarOn (d : ConditionsData) : Cedar.Spec.Decision :=
  (Cedar.Spec.isAuthorized (builder.toConcrete d).1 (builder.toConcrete d).2 policies).decision

/-! ## `Consistent` holds on real requests, and fails on a request that does not match -/

#guard consistent (unknownObject "default") ⟨"default", 0, true⟩
#guard consistent (unknownObject "default") ⟨"default", 1, true⟩
#guard consistent (unknownObject "default") ⟨"default", 2, true⟩
#guard consistent (unknownObject "default") ⟨"default", 0, false⟩
#guard consistent (unknownObject "kube-system") ⟨"kube-system", 0, true⟩
#guard consistent (knownObject "default" 0 true) ⟨"default", 0, true⟩
#guard consistent (knownObject "default" 0 false) ⟨"default", 0, false⟩
#guard consistent (knownObject "default" 2 true) ⟨"default", 2, true⟩
-- the data is for another namespace, or another object, than the attributes said
#guard !consistent (unknownObject "default") ⟨"kube-system", 0, true⟩
#guard !consistent (knownObject "default" 0 true) ⟨"default", 1, true⟩

/-! ## The decision issued: Allow, Deny, NoOpinion, a `ConditionsMap` -/

-- the object is unknown: the two policies about it stay conditions; the namespace forbid is false and gone
#guard shape (issued (unknownObject "default")) = "ConditionsMap(deny=[forbid-large], allow=[permit-public])"
-- a forbid that is true on what is known: Deny, whatever is unknown
#guard shape (issued (unknownObject "kube-system")) = "Deny"
-- everything known: a permit is true and no forbid
#guard shape (issued (knownObject "default" 0 true)) = "Allow"
-- everything known: no permit is true
#guard shape (issued (knownObject "default" 0 false)) = "NoOpinion"
-- **a forbid that errors at authorization time** (overflow): Deny, although a permit is true
#guard shape (issued (knownObject "default" 2 true)) = "Deny"
-- over the limit of conditions: fails closed to Deny, since a forbid is open
#guard shape (issued (unknownObject "default") 1) = "Deny"

/-! ## Evaluating the conditions of the `ConditionsMap`, against `full` and against Cedar -/

#guard evaluated (unknownObject "default") ⟨"default", 0, true⟩ = .allow
#guard evaluated (unknownObject "default") ⟨"default", 1, true⟩ = .deny
#guard evaluated (unknownObject "default") ⟨"default", 0, false⟩ = .noOpinion
-- **a forbid that errors when its condition is evaluated**: Deny
#guard evaluated (unknownObject "default") ⟨"default", 2, true⟩ = .deny

-- `full` on the same data
#guard fullOn ⟨"default", 0, true⟩ = .allow
#guard fullOn ⟨"default", 1, true⟩ = .deny
#guard fullOn ⟨"default", 0, false⟩ = .noOpinion
#guard fullOn ⟨"default", 2, true⟩ = .deny
#guard fullOn ⟨"kube-system", 0, true⟩ = .deny

-- Cedar's `isAuthorized` skips the erroring forbid and allows; `full` and the authorizer deny
#guard cedarOn ⟨"default", 2, true⟩ = .allow
#guard cedarOn ⟨"default", 0, true⟩ = .allow
#guard cedarOn ⟨"default", 1, true⟩ = .deny
#guard cedarOn ⟨"default", 0, false⟩ = .deny

/-! ## `Domain` holds on these requests, and not over the limit -/

#guard inDomain 128 (unknownObject "default")
#guard inDomain 128 (unknownObject "kube-system")
#guard inDomain 128 (knownObject "default" 0 true)
#guard inDomain 128 (knownObject "default" 0 false)
#guard inDomain 128 (knownObject "default" 2 true)
#guard !inDomain 1 (unknownObject "default")

end CedarK8s.Examples.EndToEnd
