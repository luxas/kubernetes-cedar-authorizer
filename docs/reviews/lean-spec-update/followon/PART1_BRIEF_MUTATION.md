# Brief M: deterministic mutation and non-vacuity checks

Read `/local/home/luxask/code/wt/kca-review/followon/PART1_COMMON.md` first; it is part of this brief.

Central question: **does every definition of the spec matter to some statement, and does every
statement have a real instance?** A spec passes a build even when its theorems are vacuous or do
not depend on the definitions they claim to be about.

Work in scratch copies only. Everything must be deterministic: a mutation is one textual edit of
one definition, followed by a build; no random testing.

1. Mutations. For every definition under `lean/K8sAuthz/Spec/` that computes something (each
   branch of `ConditionsMap.evaluate`, `evaluateErrorCount`, `partiallyEvaluateWithErrorCount`,
   `possibleDecisions` and `containsUnconditionalAllowOrDeny` of a decision, `failureDecision`,
   `foldDown`, `wellFormed`, `good`, `buildUnion`, `addUntilUnconditionalAllowOrDeny`,
   `partiallyEvaluateChildren`, `guard`, `plainRefinements`, `AgreesOn`, `effectiveResult`,
   `unionAuthorize`, `unionConditionsAwareAuthorize`, `evaluateChild`, `unionEvaluateConditions`,
   `unionFull`, `unionDomain`, `childrenRefine`, `unionRefinements`, `served`, and each clause of
   `Sound`, `Lawful`, `Guarded`), make at least one semantic mutation (swap a precedence, drop a
   branch, weaken or drop a clause or premise, change a constant). At least 30 mutations in all.
   For each: which proofs stop compiling. A broken proof script is weak evidence. So for every
   mutation where only helper lemmas break, or where you doubt it, decide whether a statement
   under `Spec/` or a theorem under `Examples/` actually becomes false: write a scratch file that
   proves its negation on the mutated spec, or repair the broken proofs and see whether
   everything is green again. **A mutation after which every statement and example can be
   re-proved is a finding** (the definition detail is not pinned down by anything).
2. Also mutate the bridge side on a full copy of `lean/`: change one branch of the specification
   function a bridge theorem is about and confirm that the bridge theorem
   (`Bridge.evaluate_toConditionsMap`, `Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap`,
   `Bridge.error_partiallyEvaluateConditionsMapInternal`,
   `Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision`) breaks. At least
   six mutations here, including one in the Deny error branch and one in the error count.
3. Non-vacuity. For every statement under `Spec/` with premises: is there a compiled instance in
   `Examples/` (or anywhere) that satisfies all premises at once with non-trivial data? List the
   statements with no instance, and for each try to build one in scratch (at least: a union of
   three members with a conditional middle member; a map with all three effects and an erroring
   condition; a non-trivial `Domain`; a `full` that can be Deny). A statement whose premises you
   can show unsatisfiable is a BLOCKER.
4. The examples: does any `*_lawful` or counterexample theorem hold for a degenerate reason (an
   empty `Consistent`, a `Domain` that is false, an authorizer that never issues a condition)?
5. The checks: `scripts/check.sh` and the environment audit at the end of
   `lean/scripts/Axioms.lean`. On a full scratch copy, introduce in turn a `sorry`, an `axiom`, a
   `native_decide`, a theorem under `Spec/`, a statement without a proof, and an import from
   `Spec/` to `Examples/`, each in the least visible spelling you can think of, and run the
   relevant step. Report every one that is not caught.

Write the report to `/local/home/luxask/code/wt/kca-review/followon/part1-round1-mutation.md`,
with one table of all mutations: definition, edit, what broke, whether a statement or example is
provably false under it.
