# Answers to the blind reviews of the Lean stage

Reports: `REVIEW_lean_statements_1.md`, `REVIEW_lean_mutations_1.md` (round 1, on 4d4ac54).

## Round 1

| Finding | Answer |
|---|---|
| A1 `Consistent` never shown satisfiable; the toy `Consistent` is empty | Fixed, in two parts. (1) `Examples/EndToEnd.lean`: a real schema (User, Secret with three attributes, action create), three policies and a builder; 35 `#guard` checks **evaluate** Cedar's `isValidAndConsistent`, Cedar's partial evaluation, `conditionsAwareAuthorize`, `evaluateConditions`, `fullDecision` and Cedar's `isAuthorized`. `Consistent` holds on eight request pairs and fails on two mismatching ones; all four kinds of decision are issued; a forbid that errors denies in each phase while Cedar's `isAuthorized` allows; `Domain` holds on five requests. These are tests by evaluation, not kernel proofs: the kernel cannot unfold Cedar's well-founded recursion on closed terms (`decide +kernel` and `rfl` both get stuck; tried). `scripts/check-cedar-layout.py` fails if the `#guard`s disappear. (2) The hypothesis is named: the docstring of `EntityBuilder` points at `K8sAuthz.ConsistencyEstablished`, and two new request-level statements take it explicitly, `CedarEnforcementForward` and `CedarEnforcementExact` (what the API server admits is what the policies allow). |
| A2 `Domain` excludes every request with a statically erroring policy | Fixed. The clause is now `r.isFalse = false → r.hasError = true ∨ (encode r).isSome = true`; new lemma `conditionOutcome_conditionOf_exact`. Example `issues_allow_next_to_erroring_permit`, and `#guard inDomain 128 (knownObject "default" 2 true)` (a forbid that is exactly `error`). A residual with a nested error node stays outside the domain. |
| M22 survived (`description := ""`) | Fixed: statement `ConditionOfCarriesPolicy` (id, description, no evaluator, type iff encodable), proof `conditionOf_carries_policy`, example `condition_of_forbidOpenTrue`. |
| Mutation observation: `Domain` clauses only pinned by `issued_exact` | Added `issues_deny_for_unencodable_forbid` and `issues_noOpinion_for_unencodable_permit` (fail closed off the domain), and `#guard !inDomain 1 ...` (over the limit). |
| Mutation observation: final statements not exercised because of the import chain | `Examples/EndToEnd.lean` now imports only `CedarK8s/Spec`, so its 35 evaluated checks judge every mutant of the definitions independently of the proof chain; round 2 builds that module for each mutant as well as the proofs. |
| N1 a failure of Cedar's partial evaluation denies the whole request (one ill-typed permit denies everything) | Kept: fail closed, proved (`partial_evaluation_failure_is_deny`). Per-policy evaluation is a design change for the policy store (load-time validation rejects such a policy, PLAN.md T-6); recorded as a risk in the report. |
| N2 uniqueness of condition ids, per-condition size limit not modelled | Kept as load-time checks (PLAN.md 3.2); listed with the hypotheses in the report. The size limit is part of `encode = none`. |
| N3 nested error nodes over-deny | By design (user: a forbid that cannot be encoded fails closed to Deny). |
| N4, N5 | No change. N5 is answered by `Examples/EndToEnd.lean`. |

## Round 2

Reports: `REVIEW_lean_statements_2.md`, `REVIEW_lean_mutations_2.md` (on c6dd661).

