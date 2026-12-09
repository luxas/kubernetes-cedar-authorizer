import K8sAuthz.Proofs.Reads
import K8sAuthz.Proofs.Authorizer

/-!
# `K8sAuthz.Examples.Reads`: the statements about reads have instances

A toy read world. The data is the tier of one object the read may return (`0` allowed, `1` no opinion, `2`
forbidden); the attributes are the selector of the read. `ReadServedIsSubset` and `ReadDenyIsVisible` are
shown on it, and a counter-example shows what the `Sound` premise is for.
-/

namespace K8sAuthz.Examples

open K8sAuthz

/-- What a read selects: only tier 0, tiers 0 and 1, every tier. -/
inductive ReadSelector
  | onlyAllowed
  | allowedAndNeutral
  | everything
  deriving DecidableEq, Repr

/-- One object the read may return has a tier; it is returned only if the selector matches its tier. -/
abbrev readWorld : World where
  Attributes := ReadSelector
  ConditionsData := Nat
  Consistent a d := d ≤ 2 ∧ match a with
    | .onlyAllowed => d = 0
    | .allowedAndNeutral => d ≤ 1
    | .everything => True

/-- The reference: tier 0 is allowed, tier 1 gets no opinion, tier 2 is denied. -/
def readFull : readWorld.Attributes → readWorld.ConditionsData → Decision
  | _, 0 => .allow
  | _, 1 => .noOpinion
  | _, _ => .deny

/-- The exact answer to each selector: Allow only if every selected tier is allowed; Deny if a denied tier is selected. -/
def readAuthorizer : Authorizer readWorld :=
  unaware fun
    | .onlyAllowed => .allow
    | .allowedAndNeutral => .noOpinion
    | .everything => .deny

theorem readAuthorizer_sound :
    Sound readFull (plainRefinements readAuthorizer) readAuthorizer := by
  refine sound_of_plain readFull readAuthorizer ?_ ?_ ?_ ?_ ?_ ?_ ?_ ?_
  · intro a; cases a <;> decide
  · intro a inner; cases a <;> simp [readAuthorizer, unaware]
  · intro _ d; rfl
  · intro a d decision hc h m hm; cases hm
  · intro a; cases a <;> decide
  · intro a d decision hc h
    obtain ⟨hd, hc⟩ := hc
    cases a <;> simp only [readAuthorizer, unaware, ConditionsAwareDecision.unconditional.injEq] at h <;> subst h <;>
      rcases d with _ | _ | _ | n <;> simp_all [readFull, Decision.rank]
  · intro a d m hc h; cases a <;> simp [readAuthorizer, unaware] at h
  · intro a d m f refined hc h; cases a <;> simp [readAuthorizer, unaware] at h

/-- `ReadServedIsSubset` on a read that is served: `onlyAllowed` selects only objects that `readFull` allows. -/
example : readFull .onlyAllowed 0 = .allow :=
  read_served_isSubset readAuthorizer readAuthorizer_sound .onlyAllowed (by decide) 0 ⟨by decide, rfl⟩

/-- Non-vacuous: the read of `onlyAllowed` is served, the read of `everything` is not. -/
example : servedRead readAuthorizer .onlyAllowed = true ∧ servedRead readAuthorizer .everything = false := by decide

/-- `ReadDenyIsVisible`: a selector that can return the forbidden tier is denied. -/
example : readAuthorizer.authorize .everything = .deny :=
  read_deny_isVisible readAuthorizer readAuthorizer_sound .everything 2 ⟨by decide, trivial⟩ rfl

/-- **The `Sound` premise is needed**: an authorizer that allows every read is not sound, and the conclusion of
`ReadServedIsSubset` fails for it: it serves `everything`, and `readFull` denies the object of tier 2. -/
def allowEverything : Authorizer readWorld := unaware fun _ => .allow

example : servedRead allowEverything .everything = true ∧ readFull .everything 2 ≠ .allow := by
  constructor <;> decide

example : ¬ Sound readFull (plainRefinements allowEverything) allowEverything := fun h =>
  absurd (read_served_isSubset allowEverything h .everything (by decide) 2 ⟨by decide, trivial⟩) (by decide)

/-- The read decision of the table, on the two answers. -/
example : readDecision .holds .holds = .allow ∧ readDecision .holds .fails = .noOpinion ∧
    readDecision .fails .holds = .deny ∧ readDecision .noAnswer .holds = .deny ∧
    readDecision .holds .noAnswer = .noOpinion := by decide

/-- A selector with one `In` requirement on `metadata.name` names the object. -/
example : requiresExactMatch [⟨"metadata.name", .FieldSelectorOpIn, ["web"]⟩] "metadata.name" = some "web" := by decide

example (fields : String → String)
    (h : FieldSelectorRequirement.AllMatch [⟨"metadata.name", .FieldSelectorOpIn, ["web"]⟩] fields) :
    fields "metadata.name" = "web" :=
  exactMatch_is_named _ _ _ _ (by decide) h

/-- A `NotIn` label requirement matches an object that has no such label. -/
example : (LabelSelectorRequirement.mk "tier" .LabelSelectorOpNotIn ["secret"]).Matches (fun _ => none) := by
  intro value h; cases h

/-! ## Every operator of Go's matching, on present and absent keys -/

