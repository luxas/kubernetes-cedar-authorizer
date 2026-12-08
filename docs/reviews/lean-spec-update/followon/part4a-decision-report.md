# Part 4a (decision level): partial evaluation on the spec

Worktree `/local/home/luxask/code/wt/kca-2-union-decision`, branch `wip-decision`, one commit `b89175d` (on top of `7fd512f`). Not pushed.
`scripts/check.sh`: verdict PASS (`lake build` ok, `sorry` 0, environment audit 1134 declarations, 44 statements, 0 violations, Rust 39/1/0). `docs/status.md` regenerated and committed.
Unavailable MCP server in this session: `chorus:chorus` (failed to start; not needed).

## Statements (all in `/local/home/luxask/code/wt/kca-2-union-decision/lean/K8sAuthz/Spec/Evaluate.lean`, after the definitions)

| Statement | Premise | Proof |
|---|---|---|
| `ConditionsMap.PartiallyEvaluatePossibleDecisions`: `∀ r m d, (m.partiallyEvaluate r).possibleDecisions.has d → m.possibleDecisions.has d` | none | `ConditionsMap.partiallyEvaluate_possibleDecisions` (`Proofs/Evaluate.lean`) |
| `ConditionsMap.PartiallyEvaluateGood`: `(m.partiallyEvaluate r).good = true` | none | `ConditionsMap.partiallyEvaluate_good` |
| `ConditionsMap.PartiallyEvaluateIdempotent`: `(m.partiallyEvaluate r).partiallyEvaluate r = m.partiallyEvaluate r` | none | `ConditionsMap.partiallyEvaluate_idempotent` |
| `ConditionsAwareDecision.PartiallyEvaluatePossibleDecisions` (P-25) | `x.wellFormed = true` (`good` not needed) | `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions` (`Proofs/EvaluateDecision.lean`, new file, imported by `Proofs/Audit.lean`) |
| `ConditionsAwareDecision.PartiallyEvaluateGood`: `x.wellFormed → (x.partiallyEvaluate r).good` (so good stays good) | `x.wellFormed = true` | `ConditionsAwareDecision.partiallyEvaluate_good` |
| `ConditionsAwareDecision.PartiallyEvaluateIdempotent` (P-31) | none | `ConditionsAwareDecision.partiallyEvaluate_idempotent` |
| `ConditionsAwareDecision.PartiallyEvaluateBooleanOrError` (P-28): `(x.partiallyEvaluate (fun c => (e c).toConditionEvaluationResult)).isUnconditional = true` | none | `ConditionsAwareDecision.partiallyEvaluate_booleanOrError` |

For a map, the possible decisions of `ofConditionsMap m` and of `.conditionsMap m` are both `m.possibleDecisions` (lemma `possibleDecisions_ofConditionsMap`), so the map statement is stated against `m.possibleDecisions`.

## Premises and counterexamples (`Examples/Counterexamples.lean`)

- P-25 needs `wellFormed`; `good` is stronger than needed. Two counterexamples, both with the function `fun _ => .unevaluatable`:
  - `partiallyEvaluate_possibleDecisions_needs_valid_names`: `union [("", allow)]`. Possible {Allow}; after partial evaluation the builder fails closed to an unconditional NoOpinion.
  - `partiallyEvaluate_possibleDecisions_needs_wellFormed_children`: `union [("outer", union [("", allow)])]`. The top-level name is valid, a child is not; same effect. So the premise is the full recursive `wellFormed`, not only `namesAreValid` at the top.
- `PartiallyEvaluateGood` (decision) needs `wellFormed`: `partiallyEvaluate_good_needs_wellFormed`. An ill-formed second child is added unevaluated after a conditional first child, and the result is not well-formed. (Every child that is evaluated is good, only the unevaluated tail is not.)
- Idempotence (map and decision) and P-28 hold without any premise, so there is no counterexample: an invalid union fails closed to an unconditional decision, which is a fixed point, and for a total function an invalid union is unconditional as well. Unlike the mirror's P-28, the statement is only "unconditional"; the mirror's equality with the full evaluation is not stated here (no decision-level `evaluate` on the spec).

## Non-vacuity (`Examples/NonVacuity.lean`)

`nestedDecision`: a union whose first child is a union (a map with a Deny, a NoOpinion and an Allow condition, and an Allow map) and whose second child is an Allow map. With `denyConditionFalse` (the Deny condition is false, the others unevaluatable): possible decisions go from {Allow, Deny, NoOpinion} to {Allow, NoOpinion}, result still conditional and good. `decide` examples plus instances of the P-25 and P-31 theorems; with a total function (`onlyAllowConditionHolds`) the result is an unconditional Allow with possible decisions {Allow} (P-28 instance). Counts: 14 new `example`s and 3 new counterexample theorems, all compiled by `decide` or by the theorem.

## Other files

`Proofs/Audit.lean` (7 lines + import), `lean/scripts/Axioms.lean` (10 lines), `docs/properties.md` (7 rows, P-25/P-26/P-28/P-31), `docs/reviews/lean-spec-update/SPEC_CHANGES.md` (section "Added"), `docs/status.md` (regenerated). No existing statement or definition changed; `lean/mirror`, `lean/CedarK8s`, `crates/` untouched.

## Not done

- No mutation check (reverting the implementation to see the new tests fail) beyond the three counterexamples, which show the premises are load-bearing.
- No decision-level statement that the partially evaluated decision means the same as the original (P-27, confluence), and no proof of equality with a decision-level full evaluation (the mirror's P-28 second conjunct); not asked.
