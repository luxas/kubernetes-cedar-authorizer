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

end K8sAuthz.Examples
