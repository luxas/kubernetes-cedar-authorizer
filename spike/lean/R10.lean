/-
R-10 (PLAN stage 1): Lean TPE (cedar-spec #1015) residuals of the five KEP-style policies, printed by
a type-erased, association-normalised printer in the same grammar as `spike::audit::canon` (Rust,
over `Policy::to_json`). Regenerate the golden file with:
  cd lean && lake env lean ../spike/lean/R10.lean > ../spike/lean/R10.out
The Rust test `r10_lean_and_rust_residuals_agree` compares R10.out with the Rust output.
-/
import Cedar.TPE
import Cedar.Spec
import Cedar.Validation
open Cedar.Spec Cedar.TPE Cedar.Validation Cedar.Data

def ActionEntityType : EntityType := ⟨"Action", []⟩
def UserEntityType : EntityType := ⟨"User", []⟩
def ResourceEntityType : EntityType := ⟨"Res", []⟩

def objectMetaType : CedarType := .record (Map.make [
  ("name", .optional .string),
  ("labels", .optional (.record (Map.make [("owner", .optional .string)]))),
  ("finalizers", .optional (.set .string))])
def objectType : CedarType := .record (Map.make [
  ("metadata", .optional objectMetaType),
  ("spec", .optional (.record (Map.make [("nodeName", .optional .string), ("replicas", .optional .int)])))])

def schema : Schema :=
  ⟨Map.make [
    (ActionEntityType, .standard ⟨default, default, default⟩),
    (UserEntityType, .standard ⟨default, Map.make [("name", .required .string), ("nodeName", .required .string)], default⟩),
    (ResourceEntityType, .standard ⟨default, Map.make [("name", .optional .string), ("request", .optional objectType), ("stored", .optional objectType)], default⟩)],
   Map.make [(⟨ActionEntityType, "Create"⟩, ⟨Set.singleton UserEntityType, Set.singleton ResourceEntityType, default, default⟩),
             (⟨ActionEntityType, "Update"⟩, ⟨Set.singleton UserEntityType, Set.singleton ResourceEntityType, default, default⟩)]⟩

-- expression helpers
def resource : Expr := .var .resource
def getAttribute (e : Expr) (a : String) : Expr := .getAttr e a
def path (xs : List String) : Expr := xs.foldl getAttribute resource
def hasAttribute (e : Expr) (a : String) : Expr := .hasAttr e a
-- left-nested, like the Cedar text parser used on the Rust side (association matters for the
-- short-circuit simplifications of TPE: `(A && false) && error` does not fold, `A && (false && error)` does)
def conjunction : List Expr → Expr
  | [] => .lit (.bool true)
  | e :: es => es.foldl (fun acc x => .and acc x) e
def stringLiteral (s : String) : Expr := .lit (.string s)
def principalAttribute (a : String) : Expr := .getAttr (.var .principal) a

def ownerPolicy : Policy := ⟨"owner", .permit, .principalScope .any,
  .actionInAny [⟨ActionEntityType, "Create"⟩, ⟨ActionEntityType, "Update"⟩], .resourceScope .any,
  [⟨.when, conjunction [hasAttribute resource "request", hasAttribute (path ["request"]) "metadata", hasAttribute (path ["request", "metadata"]) "labels",
                 hasAttribute (path ["request", "metadata", "labels"]) "owner",
                 .binaryApp .eq (path ["request", "metadata", "labels", "owner"]) (principalAttribute "name")]⟩]⟩
def unchangedPolicy : Policy := ⟨"unchanged", .forbid, .principalScope .any, .actionScope (.eq ⟨ActionEntityType, "Update"⟩), .resourceScope .any,
  [⟨.when, conjunction [hasAttribute resource "stored", hasAttribute (path ["stored"]) "spec", hasAttribute (path ["stored", "spec"]) "nodeName",
                 hasAttribute resource "request", hasAttribute (path ["request"]) "spec", hasAttribute (path ["request", "spec"]) "nodeName",
                 .unaryApp .not (.binaryApp .eq (path ["stored", "spec", "nodeName"]) (path ["request", "spec", "nodeName"]))]⟩]⟩
def prefixPolicy : Policy := ⟨"prefix", .permit, .principalScope .any, .actionScope (.eq ⟨ActionEntityType, "Create"⟩), .resourceScope .any,
  [⟨.when, conjunction [hasAttribute resource "name",
                 .unaryApp (.like [.justChar 's', .justChar 'a', .justChar 'f', .justChar 'e', .justChar '-', .star]) (path ["name"])]⟩]⟩
def finalizerPolicy : Policy := ⟨"finalizer", .forbid, .principalScope .any, .actionScope .any, .resourceScope .any,
  [⟨.when, conjunction [hasAttribute resource "request", hasAttribute (path ["request"]) "metadata", hasAttribute (path ["request", "metadata"]) "finalizers",
                 .binaryApp .contains (path ["request", "metadata", "finalizers"]) (stringLiteral "protected")]⟩]⟩
def nodeBoundPolicy : Policy := ⟨"nodebound", .permit, .principalScope .any, .actionScope (.eq ⟨ActionEntityType, "Update"⟩), .resourceScope .any,
  [⟨.when, conjunction [hasAttribute resource "stored", hasAttribute (path ["stored"]) "spec", hasAttribute (path ["stored", "spec"]) "nodeName",
                 .binaryApp .eq (path ["stored", "spec", "nodeName"]) (principalAttribute "nodeName")]⟩]⟩

def policies : List Policy := [ownerPolicy, unchangedPolicy, prefixPolicy, finalizerPolicy, nodeBoundPolicy]

def alice : EntityUID := ⟨UserEntityType, "alice"⟩
def resourceUid : EntityUID := ⟨ResourceEntityType, "r1"⟩
def partialRequest (act : String) : PartialRequest :=
  { principal := ⟨UserEntityType, some "alice"⟩, action := ⟨ActionEntityType, act⟩, resource := ⟨ResourceEntityType, some "r1"⟩, context := some Map.empty }
def aliceData : PartialEntityData := ⟨some (Map.make [("name", .value (.prim (.string "alice"))), ("nodeName", .value (.prim (.string "n1")))]), some Set.empty, some Map.empty⟩
def makeResourceData (attrs : List (String × AttrState)) : PartialEntityData := ⟨some (Map.make attrs), some Set.empty, some Map.empty⟩
def partialEntities (r : PartialEntityData) : PartialEntities := Map.make [(alice, aliceData), (resourceUid, r)]
def stringValue (s : String) : AttrState := .value (.prim (.string s))

-- printer: same grammar as spike::audit::canon
mutual
partial def canonVal : Value → String
  | .prim (.bool b) => toString b
  | .prim (.int i) => toString i
  | .prim (.string x) => "\"" ++ x ++ "\""
  | .prim (.entityUID u) => u.ty.id ++ "::\"" ++ u.eid ++ "\""
  | .set s => "(set " ++ " ".intercalate (s.elts.map canonVal) ++ ")"
  | .record _ => "?record"
  | .ext _ => "?ext"
partial def flat (isAnd : Bool) : Residual → List String
  | e@(.and a b _) => if isAnd then flat isAnd a ++ flat isAnd b else [canon e]
  | e@(.or a b _) => if isAnd then [canon e] else flat isAnd a ++ flat isAnd b
  | e => [canon e]
partial def canon : Residual → String
  | .val v _ => canonVal v
  | .var v _ => match v with | .principal => "principal" | .resource => "resource" | .action => "action" | .context => "context"
  | .ite c t e _ => "(if " ++ canon c ++ " " ++ canon t ++ " " ++ canon e ++ ")"
  | .and a b _ => "(and " ++ " ".intercalate (flat true a ++ flat true b) ++ ")"
  | .or a b _ => "(or " ++ " ".intercalate (flat false a ++ flat false b) ++ ")"
  | .unaryApp .not e _ => "(! " ++ canon e ++ ")"
  | .unaryApp (.like p) e _ =>
      "(like " ++ canon e ++ " \"" ++ String.join (p.map fun x => match x with | .star => "*" | .justChar c => c.toString) ++ "\")"
  | .unaryApp _ e _ => "(?unary " ++ canon e ++ ")"
  | .binaryApp op a b _ =>
      let o := match op with
        | .eq => "==" | .mem => "in" | .contains => "contains" | .containsAny => "containsAny"
        | .less => "<" | .lessEq => "<=" | .add => "+" | .sub => "-" | .mul => "*" | _ => "?binop"
      "(" ++ o ++ " " ++ canon a ++ " " ++ canon b ++ ")"
  | .getAttr e a _ => "(. " ++ canon e ++ " " ++ a ++ ")"
  | .hasAttr e a _ => "(has " ++ canon e ++ " " ++ a ++ ")"
  | .extHasAttr _ _ _ _ => "?extHas"
  | .set ls _ => "(set " ++ " ".intercalate (ls.map canon) ++ ")"
  | .record _ _ => "?record"
  | .call _ _ _ => "?call"
  | .error _ => "error"
end

def scenarios : List (String × String × PartialEntityData) := [
  ("create", "Create", makeResourceData [("name", .unknown), ("request", .present), ("stored", .absent)]),
  ("update", "Update", makeResourceData [("name", stringValue "settings"), ("request", .present), ("stored", .unknown)]),
  ("update-partial", "Update", makeResourceData [("name", stringValue "settings"),
      ("request", .partialRecord (Map.make [("metadata", .present), ("spec", .partialRecord (Map.make [("nodeName", .present)]))])),
      ("stored", .partialRecord (Map.make [("metadata", .unknown),
          ("spec", .partialRecord (Map.make [("nodeName", stringValue "n1"), ("replicas", .unknown)]))]))]),
  ("delete-like", "Update", makeResourceData [("name", stringValue "settings"), ("request", .absent), ("stored", .present)])]

#eval do
  for (sn, act, r) in scenarios do
    for p in policies do
      match evaluatePolicy schema p (partialRequest act) (partialEntities r) with
      | .ok x => IO.println s!"{sn}|{p.id}|{canon x}"
      | .error e => IO.println s!"{sn}|{p.id}|LEAN-ERROR {(toString (repr e)).take 100}"
