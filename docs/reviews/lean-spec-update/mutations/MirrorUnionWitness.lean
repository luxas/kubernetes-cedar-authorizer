import K8sAuthz.Bridge
import K8sAuthz.Spec.Union
import union.union

/-! Witnesses for mutations of the mirror's union handler (`lean/mirror/union/union.lean`), run by
`mirror-union-mutations.sh` on a scratch copy. Each section states, for one concrete union, what
the mutated mirror answers and what the specification's union answers: the two differ, so the
bridge theorem of `lean/K8sAuthz/BridgeUnion.lean` for that method is false on the mutated
mirror. On the unmutated mirror the first `example` of each section does not compile. The file
imports neither `BridgeUnion` nor the mirror's own property files, which stop compiling under a
mutation. Select a section with `-DwitnessSection=<n>` is not possible in Lean, so each section is
a separate file cut out by the script between the `--#` markers. -/

open K8sAuthz K8sAuthz.Bridge

abbrev witnessWorld : K8sAuthz.World := ⟨_root_.union.Attributes, authorizer.ConditionsData, fun _ _ => True⟩

def mirrorConstant (decision : authorizer.Decision) (issued : authorizer.ConditionsAwareDecision) :
    _root_.union.Authorizer where
  Authorize _ := (decision, "", none)
  ConditionsAwareAuthorize _ := issued
  EvaluateConditions _ _ := (decision, "", none)

def specificationConstant (decision : K8sAuthz.Decision)
    (issued : K8sAuthz.ConditionsAwareDecision authorizer.ConditionsData) : K8sAuthz.Authorizer witnessWorld where
  authorize _ := decision
  conditionsAwareAuthorize _ := issued
  evaluateConditions _ _ := decision
  interpretation _ := none

def allowCondition : authorizer.ConditionsMap := ⟨[], [], [{ ID := "example.com/allow" }]⟩
def denyCondition : authorizer.ConditionsMap := ⟨[{ ID := "example.com/deny" }], [], []⟩

def handlerOf (chain : List _root_.union.NamedAuthorizer) : _root_.union.unionAuthzHandler :=
  { chain := chain, nameToAuthorizer := chain.map (fun member => (member.AuthorizerName, member.Authorizer)) }

--# 1 Authorize: a Deny is treated like NoOpinion, so the next member's Allow wins
def mirrorChain1 : List _root_.union.NamedAuthorizer :=
  [⟨"a", mirrorConstant .Deny (.deny "" none)⟩, ⟨"b", mirrorConstant .Allow (.allow "" none)⟩]
def specificationChain1 : List (K8sAuthz.NamedAuthorizer witnessWorld) :=
  [⟨"a", specificationConstant .deny (.unconditional .deny)⟩, ⟨"b", specificationConstant .allow (.unconditional .allow)⟩]
example (a : _root_.union.Attributes) : toDecision ((handlerOf mirrorChain1).Authorize a).1 = .allow := rfl
example (a : _root_.union.Attributes) : (K8sAuthz.union specificationChain1).authorize a = .deny := rfl

--# 2 ConditionsAwareAuthorize: returns the deciding member's decision instead of the union
def mirrorChain2 : List _root_.union.NamedAuthorizer :=
  [⟨"a", mirrorConstant .NoOpinion (.noOpinion "" none)⟩, ⟨"b", mirrorConstant .NoOpinion (.conditionsMap allowCondition)⟩,
    ⟨"c", mirrorConstant .Deny (.deny "" none)⟩]
def specificationChain2 : List (K8sAuthz.NamedAuthorizer witnessWorld) :=
  [⟨"a", specificationConstant .noOpinion (.unconditional .noOpinion)⟩,
    ⟨"b", specificationConstant .noOpinion (toConditionsAwareDecision (.conditionsMap allowCondition))⟩,
    ⟨"c", specificationConstant .deny (.unconditional .deny)⟩]
example (a : _root_.union.Attributes) :
    toConditionsAwareDecision ((handlerOf mirrorChain2).ConditionsAwareAuthorize a) = .unconditional .deny := rfl
example (a : _root_.union.Attributes) :
    ((K8sAuthz.union specificationChain2).conditionsAwareAuthorize a).isUnconditional = false := rfl

--# 3 EvaluateConditions: no clamp, so a member's Allow on a child that can only deny is passed on
def mirrorChain3 : List _root_.union.NamedAuthorizer := [⟨"a", mirrorConstant .Allow (.allow "" none)⟩]
def specificationChain3 : List (K8sAuthz.NamedAuthorizer witnessWorld) :=
  [⟨"a", specificationConstant .allow (.unconditional .allow)⟩]
example (d : authorizer.ConditionsData) :
    toDecision ((handlerOf mirrorChain3).EvaluateConditions (.union [("a", .conditionsMap denyCondition)]) d).1 = .allow := rfl
example (d : authorizer.ConditionsData) :
    (K8sAuthz.union specificationChain3).evaluateConditions
      (toConditionsAwareDecision (.union [("a", .conditionsMap denyCondition)])) d = .deny := rfl

--# 4 New: no duplicate check, so two members with one name are accepted
example : (match _root_.union.New [⟨"a", mirrorConstant .Allow (.allow "" none)⟩, ⟨"a", mirrorConstant .Deny (.deny "" none)⟩] with
    | .ok _ => true | .error _ => false) = true := rfl
example : namesAreValid ["a", "a"] = false := by decide
--# end
