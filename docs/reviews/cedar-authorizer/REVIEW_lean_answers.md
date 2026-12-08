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
