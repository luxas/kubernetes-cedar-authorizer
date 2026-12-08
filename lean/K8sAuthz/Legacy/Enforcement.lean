import K8sAuthz.Legacy.ChainOfMembers

/-!
# `K8sAuthz.Legacy.Enforcement`: A-4 (enforcement per admission invocation), A-6, A-9

PLAN 3.1. `served` models the filter followed by the enforcer for a classified write: the
filter lets the request through iff `Allow ∈ PossibleDecisions`; an unconditional Allow is admitted; a
conditional decision is evaluated through the guard (`conditionsenforcer.go:90-141`).
-/

namespace K8sAuthz

variable {ConditionsMap : Type}

def served {W : World ConditionsMap} (A : Authorizer W) (a : W.Attributes) (d : W.ConditionsData) : Bool :=
  let x := A.conditionsAwareAuthorize a
  if (possibleDecisions x).has .allow = false then false
  else if isUnconditional x then foldDown x == .allow
  else (guard A).evaluateConditions x d == .allow

/-- **A-4, forward direction, from `Sound` alone**: whatever is admitted is allowed by the
reference semantics `full`. -/
theorem enforcement_forward {W : World ConditionsMap} {full : W.Attributes → W.ConditionsData → Decision} (A : Authorizer W)
    (hS : Sound full A) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (h : served A a d = true) : full a d = .allow := by
  unfold served at h
  simp only [] at h
  by_cases hp : (possibleDecisions (A.conditionsAwareAuthorize a)).has .allow = false
  · simp [hp] at h
  · rw [if_neg hp] at h
    cases hu : isUnconditional (A.conditionsAwareAuthorize a) with
    | true =>
      rw [if_pos hu] at h
      have h' : foldDown (A.conditionsAwareAuthorize a) = .allow := by simpa using h
      have hx := fold_allow h'
      apply hS.S3 a d hc
      rw [hx]; rfl
    | false =>
      rw [if_neg (by simp [hu])] at h
      have h' : (guard A).evaluateConditions (A.conditionsAwareAuthorize a) d = .allow := by simpa using h
      exact (guard_sound A hS).S3e a d hc _ hu (Steps.refl _) h'

/-- **A-4 (both directions)**, per admission invocation, for a `Lawful` authorizer (a chain of
`Lawful` members is one, `chain_lawful`): the enforcer admits iff `full a d = Allow`.
Hypotheses beyond `Lawful`: `Consistent a d` and `Domain a d`; the evaluating authorizer is the
issuing one (mirror `P_72` reload hypothesis, here: the same `A`); the enforcer is present
(mirror `P_68`); one admission invocation `(a, d)` (the committed object is the validated
one, `deletecollection` is per object, update-to-create adds the unconditional secondary
check, and later plugins can still reject: `Hypotheses.lean`). -/
theorem enforcement_exact {W : World ConditionsMap} {Domain : W.Attributes → W.ConditionsData → Prop}
    {full : W.Attributes → W.ConditionsData → Decision} (A : Authorizer W)
    (hL : Lawful Domain full A) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d) (hD : Domain a d) :
    served A a d = decide (full a d = .allow) := by
  have hg := hL.sound.S1 a
  have hwf : wellFormed (A.conditionsAwareAuthorize a) = true := good_wellFormed hg
  have hmem : (possibleDecisions (A.conditionsAwareAuthorize a)).has (full a d) = true := by
    rw [hL.L3 a d hc hD]; exact referenceSemantics_mem _ _ hwf
  unfold served
  simp only []
  by_cases hp : (possibleDecisions (A.conditionsAwareAuthorize a)).has .allow = false
  · simp only [hp, ite_true]
    have : full a d ≠ .allow := fun h => by rw [h] at hmem; rw [hmem] at hp; exact absurd hp (by decide)
    simp [this]
  · simp only [hp, ite_false]
    cases hu : isUnconditional (A.conditionsAwareAuthorize a) with
    | true =>
      cases hx : A.conditionsAwareAuthorize a with
      | unconditional d0 =>
        have h3 := hL.L3 a d hc hD
        rw [hx] at h3; simp [referenceSemantics] at h3
        simp [foldDown, h3]; cases d0 <;> rfl
      | conditionsMap _ _ _ => simp_all [isUnconditional]
      | emptyUnion => simp_all [isUnconditional]
      | unionCons _ _ _ => simp_all [isUnconditional]
    | false =>
      have hr : Refines (W.truth d) (A.conditionsAwareAuthorize a) (A.conditionsAwareAuthorize a) := Steps.refl _
      rw [guard_inert A hL a d hc hD _ hu hr, hL.L4 a d hc hD _ hu hr]
      generalize full a d = z; cases z <;> rfl

/-- A-4 for a two-member chain of `Lawful` members. -/
theorem chain_enforcement_exact {W : World ConditionsMap} {domainA domainB : W.Attributes → W.ConditionsData → Prop}
    {fA fB : W.Attributes → W.ConditionsData → Decision} (A B : Authorizer W)
    (hLA : Lawful domainA fA A) (hLB : Lawful domainB fB B) (hn : namesAreValid A B = true)
    (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d) (hDA : domainA a d) (hDB : domainB a d) :
    served (chainOfTwo A B) a d = decide (chainFull fA fB a d = .allow) :=
  enforcement_exact _ (chain_lawful A B hLA hLB hn) a d hc ⟨hDA, hDB⟩

/-- A-4 forward direction for a chain, from `Sound` members only. -/
theorem chain_enforcement_forward {W : World ConditionsMap} {fA fB : W.Attributes → W.ConditionsData → Decision}
    (A B : Authorizer W) (hSA : Sound fA A) (hSB : Sound fB B) (hn : namesAreValid A B = true)
    (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (h : served (chainOfTwo A B) a d = true) : chainFull fA fB a d = .allow :=
  enforcement_forward _ (chain_sound A B hSA hSB hn) a d hc h

/-- **A-6 `unaware_fail_closed`** (mirror P-49 via S2): a consumer that did not ask for
conditions and gets `Allow` from `authorize` was given an unconditional Allow decision, so a
conditional decision never turns into an Allow. With `Consistent`, `full = Allow`. -/
theorem unaware_fail_closed {W : World ConditionsMap} {full : W.Attributes → W.ConditionsData → Decision} (A : Authorizer W)
    (hS : Sound full A) (a : W.Attributes) (h : A.authorize a = .allow) : A.conditionsAwareAuthorize a = .unconditional .allow := by
  have h2 := (hS.S2 a).1
  rw [h] at h2
  have : foldDown (A.conditionsAwareAuthorize a) = .allow := by
    revert h2; cases foldDown (A.conditionsAwareAuthorize a) <;> decide
  exact fold_allow this

theorem unaware_allow_is_full {W : World ConditionsMap} {full : W.Attributes → W.ConditionsData → Decision} (A : Authorizer W)
    (hS : Sound full A) (a : W.Attributes) (d : W.ConditionsData) (hc : W.Consistent a d)
    (h : A.authorize a = .allow) : full a d = .allow := by
  apply hS.S3 a d hc
  rw [unaware_fail_closed A hS a h]; rfl

end K8sAuthz
