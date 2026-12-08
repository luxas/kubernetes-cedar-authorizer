# Part 4a (recipe half): report

Worktree `/local/home/luxask/code/wt/kca-2-union-recipe`, branch `wip-recipe`, nothing pushed.

## Commits
- `14783ee` items 1 and 2 together (SoundOfPlain, LawfulOfPlainOn, unaware, examples). They share files, so not split.
- `749ebf2` item 3 (servedWith, request-level statements, counterexample).
- `57bec24` steering fix: `unaware.evaluateConditions _ _ := .deny`, doc cites `interfaces.go:133-145` (`AuthorizerFunc`). `LawfulOfUnaware` and its proof unchanged and still hold (no conditional refinement exists).

## check.sh
`scripts/check.sh` rc=0 at each commit (last run on `57bec24`): sorry 0, environment audit 1102 declarations, 45 statements, 0 violations. `docs/status.md` regenerated and committed.

## Statements (all in `lean/K8sAuthz/Spec/`; proofs in `Proofs/`, audit lines in `Proofs/Audit.lean`, `scripts/Axioms.lean`)
- `SoundOfPlain` / `sound_of_plain`, `LawfulOfPlainOn` / `lawful_of_plain_on` (`Authorizer.lean`), premises as in the brief.
- `unaware`, `LawfulOfUnaware` / `lawful_of_unaware` (`Authorizer.lean`).
- `servedWith`, `ServedWithSelf` / `servedWith_self`, `ServedWithNeedsAllowPossible` / `servedWith_needs_allow_possible` (`Enforcement.lean`).
- `RequestEnforcementForward` / `request_enforcement_forward`, `RequestEnforcementExact` / `request_enforcement_exact`, `CommittedEnforcementForward` / `committed_enforcement_forward` (`Hypotheses.lean`).
- Examples: `failsClosedAuthorizer_lawful` now by `lawful_of_plain_on`; `remoteAuthorizer_lawful` (Deny + Allow condition, `full` can be Deny, Domain = remote answer arrived, fails closed with the map's failure decision outside), `remoteAuthorizer_not_lawful_everywhere`; `unawareMembers_lawful` plus `decide` examples of `served`; `request_enforcement_forward_needs_evaluatorIsIssuer` (Counterexamples).

## Premises: what changed and why
- `SoundOfPlain` premises as in the brief were sufficient and none superfluous. `authorize` clause is `authorizeNotMorePermissive` verbatim.
- `LawfulOfPlainOn`: the map-fold-is-`full` premise is `∀ f, interpretation d = some f → m.evaluate f = full` (existence of `f` comes from the Sound premise), the weakest form.
- `lawful_of_plain` is re-proved from `lawful_of_plain_on` (short); its statement is unchanged.
- `EvaluatorIsIssuer`: only its second component (equal `evaluateConditions`) is used; the `conditionsAwareAuthorize` equality is superfluous for these theorems since `servedWith` reads the issuer's decision.
- `RequestEnforcement*` take the issuer decision at `attributesOf request` and data `conditionsDataOf request`. `CommittedEnforcementForward` takes `W.Consistent attributes (conditionsDataOf validated)` instead of `ConsistencyEstablished` (that one is per request).
- The remote example uses its own world (`remoteWorld`, data = `Bool × Bool`) so the domain depends on the data, since `evaluateConditions` sees only the decision and the data.

## Docs
`docs/reviews/lean-spec-update/SPEC_CHANGES.md` new heading "Added"; rows in `docs/properties.md`.

## Not done
Items 1 and 2 are one commit, not two. No mutation checks on the new recipe premises beyond the examples (`remoteAuthorizer_not_lawful_everywhere` shows the Lawful domain is needed).

# Part 5 fix round

Branch `wip-recipe` (tip of `2-lean-union-proofs` at `0c50abd`, then two commits): `a249dd3` (items 1-5, 8, 9), `c6b9f38` (items 6, 7, 10-13). `scripts/check.sh` rc=0 at both: sorry 0, 61 statements, 0 violations. Nothing pushed. Every addition is listed under "Added (part 5 fix round)" in `docs/reviews/lean-spec-update/SPEC_CHANGES.md`.

Mutation checks used scratch copies of the tree (`$KIROCREW_SCRATCH/p5`, `mutate.py`, `mutate2.py`): apply the reviewer's edit; where the edit breaks old proofs, replace every failing proof under `Proofs/` by `sorry` (a repair that keeps all statements) and see which new statement or example then fails.

| Item | Added | Mutation check |
|---|---|---|
| 1 | `ConditionsMap.PartiallyEvaluateResidual` (`Spec/Evaluate.lean`), proof `partiallyEvaluate_residual` | M3, R1-R5, RALL, M1: proof of the new statement fails (statement false). |
| 2 | `ConditionsMap.PartiallyEvaluateKeepsErrorCountInAllowEffect`, proof `partiallyEvaluate_keeps_errorCount_in_allowEffect`. True as stated (agreement on all conditions plus Deny and NoOpinion conditions false under `evaluateConditionFn`). | M1: its proof fails. |
| 3 | `ConditionsAwareDecision.BuildUnionOfInvalidNames` (`Spec/ConditionsAwareDecision.lean`), `buildUnion_of_invalidNames` | B1: fails. |
| 4 | `UnawareEvaluateConditions` (`Spec/Authorizer.lean`), `unaware_evaluateConditions` | U1, U2: only this proof fails (nothing else caught them). |
| 5 | `ServedWithUnconditional`, `ServedWithDependsOnEvaluateConditionsOnly` (`Spec/Enforcement.lean`), `servedWith_of_unconditional`, `servedWith_of_evaluateConditions`; example `servedWith toyAuthorizer unawareDeny (some true) true = true` | S3: both statement proof and the example fail. S1: `request_enforcement_forward_needs_same_evaluateConditions` and `..._needs_evaluatorIsIssuer` fail. S8: `..._needs_evaluatorIsIssuer` fails. |
| 6 | `Examples/Counterexamples.lean`: `request_enforcement_forward_needs_consistency`, `committed_enforcement_forward_needs_validated`, `request_enforcement_exact_needs_domain`, `sound_of_plain_needs_selfEvaluationAgrees` (with `liarAuthorizer`), `request_enforcement_forward_needs_same_evaluateConditions`. `EvaluatorIsIssuer` unchanged; doc comment says the theorems use only the second conjunct. | See item 5 (S1, S8). Dropping the premise itself is shown by each counterexample being a satisfiable instance of all other premises. |
| 7 | `Examples/NonVacuity.lean`: `request_enforcement_forward_toy`, `request_enforcement_exact_toy`, `committed_enforcement_forward_toy`, `request_enforcement_exact_remote` (full can be Deny, Domain not everything), `sound_of_plain_remote`, `servedWith_self` and `servedWith_needs_allow_possible` instances, decision-level `partiallyEvaluate_good`, `effectiveResult_eq_effectiveConditionEvaluationResult` instance | H1, H3 (EvaluatorIsIssuer weakened/True): the `*_evaluatorIsIssuer` instances fail. H4: `*_consistencyEstablished` instances fail. H5: `committed_enforcement_forward_toy` fails. H6 (`SelfEvaluationAgrees := True`): old self-evaluation instances fail. |
| 8 | Doc comments: `ConditionsAwareDecision.PartiallyEvaluateBooleanOrError` (first half of P-28 only, no tree-level semantics on purpose) and `docs/properties.md`; `RequestEnforcementForward`, `CommittedEnforcementForward` (restate `EnforcementForward`, do not model the Go request path) | n/a |
| 9 | `ConditionsMap.PartiallyEvaluateBooleanOrErrorErrorCount`, `partiallyEvaluate_booleanOrError_errorCount`. True as stated. | M10, M11, M12, M13, M13b: its proof fails. |
| 10 | `denyFirstMembers_lawful`, `allowFirstMembers_lawful` (by `union_lawful`), `rfl` examples that the issued decision is the unconditional Deny / Allow, `served` examples | M18: checked in a Spec-only build with the examples' definitions: the Deny example fails (base passes). Not through `mutate2` because M18 breaks a mutual proof in `Proofs/Union.lean` that cannot be sorried mechanically. |
| 11 | `lostDenyAuthorizer_not_sound`, `tooPermissiveAuthorizer_not_sound`, `stricterAuthorizer_authorizeNotMorePermissive` | M34: `stricterAuthorizer_authorizeNotMorePermissive` fails. The first two do not distinguish M34 (the second conjunct of `authorizeNotMorePermissive` already fails them). |
| 12 | `unclampedAuthorizer` (not `Sound`, `unclampedAuthorizer_not_sound`), examples: its evaluator returns Allow, `served = false` by `decide`, `guard` gives Deny | **M82 is an equivalent mutant**: dropping `guard` from `served` changes nothing. A result that is served is Allow; the `possibleDecisions.has .allow` filter before it already showed Allow is possible, so the clamp keeps it. What makes `served = false` in the example is the filter. The `served` doc comment already said the two clamps agree. Nothing can pin M82; I did not add a statement. |
| 13 | `exampleResult`, `exampleIssuer` and `rfl`/`decide` examples: false and unevaluatable Deny condition shrinks to the unevaluatable one; NoOpinion residual keeps the Allow list; Deny error and NoOpinion error decide at once with their error; Allow condition that errors or is false gives NoOpinion with one error; a true Allow beats an error; errored Allow conditions are kept next to an open one (F-9) | M05, M07, M35, M37, M50, M50c, M50b: an example fails in each. |

## Reviewer items not done (recorded as follow-ups by someone else)
Unconsumed parts of `plainRefinements` (M54, M55), `Guarded.unconditionalFailsClosed` (G2), the conditional conjunct of `FailClosedIsDeny` (M84), `unionDomain []` (M76), the sublist clauses of `ConditionsMap.Refines` (M16). Also: M82 (equivalent), see item 12. Items 1 and 2 of the first round remain one commit.
