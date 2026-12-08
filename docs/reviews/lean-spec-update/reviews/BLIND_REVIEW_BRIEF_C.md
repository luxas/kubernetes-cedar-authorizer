# Blind review C: the changes made after reviews A and B

You are an independent reviewer. You have not seen the author's reasoning and should not trust
the author's claims; check them. Read only, except for scratch copies under `$KIROCREW_SCRATCH`.
Do not modify, commit or push anything in any repository or worktree.

## What to review

Repository worktree: `/local/home/luxask/code/wt/kca-2-interface` (branch `2-lean-interface`).
The range is `git diff 296b67b..51f586e` (two commits: `7580395`, `51f586e`). They answer two
earlier blind reviews, whose reports are in the worktree under
`docs/reviews/lean-spec-update/reviews/blind-review-A.md` and `blind-review-B.md`.

Lean: `export PATH="$HOME/.elan/bin:$PATH"`, toolchain v4.36.0, `cd lean && lake build K8sAuthz`
(the worktree is already built; a scratch copy of `lean/K8sAuthz/{Spec,Proofs,Examples}` with the
`lakefile.toml` and `lean-toolchain` from `docs/reviews/lean-spec-update/mutations/` builds
without the Go mirror). The Go source is at `/local/home/luxask/code/kubernetes` (read only),
package `staging/src/k8s.io/apiserver/pkg/authorization/authorizer`.

## Questions

1. New statements in `lean/K8sAuthz/Spec/Authorizer.lean` and `Spec/Union.lean`:
   `LawfulOfIssuedOnly`, `PartialEvaluationExact`, `PartialEvaluationAllowSound`,
   `UnionOfPlainPartialEvaluationSafe`, `UnionEvaluateConditionsClamped`. For each: does the formal
   statement say what its doc comment says? Is it vacuous or trivially true (a premise that can
   never hold, a conclusion that holds by definition)? Is a premise missing or superfluous? Try to
   refute each with a concrete instance in a scratch file.
2. Do `PartialEvaluationExact` and `LawfulOfIssuedOnly` together answer finding M-1 of review B
   (`Lawful` is downward closed in `refinements`), or does the gap remain somewhere? Say precisely
   what is still not guaranteed.
3. Bridge (`lean/K8sAuthz/BridgePartialEvaluation.lean`): the premise of
   `partiallyEvaluateConditionsMapInternal_toConditionsMap` is now
   `anyE m.allowConditions p = true → unevOf m.allowConditions p = []`, and the decision-level
   theorem takes `NoAllowErrorWithUnevaluatable p d`. Is the premise as weak as it can be, given
   `partiallyEvaluate_diverges_with_errors`? Is the inductive predicate right for nested unions?
   Does `error_partiallyEvaluateConditionsMapInternal` say what its doc comment claims, and is the
   claim "the mirror keeps only whether there is an error" true of `lean/mirror/authorizer`?
   Compare the Deny and NoOpinion error behaviour of `Spec/Evaluate.lean` with Go
   `evaluate.go:121-192` once more, since the bridge now covers it.
4. New examples in `lean/K8sAuthz/Examples/`: `failsClosedAuthorizer_lawful`,
   `failsClosedAuthorizer_not_lawful_everywhere`, `threeMembers_partialEvaluationExact`,
   `union_needs_denyFaithful`. Do they show what their doc comments say?
5. `scripts/check.sh`: the layout step was hardened and an axiom-audit completeness check was
   added. Try to get a proof, an axiom, or an unaudited statement past it in a scratch copy
   (`docs/reviews/lean-spec-update/mutations/layout-mutations.sh` shows how the step is run on a
   copy). Report every bypass that works, and say whether it is one the script's own comment
   already admits.
6. The answers to reviews A and B as recorded in `docs/reviews/lean-spec-update/WORK_LOG.md`,
   `FOLLOWUPS.md` (FU-9 to FU-14) and `UPDATE_PLAN.md` section 2.11: is any finding of A or B
   neither fixed nor recorded? Is any recorded answer false?
7. Consistency: does every theorem or statement name in `docs/properties.md` and `PLAN.md`
   section 3.1 exist in `lean/K8sAuthz`? Is anything in those two files now false?
8. Naming rule in `CLAUDE.md`: any new abbreviated declaration name in the range?

## Output

Write the report to `/local/home/luxask/code/wt/kca-review/reviews/blind-review-C.md`:
findings ranked BLOCKER, MAJOR, MINOR, each with file and line, a concrete witness or command,
and a one-line fix suggestion; then a short "what was checked and what was not". Keep it under
250 lines. Reply with the path and the count of findings per rank.
