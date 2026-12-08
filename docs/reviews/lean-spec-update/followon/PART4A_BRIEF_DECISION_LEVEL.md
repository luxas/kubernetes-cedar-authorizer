# Brief: decision-level facts about partial evaluation on the spec (part 4a, second half)

You write Lean 4 statements and proofs in an existing spec. No `sorry`, no axiom, no
`native_decide`.

## Where to work

Your own git worktree: `/local/home/luxask/code/wt/kca-2-union-decision`, branch `wip-decision`
(cut from `2-lean-union-proofs`). Work only there, commit there (message via `git commit -F
<file>`, last line after a blank line: `Co-authored-by: Claude <noreply@anthropic.com>`), never
push, never touch another worktree. Do not edit `lean/mirror`, `lean/CedarK8s`, `crates/`.

Environment: `export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0, `cd lean && lake build K8sAuthz`
(warm, about a minute), builds in the foreground, never `pgrep -f`. `scripts/check.sh` (75 s,
needs cargo) must pass at every commit; commit the `docs/status.md` it regenerates.

## Rules of this repository (read `CLAUDE.md`, `scripts/check.sh`)

- A statement is `abbrev Name : Prop := ...` (no parameters; quantify inside) under
  `lean/K8sAuthz/Spec/`, directly under the definitions it is about, with a doc comment ending
  `Proof: \`proof_name\`.`. Its proof is a `theorem proof_name : Name := by ...` under
  `lean/K8sAuthz/Proofs/` (same file name as the spec file, or a new `Proofs/` file imported by
  `Proofs/Audit.lean`). `Proofs/Audit.lean` gets one line `example : Name := @proof_name`,
  `lean/scripts/Axioms.lean` one line `#print axioms K8sAuthz.proof_name`.
  No theorem, example or proof under `Spec/`; `Spec/` imports only `K8sAuthz.Spec.*`.
- Names: exact Go/KEP names or full English words; no abbreviations in declaration names.
- Existing statements and definitions under `Spec/` must not change. You only add. If you think
  an existing one is wrong, stop and report.

## Background

`Spec/Evaluate.lean` defines `ConditionsMap.partiallyEvaluate` and, by mutual recursion over the
nested inductive `ConditionsAwareDecision`, `ConditionsAwareDecision.partiallyEvaluate` /
`partiallyEvaluateChildren` (Go `PartiallyEvaluateConditionsAwareDecision`, `evaluate.go:235-282`).
The spec states facts about the map level (`PartiallyEvaluateRefines`, `PartiallyEvaluateDecidesEarly`,
`PartiallyEvaluateBooleanOrError`) and about authorizers (`PartialEvaluationSafe`). Three facts of
the KEP property catalogue about the decision level are proved only on the mirror
(`lean/mirror/authorizer/evaluate_properties.lean`: `P_25_monotone`, `P_28_total_is_full`,
`P_31_idempotent`) and cited in `docs/properties.md`. State and prove them on the spec. Existing
helpers: `Proofs/Union.lean` (`partiallyEvaluateChildren_names`, `contains_partiallyEvaluate`,
`childrenContain_partiallyEvaluateChildren`, `buildUnion_cases`, `namesAreValid_of_prefix`),
`Proofs/ConditionsAwareDecision.lean`, `Proofs/Evaluate.lean`, `Proofs/ConditionsMap.lean`.

## Statements wanted (in `Spec/Evaluate.lean`, after the definitions; proofs in `Proofs/`)

1. **The possible decisions never grow** (P-25). For a `good` decision `x` (find out whether
   `wellFormed` is enough, or which premise is needed) and any function:
   every possible decision of `x.partiallyEvaluate maybeEvaluateConditionFunc` is a possible
   decision of `x`. Also for a map: every possible decision of `m.partiallyEvaluate ...` is one of
   `(ConditionsAwareDecision.ofConditionsMap m)` or of `.conditionsMap m` (choose what is true and
   useful). If a premise is needed, give a counterexample (in `Examples/Counterexamples.lean`)
   showing the statement fails without it.
2. **Partial evaluation keeps a decision good** (needed by 1 and 3, and worth stating): `good x →
   good (x.partiallyEvaluate ...)`, if true; otherwise the strongest true form.
3. **Partial evaluation is idempotent** (P-31): evaluating again with the same function changes
   nothing: `(x.partiallyEvaluate f).partiallyEvaluate f = x.partiallyEvaluate f`. State it for a
   map and for a decision. Find the premises under which it is true (none, `wellFormed`, `good`)
   and give a counterexample for each premise you need.
4. **A total function leaves nothing conditional** (P-28): with
   `fun c => (evaluateConditionFn c).toConditionEvaluationResult` for an `evaluateConditionFn :
   Condition ConditionsData → BooleanOrError`, the result of partial evaluation of a decision is
   unconditional (the map-level version exists: `PartiallyEvaluateBooleanOrError`).
5. In `Examples/NonVacuity.lean`: one concrete nested union decision (a union with a union child,
   conditions maps with all three effects) on which 1, 3 and 4 are instantiated, with `decide`
   examples showing the possible decisions before and after a partial evaluation that really
   shrinks them.

If a statement is false as written, do not weaken it silently: prove the counterexample, state
the strongest true version, and say so in the report.

## Documents

Append every statement you add to `docs/reviews/lean-spec-update/SPEC_CHANGES.md` under a
heading "Added" (name, file, one line), and add rows to the table "What a condition and a map
mean" in `docs/properties.md` (KEP property P-25, P-28, P-31).

## Report

`/local/home/luxask/code/wt/kca-review/followon/part4a-decision-report.md`: the statements as
written, premises and their counterexamples, commits on `wip-decision`, the `check.sh` result,
what is not done. If you are stuck on one item for more than 40 minutes, commit what builds,
report, and stop. Reply with the path and a three-line summary.
