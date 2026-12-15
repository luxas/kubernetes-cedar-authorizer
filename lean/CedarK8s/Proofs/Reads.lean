import CedarK8s.Spec.Reads
import CedarK8s.Proofs.Statements
import K8sAuthz.Proofs.Reads

/-! # Proofs for `CedarK8s.Spec.Reads` -/

namespace CedarK8s

open K8sAuthz

theorem write_issued_unchanged : WriteIssuedUnchanged := by
  intro configuration a h
  simp only [conditionsAwareAuthorize, conditionsAwareAuthorizeForWrite]
  cases hp : configuration.builder.toPartial a with
  | none => rfl
  | some partialInput =>
    simp only
    cases hr : Adapter.residualPolicies configuration.schema configuration.policies partialInput.1 partialInput.2 with
    | error e => rfl
    | ok rps => simp [h]

theorem read_is_unconditional : ReadIsUnconditional := by
  intro configuration a h
  unfold conditionsAwareAuthorize
  split
  · rfl
  · split
    · rfl
    · simp [h, ConditionsAwareDecision.isUnconditional]

theorem readOfUnconditional_is_itself : ReadOfUnconditionalIsItself := by
  intro configuration a decision
  simp [readOfIssued, ConditionsAwareDecision.foldDown]

theorem cedar_read_noAnswer_neverAllows : CedarReadNoAnswerNeverAllows := by
  intro configuration a m h hallow
  simp only [readOfIssued] at hallow
  have hboth := (readDecision_allow_iff _ _).mp hallow
  rcases h with h | ⟨h, hne⟩
  · exact absurd hboth.2 (by simp [h])
  · have hempty : m.denyConditions.isEmpty = false := by
      cases hd : m.denyConditions with
      | nil => exact absurd hd hne
      | cons _ _ => rfl
    simp [hempty, h] at hboth

theorem cedar_read_openForbid_isDeny : CedarReadOpenForbidIsDeny := by
  intro configuration a m hne hf
  have hempty : m.denyConditions.isEmpty = false := by
    cases hd : m.denyConditions with
    | nil => exact absurd hd hne
    | cons _ _ => rfl
  simp only [readOfIssued, hempty, Bool.false_eq_true, ite_false]
  exact readDecision_deny_of_forbid _ _ hf

theorem cedar_read_noOpenForbid_neverDenies : CedarReadNoOpenForbidNeverDenies := by
  intro configuration a m h hdeny
  simp only [readOfIssued, h, List.isEmpty_nil, ite_true] at hdeny
  unfold readDecision at hdeny
  split at hdeny
  · rename_i hne; exact hne rfl
  · split at hdeny <;> cases hdeny

theorem cedar_read_served_isSubset : CedarReadServedIsSubset := by
  intro configuration hO a hs d hc
  exact read_served_isSubset _ (cedarAuthorizer_sound configuration hO) a hs d hc

theorem cedar_read_deny_isVisible : CedarReadDenyIsVisible := by
  intro configuration hO a d hc hfull
  exact read_deny_isVisible _ (cedarAuthorizer_sound configuration hO) a d hc hfull

theorem cedar_union_read_served_isSubset : CedarUnionReadServedIsSubset := by
  intro configuration name others hO hnames hothers a hs d hc
  exact read_served_isSubset _ (cedar_union_sound configuration name others hO hnames hothers) a hs d hc

theorem cedar_read_served_isSubsetOfReturned : CedarReadServedIsSubsetOfReturned := by
  intro configuration Request Object attributesOf returns dataOf hO hE request hserved object hreturned
  exact read_served_isSubsetOfReturned (cedarAuthorizer configuration) Request Object attributesOf returns dataOf
    (cedarAuthorizer_sound configuration hO) hE request hserved object hreturned

theorem oracleSound_of_no_reads : OracleSoundOfNoReads := by
  intro configuration h a ha
  rw [h a] at ha
  cases ha

end CedarK8s
