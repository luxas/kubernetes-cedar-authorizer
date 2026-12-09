import CedarK8s.Examples.EndToEnd
import CedarK8s.Examples.Reads

/-! Conformance vectors for the Rust port of the Cedar authorizer (`crates/core`), printed as JSON.

Run by `scripts/check.sh` after `lake build`: `lake env lean --run scripts/CedarVectors.lean`. The
output is committed as `conformance/cedar-authorizer/vectors.json`; `check.sh` fails if the two differ,
and `crates/core/tests/lean_vectors.rs` checks the Rust authorizer against every vector.

Everything is computed by the definitions of `lean/CedarK8s/Spec` and `lean/K8sAuthz/Spec` on the
fixture of `CedarK8s/Examples/EndToEnd.lean` (schema, policies, builder), with Cedar's own partial
evaluation and evaluator. Vectors carry policy ids, never condition ids or texts: the codec here is
a table, in Rust it is Cedar's JSON policy format. -/

open K8sAuthz CedarK8s CedarK8s.Examples.EndToEnd

namespace CedarVectors

def quote (s : String) : String := "\"" ++ s ++ "\""

def jsonList (items : List String) : String := "[" ++ ", ".intercalate items ++ "]"

def jsonObject (fields : List (String × String)) : String :=
  "{" ++ ", ".intercalate (fields.map fun (name, value) => quote name ++ ": " ++ value) ++ "}"

def jsonBool (b : Bool) : String := if b then "true" else "false"

def decisionName : Decision → String
  | .allow => "Allow"
  | .deny => "Deny"
  | .noOpinion => "NoOpinion"

/-! ## The grid -/

def verbs : List String := ["create", "update", "get"]
def sizes : List Int64 := [-1, 0, 1, 2]
def publics : List Bool := [true, false]

def objects : List (Option (Int64 × Bool)) :=
  none :: (sizes.flatMap fun size => publics.map fun «public» => some (size, «public»))

def gridAttributes : List Attributes :=
  verbs.flatMap fun verb => ["default", "kube-system"].flatMap fun ns => objects.map fun object => ⟨verb, ns, object⟩

def gridData : List ConditionsData :=
  ["default", "kube-system", ""].flatMap fun ns => sizes.flatMap fun size => publics.map fun «public» => ⟨ns, size, «public»⟩

/-- The fixture's configuration, with a codec that carries the residual policies of the whole grid. -/
def vectorConfiguration (policyList : List Cedar.Spec.Policy) (conditionLimit : Nat) : CedarConfiguration :=
  { configurationWith policyList conditionLimit with
    codec := tableCodec (gridAttributes.flatMap (residualsOf policyList)) }

def attributesFields (a : Attributes) : List (String × String) :=
  [("verb", quote a.verb), ("namespace", quote a.namespace),
   ("object", match a.object with
     | none => "null"
     | some (size, «public») => jsonObject [("size", toString size.toInt), ("public", jsonBool «public»)])]

def dataFields (d : ConditionsData) : List (String × String) :=
  [("dataNamespace", quote d.namespace), ("dataSize", toString d.size.toInt), ("dataPublic", jsonBool d.public)]

def decisionFields (x : ConditionsAwareDecision ConditionsData) : List (String × String) :=
  match x with
  | .unconditional decision => [("kind", quote (decisionName decision)), ("deny", "[]"), ("allow", "[]")]
  | .conditionsMap m =>
    [("kind", quote "ConditionsMap"),
     ("deny", jsonList (m.denyConditions.map (quote ·.description))),
     ("allow", jsonList (m.allowConditions.map (quote ·.description)))]
  | .union _ => [("kind", quote "Union"), ("deny", "[]"), ("allow", "[]")]

/-! ## Issued decisions -/

def policySets : List (String × List Cedar.Spec.Policy × List Nat) :=
  [("all", policies, [128, 3, 2, 1, 0]), ("permit", permitPolicies, [128, 1]), ("illTyped", policiesWithIllTyped, [128])]

def issuedVectors : List String :=
  policySets.flatMap fun (name, policyList, limits) =>
    limits.flatMap fun limit =>
      gridAttributes.map fun a =>
        jsonObject ([("policies", quote name), ("limit", toString limit)] ++ attributesFields a ++
          decisionFields (conditionsAwareAuthorize (vectorConfiguration policyList limit) a))

/-! ## Evaluated decisions, `full`, `Consistent` -/

def evaluatedVectors : List String :=
  let configuration := vectorConfiguration policies 128
  gridAttributes.flatMap fun a =>
    let issued := conditionsAwareAuthorize configuration a
    gridData.map fun d =>
      jsonObject (attributesFields a ++ dataFields d ++
        [("consistent", jsonBool (consistent a d)),
         ("evaluated", quote (decisionName (evaluateConditions configuration issued d))),
         ("full", quote (decisionName (full configuration a d)))])

/-! ## The spec functions on a `ConditionsMap` -/

def resultOfLetter : Char → ConditionEvaluationResult
  | 't' => .true
  | 'f' => .false
  | 'e' => .error
  | _ => .unevaluatable