| Finding | Answer |
|---|---|
| Statements 2, finding 1: `decode_encode` demands exact structural equality of the residual, which the Cedar JSON format cannot give (no type annotations), and is a structure field, not a named definition | Fixed. New definitions `SameResidualPolicy` and `CodecRoundTrip` in `Spec/Authorizer.lean`; the field is `roundTrip : CodecRoundTrip encode decode`. Proofs go through `decodeCondition_conditionOf_some` (existence of a decoded policy that means the same), `staticResult_of_same` and the new `staticConditionResult_conditionOf`. |
| Statements 2, note: no `#guard` for the failure of Cedar's partial evaluation and for an unencodable residual | See the mutation table below. |
| Mutations 2: 62 mutants, 59 killed by the proofs, 32 by the evaluated checks, 3 survive both | All three survivors answered, and the evaluated checks extended so that `Examples/EndToEnd.lean` judges more by itself. |
| S1 `residualPolicyType` changed | `#guard` on both type constants. |
| S2 an unencodable condition carries text | New conjunct of `ConditionOfCarriesPolicy` (no text, and the unencodable type), and `#guard`s. |
| S8 `cedarUnionMember` under another name | New statement `CedarUnionMemberIs` (name, authorizer, `Domain`, `full`, refinements), proof `cedarUnionMember_is`. |
| Survivors of the evaluated checks only: M4, S39, O6 (undecodable condition) | `#guard`s: an unencodable residual policy, a condition of another type, and the text of an issued condition under another type all mean `error`, in `conditionOutcome` and in `staticConditionResult`. |
| M6, S38 (failure of partial evaluation) | `policiesWithIllTyped`: `#guard` that Cedar's partial evaluation fails and that the decision is Deny. |
| M9 (erroring permit counts as satisfied) | New policy `permit-underflow`; `#guard`s at authorization time, at evaluation time and for `full`. |
| M18, S44 (non-map decision evaluated) | `#guard`s: unconditional Allow, unconditional Deny and a union fail closed. |
| M20, S37 (limit comparison) | `#guard`s at the limit exactly (3) and one below. |
| O1, O7 (false residuals kept) | `#guard` that a map of false residuals is empty. |
| O3, O8, O12, S3, S41 (fields of a condition) | `#guard`s on id, description, type, text and the absent evaluate function of issued conditions. |
| O5 (over the limit: always Deny) | `permitPolicies`: `#guard` that an allow-only map over the limit is NoOpinion. |
| M12, S47 (`interpretation`), O10 (`authorize`), S31 (`partiallyEvaluated`) | Not computable or statement-only; killed by the proofs (`cedarAuthorizer_sound`, `cedar_partialEvaluation_exact`). No evaluated check added. |
| O2, S34, S43 (behaviour-preserving, killed only by proofs) | Equivalent mutants; no change. |

## Round 3

Reports: `REVIEW_lean_statements_3.md`, `REVIEW_lean_mutations_3.md` (on 445550c).

| Finding | Answer |
|---|---|
| Statements 3: NO ACTIONABLE FINDINGS | Two docstring notes taken anyway: `Domain` now says "neither `false` nor exactly `error`", and `full` has a docstring. The other notes (unused `id`/`effect` clauses of `SameResidualPolicy`, `CedarUnionMemberIs` as a pin, unique condition ids not modelled in the shared spec, the real JSON codec) stand as recorded; the last two are in the report's hypotheses and risks. |
| Mutations 3: 60 real mutants and 2 controls; the proofs kill 57, the evaluated checks 41; no wrong authorizer survives both | One survivor of both, O27: `Adapter.reauthorize` was dead code (left from the stage 0 skeleton). Deleted. M20 and O2 (the two type constants) survive the proofs and are killed by the `#guard`s, as intended. |
| Mutations 3, note: the evaluated checks do not cover the union member, `interpretation`, `partiallyEvaluated`, `authorize` | Those are not computable (`cedarAuthorizer` is noncomputable through its classical `interpretation`) or are statements; the proofs kill each. No change. |
| Mutations 3, note: the `id`, `effect` and `isFalse` clauses of `SameResidualPolicy` are not shown necessary | `isFalse` is read by `staticResult_of_same`. `id` and `effect` are kept on purpose: a decoded policy with another effect or id is not the same policy, and the Rust decoder checks both. |

## After round 3: amendment (reviewed in round 4)

Found by the author while planning the Rust stage, not by a reviewer: see `PLAN_lean.md` section 11. The data
does not carry the verb (placeholder action, `ConditionOutcomeIndependentOfAction`), a request can be out of
scope (`OutOfScopeIsNoOpinion`), data may be unbuildable (`UnbuildableDataFailsClosed`). Round 4 reviews and
mutates this amendment: `REVIEW_lean_statements_4.md` (statements and mutation table in one report).

## Round 4

Report: `REVIEW_lean_statements_4.md` (on 6135c89).

| Finding | Answer |
|---|---|
| NO ACTIONABLE FINDINGS; 18 mutants, 16 killed by the proofs, 2 survive them | M9 (`full` where the builder says no) is an equivalent mutant: that branch is outside `Consistent`. M18 (`mentionsAction` of an `error` residual) is killed by a `#guard` only, and nothing depends on it. No change. |
| Note: if the builder answers out of scope for a real write, an unscoped `forbid` does not deny it | That is what `ConsistencyEstablished` is for; recorded as a hypothesis and as a conformance obligation of the Rust entity builder (the shapes corpus). |
