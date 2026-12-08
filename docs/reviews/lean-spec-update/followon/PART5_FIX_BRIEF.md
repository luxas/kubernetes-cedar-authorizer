# Brief: answer the blind review of the new spec statements (part 5 fix round)

Continuation of your earlier work on this spec. Same rules as your first brief
(`PART4A_BRIEF_RECIPE.md`): statements are `abbrev Name : Prop` under `lean/K8sAuthz/Spec/` with
the doc comment ending `Proof: \`name\`.`, proofs under `Proofs/`, one line each in
`Proofs/Audit.lean` and `lean/scripts/Axioms.lean` (also for every new `Examples` theorem), no
`sorry`/axiom/`native_decide`, exact names, `scripts/check.sh` green at every commit with the
regenerated `docs/status.md` committed, commit messages via `git commit -F` with the trailer
`Co-authored-by: Claude <noreply@anthropic.com>`, never push. **Existing statements and
definitions under `Spec/` must not change** (other work builds on them); you only add, and you may
fix doc comments. Do not edit `scripts/check.sh` (someone else changes it in parallel), `lean/mirror`,
`lean/CedarK8s`, `crates/`, `lean/K8sAuthz/Bridge*.lean`.

Worktree `/local/home/luxask/code/wt/kca-2-union-recipe`, branch `wip-recipe`, reset to the tip of
`2-lean-union-proofs` (`0c50abd`). Rebuild first.

## The findings to answer

A blind reviewer showed definitions of the spec that no statement pins down: after a one-line
change of the definition and at most a few lines of proof repair, every statement and example
still compiles. Its scratch directory is `/home/luxask/.kiro/crew/scratch/c320b947/rv`: mutated
copies `mw_<id>` (each a copy of `lean/K8sAuthz/{Spec,Proofs,Examples}` that builds with its own
`lakefile.toml` in about 10 s; `mw_<id>r` is the repaired version), the edits in `tools/defs.py`,
`tools/defs2.py`, and a file of instances and counterexamples that compiles:
`nv/K8sAuthz/Examples/NV2.lean`. Read only; copy what you use.

For each item: add what is asked, then **show it pins the definition**: apply the reviewer's
mutation to a scratch copy of your tree and confirm a new statement or example fails (by a broken
proof whose statement is false, or a failing `decide`). Record the result per item in your report.

1. **Residual of map partial evaluation** (mutations M3, R1-R5, RALL: keep conditions that are
   false). Add a statement in `Spec/Evaluate.lean` that the residual is exactly what it should be:
   when `ConditionsMap.partiallyEvaluate f m` is a `.conditionsMap remaining`, then either
   (Deny effect undecided) `remaining = ⟨m.denyConditions.filter unevaluatable, m.noOpinionConditions,
   m.allowConditions⟩`, or (NoOpinion effect) `⟨[], m.noOpinionConditions.filter unevaluatable,
   m.allowConditions⟩` with every Deny condition false, or (Allow effect)
   `⟨[], [], m.allowConditions.filter (unevaluatable or error)⟩` with every Deny and NoOpinion
   condition false. Choose the cleanest exact form; it must fail under each of M3, R1-R5, RALL and
   M1 (M1: the Allow residual drops errored conditions, user decision F-9).
2. **Error count in the Allow effect** (F-9: errored Allow conditions are kept so the final error
   output is the same as full evaluation): a statement that for a function that agrees with
   `evaluateConditionFn`, when every Deny and NoOpinion condition is false under it,
   `errorCountAfterPartialEvaluation f evaluateConditionFn m = m.evaluateErrorCount evaluateConditionFn`.
   Check it is true (prove it); it must fail under M1. If it is false, find the true form and say so.
3. **Invalid names fail closed** (mutation B1: an invalid union becomes NoOpinion): statement in
   `Spec/ConditionsAwareDecision.lean`: `namesAreValid (inner.map (·.1)) = false →
   buildUnion inner = .unconditional (union inner).failureDecision`.
4. **The unaware authorizer evaluates to Deny** (mutations U1, U2): statement that
   `(unaware authorize).evaluateConditions x d = .deny` for every `x`, `d` (Go `AuthorizerFunc`).
5. **`servedWith` reads the issuer's decision** (mutation S3, and S1/S8 caught only by one
   counterexample): statements that (a) when the issued decision is unconditional, `servedWith
   issuer evaluator a d` does not depend on the evaluator (equals `served issuer a d`), and (b)
   `servedWith` depends on the evaluator only through `evaluateConditions` (two evaluators with
   equal `evaluateConditions` give equal `servedWith`).
6. **Counterexamples for premises** (from `NV2.lean`, adapt names to the repository's style): in
   `Examples/Counterexamples.lean`, `ConsistencyEstablished` cannot be dropped from
   `RequestEnforcementForward`; `CommittedIsValidated` cannot be dropped from
   `CommittedEnforcementForward`; `Domain` cannot be dropped from `RequestEnforcementExact`;
   `SelfEvaluationAgrees` cannot be dropped from `SoundOfPlain`; and the evaluator's
   `evaluateConditions` matters: a counterexample with the same `conditionsAwareAuthorize` and a
   different `evaluateConditions` (the existing `request_enforcement_forward_needs_evaluatorIsIssuer`
   differs in both). Do **not** change the definition `EvaluatorIsIssuer`; add one sentence to its
   doc comment that the theorems use only its second conjunct.
7. **Instances** in `Examples/NonVacuity.lean` (from `NV2.lean`): `request_enforcement_forward`,
   `request_enforcement_exact` (with a `full` that can be Deny and a `Domain` that is not
   everything), `committed_enforcement_forward`, `servedWith_self`,
   `servedWith_needs_allow_possible`, `sound_of_plain` applied directly, decision-level
   `partiallyEvaluate_good`, `effectiveResult_eq_effectiveConditionEvaluationResult`.
8. **Doc comments only**: (a) `ConditionsAwareDecision.PartiallyEvaluateBooleanOrError` is labelled
   P-28 but states only "nothing stays conditional"; P-28 also says the result equals full
   evaluation, which the spec states for maps (`ConditionsMap.PartiallyEvaluateBooleanOrError`) and
   for authorizers through `PartialEvaluationExact`, not for a bare decision tree (the spec has no
   tree-level reference semantics on purpose). Say that in its doc and in `docs/properties.md`.
   (b) `RequestEnforcementForward` and `CommittedEnforcementForward`: say that they restate
   `EnforcementForward` with the hypotheses as premises; they do not model the Go request path.

## Report

Append a section "Part 5 fix round" to
`/local/home/luxask/code/wt/kca-review/followon/part4a-recipe-report.md`: per item what you added
(name, file), and the mutation check result. List every addition under the heading "Added" of
`docs/reviews/lean-spec-update/SPEC_CHANGES.md`. If stuck on one item for more than 40 minutes,
commit what builds, report and stop. Reply with a three-line summary.
