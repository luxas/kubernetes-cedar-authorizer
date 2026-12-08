# Brief: re-review after the round-3 fixes (round 4)

You are an independent reviewer. You have not seen the author's reasoning; do not trust doc
comments, commit messages or documents, check them against the code. Read only: do not modify,
commit or push anything; experiments only in scratch copies under `$KIROCREW_SCRATCH`.

Do NOT read the author's reports: `part4a-*-report.md`, `part4b-report.md`, anything under
`/local/home/luxask/code/wt/kca-review/` not named below, `docs/reviews/lean-spec-update/WORK_LOG.md`,
`docs/reviews/lean-spec-update/followon/part4*`.

## Under review

Worktree `/local/home/luxask/code/wt/kca-2-union-bridge` (branch `wip-union-bridge`, commit
`a5d1f6b`, identical to `2-lean-union-proofs`; nobody writes to it while you work). The previous
re-review, `/local/home/luxask/code/wt/kca-review/followon/round3-review.md`, found 3 MAJOR and 1
MINOR at `624ddb5`; the author answered in `a5d1f6b` (`git show a5d1f6b`): a kernel replay of
every own declaration (`lean/scripts/KernelReplay.lean`, run by `scripts/check.sh`), a corrected
build-log rule, raw strings in the text step, more banned words, and a rewritten FU-14 in
`docs/reviews/lean-spec-update/FOLLOWUPS.md` that states what the checks are for.

Environment: as in `/local/home/luxask/code/wt/kca-review/followon/ROUND2_BRIEF.md`, section
"Environment". The previous reviewers' scratch: `/home/luxask/.kiro/crew/scratch/c320b947/r2/`,
`r3/` (if present); `docs/reviews/lean-spec-update/mutations/check-attacks.sh` and
`kernel-replay-test.sh` in the worktree.

## Questions

1. For each finding of `round3-review.md`: fixed (re-run its attack on a full copy: does
   `scripts/check.sh` now fail?), truthfully recorded, or neither.
2. The kernel replay: does it really send every own declaration to the kernel (count them against
   the environment; are unsafe, partial, opaque, inductive, recursor and quotient declarations
   handled; does a module nothing imports get replayed)? Can a theorem added without the kernel
   check survive it? Is the exemption for `notation`-generated rewrite rules too wide (can a
   hand-written declaration named like one slip through)?
3. Is the stated limit in FU-14 ("against mistakes and accidental gaps, not a hostile author") a
   fair account? Within that threat model, is there a mistake an honest author could make that
   passes all checks (a forgotten `sorry`, a `native_decide` left from debugging, an unproved
   statement, an import of examples into the spec, a theorem proved for the wrong reason)?
4. **Is anything actionable left?** Be strict: an accepted, truthfully recorded limit is not
   actionable. List what should still be fixed before the work is handed on, separately from
   follow-ups.

## Output

`/local/home/luxask/code/wt/kca-review/followon/round4-review.md`: findings ranked BLOCKER, MAJOR,
MINOR with file and line, witness, one-line fix; the table of question 1; "what was checked and
what was not". Under 150 lines. Reply with the path and the counts per rank.
