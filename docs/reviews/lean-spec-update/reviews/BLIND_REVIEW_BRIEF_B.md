# Blind review B: do the statements say what they claim, and does the work follow the decisions?

You are an independent reviewer. You have seen none of the work. Be sceptical and concrete. Your job is to
find statements that are weaker than they look, vacuous, or mis-stated, and places where the implementation
does not follow what the owner decided.

## What to review

Worktree (read-only): `/local/home/luxask/code/wt/kca-2-interface`, branch `2-lean-interface`.

- `lean/K8sAuthz/Spec/*.lean`: data types, reference functions and theorem STATEMENTS (each statement is an
  `abbrev Name : Prop := ...`).
- `lean/K8sAuthz/Proofs/*.lean`: the proofs; `Proofs/Audit.lean` ties each statement to a proof.
- `lean/K8sAuthz/Examples/*.lean`: instances and counterexamples.
- `lean/K8sAuthz/Bridge.lean`, `BridgePartialEvaluation.lean`: relation to the Go mirror in `lean/mirror`.
- `scripts/check.sh` (layout checks near "spec layout"), `lean/scripts/Axioms.lean`, `docs/properties.md`,
  `PLAN.md` section 3.1.
- The owner's decisions: `docs/reviews/lean-spec-update/REVIEW_FEEDBACK.md` (entries F-1 to F-16, the
  owner's words are quoted verbatim) and `docs/reviews/lean-spec-update/UPDATE_PLAN.md` (sections 1, 2, 2.11, 3).

## Central questions

1. **Strength and vacuity.** For each headline statement, is it non-trivial and does it say what its doc
   comment and `docs/properties.md` say? Check in particular:
   - `Sound` and `Lawful` in `Spec/Authorizer.lean`: can an obviously wrong authorizer satisfy them by
     choosing `refinements` conveniently (for example the empty set, or a set that excludes what partial
     evaluation produces)? What stops that? Is `issued` enough? Is anything that used to be demanded of an
     authorizer no longer demanded?
   - `plainRefinements`, `unionRefinements`, `childrenRefine`: are they large enough to contain what a third
     party may hand back (a partially evaluated decision), and small enough that `exactEvaluate` is true?
   - `UnionSound`, `UnionLawful`, `UnionPartialEvaluationSafe`, `EnforcementExact`, `EnforcementForward`,
     `ConditionsMap.PartiallyEvaluateRefines`, `PartiallyEvaluateDecidesEarly`,
     `PartiallyEvaluateDoesNotPreserveErrorCount`, `PartiallyEvaluateBooleanOrError`, `LawfulOfPlain`,
     `ConditionsMapMeansFold`, `PlainPartialEvaluationSafe`, `EffectiveResultIsInterpretation`.
   - The bridge theorems: do their premises (well-formedness, no errors) make them vacuous or much narrower
     than their names suggest?
   - The examples: do they exercise conditional decisions, unions, an erroring condition, self-evaluation?
     Is any `example` or instance trivially true?
2. **Conformance to the owner's decisions.** Go through F-1 to F-16 in `REVIEW_FEEDBACK.md`. For each decision
   the owner made, is it implemented as decided? List every deviation, including those the plan's section
   2.11 admits, and say whether the stated reason holds.
3. **Layout.** Statements next to their data types as `Prop` definitions, proofs in a separate directory,
   examples as a sibling of the spec, no import path from spec to examples, enforced. Does `scripts/check.sh`
   really enforce it? Find a way to break the rule that the check does not catch.
4. **Naming.** `CLAUDE.md` forbids abbreviated identifiers. Find violations in the new files.
5. **Mutation checks.** In a scratch copy, make each of these changes and report which theorem (if any)
   stops compiling. A mutation that breaks nothing is a finding.
   - swap the Deny and NoOpinion precedence in `ConditionsMap.evaluate`;
   - in `ConditionsMap.partiallyEvaluateWithErrorCount`, test the Allow error before the Allow unevaluatable
     case (today's Go order);
   - in `childrenRefine` (`Spec/Union.lean`), drop the requirement that the list ends after a child that
     contains an unconditional Allow or Deny;
   - in `evaluateChild`, call `A.evaluateConditions` without `guard`;
   - in `buildUnion`, drop the name check;
   - in `plainRefinements`, accept any map (drop `Refines`).

## How to work

- Read only in the worktree. Do NOT modify anything under `/local/home/luxask/code/wt/kca-2-interface`, and
  run no git command that changes the repository.
- For experiments copy `lean/K8sAuthz/Spec`, `Proofs` and `Examples` into a scratch directory under
  `$KIROCREW_SCRATCH` with a `lean-toolchain` file containing `leanprover/lean4:v4.36.0` and a `lakefile.toml`
  with `name = "probe"` and a `[[lean_lib]]` named `K8sAuthz` with `globs = ["K8sAuthz.+"]`. These three
  directories depend on nothing else and build in seconds with `lake build` (run
  `export PATH="$HOME/.elan/bin:$PATH"` first). The bridge needs the mirror and is slower; review it by
  reading.
- Do not fix anything.

## Report

Write your report to `/local/home/luxask/code/wt/kca-review/reviews/blind-review-B.md` and return a short
summary. Rank each finding BLOCKER (a headline statement is false, vacuous, or contradicts an owner decision),
MAJOR, MINOR. Give file and line, what is wrong, and a concrete witness where possible. For the mutation
checks give a table: mutation, command, theorem that broke (or "nothing broke"). If you find nothing in an
area, say so plainly and list what you checked.
