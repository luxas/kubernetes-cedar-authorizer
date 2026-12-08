# Blind review of new Lean proofs: common part of every brief

You are an independent reviewer. You have not seen the author's reasoning. Do not trust doc
comments, commit messages or documents: check them against the code.

## Read only

Do not modify, commit or push anything in any repository or worktree. Experiments go in scratch
copies under `$KIROCREW_SCRATCH`. The Kubernetes checkout is read-only (Go experiments only with
`go test -overlay`, never writing into the checkout).

Do NOT read, they contain the author's reports or earlier reviews: anything under
`/local/home/luxask/code/wt/kca-review/` except `REVIEW_FEEDBACK.md`; in the repository
`docs/reviews/lean-spec-update/reviews/`, `docs/reviews/lean-spec-update/followon/`,
`docs/reviews/lean-spec-update/WORK_LOG.md`, `docs/reviews/lean-spec-update/mutations/README.md`
and `*results*.log` there.

## What is under review

Worktree `/local/home/luxask/code/wt/kca-2-union-bridge` (branch `wip-union-bridge`, commit
`823bfb7`; nobody else writes to it while you work). The work under review is the range
`e4778d8..823bfb7` (`git log --oneline e4778d8..823bfb7`), in particular:

- `lean/K8sAuthz/BridgeUnion.lean`: the mirror's union handler (`lean/mirror/union/union.lean`, a
  hand-written Lean model of Go `union.go`) against the spec union (`lean/K8sAuthz/Spec/Union.lean`):
  `Corresponds`, `NamedCorresponds`, `EvaluatesByTranslation`, `Routes`, and one theorem per Go
  method (`New`, `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions`), with
  counterexamples for their premises.
- `lean/K8sAuthz/BridgeUnionTheorems.lean`: facts the mirror proves about the Go port
  (`lean/mirror/union/union_properties.lean`: `P_41_CAA_agrees_with_Authorize`,
  `P_44_EvaluateConditions_in_PD`; `lean/mirror/authorizer/evaluate_properties.lean`:
  `P_25_monotone`, `P_27_confluence`; `lean/mirror/conditionsenforcer/...`: `end_to_end_safety`),
  restated from the spec's theorems through the bridge.
- New definitions and statements under `lean/K8sAuthz/Spec/` (listed with old and new form in
  `docs/reviews/lean-spec-update/SPEC_CHANGES.md`; verify that list against
  `git diff e4778d8..823bfb7 -- lean/K8sAuthz/Spec`): the clause `Sound.selfEvaluationAgrees`,
  `effectiveConditionEvaluationResult`, `SoundOfPlain`, `LawfulOfPlainOn`, `unaware`,
  `LawfulOfUnaware`, `servedWith`, `RequestEnforcementForward`, `RequestEnforcementExact`,
  `CommittedEnforcementForward`, and in `Spec/Evaluate.lean` the decision-level
  `PartiallyEvaluatePossibleDecisions`, `PartiallyEvaluateGood`, `PartiallyEvaluateIdempotent`,
  `PartiallyEvaluateBooleanOrError` (and their map-level versions).
- Their proofs under `lean/K8sAuthz/Proofs/`, and the examples and counterexamples in
  `lean/K8sAuthz/Examples/` (`BridgeUnionExamples.lean`, additions to `NonVacuity.lean` and
  `Counterexamples.lean`).
- `scripts/check.sh` and the environment audit at the end of `lean/scripts/Axioms.lean`.

The owner's design decisions are in `/local/home/luxask/code/wt/kca-review/REVIEW_FEEDBACK.md`
(F-1 to F-16). Repository rules: `CLAUDE.md` (exact Go/KEP names, no abbreviations).

## Environment

- `export PATH="$HOME/.elan/bin:$PATH"`; Lean v4.36.0. The worktree is built:
  `cd lean && lake build K8sAuthz` takes about a minute. For experiments copy the whole `lean/`
  directory with its `.lake` (about 330 MB) into scratch and build there.
- `scripts/check.sh` (about 90 s, needs cargo) writes `docs/status.md`; run it only on a copy.
- Go: `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review`,
  `staging/src/k8s.io/apiserver/pkg/authorization/{authorizer,union}`; KEP text `review/kep.md`.
- Never wait on a process with `pgrep -f`; run builds in the foreground.
- The MCP server `chorus` may fail to start; it is not needed.

## Report format

Findings ranked BLOCKER, MAJOR, MINOR. Each: file and line, what is wrong, a concrete witness (an
input, a compiled scratch file, or a command with its output), and a one-line fix suggestion. Say
"by reading" when you did not compile or run the witness. Then "what was checked and what was
not". After writing the findings, read `docs/reviews/lean-spec-update/FOLLOWUPS.md` and mark each
finding "recorded as <id>" or "not recorded". Under 300 lines. Reply with the report path and the
count per rank.
