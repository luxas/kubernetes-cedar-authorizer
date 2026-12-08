import K8sAuthz.Spec.Enforcement

/-!
# `K8sAuthz.Spec.Hypotheses`: what the theorems rest on that is not proved in Lean

Named `Prop`s, so that a theorem which needs one takes it as an explicit argument and
`docs/properties.md` can point at a definition. Nothing here is an axiom, and none of these is a
statement with a proof in `K8sAuthz/Proofs/`.
-/

namespace K8sAuthz

variable {W : World}

/-- **Consistency is established** (a Go-side conformance property, checked by the request corpus):
decoding the admission request and recomputing the attributes gives a consistent pair, for every
request the corpus covers. `Request` is the type of classified write requests. A `Consistent` that
is empty on real requests would make `EnforcementExact` vacuous (`LawfulOfEmptyConsistent`). -/
def ConsistencyEstablished (W : World) (Request : Type) (attributesOf : Request → W.Attributes)
    (conditionsDataOf : Request → W.ConditionsData) : Prop :=
  ∀ request, W.Consistent (attributesOf request) (conditionsDataOf request)

/-- **Status agreement**: the filter and the enforcer map `(decision, hasError)` to an HTTP status
with one function. -/
def StatusAgreement (filterStatus enforcerStatus : Decision → Bool → Nat) : Prop :=
  ∀ decision hasError, filterStatus decision hasError = enforcerStatus decision hasError

/-- **`evaluateConditions` reads nothing but the decision and the data** (an implementation
obligation). Every Lean function is pure, so the statement with content is stability under a
store snapshot: a family of authorizers indexed by snapshots has one `evaluateConditions`. -/
def EvaluateConditionsSnapshotIndependent (Snapshot : Type) (A : Snapshot → Authorizer W) : Prop :=
  ∀ s t x d, (A s).evaluateConditions x d = (A t).evaluateConditions x d

/-- **The evaluator is the issuer**: the authorizer that evaluates a decision is the one that
issued it. In the spec this is built into `served`, where the same authorizer appears twice
The request-level theorems use only its second conjunct (equal `evaluateConditions`). -/
def EvaluatorIsIssuer (issuer evaluator : Authorizer W) : Prop :=
  issuer.conditionsAwareAuthorize = evaluator.conditionsAwareAuthorize ∧
  issuer.evaluateConditions = evaluator.evaluateConditions

/-- **The committed object is the validated object**: the data used in the last admission
invocation describes the object that is stored. A request-level statement. -/
def CommittedIsValidated (Object : Type) (validated committed : Object) : Prop := validated = committed

/-- **The failure policy is Deny**: a member that fails closed must keep a Deny of its `full`
(`Sound.denyFaithful`). A webhook whose failure policy is NoOpinion does not, and makes a union
fail open (`FailClosedToNoOpinionIsFailOpen`). -/
def FailClosedIsDeny (full : W.Attributes → W.ConditionsData → Decision) (A : Authorizer W) : Prop :=
  ∀ a d, W.Consistent a d → full a d = .deny →
    ((A.conditionsAwareAuthorize a).isUnconditional = true → A.conditionsAwareAuthorize a = .unconditional .deny) ∧
    ((A.conditionsAwareAuthorize a).isUnconditional = false →
      A.evaluateConditions (A.conditionsAwareAuthorize a) d = .deny)

/-- A `Sound` authorizer keeps a Deny when it fails closed. Proof: `failClosedIsDeny_of_sound`. -/
abbrev FailClosedIsDenyOfSound : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → FailClosedIsDeny full A

/-! ## The request-level statements -/

/-- **A request that is served is allowed**, for a `Sound` issuer when the evaluator is the issuer
and consistency is established: the decision was issued for `attributesOf request` and is
evaluated with `conditionsDataOf request`. This restates `EnforcementForward` with the hypotheses
of the request path as premises; it does not model the Go request path. Proof:
`request_enforcement_forward`. -/
abbrev RequestEnforcementForward : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (issuer evaluator : Authorizer W) (Request : Type) (attributesOf : Request → W.Attributes)
    (conditionsDataOf : Request → W.ConditionsData),
    Sound full refinements issuer → ConsistencyEstablished W Request attributesOf conditionsDataOf →
    EvaluatorIsIssuer issuer evaluator → ∀ request,
    servedWith issuer evaluator (attributesOf request) (conditionsDataOf request) = true →
    full (attributesOf request) (conditionsDataOf request) = .allow

/-- **A request is served exactly when it is allowed**, for a `Lawful` issuer, the same
hypotheses, and requests in `Domain`. Proof: `request_enforcement_exact`. -/
abbrev RequestEnforcementExact : Prop :=
  ∀ {W : World} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (issuer evaluator : Authorizer W) (Request : Type) (attributesOf : Request → W.Attributes)
    (conditionsDataOf : Request → W.ConditionsData),
    Lawful Domain full refinements issuer → ConsistencyEstablished W Request attributesOf conditionsDataOf →
    EvaluatorIsIssuer issuer evaluator → ∀ request,
    Domain (attributesOf request) (conditionsDataOf request) →
    servedWith issuer evaluator (attributesOf request) (conditionsDataOf request) =
      decide (full (attributesOf request) (conditionsDataOf request) = .allow)

/-- **What is committed is allowed**, when the data of the validated object was used. The decision
was issued for `attributes` and evaluated with the data of `validated`; the committed object is
the validated one, so `full` on the data of `committed` is Allow. This restates
`EnforcementForward` with the hypotheses as premises; it does not model the Go request path.
Proof: `committed_enforcement_forward`. -/
abbrev CommittedEnforcementForward : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (issuer evaluator : Authorizer W) (Object : Type) (conditionsDataOf : Object → W.ConditionsData)
    (attributes : W.Attributes) (validated committed : Object),
    Sound full refinements issuer → W.Consistent attributes (conditionsDataOf validated) →
    EvaluatorIsIssuer issuer evaluator → CommittedIsValidated Object validated committed →
    servedWith issuer evaluator attributes (conditionsDataOf validated) = true →
    full attributes (conditionsDataOf committed) = .allow

end K8sAuthz
