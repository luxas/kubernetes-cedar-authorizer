import CedarK8s.Proofs.Statements

/-!
# `CedarK8s.Proofs.Audit`: every statement in `CedarK8s/Spec` has a proof

One line per statement. A statement without a proof of exactly its type breaks the build, and
`scripts/check.sh` checks that no statement is missing from this file.
-/

namespace CedarK8s

-- Spec/Authorizer.lean
example : ConditionOfCarriesPolicy := conditionOf_carries_policy
example : FullNotMorePermissiveThanIsAuthorized := fullDecision_le_isAuthorized
example : FullEqIsAuthorizedWithoutErroringForbid := fullDecision_eq_isAuthorized_of_no_erroring_forbid
example : CedarAuthorizerSound := cedarAuthorizer_sound
example : CedarAuthorizerLawful := cedarAuthorizer_lawful
example : CedarAuthorizerGuarded := cedarAuthorizer_guarded
example : StaticConditionResultAgrees := staticConditionResult_agrees
example : CedarSelfEvaluationAgrees := cedar_selfEvaluationAgrees
example : CedarPartialEvaluationSafe := cedarPartialEvaluationSafe
example : CedarPartialEvaluationExact := cedar_partialEvaluation_exact
example : CedarPartialEvaluationAllowSound := cedar_partialEvaluation_allowSound
example : ErroringForbidIsDenyAtAuthorization := erroring_forbid_is_deny_at_authorization
example : ErroringDenyConditionIsDenyAtEvaluation := erroring_deny_condition_is_deny_at_evaluation
example : PartialEvaluationFailureIsDeny := partial_evaluation_failure_is_deny
example : OutOfScopeIsNoOpinion := out_of_scope_is_noOpinion
example : UnbuildableDataFailsClosed := unbuildable_data_fails_closed
example : ConditionOutcomeIndependentOfAction := conditionOutcome_independent_of_action
example : CedarEnforcementForward := cedar_enforcement_forward
example : CedarEnforcementExact := cedar_enforcement_exact
example : CedarUnionMemberIs := cedarUnionMember_is
example : CedarUnionSound := cedar_union_sound
example : CedarUnionLawful := cedar_union_lawful

end CedarK8s
