# Brief: re-review after the fixes (round 2, parts 1 and 5)

You are an independent reviewer. You have not seen the author's reasoning; do not trust doc
comments, commit messages or documents, check them against the code.

## Read only

Do not modify, commit or push anything in any repository or worktree. Experiments only in scratch
copies under `$KIROCREW_SCRATCH`. The Kubernetes checkout is read-only.

Do NOT read the author's reports: `part4a-*-report.md`, `part4b-report.md`, anything under
`/local/home/luxask/code/wt/kca-review/` not named below, and in the repository
`docs/reviews/lean-spec-update/WORK_LOG.md`, `docs/reviews/lean-spec-update/followon/part4*`.

## What is under review

Worktree `/local/home/luxask/code/wt/kca-2-union-bridge` (branch `wip-union-bridge`, commit
`d7ab7e4`, identical to `2-lean-union-proofs`; nobody writes to it while you work). Five earlier
blind reviews found problems; the author has since committed fixes. Their reports, which you may
read:

- `/local/home/luxask/code/wt/kca-review/followon/part1-round1-plan.md`, `part1-round1-go.md`,
  `part1-round1-mutation.md` (reviews of the spec at `e4778d8`);
- `/local/home/luxask/code/wt/kca-review/followon/part5-round1-bridge.md`, `part5-round1-spec.md`
  (reviews of new proofs at `823bfb7`).

Each finding was supposed to be fixed in code, or recorded in
`docs/reviews/lean-spec-update/FOLLOWUPS.md` with a true description. The list of every change
under `lean/K8sAuthz/Spec` since `e4778d8` is `docs/reviews/lean-spec-update/SPEC_CHANGES.md`.
The owner's decisions: `/local/home/luxask/code/wt/kca-review/REVIEW_FEEDBACK.md`. Repository
rules: `CLAUDE.md`.

## Environment

`export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0; the worktree is built (`cd lean && lake
build K8sAuthz`, about a minute). For experiments copy `lean/` with its `.lake` (330 MB). A copy of
only `lean/K8sAuthz/{Spec,Proofs,Examples}` builds without the mirror with the `lakefile.toml` and
`lean-toolchain` in `docs/reviews/lean-spec-update/mutations/`. `scripts/check.sh` (about 90 s)
needs cargo; on a copy, a stub `cargo` on `PATH` that prints `test result: ok. 1 passed; 0 failed;
0 ignored` is enough (`docs/reviews/lean-spec-update/mutations/check-attacks.sh` does that). The
earlier reviewers' scratch directories are under `/home/luxask/.kiro/crew/scratch/c320b947/`
(`mutrev/`, `rv/`, `br/`), with their mutation harnesses and witness files: you may re-run them
on a copy of the new tree. Run builds in the foreground; never wait with `pgrep -f`.

## Questions

1. **Every earlier finding.** One table: report, finding id, state at `d7ab7e4` (fixed in code:
   where; recorded: which id, and is the record true; neither). For each finding fixed in code,
   check the fix: re-run the reviewer's witness or mutation where one exists and say whether it
   now fails as it should. A finding that is neither fixed nor truthfully recorded is MAJOR.
2. **The fixes themselves.** `git diff 823bfb7..d7ab7e4` and `git diff e4778d8..823bfb7` for the
   commits after `e4778d8` that answer part 1 (`git log --oneline e4778d8..d7ab7e4`). Did a fix
   change an existing statement or definition under `Spec/` that `SPEC_CHANGES.md` does not list?
   Is a new statement vacuous, weaker than its doc comment, or provable for the wrong reason? Run at
   least 15 new deterministic one-line mutations aimed at the new statements and definitions (the
   residual statement, the error-count statements, `BuildUnionOfInvalidNames`, `unaware`,
   `servedWith`, `effectiveConditionEvaluationResult`, the `*_reportsError` theorems of
   `BridgeUnion.lean`, `Bridge.error_evaluate_toConditionsMap`), and say for each whether a
   statement or example becomes provably false.
3. **`scripts/check.sh` and the environment audit** (`lean/scripts/Axioms.lean`, end): on a full
   copy, try to get past them a `sorry`, `admit`, an axiom, native code, a theorem or a proof
   under `Spec/`, an unproved statement, an import from `Spec/` to `Proofs/` or `Examples/`, in
   `lean/K8sAuthz`, `lean/CedarK8s` and `lean/mirror`, in the least visible spellings you can find.
   Report every one that passes, and whether `FOLLOWUPS.md` admits it.
4. **Is anything actionable left?** Name every item you think should still be fixed before the work
   is handed on, separately from those that are reasonable follow-ups.

## Output

`/local/home/luxask/code/wt/kca-review/followon/round2-review.md`, findings ranked BLOCKER, MAJOR,
MINOR, each with file and line, a witness, and a one-line fix; then the table of question 1; then
"what was checked and what was not". Under 300 lines. Reply with the path and the counts per
rank.
