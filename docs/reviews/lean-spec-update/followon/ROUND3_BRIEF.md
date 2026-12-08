# Brief: re-review after the round-2 fixes (round 3)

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
`624ddb5`, identical to `2-lean-union-proofs`; nobody writes to it while you work).

The previous re-review, `/local/home/luxask/code/wt/kca-review/followon/round2-review.md`, found
2 MAJOR and 4 MINOR problems at `d7ab7e4`; the author answered them in commit `624ddb5`
(`git show 624ddb5`). The earlier reviews it checked are in the same directory
(`part1-round1-*.md`, `part5-round1-*.md`); you may read them.

## Environment

As in `/local/home/luxask/code/wt/kca-review/followon/ROUND2_BRIEF.md`, section "Environment"
(read it). The previous reviewer's scratch is `/home/luxask/.kiro/crew/scratch/c320b947/r2/`
(attacks under `att/`, witnesses under `wit/`, harnesses); you may re-run them on a copy of the
new tree.

## Questions

1. For each finding of `round2-review.md`: fixed in code (re-run its witness or attack: does it
   now fail as it should?), truthfully recorded in `docs/reviews/lean-spec-update/FOLLOWUPS.md`, or
   neither.
2. The commit `624ddb5` itself: does it change an existing statement or definition under
   `lean/K8sAuthz/Spec` (beyond doc comments)? Are the new instances in
   `Examples/Instances.lean` and `Examples/BridgeUnionExamples.lean` non-vacuous and do they apply
   the theorems they claim to? Does the stricter text step of `scripts/check.sh` reject anything
   legitimate, or miss a spelling of what it means to reject (try at least ten spellings:
   `elab` and `macro` under other names, `local elab`, `scoped macro`, `#eval` side effects,
   `run_cmd`, `run_tac`, `open ... in` combinations, `attribute [implemented_by]`, unicode
   look-alikes, a tactic from an imported Cedar or Batteries module that can close any goal)?
3. On a full copy, try once more to get past `scripts/check.sh` a false theorem, a `sorry`, an
   axiom or native code, anywhere under `lean/K8sAuthz`, `lean/CedarK8s`, `lean/mirror`. Report
   every one that passes and whether `FOLLOWUPS.md` (FU-14, FU-18, FU-27) admits it.
4. **Is anything actionable left?** List what should still be fixed before the work is handed on,
   separately from reasonable follow-ups. Be strict about the difference: an accepted, truthfully
   recorded limit is not actionable.

## Output

`/local/home/luxask/code/wt/kca-review/followon/round3-review.md`: findings ranked BLOCKER, MAJOR,
MINOR, each with file and line, a witness, and a one-line fix; the table of question 1; "what was
checked and what was not". Under 200 lines. Reply with the path and the counts per rank.
