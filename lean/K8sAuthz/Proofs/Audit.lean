import K8sAuthz.Proofs.Authorizer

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
example : ConditionsAwareDecision.FoldDownBuildUnion := @ConditionsAwareDecision.foldDown_buildUnion

-- Spec/Evaluate.lean
example : ConditionsMap.PartiallyEvaluateRefines := @ConditionsMap.partiallyEvaluate_refines
example : ConditionsMap.PartiallyEvaluateDecidesEarly := @ConditionsMap.partiallyEvaluate_decides_early
example : ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount :=
  ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount
example : ConditionsMap.PartiallyEvaluateBooleanOrError := @ConditionsMap.partiallyEvaluate_booleanOrError

-- Spec/Authorizer.lean
example : GuardGuarded := @guard_guarded
example : GuardInert := @guard_inert
example : GuardSound := @guard_sound
example : GuardLawful := @guard_lawful
example : LawfulOfPlain := @lawful_of_plain
example : ConditionsMapMeansFold := @conditionsMap_means_fold
example : PlainPartialEvaluationSafe := @plain_partialEvaluationSafe
example : EffectiveResultIsInterpretation := @effectiveResult_eq_interpretation
example : LawfulOfEmptyConsistent := @lawful_of_empty_consistent

end K8sAuthz
