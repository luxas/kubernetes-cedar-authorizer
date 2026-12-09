import K8sAuthz.Spec.Enforcement
import K8sAuthz.Spec.Selectors

/-!
# `K8sAuthz.Spec.Reads`: a read is answered without conditions, from its selectors

Go: `pkg/controlplane/apiserver/config.go` (`conditionalRequestClassifier`) and
`pkg/endpoints/filters/authorization.go` (`withConditionsAwareAuthorization`). The classifier is true only
for the verbs of `admissionVerbs`, which are writes. A read, `get`, `list` or `watch`, is authorized with
`Authorize` lifted by `ConditionsAwareDecisionFromParts`: unconditional, and no enforcement point evaluates
conditions for it (the `AuthorizationConditionsEnforcer` runs in admission). So a read is **served** exactly
when `authorize` says Allow (`servedRead`), and what an authorizer owes a read is an unconditional Allow,
Deny or NoOpinion.

For a read, the data of the world (`World.ConditionsData`) is **one object the read may return**, and
`Consistent a d` says the object is one the request can return, selectors included. `Sound` then says
what a read needs, with no new clause: an unconditional Allow is an Allow of `full` for **every** such
object (the set the selectors match is a subset of the set `full` allows), and if some such object is
denied by `full`, the decision is Deny. The two statements below name this for reads.

A read that depends on the stored object is decided by two yes/no queries about the set of objects
the selectors can match: does a `forbid` possibly apply to one of them (`forbid`), and is some `permit` true on
all of them (`permit`). `readDecision` is the table that turns the two answers into a decision. An answer
is `noAnswer` when the query could not be decided (solver error, timeout), and then the read is never allowed.
-/

namespace K8sAuthz

variable {W : World}

/-- Whether a read with attributes `a` is served: the authorization filter calls `Authorize` and lets the request
through iff it is Allow. A write is `served` (conditions-aware); a read is not classified conditional. -/
def servedRead (A : Authorizer W) (a : W.Attributes) : Bool := A.authorize a == .allow

/-- **An allowed read is allowed for every object consistent with the request**, for a `Sound` authorizer: if the read is
served, `full` is Allow on every `d` with `Consistent a d`. That these are all the objects the API server can return is
the hypothesis `ReadConsistencyEstablished` (`ReadServedIsSubsetOfReturned`). -/
abbrev ReadServedIsSubset : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → ∀ a, servedRead A a = true →
    ∀ d, W.Consistent a d → full a d = .allow

/-- **A denied object denies the read**, for a `Sound` authorizer: if `full` is Deny on some object the read can
return, `authorize` of this authorizer is Deny. In a chain, the authorizers after this one cannot serve the read
(a Deny stops the union); one before it that allows serves it without asking this one. -/
abbrev ReadDenyIsVisible : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W), Sound full refinements A → ∀ a d, W.Consistent a d → full a d = .deny →
    A.authorize a = .deny

/-- **Consistency is established for reads** (a named hypothesis, the read counterpart of
`ConsistencyEstablished`): every object the API server can return for a request is represented by a witness that is
consistent with the attributes of the request. `returns request object` says the server would return `object` for
`request`; `dataOf` is the witness the builder makes of it. It holds only if the builder's selection covers the selectors
(`SelectionCoversSelectors`), the object converts, and the selection policy does not error on it. -/
def ReadConsistencyEstablished (W : World) (Request Object : Type) (attributesOf : Request → W.Attributes)
    (returns : Request → Object → Prop) (dataOf : Request → Object → W.ConditionsData) : Prop :=
  ∀ request object, returns request object → W.Consistent (attributesOf request) (dataOf request object)

/-- **A served read is allowed for every object the server returns**: `ReadServedIsSubset` under
`ReadConsistencyEstablished`. -/
abbrev ReadServedIsSubsetOfReturned : Prop :=
  ∀ {W : World} {full : W.Attributes → W.ConditionsData → Decision} {refinements : Refinements W}
    (A : Authorizer W) (Request Object : Type) (attributesOf : Request → W.Attributes)
    (returns : Request → Object → Prop) (dataOf : Request → Object → W.ConditionsData),
    Sound full refinements A → ReadConsistencyEstablished W Request Object attributesOf returns dataOf →
    ∀ request, servedRead A (attributesOf request) = true →
    ∀ object, returns request object → full (attributesOf request) (dataOf request object) = .allow

/-- The answer to one yes/no query about the objects a read can return. `holds`: it holds for all of them.
`fails`: a counterexample exists. `noAnswer`: not decided (solver error, timeout, unsupported policy). -/
inductive QueryAnswer
  | holds
  | fails
  | noAnswer
  deriving DecidableEq, Repr

/-! Deny and not NoOpinion when the `forbid` query has no answer (a solver error or timeout) and a `forbid` is open: `Sound.denyFaithful` obliges
Deny whenever some consistent object may be denied, and an unanswered query cannot rule that out. A Deny stops the union (a later
authorizer cannot allow the read), where a webhook failure in Go is an error that falls through; that is the cost of failing closed
and the ruling of `READS_PLAN.md` section 0. -/

/-- The decision of a read that depends on the stored object, from the answers of the two queries
(`forbid`: no `forbid` is true or errors on any matching object; `permit`: some `permit` is true on every matching
object). Deny if the first does not hold, Allow if both do, else NoOpinion. -/
def readDecision (forbid permit : QueryAnswer) : Decision :=
  if forbid ≠ .holds then .deny else if permit = .holds then .allow else .noOpinion

/-- **A read is allowed exactly when both queries hold.** -/
abbrev ReadDecisionAllowIff : Prop :=
  ∀ forbid permit, readDecision forbid permit = .allow ↔ forbid = .holds ∧ permit = .holds

/-- **A query that was not decided never allows a read.** -/
abbrev ReadDecisionNoAnswerNeverAllows : Prop :=
  ∀ forbid permit, forbid = .noAnswer ∨ permit = .noAnswer → readDecision forbid permit ≠ .allow

/-- **A `forbid` that may apply denies the read**, also when the query was not decided. -/
abbrev ReadDecisionDenyOfForbid : Prop :=
  ∀ forbid permit, forbid ≠ .holds → readDecision forbid permit = .deny

/-- **NoOpinion exactly when no `forbid` can apply and the `permit` query does not hold.** -/
abbrev ReadDecisionNoOpinionIff : Prop :=
  ∀ forbid permit, readDecision forbid permit = .noOpinion ↔ forbid = .holds ∧ permit ≠ .holds

end K8sAuthz
