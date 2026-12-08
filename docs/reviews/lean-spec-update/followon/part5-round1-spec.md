# Part 5, round 1, brief S: the new spec statements, mutations, instances

Reviewed: worktree `kca-2-union-bridge` at `823bfb7`, range `e4778d8..823bfb7`, `lean/K8sAuthz/{Spec,Proofs,Examples}`,
`scripts/check.sh`, `lean/scripts/Axioms.lean`. Nothing in any repository or worktree was modified. All experiments are
under `$KIROCREW_SCRATCH/rv` (= `/home/luxask/.kiro/crew/scratch/c320b947/rv`): `mutbase` (Spec/Proofs/Examples without the
mirror, builds in 8 s), `mw_<id>` (one mutation each), `nv/K8sAuthz/Examples/NV2.lean` (new instances and counterexamples,
compiles), `tools/Falsify.lean` (fuzzer), `full` (whole repo copy for `check.sh`, `cargo` replaced by a stub that prints one
passing test line; the Lean steps are real).

Findings: BLOCKER 0, MAJOR 4, MINOR 12.

## Findings

### MAJOR

**M-1. Partial evaluation of a map is not pinned to prune its residual.** `Spec/Evaluate.lean`, `partiallyEvaluateWithErrorCount`.
Replace the three residual lists by the unfiltered lists (Deny phase `⟨D,N,A⟩`, NoOpinion phase `⟨[],N,A⟩`, Allow phase `⟨[],[],A⟩`,
i.e. keep false conditions and decide only when a decision is reached). After editing only the proof of
`ConditionsMap.partiallyEvaluate_refines` (three `ofConditionsMap_refines` calls, `Sublist.refl` instead of `filter_sublist`, `simp [evaluate, hDf, hNf]`),
`lake build K8sAuthz` is green: every statement and every example still compiles. Witness: `mw_RALL` (`lake build K8sAuthz` ends "Build completed successfully (42 jobs)").
Single-effect variants R2 (NoOpinion list), R3 (Allow list), R4 (Allow residual keeps Deny list), M3/R5 (Deny list) are green the same way after the same proof edit
(`mw_M3r`, `mw_RALL`); only R1 (NoOpinion residual keeps the Deny list) is caught, by one example (`NonVacuity.lean:775`, "Deny is no longer possible").
The fuzzer (60000 random trees and maps, all eight decision-level and map-level statements as executable checks) finds no counterexample for R1..R5/M3.
Every statement about the residual is an inequality (`Refines` with `Sublist`, possible decisions never grow, good, idempotent), and all hold for a function that never prunes.
Fix: one statement that the residual of a deciding-free effect is exactly the unevaluatable conditions (`remaining.denyConditions = D.filter isUnevaluatable` and so on), or an example per phase.

