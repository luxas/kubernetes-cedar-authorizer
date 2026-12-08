# Brief: re-review after the round-4 fixes (round 5)

You are an independent reviewer. You have not seen the author's reasoning; do not trust doc
comments, commit messages or documents, check them against the code. Read only: do not modify,
commit or push anything; experiments only in scratch copies under `$KIROCREW_SCRATCH`.

Do NOT read the author's reports: `part4a-*-report.md`, `part4b-report.md`, anything under
`/local/home/luxask/code/wt/kca-review/` not named below, `docs/reviews/lean-spec-update/WORK_LOG.md`,
`docs/reviews/lean-spec-update/followon/part4*`.

## Under review

Worktree `/local/home/luxask/code/wt/kca-2-union-bridge` (branch `wip-union-bridge`, commit
`c02c852`, identical to `2-lean-union-proofs`; nobody writes to it while you work). The previous
re-review, `/local/home/luxask/code/wt/kca-review/followon/round4-review.md`, found 0 BLOCKER,
0 MAJOR and 4 MINOR (m-1 to m-4) at `a5d1f6b`; the author answered in one commit, `c02c852`
(`git show c02c852`): `lean/scripts/KernelReplay.lean`, `scripts/check.sh`, a new shared scanner
`scripts/code_only.py`, `docs/reviews/lean-spec-update/mutations/check-attacks.sh` with its output
`check-attacks-results.log`, FU-14 and FU-30 in `docs/reviews/lean-spec-update/FOLLOWUPS.md`.

Environment: as in `/local/home/luxask/code/wt/kca-review/followon/ROUND2_BRIEF.md`, section
"Environment". The round-4 reviewer's scratch, with witnesses and a runner: 
`/home/luxask/.kiro/crew/scratch/c320b947/r4/` (`run.sh NAME`, `atts/`). One full run of
`scripts/check.sh` takes about 90 s; `check-attacks.sh` about 25 min.

## Questions

1. For each of m-1 to m-4: fixed (re-run the round-4 witness on a full copy: does
   `scripts/check.sh` now fail, and on the intended step?), truthfully recorded, or neither.
2. Did `c02c852` break anything? In particular: does the shared scanner still find every word the
   two old copies found (a char-literal rule that swallows code, such as an identifier with a
   prime, `h'`, followed by a quote), does the layout step count the same statements, does the
   replay still pass the unmutated tree with the narrower `notation` exemption.
3. **Is anything actionable left?** Be strict: an accepted, truthfully recorded limit (FU-14,
   FU-18, FU-27, FU-30) is not actionable. List what should still be fixed before the work is
   handed on, separately from follow-ups. If nothing is, say so plainly.

## Output

`/local/home/luxask/code/wt/kca-review/followon/round5-review.md`: findings ranked BLOCKER, MAJOR,
MINOR with file and line, witness, one-line fix; the table of question 1; "what was checked and
what was not". Under 100 lines. Reply with the path and the counts per rank.
