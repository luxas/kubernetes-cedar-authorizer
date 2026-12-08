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

## The mirror's union handler

`mirror-union-mutations.sh` changes `lean/mirror/union/union.lean` on a scratch copy of `lean/`
(the vendored mirror in the repository is never changed) and checks the bridge of
`lean/K8sAuthz/BridgeUnion.lean`. Output of the last run: `mirror-union-results.log`.

| # | Mutation of the mirror | Witness (`MirrorUnionWitness.lean`): the bridge theorem is false on the mutated mirror |
|---|---|---|
| 1 | `Authorize` treats a Deny like NoOpinion | members Deny, Allow: the mirror answers Allow, the spec union Deny (`Bridge.authorize_toDecision`) |
| 2 | `ConditionsAwareAuthorize` returns the deciding member's decision instead of the union | members NoOpinion, a conditions map, Deny: the mirror answers an unconditional Deny, the spec union a conditional union (`Bridge.conditionsAwareAuthorize_toConditionsAwareDecision`) |
| 3 | `EvaluateConditions` without the clamp | a member that answers Allow, a child that can only deny: the mirror answers Allow, the spec union Deny (`Bridge.evaluateConditions_toDecision`) |
| 4 | `New` without the duplicate-name check | two members named `a`: `New` succeeds, `namesAreValid` is false (`Bridge.new_ok_iff_namesAreValid`) |

Each witness fails to compile on the unmutated mirror. Under each mutation the mirror's own
`union.union_properties` stops building first, so `BridgeUnion` is not reached by the build; the
witness files import neither. In each witness the spec members are written by hand as the
constant counterparts of the mirror members.

Blind review B ran 15 mutations of its own (`../reviews/blind-review-B.md`, section 5); blind
review C tried 12 spellings against the layout step (`../reviews/blind-review-C.md`).

## Attacks on `scripts/check.sh`

`check-attacks.sh` runs the real `scripts/check.sh` on a scratch copy of the repository once per
attack (cargo replaced by a stub) and prints the step that failed first. Each attack hides a proof
gap in a spelling a check could miss: `admit`, `sorryAx`, an axiom and `native_decide` in the
mirror; a `sorry` after a string that opens a comment; anonymous examples by `admit`, `sorry`,
`stop`, `decide +native` and `decide (config := { native := true })`; a module nothing imports; a
two-line import of `Examples` into `Spec/`; an `elab` tactic, a `run_cmd` that adds a theorem
without the kernel, a simproc returning `sorryAx`; a raw string and a char literal `'\"'` that blind
the text step; `#guard_msgs` swallowing the build log; a metaprogram named like a `notation` rule;
and a new mirror package that the kernel replay does not list. The baseline passes and every attack
fails the check; output of the last run: `check-attacks-results.log`. `kernel-replay-test.sh`
checks the kernel replay alone on a theorem added without the kernel.
