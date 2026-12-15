import K8sAuthz.Proofs.Reads
import K8sAuthz.Proofs.Enforcement
import K8sAuthz.Proofs.EvaluateDecision

/-!
# `K8sAuthz.Proofs.Audit`: every statement in `K8sAuthz/Spec` has a proof

One line per statement. A statement without a proof of exactly its type breaks the build, and
`scripts/check.sh` checks that no statement is missing from this file.
-/

namespace K8sAuthz

-- Spec/ConditionsMap.lean
example : ConditionsMap.EvaluateMemPossibleDecisions := @ConditionsMap.evaluate_mem_possibleDecisions
example : ConditionsMap.RefinesRefl := @ConditionsMap.refines_refl

-- Spec/ConditionsAwareDecision.lean
example : ConditionsAwareDecision.FailureDecisionNeAllow := @ConditionsAwareDecision.failureDecision_ne_allow
example : ConditionsAwareDecision.PossibleDecisionsOfContainsUnconditionalAllowOrDeny :=
  @ConditionsAwareDecision.possibleDecisions_of_containsUnconditionalAllowOrDeny
example : ConditionsAwareDecision.GoodBuildUnion := @ConditionsAwareDecision.good_buildUnion
example : ConditionsAwareDecision.BuildUnionOfInvalidNames := @ConditionsAwareDecision.buildUnion_of_invalidNames
example : ConditionsAwareDecision.FoldDownBuildUnion := @ConditionsAwareDecision.foldDown_buildUnion

-- Spec/Evaluate.lean
example : ConditionsMap.PartiallyEvaluateRefines := @ConditionsMap.partiallyEvaluate_refines
example : ConditionsMap.PartiallyEvaluateDecidesEarly := @ConditionsMap.partiallyEvaluate_decides_early
example : ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount :=
  ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount
example : ConditionsMap.PartiallyEvaluateBooleanOrError := @ConditionsMap.partiallyEvaluate_booleanOrError
example : ConditionsMap.PartiallyEvaluateResidual := @ConditionsMap.partiallyEvaluate_residual
example : ConditionsMap.PartiallyEvaluateKeepsErrorCountInAllowEffect :=
  @ConditionsMap.partiallyEvaluate_keeps_errorCount_in_allowEffect
example : ConditionsMap.PartiallyEvaluateBooleanOrErrorErrorCount :=
  @ConditionsMap.partiallyEvaluate_booleanOrError_errorCount
example : EffectiveResultIsEffectiveConditionEvaluationResult :=
  @effectiveResult_eq_effectiveConditionEvaluationResult
example : ConditionsMap.PartiallyEvaluatePossibleDecisions := @ConditionsMap.partiallyEvaluate_possibleDecisions
example : ConditionsMap.PartiallyEvaluateGood := @ConditionsMap.partiallyEvaluate_good
example : ConditionsMap.PartiallyEvaluateIdempotent := @ConditionsMap.partiallyEvaluate_idempotent
example : ConditionsAwareDecision.PartiallyEvaluatePossibleDecisions :=
  @ConditionsAwareDecision.partiallyEvaluate_possibleDecisions
example : ConditionsAwareDecision.PartiallyEvaluateGood := @ConditionsAwareDecision.partiallyEvaluate_good
example : ConditionsAwareDecision.PartiallyEvaluateIdempotent := @ConditionsAwareDecision.partiallyEvaluate_idempotent
example : ConditionsAwareDecision.PartiallyEvaluateBooleanOrError :=
  @ConditionsAwareDecision.partiallyEvaluate_booleanOrError

-- Spec/Authorizer.lean
example : GuardGuarded := @guard_guarded
example : GuardInert := @guard_inert
example : GuardSound := @guard_sound
example : GuardLawful := @guard_lawful
example : LawfulOfPlain := @lawful_of_plain
example : LawfulOfUnaware := @lawful_of_unaware
example : UnawareEvaluateConditions := @unaware_evaluateConditions
example : SoundOfPlain := @sound_of_plain
example : LawfulOfPlainOn := @lawful_of_plain_on
example : ConditionsMapMeansFold := @conditionsMap_means_fold
example : PlainPartialEvaluationSafe := @plain_partialEvaluationSafe
example : EffectiveResultIsInterpretation := @effectiveResult_eq_interpretation
example : EffectiveConditionEvaluationResultAgreesWithInterpretation :=
  @effectiveConditionEvaluationResult_agreesWithInterpretation
example : LawfulOfEmptyConsistent := @lawful_of_empty_consistent
example : LawfulOfIssuedOnly := @lawful_of_issued_only
example : PartialEvaluationExact := @partialEvaluation_exact
example : PartialEvaluationAllowSound := @partialEvaluation_allowSound

-- Spec/Union.lean
example : UnionEvaluateConditionsClamped := @union_evaluateConditions_clamped
example : UnionSound := @union_sound
example : UnionLawful := @union_lawful
example : UnionPartialEvaluationSafe := @union_partialEvaluationSafe
example : UnionOfPlainPartialEvaluationSafe := @unionOfPlain_partialEvaluationSafe
example : FirstNonNoOpinionNotMorePermissive := firstNonNoOpinion_notMorePermissive
example : FirstNonNoOpinionAllowSound := firstNonNoOpinion_allowSound
example : FailClosedToNoOpinionIsFailOpen := fail_closed_to_noOpinion_is_fail_open

-- Spec/Enforcement.lean
example : EnforcementForward := @enforcement_forward
example : EnforcementExact := @enforcement_exact
example : UnionEnforcementForward := @union_enforcement_forward
example : UnionEnforcementExact := @union_enforcement_exact
example : UnawareFailClosed := @unaware_fail_closed
example : UnawareAllowIsFull := @unaware_allow_is_full
example : ServedWithSelf := @servedWith_self
example : ServedWithNeedsAllowPossible := @servedWith_needs_allow_possible
example : ServedWithUnconditional := @servedWith_of_unconditional
example : ServedWithDependsOnEvaluateConditionsOnly := @servedWith_of_evaluateConditions

-- Spec/Hypotheses.lean
example : FailClosedIsDenyOfSound := @failClosedIsDeny_of_sound
example : RequestEnforcementForward := @request_enforcement_forward
example : RequestEnforcementExact := @request_enforcement_exact
example : CommittedEnforcementForward := @committed_enforcement_forward

-- Spec/Selectors.lean, Spec/Reads.lean
example : SelectorsOnlyNarrow := selectors_only_narrow
example : ExactMatchIsNamed := exactMatch_is_named
example : SelectionOfKeptRequirementsCoversAll := selectionOfKeptRequirements_coversAll
example : ReadServedIsSubset := read_served_isSubset
example : ReadServedIsSubsetOfReturned := read_served_isSubsetOfReturned
example : ReadDenyIsVisible := read_deny_isVisible
example : ReadDecisionAllowIff := readDecision_allow_iff
example : ReadDecisionNoAnswerNeverAllows := readDecision_noAnswer_neverAllows
example : ReadDecisionDenyOfForbid := readDecision_deny_of_forbid
example : ReadDecisionNoOpinionIff := readDecision_noOpinion_iff

end K8sAuthz
