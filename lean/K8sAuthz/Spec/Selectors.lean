import K8sAuthz.Spec.Decision

/-!
# `K8sAuthz.Spec.Selectors`: the label and field selectors of a read

Go: `k8s.io/api/authorization/v1` `ResourceAttributes.FieldSelector` / `LabelSelector`
(`FieldSelectorAttributes`, `LabelSelectorAttributes`), whose `requirements` are
`metav1.FieldSelectorRequirement` and `metav1.LabelSelectorRequirement`
(`webhook.go`: `resourceAttributesFrom`, `fieldSelectorToAuthorizationAPI`,
`labelSelectorToAuthorizationAPI`). The API server returns only the objects that match every
requirement of the selectors of a `list` or `watch`; the requirements are AND'd.

This file states what the wire requirements mean for one object, and the two facts the read
decision relies on: a requirement only narrows the set of objects, so dropping one (what the webhook
client does with an operator it cannot express, and what the Cedar builder does with a field it does
not know) can only enlarge it (`SelectorsOnlyNarrow`); and an exact match on `metadata.name` is the
name of the request (Go `fields.Selector.RequiresExactMatch`, used by `requestinfo.go` to put the name
of a single-item `list` or `watch` into the request).
-/

namespace K8sAuthz

/-- Go `metav1.LabelSelectorOperator`. -/
inductive LabelSelectorOperator
  | LabelSelectorOpIn
  | LabelSelectorOpNotIn
  | LabelSelectorOpExists
  | LabelSelectorOpDoesNotExist
  deriving DecidableEq, Repr

/-- Go `metav1.FieldSelectorOperator`. -/
inductive FieldSelectorOperator
  | FieldSelectorOpIn
  | FieldSelectorOpNotIn
  | FieldSelectorOpExists
  | FieldSelectorOpDoesNotExist
  deriving DecidableEq, Repr

/-- Go `metav1.LabelSelectorRequirement`. -/
structure LabelSelectorRequirement where
  key : String
  operator : LabelSelectorOperator
  values : List String

/-- Go `metav1.FieldSelectorRequirement`. -/
structure FieldSelectorRequirement where
  key : String
  operator : FieldSelectorOperator
  values : List String

/-- A label requirement holds for the labels of an object (`labels key = none`: no such label). `NotIn` holds
for an object without the key, as in Go (`labels.Requirement.Matches`). -/
def LabelSelectorRequirement.Matches (requirement : LabelSelectorRequirement) (labels : String → Option String) : Prop :=
  match requirement.operator with
  | .LabelSelectorOpIn => ∃ value, labels requirement.key = some value ∧ value ∈ requirement.values
  | .LabelSelectorOpNotIn => ∀ value, labels requirement.key = some value → value ∉ requirement.values
  | .LabelSelectorOpExists => labels requirement.key ≠ none
  | .LabelSelectorOpDoesNotExist => labels requirement.key = none

/-- A field requirement holds for the fields of an object. A field the object does not have is the empty
string (Go `fields.Set.Get`), so `fields` is total. -/
def FieldSelectorRequirement.Matches (requirement : FieldSelectorRequirement) (fields : String → String) : Prop :=
  match requirement.operator with
  | .FieldSelectorOpIn => fields requirement.key ∈ requirement.values
  | .FieldSelectorOpNotIn => fields requirement.key ∉ requirement.values
  | .FieldSelectorOpExists => fields requirement.key ≠ ""
  | .FieldSelectorOpDoesNotExist => fields requirement.key = ""