**M-2. The owner's decision F-9 (errored Allow conditions stay in the residual) is not pinned.** `Spec/Evaluate.lean`, Allow phase, `isUnevaluatable || isError`.
Mutation M1 drops `|| isError` (so the Allow residual keeps only unevaluatable conditions, which is Go's current rule for the residual). Only the proof of `partiallyEvaluate_refines`
needs one changed line (`any_congr_filter A _ _ (fun c hc hk => (hA c hc).not_isTrue (all_false_of_any hAt' c hc) hk)`); then the build is green, all statements and examples (`mw_M1r`).
The only statement about error counts is the negative existential `PartiallyEvaluateDoesNotPreserveErrorCount`; nothing says the Allow phase keeps the count that F-9 asked for ("keep the same error outputs").
Fix: state `errorCountAfterPartialEvaluation = evaluateErrorCount` for the Allow phase (the case the file header promises), with an example.

**M-3. The fail-closed rebuild of an invalid union is not pinned.** `Spec/ConditionsAwareDecision.lean`, `buildUnion`.
Replace `.unconditional (union inner).failureDecision` by `.unconditional .noOpinion` (fail open). One line of proof repair
(`Proofs/EvaluateDecision.lean`, the type of `hb` in `partiallyEvaluate_idempotent'`), then the whole build is green (`mw_B1r`).
Witness that behaviour changed: in `mutbase`, `((.union [("", .unconditional .deny), ("", .unconditional .allow)] : ConditionsAwareDecision Unit).partiallyEvaluate (fun _ => .unevaluatable)).foldDown = .noOpinion`
is refuted by `decide` (original gives Deny); in `mw_B1r` it holds. All statements that mention the rebuild (`GoodBuildUnion`, `FoldDownBuildUnion`, P-25, P-28, Good) assume valid names; Idempotent holds for any fixed point.
The sibling mutations B2 (fail to Deny) and B4 (no name check) are caught, but only by the counterexamples `partiallyEvaluate_possibleDecisions_needs_valid_names` (`Counterexamples.lean:170,182`), not by a statement.
(The bridge may pin this against the mirror; not checked, out of the build scope of this brief.) Fix: a statement `buildUnion inner = .unconditional (union inner).failureDecision` when the names are invalid, and use it in P-25/P-28 docs.

**M-4. `PartiallyEvaluateBooleanOrError` is labelled P-28 but states less than P-28.** `Spec/Evaluate.lean` (decision level).
KEP `review/kep.md:1306-1307`: partial evaluation with a total evaluator equals full evaluation (P-28), for well-formed names. Mirror `P_28_total_is_full`
(`lean/mirror/authorizer/evaluate_properties.lean:613`): `(peval d o).IsUnconditional ∧ (peval d o).dec? = some (refSem o d)` for `WF d`. The spec states only `isUnconditional = true`
(for every tree, no premise), the map level states the equality (`= .unconditional (m.evaluate f)`). The spec has no tree-level full evaluation to state it against; for unions the equality exists only through
`PartialEvaluationExact`/`union_lawful` with a `Lawful` authorizer, which is a different (and agreement-premised) statement. P-31 and P-25 do match the mirror (same premises: none, `WF`).
Fix: either rename the statement and its doc to what it says ("a total function leaves nothing conditional") or add the equality for a decision tree using `unionEvaluateConditions` members.

### MINOR

**m-1. `servedWith` is pinned to the evaluator only through one counterexample.** `Spec/Enforcement.lean`. Mutation S3 (the unconditional case reads the *evaluator's* decision) is green after a 2-line repair
of `servedWith_of_evaluatorIsIssuer` using `h.1` (`mw_S3r`): all statements and examples stay provable. S1 (ignore the evaluator, use the issuer) and S8 (evaluate the evaluator's own decision) keep every statement true and are caught
only by `request_enforcement_forward_needs_evaluatorIsIssuer` (`Counterexamples.lean:156`, a `decide`). The doc says "The filter and the unconditional case read the issuer's decision" and no theorem says so; the three request-level statements only use `EvaluatorIsIssuer`, which forces equality. Fix: `servedWith_unconditional_reads_issuer` as an `rfl` lemma / statement, or an example with `issuer.conditionsAwareAuthorize ≠ evaluator.conditionsAwareAuthorize`.

**m-2. `EvaluatorIsIssuer` has an unused conjunct, and the repository's counterexample refutes it through that conjunct.** `Spec/Hypotheses.lean`. The first conjunct (`conditionsAwareAuthorize` equal) is never used: weaken the definition to `issuer.evaluateConditions = evaluator.evaluateConditions`, change `h.2` to `h` in `servedWith_of_evaluatorIsIssuer` and the counterexample's `congrFun h.1 none` to a test of `evaluateConditions`; everything is green (`mw_H1r`). The counterexample `request_enforcement_forward_needs_evaluatorIsIssuer` uses `allowEverythingAuthorizer`, which differs from `toyAuthorizer` in `conditionsAwareAuthorize` too, so it shows the unused conjunct, not the necessary one. NV2 `forward_needs_same_evaluateConditions` (same `conditionsAwareAuthorize`, different `evaluateConditions`; served although `toyFull` is not Allow) compiles. Fix: weaken the definition or add that counterexample.

**m-3. `unaware.evaluateConditions` is unpinned.** `Spec/Authorizer.lean`. U1 (`.noOpinion`) and U2 (`.allow`) leave every proof, statement and example compiling unchanged (`mw_U1`, `mw_U2`, `lake build` green, no edit). The doc says Deny for every input (Go `AuthorizerFunc.EvaluateConditions`, `interfaces.go:141-143`: Deny plus `ErrorConditionEvaluationNotSupported`); `Lawful` constrains `evaluateConditions` only on conditional refinements, and `unaware` has none; the union never calls it for an unconditional child. Fix: `theorem unaware_evaluateConditions : (unaware f).evaluateConditions x d = .deny := rfl` as an audited statement, or `Guarded (unaware f)`-style statement. U3 (decision always NoOpinion), U4 (`authorize` constant Allow), U5 (interpretation `some`) are caught by `LawfulOfUnaware`.

**m-4. Counterexamples missing for premises of the new statements.** `Examples/Counterexamples.lean` only adds `request_enforcement_forward_needs_evaluatorIsIssuer` (see m-2) and `SoundExceptDenyFaithful`. No example shows that these are needed: `ConsistencyEstablished`, `CommittedIsValidated`, `Domain` in `RequestEnforcementExact`, and the new `SelfEvaluationAgrees` premise of `SoundOfPlain`/`LawfulOfPlain`/`LawfulOfPlainOn`. Each compiles in scratch (`NV2.lean`, all premises but one hold): `forward_needs_consistency` (attributes `some true`, data `false`), `committed_needs_validated` (validated data `true`, committed data `false`), `exact_needs_domain` (`remoteAuthorizer`, request `(false,true)`), `soundOfPlain_needs_selfEvaluationAgrees` (`liarAuthorizer`: own evaluate says false, interpretation says true; the seven other premises hold, `¬ SelfEvaluationAgrees`, `¬ Sound`). Under Go's order a condition that disagrees changes a result: `(liarAuthorizer.conditionsAwareAuthorize none).partiallyEvaluate (effectiveConditionEvaluationResult (fun _ => .true) true) = .unconditional .noOpinion`, while `fun _ => .true` alone gives Allow (`rfl`). Existing: `union_needs_denyFaithful` (premises satisfied except the clause, checked), `partiallyEvaluate_*_needs_*` (each satisfies every premise but `wellFormed`, checked by `decide`).

**m-5. No compiled instance in the repository for several new statements.** Searched `Examples/` and the bridge examples: no application of `request_enforcement_forward`, `request_enforcement_exact`, `committed_enforcement_forward`, `servedWith_self`, `servedWith_needs_allow_possible`, `sound_of_plain` (only inside `lawful_of_plain_on`), `partiallyEvaluate_good` (decision level), `effectiveResult_eq_effectiveConditionEvaluationResult`. None is unsatisfiable: NV2 builds instances with non-trivial data: a conditional decision (`toyAuthorizer`, `none` attributes), an evaluator that differs from the issuer as a record (`toyEvaluator`: other `authorize` and `interpretation`), a `full` that can be Deny and a non-total `Domain` (`remoteAuthorizer`, `remoteFull`, domain `d.1 = true`), `SoundOfPlain` applied directly to `remoteAuthorizer`, `Good` on `nestedDecision`. `LawfulOfUnaware`, `LawfulOfPlainOn`, `Effective...AgreesWithInterpretation`, P-25/P-31/P-28 have instances (`unawareMembers_lawful`, `failsClosedAuthorizer_lawful`, `remoteAuthorizer_lawful`, `NonVacuity.lean:779-805`). `Sound.selfEvaluationAgrees` is satisfied non-vacuously by a union whose member carries self-evaluating conditions (`threeMembers_lawful`, member `toyMember` with `dataIsTrue.evaluate := some _`; the union's own clause is vacuous because `interpretation := none`, the members' clauses are inputs of `union_sound`); all other `Sound` instances (`selfEvaluationAgrees_of_evaluate_none`) satisfy the clause trivially, so they mean what they did before.

**m-6. P-25 `PartiallyEvaluatePossibleDecisions` premise is stronger than needed.** `Spec/Evaluate.lean`. KEP `kep.md:1264-1266` asks for well-formed names. The statement asks `wellFormed`, which also demands that every map has a Deny or Allow condition. Fuzz (`tools/Falsify2.lean`, 200000 trees): 4815 trees with valid names at every level but a NoOpinion-only/empty map: P-25 holds in all (0 failures); `Good` does fail for 10 of them, so `wellFormed` is needed there. Not proved; fix: premise "names valid at every level" (and keep `wellFormed` for Good).

**m-7. Lazy tail of partial evaluation is not pinned (by reading, not mechanised).** Mutation P4 (keep partially evaluating the children after the first conditional one instead of adding them unevaluated, the Go comment at `evaluate.go:256-262`) is not falsified by the eight decision/map statements (fuzz 60000, `mw_P4`: 0), and `union_partialEvaluationSafe` plausibly stays true because each member's refinements accept its own partially evaluated decision. I did not re-prove the broken helper lemmas (`childrenRefine_partiallyEvaluateChildren` and 8 others), so this is a reading, not a green build. P1 (no `buildUnion`), P2, P3, P5, A1..A4 are caught (table).

**m-8. `RequestEnforcementForward` and `CommittedEnforcementForward` add no content to `EnforcementForward`.** Proofs are `rw [servedWith_of_evaluatorIsIssuer hE]; exact enforcement_forward ...`, and `CommittedIsValidated` is `validated = committed`, a `subst`. They name hypotheses; they do not check the Go enforcement path. Fine if intended; the docs ("what is committed is allowed") read stronger.

**m-9. `scripts/check.sh` and the audit do not cover `lean/mirror`.** The environment audit visits modules whose root is `K8sAuthz` or `CedarK8s`. In `full`, all of these pass (rc 0, verdict PASS): `theorem t : (1:Nat) = 2 := by admit` in `lean/mirror/authorizer/x.lean` (C9); `sorryAx _ false` (C9b); a new `axiom` (C9d, `docs/status.md` prints the axiom count but does not fail); `by native_decide` (C9g); `by sorry` after a line `def s : String := "/-"` (C9f: the comment stripper does not know strings, so the rest of the file counts as a comment). Caught: `sorry` on a line after `"--"` (C9e, regex), `sorry` in K8sAuthz after `"/-"` (C10, by the environment audit). Any mirror theorem that a bridge theorem uses is audited through `K8sAuthz.Bridge.*` (collectAxioms is transitive), so the gap is mirror theorems that nothing in K8sAuthz uses. Fix: run `#audit_own_declarations` over the `authorizer`, `union`, ... roots too, or reject `admit|sorryAx|native_decide|^axiom` in the text step.

**m-10. An unproved statement spelled `structure ... : Prop` or `inductive ... : Prop` under `Spec/` passes.** C7b/C7c, rc 0, 54 statements, 0 violations. `def X : Prop`, `@[reducible] def X : Prop`, `abbrev X : Prop` (C7, C7e, C16), with or without `variable`, are caught (C7d is caught by the text step only). By design `Sound`/`Lawful` are `structure ... : Prop`, so it cannot be refused outright; the audit could require every `Prop` structure under `Spec/` to be listed or to have an instance in `Examples/`.

**m-11. Proof carried as data under `Spec/` passes** (`def c : PLift (2+2=4) := ⟨rfl⟩`, `def w : {n : Nat // n = n} := ⟨0, rfl⟩`, a structure with a `Prop` field, C6c/C6d, rc 0). A false proof via `sorryAx` in such data is caught (C6b). Recorded as FU-18.

**m-12. `Proofs/Audit.lean` is matched to statements by the last name component.** `ConditionsMap.PartiallyEvaluateGood` and `ConditionsAwareDecision.PartiallyEvaluateGood` (and Idempotent, BooleanOrError, PossibleDecisions) share a short name. Deleting the line for one and adding any duplicate line keeps `statements = audited` and passes (C13, rc 0). Harmless today because the environment audit proves every statement has a theorem; the text step's claim is weaker than its message. Also: a statement made trivially `True` with a matching trivial proof passes (C14), unavoidable.

## Questions answered (brief item 1)

- `Sound.selfEvaluationAgrees`: see m-5. For a union it is vacuous (`interpretation := none`); the union theorems take it from the members. Every existing instance proves it by `selfEvaluationAgrees_of_evaluate_none`, so none changed meaning. `toyAuthorizer` and the unions over `toyMember` are the only non-trivial instances. The clause quantifies over `Consistent` pairs and over the top-level `.conditionsMap` the authorizer issues, as `AgreesWithInterpretation` always did (moved, text identical in `git diff`).
- `effectiveConditionEvaluationResult` against `evaluate.go:122-131`: own `Evaluate` first, function only if the own result is unevaluatable, nil function = `fun _ => .unevaluatable`, own error returned as is (no fallback). Matches line by line; mutations E1..E5 are all caught (table). A nil Go function with a condition that errors itself: the own error is returned in both. Not modelled: an unknown `resultType` (Go's `default` branch in `conditionsToAppliedErroredUnevaluated`).
- `SoundOfPlain`/`LawfulOfPlainOn`: I found no premise that can be dropped (reading; each is used for one `Sound`/`Lawful` field; `huncond` and `hmap` are exactly the rank forms of `allowSoundUnconditional` plus `denyFaithful`). They allow an authorizer exact only on a domain: `failsClosedAuthorizer_lawful`, `remoteAuthorizer_lawful`, and NV2 `nv_soundOfPlain` (direct).
- `unaware` against `interfaces.go:133-145`: `ConditionsAwareAuthorize = FromParts(Authorize)`, `EvaluateConditions` = Deny plus error (error not modelled): matches, except that the evaluator is unpinned (m-3). `LawfulOfUnaware` takes `full := authorize`, so it states that the authorizer is exact for its own decision (tautological on purpose).
- `servedWith`, request-level statements: `ConsistencyEstablished` and `CommittedIsValidated` are used and necessary (m-4 counterexamples); `EvaluatorIsIssuer` is used only through its second conjunct (m-2); the statements hold without the first conjunct. With `EvaluatorIsIssuer := True` or `ConsistencyEstablished := True` they are false (H3, H4, counterexamples).
- Decision-level P-25/P-28/P-31 against KEP and mirror: M-4, m-6. `PartiallyEvaluateIdempotent` equals mirror `P_31_idempotent` (any tree, any function, equality); fuzz agrees (0 of 60000).
- `SPEC_CHANGES.md` against `git diff e4778d8..823bfb7 -- lean/K8sAuthz/Spec`: complete; every added or changed name in the diff is listed, with the right file; doc-only changes listed correctly (including the changed line numbers `conditionsmap.go:158-162` for the old `:170-175`).

## Mutations (brief item 2): 52 one-line edits on `mutbase`

"Broke" = modules with errors in `lake build K8sAuthz` before any repair. "False?" = a statement or example is false or fails, shown by: fuzz (F, `tools/Falsify.lean`), a failing example (Ex), a statement whose proof had to be dropped and is false by the reasoning given (St), or "none" = everything green after the repair named. Edits are in `tools/defs.py`, `tools/defs2.py`; per-mutation directories `mw_<id>`.

| id | definition | edit | what broke | statement/example provably false? |
|---|---|---|---|---|
| E1 | effectiveConditionEvaluationResult | function first, own second | Proofs.Evaluate (5 errors) | St: `EffectiveResultIsEffective...` (own true, function unevaluatable) |
| E2 | same | ignore function | Proofs.Evaluate | St: same statement |
| E3 | same | ignore own answer | Proofs.Evaluate, NonVacuity 131,133,141 | Ex + St |
| E4 | same | own error falls through | Proofs.Evaluate | St: `EffectiveResultIsEffective...` |
| E5 | same | own false falls through | Proofs.Evaluate, NonVacuity 133 | Ex + St |
| U1 | unaware | evaluateConditions := noOpinion | nothing | **none: all green, no edit** (m-3) |
| U2 | unaware | evaluateConditions := allow | nothing | **none: all green, no edit** (m-3) |
| U3 | unaware | conditionsAwareAuthorize := noOpinion | Proofs.Authorizer | St: `LawfulOfUnaware` |
| U4 | unaware | authorize := allow | Proofs.Authorizer | St: `LawfulOfUnaware` (authorizeFoldDown) |
| U5 | unaware | interpretation := some | Proofs.Authorizer | St: `LawfulOfUnaware` (interpretationNone) |
| S1 | servedWith | evaluator ignored | Proofs.Enforcement; Counterexamples 156 | Ex only; statements stay true (m-1) |
| S2 | servedWith | filter reads evaluator | Proofs.Enforcement | St: `ServedWithNeedsAllowPossible` |
| S3 | servedWith | unconditional case reads evaluator | Proofs.Enforcement (helper) | **none after 2-line repair (`mw_S3r`)** (m-1) |
| S4 | servedWith | no `possibleDecisions` filter | Proofs.Enforcement | St: `ServedWithSelf`, `ServedWithNeedsAllowPossible` |
| S5 | servedWith | no guard on evaluator | Proofs.Enforcement | St: `ServedWithSelf` |
| S6 | servedWith | `!= .deny` in unconditional case | Proofs.Enforcement (`rfl`) | equivalent mutant (that branch is only reached when Allow is possible) |
| S7 | servedWith | `!= .deny` in conditional case | Proofs.Enforcement | St: `ServedWithSelf` |
| S8 | servedWith | evaluates evaluator's decision | Proofs.Enforcement; Counterexamples 156 | Ex only (m-1) |
| P1 | partiallyEvaluate | union without buildUnion | Proofs.Union, EvaluateDecision | F: Good 1225, BooleanOrError 19912 |
| P2 | partiallyEvaluateChildren | no stop at deciding child | Proofs.Union | F: BooleanOrError 658 |
| P3 | same | drop tail after conditional | Proofs.Union | F: P-25 48 |
| P4 | same | evaluate tail after conditional | Proofs.Union, EvaluateDecision (helpers) | **F: none**; reading only (m-7) |
| P5 | same | stop at any unconditional | Proofs.Union | F: P-25 264 |
| B1 | buildUnion | invalid names fail open | Proofs.EvaluateDecision (`hb`) | **none after 1-line repair (`mw_B1r`)** (M-3) |
| B2 | buildUnion | invalid names to Deny | Proofs.EvaluateDecision | Ex: Counterexamples 170, 182 |
| B3 | buildUnion | never collapses | Proofs.ConditionsAwareDecision | F: Good 1225, BooleanOrError 13644; St `GoodBuildUnion`, `FoldDownBuildUnion` |
| B4 | buildUnion | no name check | Proofs.EvaluateDecision | Ex: `needs_valid_names` (checked by `decide` in `mw_B4`) |
| B5 | buildUnion | collapse to NoOpinion | Proofs.ConditionsAwareDecision | F: P-25 2420; Ex NonVacuity 357,746,800,804 |
| A1 | addUntil | no stop at deciding child | Proofs.Union | St: `UnionPartialEvaluationSafe` (children after a deciding child, by reading); F none |
| A2 | addUntil | stop at any unconditional | Proofs.Union | F: P-25 3 |
| A3 | addUntil | drop the deciding child | Proofs.Union | F: P-25 48 |
| A4 | addUntil | stop at conditionsMap | Proofs.Union | F: P-25 1 |
| M1 | partiallyEvaluate (map) | Allow residual drops errored | Proofs.Evaluate (refines) | **none after 1-line repair (`mw_M1r`)** (M-2) |
| M2 | same | Deny error gives NoOpinion | Proofs.Evaluate | F: refines 846, early 9359, boe 11601 |
| M3 | same | Deny residual keeps whole list | Proofs.Evaluate (refines) | **none after 1-line repair (`mw_M3r`)** (M-1) |
| M4 | same | NoOpinion error ignored | Proofs.Evaluate | F: refines 100, early 2010 |
| M5 | same | Allow true gives NoOpinion | Proofs.Evaluate, NonVacuity 131,357,359,800,804 | F + Ex |
| M6 | same | Deny residual drops later lists | Proofs.Evaluate | F: refines 108 |
| R1 | same | NoOpinion residual keeps Deny list | Proofs.Evaluate | Ex: NonVacuity 775 |
| R2 | same | NoOpinion residual keeps whole NoOpinion list | Proofs.Evaluate (refines) | none (with `mw_RALL` repair) |
| R3 | same | Allow residual keeps whole list | Proofs.Evaluate (refines) | none (with `mw_RALL` repair) |
| R4 | same | Allow residual keeps Deny list | Proofs.Evaluate (refines) | none (with `mw_RALL` repair); fuzz 0 |
| R5 | same | Deny residual keeps whole list | Proofs.Evaluate (refines) | none (as M3) |
| RALL | same | R5+R2+R3 together | Proofs.Evaluate (refines) | **none after 3 proof edits (`mw_RALL`)** (M-1) |
| H1 | EvaluatorIsIssuer | only evaluateConditions equal | Proofs.Enforcement, Counterexamples 155,158 | **none after repair (`mw_H1r`)** (m-2) |
| H2 | EvaluatorIsIssuer | only conditionsAwareAuthorize equal | Proofs.Enforcement, Counterexamples | St: request statements (NV2 `forward_needs_same_evaluateConditions`) |
| H3 | EvaluatorIsIssuer | True | Proofs.Enforcement, Counterexamples | St + Ex (existing counterexample) |
| H4 | ConsistencyEstablished | True | Proofs.Enforcement, Counterexamples 156 | St (NV2 `forward_needs_consistency`) |
| H5 | CommittedIsValidated | True | Proofs.Enforcement | St (NV2 `committed_needs_validated`) |
| H6 | SelfEvaluationAgrees | := True | Proofs.Authorizer, NonVacuity 58,119,312 | St: `Effective...AgreesWithInterpretation` (liar) + Ex |
| H7 | AgreesWithInterpretation | drop `Consistent` premise | Proofs.Authorizer, NonVacuity 58,318 | St: `LawfulOfEmptyConsistent` |
| H8 | AgreesOn | also allow `.error` | Proofs.Evaluate (8), NonVacuity 68 | St: `PartiallyEvaluateRefines`; Ex |

Premise drops of the new statements (reading plus the NV2 counterexamples): `SoundOfPlain`/`LawfulOfPlain` without the `SelfEvaluationAgrees` premise is false (`soundOfPlain_needs_selfEvaluationAgrees`); the request statements without `EvaluatorIsIssuer.2`, `ConsistencyEstablished`, `CommittedIsValidated`, `Domain` are false (m-4); P-25/Good without `wellFormed` are false (repository counterexamples, premises checked); P-25 with only valid names looks true (m-6).

## Non-vacuity (brief item 3)
No statement has unsatisfiable premises; no BLOCKER. Instances missing in the repository are listed in m-5 and built in `nv/K8sAuthz/Examples/NV2.lean` (compiles: "Build completed successfully (44 jobs)").

## Counterexamples (brief item 4)
`union_needs_denyFaithful`: both members satisfy `SoundExceptDenyFaithful` (every other clause), names valid, conclusion `¬ Sound`. Correct. `partiallyEvaluate_possibleDecisions_needs_valid_names`, `..._needs_wellFormed_children`, `partiallyEvaluate_good_needs_wellFormed`: each has the premise `wellFormed = false` and all else true; checked by `decide`. `request_enforcement_forward_needs_evaluatorIsIssuer`: satisfies Sound and consistency, refutes `EvaluatorIsIssuer` but via the unused conjunct (m-2). Missing counterexamples: m-4.

## check.sh and environment audit (brief item 5)
Baseline on `full` (cargo stubbed): rc 0, "environment audit: 1432 declarations in 28 modules ... 54 statements, 0 violations". Attacks (`tools/attacks.py`, `attacks2.py`, logs `attack_<id>.log`), each on a fresh reset of the copy:

| attack | result |
|---|---|
| `sorryAx _ false` in a Proofs theorem (C1) | caught (audit: depends on sorryAx) |
| `admit` in an orphan module nothing imports (C2) | caught |
| `native_decide` in Examples (C3), `decide +native` in an orphan module (C3b) | caught (extra axiom, three violations) |
| `axiom` in an orphan module (C4) | caught |
| theorem under `Spec/` made by a macro, no keyword on the line (C5, C5b) | caught by the audit (the text step also sees `theorem` in the macro body) |
| `def : Prop` / `@[reducible] def : Prop` / `abbrev : Prop` without proof (C7, C7e, C16) | caught by the audit |
| `abbrev` after `variable (n : Nat)` (C7d) | caught by the text step (no audit line) |
| import `K8sAuthz.Examples.*` in `Spec/`: plain, `public import`, `import all`, comment between, in an orphan Spec module (C8e-C8j) | caught (cycle or audit; C8h, keyword and module on different lines, caught by the audit only) |
| `sorry` data, `private theorem ... sorry` (C11, C12), `sorry` after `"/-"` in K8sAuthz (C10), `sorry` after `"--"` in mirror on one line (C9e) | caught |
| `admit`, `sorryAx`, new `axiom`, `native_decide`, `sorry` after `"/-"` in `lean/mirror` (C9, C9b, C9d, C9g, C9f) | **PASS (m-9)** |
| `structure X : Prop` / `inductive X : Prop` with an unproved claim under `Spec/` (C7b, C7c) | **PASS (m-10)** |
| proof as data under `Spec/` (C6c, C6d) | **PASS (m-11, FU-18)** |
| Audit line removed for a short-name twin and a duplicate added (C13) | **PASS (m-12)** |
| `debug.skipKernelTC` bypass (C17) | not exercised (my term did not elaborate) |
Not tried: `Lean.addDeclWithoutChecking`-style kernel bypass from a Proofs module that imports `Lean`.

## What was checked and what was not
Checked: diff of the Spec range against `SPEC_CHANGES.md`; Go `evaluate.go`, `conditionsunion.go`, `conditionsmap.go`, `interfaces.go` against the new definitions; KEP P-25/P-28/P-31 and mirror `P_25_monotone`, `P_28_total_is_full`, `P_31_idempotent`; 52 mutations on a scratch copy of Spec/Proofs/Examples (builds; fuzzer of 60000 random trees/maps for 8 statements; 200000 for the P-25 premise); 42 `check.sh` attacks and a control; NV2 instances and counterexamples compile.
Not checked: `BridgeUnion*`, `BridgePartialEvaluation` and `BridgeUnionExamples` (need the mirror build; brief P part B); whether the bridge pins M-1..M-3 against the mirror; `cargo test`; mechanised proofs of m-6 and m-7; the sorry-eliminating helper of my tool cannot rewrite `mutual` blocks, so P1..P5, B1..B4, A1..A4 were judged by fuzz or by the failing statement, not by a green rebuild, except where a `r` directory is named.

## FOLLOWUPS.md cross-check (`docs/reviews/lean-spec-update/FOLLOWUPS.md`)
M-1 not recorded. M-2 not recorded (GO-1/GO-1a/GO-1b record the Go change and Go tests, not a Lean statement). M-3 not recorded. M-4 not recorded (FU-20 lists a different total-function gap, "one of its possible decisions"). m-1 not recorded (GO-7 records that evaluator may differ, not the pinning). m-2 not recorded. m-3 not recorded. m-4 not recorded (FU-16 is about a Deny example). m-5 not recorded. m-6 not recorded. m-7 not recorded (FU-15 (1) concerns a second round, not the lazy tail). m-8 not recorded. m-9 not recorded (FU-14 covers K8sAuthz/CedarK8s; mirror not mentioned). m-10 not recorded (FU-14 names only `def ... → Prop`). m-11 recorded as FU-18. m-12 not recorded.
