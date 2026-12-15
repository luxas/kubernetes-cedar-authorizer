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
# Lean names of the old comments (after the PR 3 review): laws, definitions and the Lean spelling of functions.
lean_names='CodecRoundTrip|cedarWorld|\bConsistent\b|staticResult|conditionOutcome|ResidualCodec|residualPolicies|fullDecision|readOracle|evaluationOutcome|withAction|toConcrete|toPartial|ofConditionsMap|partiallyEvaluate|[A-Z][a-z]+(Sound|Lawful|Guarded)\b|IsDenyAt|IsNoOpinion|FailsClosed\b'
git diff -M "$base" "$head" -- . ':!Cargo.lock' ':!*openapi-core-v1.json' \
  | grep '^+' | grep -v '^+++' \
  | grep -nE "$gate|$widened|$lean_names" \
  | cut -c1-200