/-- All requirements hold (they are AND'd). -/
def LabelSelectorRequirement.AllMatch (requirements : List LabelSelectorRequirement) (labels : String → Option String) : Prop :=
  ∀ requirement ∈ requirements, requirement.Matches labels

/-- All requirements hold (they are AND'd). -/
def FieldSelectorRequirement.AllMatch (requirements : List FieldSelectorRequirement) (fields : String → String) : Prop :=
  ∀ requirement ∈ requirements, requirement.Matches fields

/-- **A sub-list of the requirements only broadens**: if all requirements match, every sub-list of them matches. Go
drops a requirement the webhook client cannot express (`webhook.go:594-626`: only `In` and `NotIn` of the equality
operators, label `Gt` and `Lt` dropped), and the builder drops one the schema cannot express; the read is then judged as
the broader read, never as a narrower one. The conversion itself is not modelled, only this property of its result: this is a lemma that
the builder's dropping is safe, not a statement about what Go returns. -/
abbrev SelectorsOnlyNarrow : Prop :=
  (∀ (requirements kept : List LabelSelectorRequirement) (labels : String → Option String),
    (∀ requirement ∈ kept, requirement ∈ requirements) →
    LabelSelectorRequirement.AllMatch requirements labels → LabelSelectorRequirement.AllMatch kept labels) ∧
  (∀ (requirements kept : List FieldSelectorRequirement) (fields : String → String),
    (∀ requirement ∈ kept, requirement ∈ requirements) →
    FieldSelectorRequirement.AllMatch requirements fields → FieldSelectorRequirement.AllMatch kept fields)

/-! Not modelled: a selector that fails to parse. Go returns the requirements it could read together with the error
(`GetFieldSelector`, `GetLabelSelector`), and the webhook client sends them (`webhook.go:575-583`): fewer requirements, so a
broader selection, which `SelectorsOnlyNarrow` covers. The field operators `Exists` and `DoesNotExist` are never sent (the
client emits `In` and `NotIn` with one value, `webhook.go:594-626`); their meaning here treats an empty field as absent (a guess: no theorem depends on it, since `Matches` only enters through `AllMatch`
hypotheses). -/

/-- Go `fields.Selector.RequiresExactMatch(field)`: the value of the first requirement that is `field In [value]`. -/
def requiresExactMatch (requirements : List FieldSelectorRequirement) (field : String) : Option String :=
  match requirements with
  | [] => none
  | requirement :: rest =>
    match requirement.operator, requirement.values with
    | .FieldSelectorOpIn, [value] => if requirement.key = field then some value else requiresExactMatch rest field
    | _, _ => requiresExactMatch rest field

/-- **An exact match names the object**: if the selector requires `field = value`, every matching object has
that value. With `field = "metadata.name"` this is why a `list` or `watch` of one name carries the name
(`requestinfo.go:246-249`), and why a policy sees a known `resource.name`. -/
abbrev ExactMatchIsNamed : Prop :=
  ∀ (requirements : List FieldSelectorRequirement) (field value : String) (fields : String → String),
    requiresExactMatch requirements field = some value →
    FieldSelectorRequirement.AllMatch requirements fields → fields field = value

/-- **The selection covers the selectors** (the part of the builder's trusted gap that is about selectors): the set of
objects a builder's selection policy accepts contains every object that matches all the wire requirements. The builder
drops a requirement it cannot express and keeps the others, so what it can promise is this, for the requirements it kept
(`SelectionOfKeptRequirementsCoversAll`). `labelsOf` and `fieldsOf` read an object. -/
def SelectionCoversSelectors {Object : Type} (labelsOf : Object → String → Option String)
    (fieldsOf : Object → String → String) (labelRequirements : List LabelSelectorRequirement)
    (fieldRequirements : List FieldSelectorRequirement) (selected : Object → Prop) : Prop :=
  ∀ object, LabelSelectorRequirement.AllMatch labelRequirements (labelsOf object) →
    FieldSelectorRequirement.AllMatch fieldRequirements (fieldsOf object) → selected object

/-- **Dropping requirements keeps the selection covering**: if a selection covers the requirements the builder kept, it
covers all the requirements of the request, because each requirement only narrows (`SelectorsOnlyNarrow`). -/
abbrev SelectionOfKeptRequirementsCoversAll : Prop :=
  ∀ {Object : Type} (labelsOf : Object → String → Option String) (fieldsOf : Object → String → String)
    (labelRequirements keptLabelRequirements : List LabelSelectorRequirement)
    (fieldRequirements keptFieldRequirements : List FieldSelectorRequirement) (selected : Object → Prop),
    (∀ requirement ∈ keptLabelRequirements, requirement ∈ labelRequirements) →
    (∀ requirement ∈ keptFieldRequirements, requirement ∈ fieldRequirements) →
    SelectionCoversSelectors labelsOf fieldsOf keptLabelRequirements keptFieldRequirements selected →
    SelectionCoversSelectors labelsOf fieldsOf labelRequirements fieldRequirements selected

end K8sAuthz
