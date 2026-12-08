# Mutation checks of the spec

`run.sh` copies `lean/K8sAuthz/{Spec,Proofs,Examples}` to a scratch directory, changes one
definition at a time and builds. `results.log` is the output of the last run (2026-12-08, Lean
v4.36.0). Nothing in the repository is changed by a run.

A proof that stops compiling shows that the proof depended on the definition, not that the
statement became false. Where that was in doubt, a witness file proves a statement false under the
mutation (`witnesses.py`), or the first broken proof was repaired to see what breaks next
(`mutate2.py`).

| # | Mutation | First proofs that stop compiling | Semantic evidence |
|---|---|---|---|
| 1 | swap Deny and NoOpinion precedence in `ConditionsMap.evaluate` | `ConditionsMap.evaluate_mem_possibleDecisions` | with that proof repaired: `ConditionsMap.partiallyEvaluate_refines` |
| 2 | today's Go order in the Allow effect of partial evaluation | `ConditionsMap.partiallyEvaluate_refines` | the Go reproducer (`../reproducer-partial-evaluation`) and `Bridge.partiallyEvaluate_diverges_with_errors` |
| 3 | `childrenRefine` without the cut after an unconditional Allow or Deny | `childrenRefine_names`, `childrenRefine_wellFormed`, `childrenRefine_unionConditionsAwareAuthorize`, `union_exact_of_childrenRefine`, `union_sound_of_childrenRefine`, `childrenRefine_partiallyEvaluateChildren` | none beyond the proofs |
| 4 | `evaluateChild` without `guard` | `evaluateChild_conditional` | `Witness4.lean`: `UnionEvaluateConditionsClamped` is false |
| 5 | `buildUnion` without the name check | `good_buildUnion`, `foldDown_buildUnion` (both stay true: they assume valid names); repaired: `buildUnion_cases` | `Witness5.lean`: the counterexample `Examples.union_needs_valid_names` is false |
| 6 | `plainRefinements` accepts any map | `lawful_of_plain`, `plain_partialEvaluationSafe` | `Witness6.lean`: `LawfulOfPlain` is false |
| 7 | `unionFull` takes the later members first | `union_exact_of_childrenRefine`, `union_sound_of_childrenRefine` | none beyond the proofs |
| 8 | `unionConditionsAwareAuthorize` does not stop after an unconditional Allow or Deny | `unionConditionsAwareAuthorize_names`, `unionConditionsAwareAuthorize_wellFormed`, `childrenRefine_unionConditionsAwareAuthorize`, `unionFoldDown_eq`, `addUntil_unionConditionsAwareAuthorize` | none beyond the proofs |

Each witness file fails to compile on the unmutated spec and compiles on the mutated one.

Layout rules (`layout-mutations.sh`, the layout step of `scripts/check.sh` on mutated copies): an
import of `Examples` or `Proofs` from `Spec/` (also `import all`), a `theorem` in `Spec/` (also
behind a docstring, `set_option ... in`, `nonrec`), an `example`, an `axiom`, a statement without
an `Audit.lean` line (also multi-line or indented), a parameterised or private statement, and an
audited proof or example theorem missing from the axiom audit are all reported. The words
"theorem" and "example" in a comment or a string are not.

The layout step reads the source text and can be dodged by spelling. `environment-audit.sh` shows
what the audit of the compiled environment (the last command of `lean/scripts/Axioms.lean`, run by
`scripts/check.sh`) reports on a copy with six such spellings: a proof under `Spec/` as a `def` and
as an `instance`, a statement spelled `(Prop)` that nobody proves, two imports on one line, an
axiom standing in for a proof with its `#print axioms` line commented out, and `native_decide` in
an example. Nine violations, none on the unmutated copy.

Blind review B ran 15 mutations of its own (`../reviews/blind-review-B.md`, section 5); blind
review C tried 12 spellings against the layout step (`../reviews/blind-review-C.md`).