private def labelsWith : String → Option String := fun key => if key = "tier" then some "a" else none
private def noLabels : String → Option String := fun _ => none
private def label (operator : LabelSelectorOperator) (values : List String) : LabelSelectorRequirement := ⟨"tier", operator, values⟩

-- In: needs the key and a listed value
example : (label .LabelSelectorOpIn ["a", "b"]).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
example : ¬ (label .LabelSelectorOpIn ["b"]).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
example : ¬ (label .LabelSelectorOpIn ["a"]).Matches noLabels := by simp [LabelSelectorRequirement.Matches, label, noLabels]
-- NotIn: a missing key matches, a listed value does not
example : (label .LabelSelectorOpNotIn ["a"]).Matches noLabels := by simp [LabelSelectorRequirement.Matches, label, noLabels]
example : ¬ (label .LabelSelectorOpNotIn ["a"]).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
example : (label .LabelSelectorOpNotIn ["b"]).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
-- Exists, DoesNotExist
example : (label .LabelSelectorOpExists []).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
example : ¬ (label .LabelSelectorOpExists []).Matches noLabels := by simp [LabelSelectorRequirement.Matches, label, noLabels]
example : (label .LabelSelectorOpDoesNotExist []).Matches noLabels := by simp [LabelSelectorRequirement.Matches, label, noLabels]
example : ¬ (label .LabelSelectorOpDoesNotExist []).Matches labelsWith := by simp [LabelSelectorRequirement.Matches, label, labelsWith]
-- fields: an absent field is the empty string
private def fieldsWith : String → String := fun key => if key = "metadata.name" then "web" else ""
private def field (operator : FieldSelectorOperator) (values : List String) : FieldSelectorRequirement := ⟨"metadata.name", operator, values⟩
example : (field .FieldSelectorOpIn ["web"]).Matches fieldsWith := by simp [FieldSelectorRequirement.Matches, field, fieldsWith]
example : ¬ (field .FieldSelectorOpIn ["db"]).Matches fieldsWith := by simp [FieldSelectorRequirement.Matches, field, fieldsWith]
example : (field .FieldSelectorOpNotIn ["db"]).Matches fieldsWith := by simp [FieldSelectorRequirement.Matches, field, fieldsWith]
example : ¬ (field .FieldSelectorOpNotIn ["web"]).Matches fieldsWith := by simp [FieldSelectorRequirement.Matches, field, fieldsWith]
example : (field .FieldSelectorOpIn [""]).Matches (fun _ => "") := by simp [FieldSelectorRequirement.Matches, field]
example : ¬ (field .FieldSelectorOpNotIn [""]).Matches (fun _ => "") := by simp [FieldSelectorRequirement.Matches, field]
example : (field .FieldSelectorOpDoesNotExist []).Matches (fun _ => "") := by simp [FieldSelectorRequirement.Matches, field]
example : ¬ (field .FieldSelectorOpDoesNotExist []).Matches fieldsWith := by simp [FieldSelectorRequirement.Matches, field, fieldsWith]

/-! ## The hypotheses of reads have instances -/

/-- The objects the server returns for a selector are the tiers it selects. -/
def readReturns : ReadSelector → Nat → Prop
  | .onlyAllowed, o => o = 0
  | .allowedAndNeutral, o => o ≤ 1
  | .everything, o => o ≤ 2

/-- `ReadConsistencyEstablished` for the toy world: every object returned is a consistent witness. -/
theorem readWorld_readConsistencyEstablished :
    ReadConsistencyEstablished readWorld ReadSelector Nat id readReturns (fun _ o => o) := by
  intro selector object h
  cases selector
  · have h0 : object = 0 := h
    subst h0
    exact ⟨by decide, rfl⟩
  · exact ⟨Nat.le_trans (show object ≤ 1 from h) (by decide), show object ≤ 1 from h⟩
  · exact ⟨show object ≤ 2 from h, trivial⟩

/-- `SelectionCoversSelectors` for a selection: the objects are the value of the `tier` label; the selector is `tier In [a]`;
the selection accepts exactly `a`. -/
example : SelectionCoversSelectors (Object := Option String) (fun o key => if key = "tier" then o else none) (fun _ _ => "")
    [⟨"tier", .LabelSelectorOpIn, ["a"]⟩] [] (fun o => o = some "a") := by
  intro o hl _
  obtain ⟨v, hv, hm⟩ := hl ⟨"tier", .LabelSelectorOpIn, ["a"]⟩ (by simp)
  simp at hv hm
  rw [hv, hm]

/-- And dropping the requirement the selection was built for keeps it covering (`SelectionOfKeptRequirementsCoversAll`). -/
example : SelectionCoversSelectors (Object := Option String) (fun o key => if key = "tier" then o else none) (fun _ _ => "")
    [⟨"tier", .LabelSelectorOpIn, ["a"]⟩, ⟨"tier", .LabelSelectorOpExists, []⟩] [] (fun o => o = some "a") :=
  selectionOfKeptRequirements_coversAll _ _ _ [⟨"tier", .LabelSelectorOpIn, ["a"]⟩] _ [] _ (by simp) (by simp)
    (by
      intro o hl _
      obtain ⟨v, hv, hm⟩ := hl ⟨"tier", .LabelSelectorOpIn, ["a"]⟩ (by simp)
      simp at hv hm
      rw [hv, hm])

end K8sAuthz.Examples
