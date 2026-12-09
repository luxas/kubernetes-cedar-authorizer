import KcaAeneas.NonVacuity
import KcaAeneas.ConditionsAwareDecision

/-!
# `KcaAeneas.Audit`: the axioms of every equivalence theorem

`scripts/audit.sh` builds this file and fails if a theorem depends on `sorryAx` or on any axiom
other than Lean's three (`propext`, `Classical.choice`, `Quot.sound`).
-/

#print axioms KcaAeneas.decisionSet_has_eq
#print axioms KcaAeneas.decisionSet_singleton_eq
#print axioms KcaAeneas.decisionSet_union_eq
#print axioms KcaAeneas.decisionSet_empty_eq
#print axioms KcaAeneas.booleanOrError_isTrue_eq
#print axioms KcaAeneas.booleanOrError_isError_eq
#print axioms KcaAeneas.booleanOrError_toConditionEvaluationResult_eq
#print axioms KcaAeneas.conditionEvaluationResult_isTrue_eq
#print axioms KcaAeneas.conditionEvaluationResult_isError_eq
#print axioms KcaAeneas.conditionEvaluationResult_isUnevaluatable_eq
#print axioms KcaAeneas.conditionsMap_possibleDecisions_eq
#print axioms KcaAeneas.conditionsMap_failureDecision_eq
#print axioms KcaAeneas.conditionsMap_wellFormed_eq
#print axioms KcaAeneas.conditionsMap_evaluate_eq
#print axioms KcaAeneas.fullDecision_eq
#print axioms KcaAeneas.conditionsMap_evaluate_eq_of_pure
#print axioms KcaAeneas.containsUnconditionalAllowOrDeny_eq
#print axioms KcaAeneas.childrenContainUnconditionalAllowOrDeny_eq
#print axioms KcaAeneas.possibleDecisions_eq
#print axioms KcaAeneas.childrenPossibleDecisions_eq
#print axioms KcaAeneas.failureDecision_eq
#print axioms KcaAeneas.foldDown_eq
#print axioms KcaAeneas.isUnconditional_eq
