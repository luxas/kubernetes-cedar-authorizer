# Lean mutation check 1: `CedarK8s/Spec/Authorizer.lean`

Setup: Lean v4.36.0, scratch worktree `/local/home/luxask/code/wt/kca-mutation-lean` (detached at `3-lean-cedar`, `4d4ac54`), one mutant at a time, `lake build CedarK8s` in `lean/`, then `git checkout -- .`. Unmutated baseline: `Build completed successfully (452 jobs)`.
Each mutant is a one-hunk edit to `lean/CedarK8s/Spec/Authorizer.lean` only. Every mutant type-checks in the Spec; every failure is in a proof file.
A mutant is KILLED when a named theorem in `lean/CedarK8s/Proofs` fails to build. The failing theorem is reported by `file:line` mapped to the enclosing declaration.

Caveat on the method: the proof modules form a chain `Residuals → Issued → Decision → Authorizer → Statements → Audit → Examples/NonVacuity`, with `Relation` on the side. Lake does not build a module whose import failed. So the table lists the first failing theorems. Later statements (`Statements`, `Audit`, `Examples`) were not elaborated for these mutants, and the table does not show whether they would also break.

## Results

| # | Mutant (change in Spec/Authorizer.lean) | Killed by (theorem, file) |
|---|---|---|
| M1 | `fullDecision`: forbid fires only if `isTrue` (drop `isError`) | `full_eq_fullOfResiduals` (Proofs/Issued); `fullDecision_le_isAuthorized`, `fullDecision_eq_isAuthorized_of_no_erroring_forbid` (Proofs/Relation) |
| M2 | `conditionsMapOfResiduals`: `denyConditions := []` | `deny_any_iff` (Issued) |
| M3 | `staticResult`: `hasError` gives `.false` instead of `.error` | `staticResult_agrees` (Residuals) |
| M4 | `conditionOutcome`: undecodable gives `.false` instead of `.error` | `conditionOutcome_conditionOf`, `staticConditionResult_agreesOn` (Residuals) |
| M5 | `evaluateConditions`: evaluate the map with `denyConditions := []` | `cedarAuthorizer_sound`, `cedarAuthorizer_lawful`, `cedarAuthorizer_guarded` (Proofs/Authorizer) |
| M6 | `conditionsAwareAuthorize`: Cedar partial-evaluation failure gives `.unconditional .noOpinion` | `issued_faithful` (Decision, l.106) |
| M7 | drop `limitConditions` (`x`) | `limitConditions_good`, `limitConditions_ne_union`, `issued_faithful`, `issued_exact` (Decision) |
| M8 | `limitConditions` clamps to `.unconditional .allow` | `issued_faithful` (Proofs/Decision) |
| M9 | `fullDecision`: an erroring permit counts as satisfied | `full_eq_fullOfResiduals` (Issued); `fullDecision_le_isAuthorized`, `fullDecision_eq_isAuthorized_of_no_erroring_forbid` (Relation) |
| M10 | `Domain := True ∨ …` (trivially true) | `issued_exact` (Decision) |
| M11 | `staticResult`: open residual gives `.true` instead of `.unevaluatable` | `staticResult_agrees` (Residuals, l.89) |
| M12 | `interpretation` always `none` | `interpretation_of_issued_map` (Authorizer) |
| M13 | swap forbid/permit effect when building the map | `deny_any_iff`, `allow_any_iff` (Issued) |
| M14 | off-by-one limit: `<` instead of `≤` | `limitConditions_ne_union`, `issued_faithful`, `issued_exact` (Decision) |
| M15 | `conditionsMapOfResiduals`: do not filter out `false` residuals | `deny_any_iff`, `allow_any_iff` (Issued) |
| M16 | `staticResult`: satisfied gives `.false` | `staticResult_agrees` (Residuals, l.84) |
| M17 | `decodeCondition`: ignore the condition type tag | `decodeCondition_conditionOf_none` (Residuals) |
| M18 | `Domain`: drop the "every non-false residual is encodable" clause | `issued_exact` (Decision) |
| M19 | `evaluateConditions` on a non-map decision returns `.allow` instead of `failureDecision` | `cedarAuthorizer_guarded` (Authorizer) |
| M20 | `conditionsAwareAuthorize`: drop forbid residuals before issuing | `issued_faithful`, `issued_exact` (Decision) |
| M21 | `staticResult`: test `hasError` before `satisfied`/`isFalse` | `staticResult_agrees` (Residuals, l.84/86) |
| M22 | `conditionOf`: `description := ""` instead of the policy id | **SURVIVED** (build succeeds, exit 0) |
| M23 | `conditionOf`: unencodable residual keeps `residualPolicyType` instead of `unencodableResidualPolicyType` | `decodeCondition_conditionOf_none` (Residuals) |
| M24 | `staticResult`: an erroring permit gives `.false` instead of `.error` | `staticResult_agrees` (Residuals, l.88) |
| M25 | map also puts the forbid conditions into `noOpinionConditions` | `evaluate_conditionsMapOfResiduals` (Issued) |
| M26 | partial-evaluation failure gives `.unconditional .allow` | `issued_faithful` (Decision, l.106) |
| M27 | `conditionOutcome`: undecodable gives `.true` | `conditionOutcome_conditionOf`, `staticConditionResult_agreesOn` (Residuals) |

M1–M12 were the requested mutants, M13–M27 are additions. Killed: 26 of 27. Survived: M22.

## Surviving mutant

**M22: `description := residualPolicy.id` replaced by `""`.** No theorem mentions `Condition.description`. It carries the human-readable policy id to the user in Kubernetes. Nothing in the proofs relies on it, because the `id` field (via `codec.conditionId`) is the only field the semantics reads.

Proposed deterministic statement (kills M22, and `rfl` suffices since `conditionOf` unfolds by `match`):

```lean
theorem conditionOf_description (r : Cedar.TPE.ResidualPolicy) :
    (conditionOf configuration r).description = r.id := by
  unfold conditionOf; split <;> rfl
```

Optionally add the same fact for `id` (`= configuration.codec.conditionId r.id`) so a regression in either label field is caught, and one `example` in `Examples/NonVacuity.lean` that reads `description` of a concrete issued condition, to tie it to the Rust `description` field.

## Observations

- Most mutants die in helper lemmas (`Residuals`, `Issued`, `Decision`, `Relation`), not directly in the final `Statements` abbrevs. That is fine as a kill (the lemmas are named theorems and the final statements depend on them), but it means the final statements were never exercised by these runs because of the import chain. A stronger check would copy each final statement into a stub that `sorry`s its helper dependencies, or run mutants with the helper lemmas `sorry`d, so that the final statement and `Examples` must fail by themselves. This was not done.
- `Domain` mutants (M10, M18) are caught only by `issued_exact`. If that theorem were weakened, the encodability and limit clauses of `Domain` would go untested. An example with a residual that cannot be encoded (`encode = none`), showing that the decision is the fail-closed one off the domain, would pin them independently.
- No mutant on the limit comparison survived (M14), so the boundary `length = conditionLimit` is covered by the proofs.

## State

The scratch worktree was restored with `git checkout -- .` after each mutant and `git status --short` is empty. `/local/home/luxask/code/wt/kca-3-lean-cedar` was only read (for `.lake`) apart from this report. Nothing was committed. Mutant patch scripts: `/tmp/mut/*.py` (generator `/tmp/mut/gen.py`, runner `/tmp/mut/run.sh`), logs `/tmp/mut/M*.log`.
