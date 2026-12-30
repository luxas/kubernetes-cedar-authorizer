#!/bin/bash
# Scrub gate (plan 7.2, widened after the PR 2 review): prints the added lines of a diff that match.
# usage: scrub_gate.sh <base> <head>     (run in a checkout of the repository)
# The widened part (ids like G5 or D1, "mutation check") also matches API words such as V1 or SHA-256;
# review those hits by eye.
set -u
base=$1
head=$2
gate='\bLean\b|CedarK8s|lean_|PLAN\.md|READS_PLAN|\b[A-Z]{1,2}-[0-9]+\b|\b[MN][0-9]{1,3}\b|blind review|reviewer|Rust stage|\bstage [0-9]|task brief|builder-security|security\.md|Aeneas|KIROCREW|spike|gen_[a-z_]+\.py|inventory\.py|CASE_CHANGES|docs/(reads|reviews)'
widened='\b[A-Z]{1,2}[0-9]{1,2}\b|[Mm]utation check|[Cc]heck [0-9]'
# Lean names of the old comments (after the PR 3 review): every name that followed "Lean" in a comment of the
# source branches and is not a Rust identifier of this repository (laws, theorems, the camelCase spelling of
# functions).
lean_names='CodecRoundTrip|cedarWorld|\bConsistent\b|staticResult|conditionOutcome|ResidualCodec|residualPolicies|fullDecision|readOracle|evaluationOutcome|withAction|toConcrete|toPartial|ofConditionsMap|partiallyEvaluate|[A-Z][a-z]+(Sound|Lawful|Guarded)\b|IsDenyAt|IsNoOpinion|FailsClosed\b|ConditionOfCarriesPolicy|ConditionOutcomeIndependentOfAction|ErroringDenyConditionIsDenyAtEvaluation|ErroringForbidIsDenyAtAuthorization|OutOfScopeIsNoOpinion|PartialEvaluationFailureIsDeny|UnbuildableDataFailsClosed|partiallyEvaluateWithErrorCount|possibleDecisions|failureDecision|foldDown|isUnconditional|containsUnconditionalAllowOrDeny|wellFormed|conditionId|encodeResidualPolicy|decodeCondition|conditionsMapOfResiduals|issueFromResiduals|limitConditions|conditionsAwareAuthorize|evaluateConditions|readOfIssued|modelOracle|policyOutcome|residualPolicyType|staticConditionResult|policiesWithIllTyped|unknownObject|fullOnObject|mentionsAction|readDecision|\bconditionOf\b|toConditionEvaluationResult|K8sAuthz'
git diff -M "$base" "$head" -- . ':!Cargo.lock' ':!*openapi-core-v1.json' \
  | grep '^+' | grep -v '^+++' \
  | grep -nE "$gate|$widened|$lean_names" \
  | cut -c1-200
