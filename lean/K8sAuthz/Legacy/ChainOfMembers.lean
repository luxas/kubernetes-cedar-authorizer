import K8sAuthz.Legacy.Chain

/-!
# `K8sAuthz.Legacy.ChainOfMembers`: n-member chains by induction (A-1)

`chainOfMembers` composes members as nested two-member unions, innermost last (a union authorizer can
itself be a member of another union, as in Go). The flat n-member union is not mechanised:
names are then compared pairwise across all members, here only against the inner chain's
fixed name; see docs/properties.md.
-/

namespace K8sAuthz

variable {ConditionsMap : Type}

/-- A member together with its domain, reference semantics and lawfulness proof. -/
structure Member (W : World ConditionsMap) where
  authorizer : Authorizer W
  Domain : W.Attributes → W.ConditionsData → Prop
  full : W.Attributes → W.ConditionsData → Decision
  lawful : Lawful Domain full authorizer

/-- The empty chain: always `NoOpinion`. -/
def emptyAuthorizer (W : World ConditionsMap) : Authorizer W where
  name := "chain"
  authorize _ := .noOpinion
  conditionsAwareAuthorize _ := .unconditional .noOpinion
  evaluateConditions x _ := failureDecision x

theorem emptyAuthorizer_lawful (W : World ConditionsMap) :
    Lawful (fun _ _ => True) (fun _ _ => Decision.noOpinion) (emptyAuthorizer W) where
  sound := by
    refine ⟨fun _ => rfl, fun _ => ⟨Nat.le_refl _, fun h => by simp [emptyAuthorizer, foldDown] at h⟩, ?_, ?_, ?_, ?_⟩
    · intro a d _ h; simp [emptyAuthorizer, referenceSemantics] at h
    · intro a d _ x hx hr; exact absurd (steps_unconditional hr ▸ hx) (by simp [isUnconditional])
    · intro a d _ h; exact absurd h (by decide)
    · intro a d _ x hx hr; exact absurd (steps_unconditional hr ▸ hx) (by simp [isUnconditional])
  L2 _ _ _ _ := rfl
  L3 _ _ _ _ := rfl
  L4 a d _ _ x hx hr := by
    have := steps_unconditional hr
    subst this; simp [isUnconditional] at hx

/-- Nested chain of members. -/
def chainOfMembers {W : World ConditionsMap} : List (Member W) → Authorizer W
  | [] => emptyAuthorizer W
  | m :: rest => chainOfTwo m.authorizer (chainOfMembers rest)

def chainOfMembersDomain {W : World ConditionsMap} : List (Member W) → W.Attributes → W.ConditionsData → Prop
  | [] => fun _ _ => True
  | m :: rest => fun a d => m.Domain a d ∧ chainOfMembersDomain rest a d

def chainOfMembersFull {W : World ConditionsMap} : List (Member W) → W.Attributes → W.ConditionsData → Decision
  | [] => fun _ _ => .noOpinion
  | m :: rest => chainFull m.full (chainOfMembersFull rest)

/-- Names of the members: non-empty and different from the fixed name of the inner chain. -/
def MemberNamesAreValid {W : World ConditionsMap} (ms : List (Member W)) : Prop :=
  ∀ m ∈ ms, m.authorizer.name ≠ "" ∧ m.authorizer.name ≠ "chain"

theorem chainOfMembers_name {W : World ConditionsMap} (ms : List (Member W)) : (chainOfMembers ms).name = "chain" := by
  cases ms <;> rfl

theorem namesAreValid_chainOfMembers {W : World ConditionsMap} (m : Member W) (rest : List (Member W))
    (h : m.authorizer.name ≠ "" ∧ m.authorizer.name ≠ "chain") : namesAreValid m.authorizer (chainOfMembers rest) = true := by
  simp [namesAreValid, chainOfMembers_name, h.1, h.2]

/-- **A-1 (n members, by induction)**: a chain of `Lawful` members with valid names is
`Lawful`, with `full = firstNonNoOpinion (members.map full)` on the conjunction of the domains. -/
theorem chainOfMembers_lawful {W : World ConditionsMap} (ms : List (Member W)) (h : MemberNamesAreValid ms) :
    Lawful (chainOfMembersDomain ms) (chainOfMembersFull ms) (chainOfMembers ms) := by
  induction ms with
  | nil => exact emptyAuthorizer_lawful W
  | cons m rest ih =>
    have hn := namesAreValid_chainOfMembers m rest (h m (by simp))
    exact chain_lawful m.authorizer (chainOfMembers rest) m.lawful (ih (fun x hx => h x (by simp [hx]))) hn

end K8sAuthz