/-- Every string of the given length over `t`, `f`, `e`, `u`. -/
def assignments : Nat → List String
  | 0 => [""]
  | n + 1 => (assignments n).flatMap fun s => ["t", "f", "e", "u"].map (s ++ ·)

/-- Conditions whose id is the list's letter and the position; the result of a condition is the letter of
the assignment at its position. -/
def conditionsOf (list : String) (assignment : String) : List (Condition Unit) :=
  (List.range assignment.length).map fun i => { id := list ++ toString i }

def resultOf (deny noOpinion allow : String) (c : Condition Unit) : ConditionEvaluationResult :=
  let letters := if c.id.startsWith "d" then deny else if c.id.startsWith "n" then noOpinion else allow
  resultOfLetter ((letters.toList.drop (c.id.drop 1).toNat!).headD 'u')

def booleanOf (deny noOpinion allow : String) (c : Condition Unit) : BooleanOrError :=
  match resultOf deny noOpinion allow c with
  | .true => .true
  | .error => .error
  | _ => .false

def conditionsMapVectors : List String :=
  (assignments 0 ++ assignments 1 ++ assignments 2).flatMap fun deny =>
    (assignments 0 ++ assignments 1).flatMap fun noOpinion =>
      (assignments 0 ++ assignments 1 ++ assignments 2).map fun allow =>
        let m : ConditionsMap Unit := ⟨conditionsOf "d" deny, conditionsOf "n" noOpinion, conditionsOf "a" allow⟩
        let partiallyEvaluated := m.partiallyEvaluate (resultOf deny noOpinion allow)
        let partialFields := match partiallyEvaluated with
          | .unconditional decision => [("partial", quote (decisionName decision)), ("remaining", "[]")]
          | .conditionsMap remaining => [("partial", quote "ConditionsMap"),
              ("remaining", jsonList (remaining.all.map (quote ·.id)))]
          | .union _ => [("partial", quote "Union"), ("remaining", "[]")]
        -- `evaluate` takes a function that always answers: only for assignments without `u`
        let evaluated := if (deny ++ noOpinion ++ allow).contains 'u' then "null"
          else quote (decisionName (m.evaluate (booleanOf deny noOpinion allow)))
        jsonObject ([("deny", quote deny), ("noOpinion", quote noOpinion), ("allow", quote allow)] ++
          partialFields ++ [("evaluate", evaluated)])

/-! ## Reads

On the fixture of `CedarK8s/Examples/Reads.lean`: what the authorizer decides for a read, with the model oracle
(it enumerates the tiers `a`, `b`, `restricted` and evaluates the policies on each) and with the oracle that never
answers, and `full` and `Consistent` for each object (tier) of the model. -/

def readVerbs : List String := ["list", "get", "delete"]
def readNamespaces : List String := ["dev", "prod", "kube-system"]
def readSelectors : List (Option (List String)) :=
  [none, some ["a"], some ["a", "b"], some ["b"], some ["a", "restricted"], some ["restricted"], some ["a", "b", "restricted"]]

def readAttributesGrid : List CedarK8s.Examples.Reads.Attributes :=
  readVerbs.flatMap fun verb => readNamespaces.flatMap fun ns => readSelectors.map fun tiers => ⟨verb, ns, tiers⟩

def readDecisionName (x : ConditionsAwareDecision CedarK8s.Examples.Reads.ConditionsData) : String :=
  match x with
  | .unconditional decision => decisionName decision
  | .conditionsMap _ => "ConditionsMap"
  | .union _ => "Union"

def readVectors : List String :=
  readAttributesGrid.map fun a =>
    let tierFields := CedarK8s.Examples.Reads.tiers.map fun t =>
      let d : CedarK8s.Examples.Reads.ConditionsData := ⟨a.«namespace», t⟩
      jsonObject [("tier", quote t), ("consistent", jsonBool (CedarK8s.Examples.Reads.consistent a d)),
        ("full", quote (decisionName (CedarK8s.Examples.Reads.fullOn a d)))]
    jsonObject [("verb", quote a.verb), ("namespace", quote a.«namespace»),
      ("tiers", match a.tiers with | none => "null" | some ts => jsonList (ts.map quote)),
      ("model", quote (readDecisionName (CedarK8s.Examples.Reads.issued CedarK8s.Examples.Reads.modelOracle a))),
      ("silent", quote (readDecisionName (CedarK8s.Examples.Reads.issued CedarK8s.Examples.Reads.silentOracle a))),
      ("objects", jsonList tierFields)]

def vectorSection (name : String) (vectors : List String) : String :=
  quote name ++ ": [\n" ++ ",\n".intercalate vectors ++ "\n]"

end CedarVectors

open CedarVectors in
def main : IO Unit := do
  IO.println "{"
  IO.println (vectorSection "issued" issuedVectors ++ ",")
  IO.println (vectorSection "evaluated" evaluatedVectors ++ ",")
  IO.println (vectorSection "conditionsMap" conditionsMapVectors ++ ",")
  IO.println (vectorSection "reads" readVectors)
  IO.println "}"
