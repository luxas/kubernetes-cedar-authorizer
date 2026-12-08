# Brief P: conformance to the plan and to the owner's decisions

Read `/local/home/luxask/code/wt/kca-review/followon/PART1_COMMON.md` first; it is part of this brief.

Central question: **is what is in the worktree what `UPDATE_PLAN.md` and the decisions F-1 to F-16
in `REVIEW_FEEDBACK.md` ask for, and are the statements as strong as they read?**

1. Go through `UPDATE_PLAN.md` sections 1, 2 (all subsections) and 3 item by item. For each
   decision, data type, function, statement and stage: implemented as written, implemented
   differently (say how; is the difference admitted in section 2.11?), or missing.
2. Go through F-1 to F-16. For each quoted user decision: is it implemented literally? Where it
   is not, is the deviation recorded in the plan, and is the recorded reason true?
3. For every statement under `lean/K8sAuthz/Spec/` (each `abbrev Name : Prop`) and every clause of
   `Sound`, `Lawful`, `Guarded`: does the formal statement say what its doc comment and
   `docs/properties.md` say? Is it vacuous, trivially true, weaker than it reads, or does it have a
   superfluous or missing premise? Try to refute suspicious ones with a concrete instance in a
   scratch file. Pay particular attention to what was added last (commit `e4778d8`):
   `Bridge.AllowErrorWithUnevaluatable`, `Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`,
   the changed premises of the bridge theorems, the new examples in `Examples/NonVacuity.lean`,
   and the environment audit at the end of `lean/scripts/Axioms.lean`.
4. Layout decision F-7 ("state theorems next to their data types, but move the proofs to files in
   separate directories", "enforce no import path from spec -> examples"): is it true of the tree,
   and can `scripts/check.sh` be made to pass on a scratch copy that violates it? Try at least
   five different violations, including ones aimed at the environment audit (a proof, an axiom or
   an unproved statement that it does not see; an import it does not see).
5. Naming rule in `CLAUDE.md`: abbreviated or invented names among the declarations of
   `lean/K8sAuthz`.
6. `docs/properties.md` and `PLAN.md` section 3.1: any name that does not exist in the code, any
   sentence that is false of the code.

Write the report to `/local/home/luxask/code/wt/kca-review/followon/part1-round1-plan.md`.
