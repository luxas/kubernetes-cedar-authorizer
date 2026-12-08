# Part 1, round 1: deterministic mutation and non-vacuity review (Brief M)

Reviewed commit `e4778d8` (`2-lean-interface`). Spec/Proofs/Examples copied from `git`-identical files into `/home/luxask/.kiro/crew/scratch/c320b947/mutrev/base`;
bridge and `check.sh` runs on a copy of the `kca-2-interface` worktree (also `e4778d8`). Read-only: nothing in any
repository was changed. Note: the worktree `kca-2-union-proofs` advanced to `823bfb7` while I worked; I used `e4778d8` throughout.
Unavailable MCP server: `chorus` (failed to start, not needed). All scratch files are under `/home/luxask/.kiro/crew/scratch/c320b947/mutrev`
(`harness.py` mutate+build, `w/*.lean` witnesses, `chk/` check.sh runs, `mb/` bridge copies).

Method: one textual edit, then every module built with `lean` directly; a declaration that fails is replaced by `sorry` so that later
modules still build, and its name is listed. A broken proof is weak evidence, so each doubtful mutation got one of: **EX** an `Examples/`
statement now decides false; **PR** a concrete clause of an example's `Lawful`/`Sound` (on its issued decision) decides false
(`w/probe*.lean`, all pass on the unmutated copy); **W** a scratch file proves the negation of a `Spec/` statement (each fails on the
unmutated copy); **REPAIRED** the broken proofs were edited and every statement and example is green again (so the edit is not pinned).

## Findings

Counts: BLOCKER 0, MAJOR 2, MINOR 8.

### BLOCKER
None. No statement under `Spec/` with premises has unsatisfiable premises: every one has an instance (see "Non-vacuity").

### MAJOR

**M-1. Error accounting in the specification is almost unpinned.** `/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/ConditionsMap.lean:77` (`evaluateErrorCount`) and
`/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/Evaluate.lean:31-62` (the counts of `partiallyEvaluateWithErrorCount`, `errorCountAfterPartialEvaluation`).
Witness: M10, M11, M12, M13, M13b (five edits of `evaluateErrorCount`), M48 (`errorCountAfterPartialEvaluation` remaining-map count to 0): every
statement and example stays green, and the bridge stays green too (`evaluateErrorCount` is not named in `Bridge*.lean`). M39 (Allow count to 0)
and M40 (NoOpinion count to 0): Spec green after a different witness for `PartiallyEvaluateDoesNotPreserveErrorCount` (M40 repaired,
`e_M40r.json`); only the bridge, which compares `0 < count` (`Bridge.error_partiallyEvaluateConditionsMapInternal`), notices (w/br2.lean proves it false under both).
M38 (the Allow branch stops keeping errored conditions in the returned map) is REPAIRED green in the Spec and is outside the bridge's premise
`¬AllowErrorWithUnevaluatable`; the reason given in `Evaluate.lean` for the GO-1 deviation ("so that their errors are still reported later") has no statement.
Fix: state `errorCountAfterPartialEvaluation = evaluateErrorCount` outside the documented deviations (and a statement for the retained errors), and bridge `evaluateErrorCount` to the mirror's `Evaluate` error.

**M-2. `scripts/check.sh` passes false or unaxiomatised proofs in places it does not look.** All run on `chk/repo` (check.sh with only the cargo step stubbed; baseline PASS).
Not caught (rc=0, PASS): (a) `example : (1:Nat) = 2 := by admit` in `Examples/Counterexamples.lean` and in `Proofs/Audit.lean` (anonymous examples are not environment
constants and the text check looks for the word `sorry` only; `lake build` only warns); (b) `example : 2 + 2 = 4 := by decide +native` in an example; (c) `admit` or
`native_decide` in a `lean/mirror` theorem not listed in `scripts/Axioms.lean`; (d) a new `axiom` in `lean/mirror` that nothing uses, even used by a mirror
theorem (status.md only prints "Mirror axiom declarations 3 (STATUS.md: 2)"); (e) a new module `lean/K8sAuthz/Spec/Leaf.lean` that no module imports:
`def leafProof : (1:Nat) = 2 := by admit` passes, because the environment audit walks only modules reachable from `K8sAuthz.lean` and the text check misses `def` and `admit`.
Caught: `admit`/`sorryAx` in a named K8sAuthz theorem, an `axiom` in Proofs, `native_decide` (named, K8sAuthz or Examples), `theorem`/`example`/`def`-proof/`instance`-proof/
Prop-structure-instance under `Spec/`, an `abbrev` statement without an Audit line, a `def` statement without a proof, every import spelling tried (two spaces, after a comment,
same-line list, new Spec leaf, a non-Spec re-export module). Fix: fail on the log line "declaration uses `sorry`" in `lake.log`; run the audit over every module the glob builds (generate an `import` of all modules);
compare the mirror axiom count with 2; reject `admit`, `decide +native`, `native_decide` textually in all of `lean/`.

### MINOR

**m-1. The three `Sublist` clauses of `Refines` are pinned by nothing.** `/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/ConditionsMap.lean:90-96`. M16/M16b/M16c (drop one clause; only tuple shapes and two projection indices in
`Proofs/ConditionsMap.lean`, `Proofs/Evaluate.lean`, `Proofs/Authorizer.lean` repaired): every statement and example green. Nothing consumes the clauses (`lawful_of_plain` uses only clauses 4 and 5).
So "no condition is added" is held by `PartiallyEvaluateRefines` alone; no example has a partial evaluation that shrinks a map (see m-5). Fix: an example with `[false, unevaluatable]` conditions (built, see m-5) and a lemma that `Lawful` refinements are sublists.

**m-2. The Deny half of `containsUnconditionalAllowOrDeny` is not pinned in the Spec.** `/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/ConditionsAwareDecision.lean:59`. M18 (`decision == .allow`): REPAIRED with one 15-line helper
(`contains_allow_poss`), then Spec/Proofs/Examples all green. No example has an unconditional Deny or Allow member followed by another member of a union
(the probes `aT`, `dT` in `w/probe2.lean` pass unmutated but also under M18). The bridge breaks (`possibleDecisions_toConditionsAwareDecision`), so the repository as a whole pins it. Fix: an example `[denyM, toyMember]` whose union is `Lawful` and whose `children` stop (built in `w/nv.lean` for Allow).

**m-3. `served` has parts no statement needs.** `/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/Enforcement.lean:19-23`. M82 (drop `guard` from the conditional branch): REPAIRED with two edited lines, everything green. M80b (drop the "Allow impossible, so false" exit) and M81 (unconditional branch `≠ Deny`):
proofs of `enforcement_forward/exact` break on shape; by reading, both are equivalent under `Sound` (an unconditional decision with Allow possible is an unconditional Allow; a good conditional decision never evaluates to Allow when Allow is impossible). So the docstring claim "through the clamp" is not tested. Fix: a non-`Sound` authorizer example showing the clamp matters, or drop the redundant parts.

**m-4. Dead or unconsumed definitions and clauses.** (a) `ConditionsMap.failureDecision` (`ConditionsMap.lean:54`) is used nowhere: M03 all green. (b) `Decision.rank` (`Decision.lean:19`): M34 swaps the Deny and NoOpinion ranks, all green, bridge green. (c) `buildUnion` invalid-names result (`ConditionsAwareDecision.lean:109`): M28 NoOpinion instead of `failureDecision` is green in Spec and bridge; only "not Allow" is pinned (M28b caught by an example). (d) `plainRefinements` branches for a map without interpretation and for a union (`Authorizer.lean:219`): M54, M55 green.
(e) `Guarded.unconditionalFailsClosed` (`Authorizer.lean:136`): G2 green, no theorem consumes `Guarded`. (f) `FailClosedIsDeny`'s conditional-Deny conjunct (`Hypotheses.lean:47`): M84 only changes a proof shape. (g) `unionDomain []` (`Union.lean`): M76 `False` only makes `UnionLawful` vacuous. Fix: delete or add a consumer.

**m-5. Non-vacuity: statements with no instance in `Examples/`.** All have instances (built in scratch, compile unmutated): `/home/luxask/.kiro/crew/scratch/c320b947/mutrev/w/nv.lean`, `nv2.lean`. By Examples coverage: no example names `lawful_of_empty_consistent` (built: empty-Consistent world), `union_partialEvaluationSafe` (built: `[toy, strict]`),
`union_enforcement_forward` and `enforcement_forward` (built: a union with `failsClosedAuthorizer`, which is only `Sound`), `guard_inert/sound/lawful`, `conditionsMap_means_fold`, `unaware_*`, `failClosedIsDenyOfSound`, `effectiveResult_eq_interpretation`, `partiallyEvaluate_refines` proper-shrink branch (built: `[A false, B unevaluatable]` gives `⟨[B],[],[]⟩`).
Union with a restricted `Domain` (built: `[failsClosed, strict]` with `unionDomain`), unconditional Allow before a conditional member (built: `[allow, toy]`). The four items the brief asks for exist: three members with a conditional middle (`threeMembers`), a map with all three effects and an erroring condition (`strictAuthorizer`), a non-trivial `Domain` (`failsClosedAuthorizer_lawful`, `a ≠ none`; never used inside a union in `Examples/`), a `full` that is Deny (`strictFull`). Related: FU-16.

**m-6. Degenerate or weak examples.** (a) `forwarding_lawful` is `:= h` (`NonVacuity.lean:354`): `forwarding` has the remote's four fields, so it tests nothing about the contract. (b) `union_needs_denyFaithful` at `e4778d8` states data (the union issues an unconditional Allow while `unionFull` is Deny) but not `¬ Sound`; the later version in the worktree adds it. (c) In `strictAuthorizer` the Allow condition never decides (d=true: NoOpinion error shadows it; d=false: Deny), so no example has an Allow condition that errors or is false inside a three-effect map: M05, M07, M35, M37, M50-M50c are caught only by the general proofs (witnesses in `w/ev1,ev2.lean`), not by any example.
(d) Of the 67 Spec mutations shown false: 30 only by a scratch witness (W), 9 only by concrete clauses of example authorizers (PR), 28 by an in-repo `Examples/` statement that decides false (EX).

**m-7. Claims that need no proof.** A `structure N : Prop` claim and a `def N (x : _) : Prop` claim under `Spec/` pass `check.sh` and the audit without any theorem (injections I3, I4). Known and documented as accepted (FU-14).

**m-8. Filtering of false conditions is not pinned in the Spec.** `/local/home/luxask/code/wt/kca-2-union-proofs/lean/K8sAuthz/Spec/Evaluate.lean:36-40` (Deny and NoOpinion branches keep only the unevaluatable conditions). M36 (keep all Deny conditions): REPAIRED, Spec green. The bridge's helper breaks, T5 (`Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap`) would be false for a Deny list holding a false and an unevaluatable condition (by reading, not witnessed).

## Mutation table (Spec)
Columns: id, definition, edit, what broke (statement proofs / helper lemmas / examples), result. `w/…` files are in `/home/luxask/.kiro/crew/scratch/c320b947/mutrev/w/`.
Row classes: FALSE 67, UNPINNED 25, OPEN 17 (proof-level only; falsity not shown).

| id | definition | edit | broke | result |
|---|---|---|---|---|
| M01 | ConditionsMap.possibleDecisions | NoOpinion field `true`→`false` | 1 stmt proofs, 1 helpers, 3 examples | EX: toy/set/unset Lawful decide false |
| M02 | ConditionsMap.possibleDecisions | Allow field → `true` | 0 stmt proofs, 0 helpers, 1 examples | EX: clamp example (L471) false |
| M03 | ConditionsMap.failureDecision | Deny branch → NoOpinion | none (green) | none: all green, definition is dead (unused) |
| M04 | ConditionsMap.wellFormed | drop `allow` disjunct | 0 stmt proofs, 1 helpers, 3 examples | EX: toy/set/unset Lawful false |
| M05 | ConditionsMap.evaluate | Deny: drop `isError` | 1 stmt proofs, 0 helpers, 0 examples | W: ¬PartiallyEvaluateBooleanOrError (w/ev1); Bridge T4 breaks |
| M06 | ConditionsMap.evaluate | NoOpinion: drop `isError` | 1 stmt proofs, 0 helpers, 2 examples | EX: strict Lawful false; PR strict.eval; Bridge T4 |
| M07 | ConditionsMap.evaluate | Allow also on `isError` | 1 stmt proofs, 0 helpers, 0 examples | W: ¬PartiallyEvaluateBooleanOrError (w/ev2); Bridge T4 |
| M08 | ConditionsMap.evaluate | swap Deny/NoOpinion order | 2 stmt proofs, 0 helpers, 1 examples | PR: strict/two/three Lawful clauses false |
| M09 | ConditionsMap.evaluate | final else → Deny | 2 stmt proofs, 1 helpers, 3 examples | PR: toy/set/unset eval clause false |
| M10 | evaluateErrorCount | Deny-true count 0→1 | none (green) | NONE: all green, Bridge green: UNPINNED |
| M11 | evaluateErrorCount | NoOpinion count → length | none (green) | NONE: all green, Bridge green: UNPINNED |
| M12 | evaluateErrorCount | Allow else-count → 0 | none (green) | NONE: all green, Bridge green: UNPINNED |
| M13 | evaluateErrorCount | Allow-true count 0→1 | none (green) | NONE: all green, Bridge green: UNPINNED |
| M13b | evaluateErrorCount | Deny error count +1 | none (green) | NONE: all green: UNPINNED |
| M14 | ConditionsMap.Refines | drop wellFormed clause | 2 stmt proofs, 1 helpers, 0 examples | W: toyAuthorizer_lawful false (w/pl) |
| M15 | ConditionsMap.Refines | drop evaluate-equality clause | 2 stmt proofs, 1 helpers, 0 examples | W: strictAuthorizer_lawful false (w/pl) |
| M16 | ConditionsMap.Refines | drop Deny Sublist clause | 2 stmt proofs, 1 helpers, 0 examples | REPAIRED: tuple shapes only; all green: UNPINNED |
| M16b | ConditionsMap.Refines | drop Allow Sublist clause | 2 stmt proofs, 1 helpers, 0 examples | REPAIRED: all green: UNPINNED |
| M16c | ConditionsMap.Refines | drop NoOpinion Sublist clause | 2 stmt proofs, 1 helpers, 0 examples | REPAIRED: all green: UNPINNED |
| M17 | CAD.possibleDecisions (union) | NoOpinion field → `true` | 0 stmt proofs, 4 helpers, 4 examples | EX: partial-eval + good_needs_more examples false |
| M18 | containsUnconditionalAllowOrDeny | Deny no longer counts | 0 stmt proofs, 1 helpers, 0 examples | REPAIRED (+15 lines helper): all green; Bridge T-helper breaks |
| M19 | childrenContainUnconditional… | `||`→`&&` | 0 stmt proofs, 5 helpers, 5 examples | EX: 4 examples false |
| M20 | childrenPossibleDecisions | drop tail union | 0 stmt proofs, 5 helpers, 5 examples | EX: 5 examples false |
| M21 | CAD.failureDecision | Deny iff NoOpinion impossible | 1 stmt proofs, 2 helpers, 3 examples | EX+PR: fold probes, 4 examples false |
| M22 | CAD.foldDown | conditional → NoOpinion | 1 stmt proofs, 3 helpers, 1 examples | PR: fold probes; foldDown_buildUnion false |
| M23 | CAD.wellFormed (union) | drop namesAreValid | 0 stmt proofs, 1 helpers, 0 examples | helper only (1); falsity not shown; Bridge wellFormed_… breaks |
| M24 | namesAreValid | drop empty-name test | 0 stmt proofs, 2 helpers, 1 examples | EX: union_needs_valid_names false |
| M25 | namesAreValid | drop duplicate test | 0 stmt proofs, 2 helpers, 0 examples | W: ¬UnionLawful, two members both named x (w/un) |
| M26 | CAD.good | drop failure-decision-possible conjunct | 2 stmt proofs, 3 helpers, 0 examples | W: ¬UnionEvaluateConditionsClamped (w/un) |
| M26b | CAD.good | drop `isUnconditional` disjunct | 1 stmt proofs, 1 helpers, 2 examples | EX: toy2 good, failsClosed false |
| M27 | addUntilUnconditionalAllowOrDeny | never stops | 0 stmt proofs, 1 helpers, 0 examples | helper only (1); falsity not shown; Bridge loopB_inner breaks |
| M28 | buildUnion | invalid names → NoOpinion (was failureDecision) | none (green) | NONE: all green, Bridge green: UNPINNED |
| M28b | buildUnion | invalid names → Allow | 0 stmt proofs, 0 helpers, 1 examples | EX: union_needs_valid_names false |
| M29 | buildUnion | single-decision collapse removed | 2 stmt proofs, 1 helpers, 4 examples | EX+PR: 4 examples, good_buildUnion false |
| M30 | CAD.ofConditionsMap | not-wf → Deny | 0 stmt proofs, 1 helpers, 0 examples | W: ¬PartiallyEvaluateRefines (w/ev2) |
| M31 | DecisionSet.theOnly | Allow-only → Deny | 1 stmt proofs, 3 helpers, 3 examples | EX: 5 examples false |
| M32 | DecisionSet.union | Deny `||`→`&&` | 0 stmt proofs, 5 helpers, 0 examples | PR: 60 probes false (two/three/nested Lawful) |
| M33 | firstNonNoOpinion | last wins | 2 stmt proofs, 6 helpers, 1 examples | EX+PR: union_needs_denyFaithful false |
| M34 | Decision.rank | swap Deny/NoOpinion ranks | none (green) | NONE: all green, Bridge green: UNPINNED |
| M35 | partiallyEvaluateWithErrorCount | Deny error → NoOpinion | 2 stmt proofs, 0 helpers, 0 examples | W: ¬DecidesEarly (w/ev2); Bridge T5 false (w/br) |
| M36 | partiallyEvaluateWithErrorCount | Deny unevaluatable keeps all Deny conditions | 1 stmt proofs, 0 helpers, 0 examples | REPAIRED: Spec all green: UNPINNED in Spec; Bridge T5 helper breaks |
| M37 | partiallyEvaluateWithErrorCount | NoOpinion branch drops Allow conditions | 1 stmt proofs, 0 helpers, 0 examples | W: ¬PartiallyEvaluateRefines (w/ev2) |
| M38 | partiallyEvaluateWithErrorCount | Allow branch drops errored conditions | 1 stmt proofs, 0 helpers, 0 examples | REPAIRED: Spec all green: UNPINNED; Bridge excludes this case |
| M39 | partiallyEvaluateWithErrorCount | final Allow error count → 0 | none (green) | Spec all green: UNPINNED; Bridge T8 false (w/br2) |
| M40 | partiallyEvaluateWithErrorCount | NoOpinion error count → 0 | 1 stmt proofs, 0 helpers, 0 examples | REPAIRED (other witness): UNPINNED in Spec; Bridge T8 false |
| M41 | partiallyEvaluateWithErrorCount | Allow-true → NoOpinion | 2 stmt proofs, 0 helpers, 2 examples | EX+PR: 2 examples false; PartiallyEvaluateRefines false |
| M42 | AgreesOn | drop `unevaluatable` disjunct | 3 stmt proofs, 4 helpers, 2 examples | proof-level (6+1 proofs); ¬DoesNotPreserveErrorCount by reading |
| M43 | AgreesOn | weaken to `unevaluatable ∨ True` | 2 stmt proofs, 4 helpers, 1 examples | W: ¬PartiallyEvaluateRefines (w/ev2) |
| M44 | effectiveResult | unevaluatable → false | 1 stmt proofs, 0 helpers, 0 examples | W: ¬EffectiveResultIsInterpretation (w/ev2) |
| M45 | effectiveResult | error → false | 1 stmt proofs, 0 helpers, 0 examples | W: ¬EffectiveResultIsInterpretation (w/ev2) |
| M46 | partiallyEvaluateChildren | do not stop at unconditional Allow/Deny | 0 stmt proofs, 2 helpers, 2 examples | EX: threeMembers partial-eval examples false |
| M47 | partiallyEvaluateChildren | drop rest after a conditional child | 0 stmt proofs, 2 helpers, 0 examples | PR3: PartialEvaluationExact false (st/ss/sts/Sa/SD); Bridge loopB_inner |
| M48 | errorCountAfterPartialEvaluation | remaining map count → 0 | none (green) | NONE: all green, Bridge green: UNPINNED |
| M49 | CAD.partiallyEvaluate (union) | no buildUnion | 1 stmt proofs, 1 helpers, 3 examples | EX: 3 examples false; Bridge union helper breaks |
| M50 | partiallyEvaluateWithErrorCount | Deny error branch disabled | 2 stmt proofs, 0 helpers, 0 examples | W: ¬DecidesEarly (w/ev2) |
| M50b | partiallyEvaluateWithErrorCount | NoOpinion error branch disabled | 3 stmt proofs, 0 helpers, 0 examples | W: ¬DecidesEarly (w/ev2) |
| M50c | partiallyEvaluateWithErrorCount | Allow also on error | 2 stmt proofs, 0 helpers, 0 examples | W: ¬PartiallyEvaluateRefines (w/ev2) |
| M51 | guard | clamp result → Allow | 2 stmt proofs, 0 helpers, 1 examples | EX: clamp example false |
| M52 | guard | drop clamp | 2 stmt proofs, 0 helpers, 1 examples | EX: clamp example false |
| M52b | guard | unconditional → Allow | 1 stmt proofs, 0 helpers, 1 examples | EX: unconditional_is_failureDecision false |
| M53 | plainRefinements | drop unconditional-meaning refinement | 3 stmt proofs, 0 helpers, 0 examples | W: toyAuthorizer_selfEvaluationSafe false (w/pl) |
| M54 | plainRefinements | interpretation `none` → True | none (green) | NONE: all green: UNPINNED (branch unreachable under premises) |
| M55 | plainRefinements | union decision → True | none (green) | NONE: all green: UNPINNED |
| M55b | plainRefinements | drop `Refines` from refined maps | 2 stmt proofs, 0 helpers, 0 examples | W: toyAuthorizer_lawful false (w/pl) |
| M56 | plainRefinements | unconditional case → True | 1 stmt proofs, 0 helpers, 1 examples | proof-level only (lawful_of_plain, failsClosed); falsity not shown |
| S1 | Sound.issuedGood | → True | 5 stmt proofs, 1 helpers, 1 examples | proof-level only (5 statements); falsity not shown |
| S2 | Sound.issued | → True | 7 stmt proofs, 1 helpers, 2 examples | proof-level only (7 statements); falsity not shown |
| S3 | Sound.refinementsGood | → True | 3 stmt proofs, 3 helpers, 1 examples | proof-level only (3 statements); falsity not shown |
| S4 | Sound.interpretationNone | → True | 3 stmt proofs, 0 helpers, 1 examples | proof-level only (3 statements); falsity not shown |
| S5a | Sound.authorizeNotMorePermissive | drop rank conjunct | 4 stmt proofs, 1 helpers, 0 examples | W: ¬UnawareFailClosed (w/snd) |
| S5b | Sound.authorizeNotMorePermissive | drop Deny-kept conjunct | 4 stmt proofs, 1 helpers, 0 examples | proof-level only (4 statements); falsity not shown |
| S6 | Sound.allowSoundUnconditional | → True | 6 stmt proofs, 2 helpers, 1 examples | W: ¬EnforcementForward (w/snd) |
| S7 | Sound.allowSoundEvaluate | → True | 5 stmt proofs, 1 helpers, 0 examples | W: ¬EnforcementForward (w/snd) |
| S8a | Sound.denyFaithful | drop `deny possible` | 2 stmt proofs, 1 helpers, 0 examples | proof-level only (guard_sound, union_sound); falsity not shown |
| S8b | Sound.denyFaithful | drop unconditional-is-Deny | 3 stmt proofs, 1 helpers, 0 examples | proof-level only (4 statements); falsity not shown |
| S8c | Sound.denyFaithful | drop evaluate-is-Deny | 4 stmt proofs, 1 helpers, 0 examples | proof-level only (4 statements); falsity not shown |
| L1 | Lawful.authorizeFoldDown | → True | 2 stmt proofs, 1 helpers, 1 examples | proof-level only; falsity not shown |
| L2 | Lawful.fullPossible | → True | 4 stmt proofs, 1 helpers, 1 examples | proof-level only; falsity not shown |
| L3 | Lawful.exactUnconditional | → True | 5 stmt proofs, 1 helpers, 3 examples | EX: failsClosed_not_lawful_everywhere, partialEvaluation_needs_agreement false |
| L4 | Lawful.exactEvaluate | → True | 6 stmt proofs, 1 helpers, 0 examples | proof-level only (6 statements); falsity not shown |
| G1 | Guarded.conditionalInPossibleDecisions | → True | 1 stmt proofs, 2 helpers, 0 examples | proof-level only (guard_guarded); falsity not shown |
| G2 | Guarded.unconditionalFailsClosed | → True | none (green) | NONE: all green: UNPINNED (no consumer of Guarded) |
| G3 | Guarded.allowIsPossible | → True | 1 stmt proofs, 0 helpers, 0 examples | proof-level only (guard_guarded); falsity not shown |
| M60 | unionAuthorize | argument order swapped | 0 stmt proofs, 2 helpers, 0 examples | PR: fold probes false |
| M61 | unionConditionsAwareAuthorize | never stops | 0 stmt proofs, 5 helpers, 1 examples | EX: union_needs_good_members false |
| M62 | evaluateChild | no guard | 0 stmt proofs, 1 helpers, 1 examples | EX: clamp example false |
| M63 | evaluateChild | unknown name → NoOpinion | 0 stmt proofs, 1 helpers, 0 examples | W: ¬UnionEvaluateConditionsClamped (w/un) |
| M63b | evaluateChild | unknown name → Allow | 0 stmt proofs, 1 helpers, 0 examples | W: ¬UnionEvaluateConditionsClamped (w/un) |
| M64 | findAuthorizer | finds nothing past first | 0 stmt proofs, 1 helpers, 3 examples | EX: 3 served examples false |
| M65 | unionEvaluateConditions | [] → Deny | 0 stmt proofs, 2 helpers, 0 examples | W+PR2: clamp false; us/su/n2 eval false |
| M66 | union.evaluateConditions | non-union → Allow | 0 stmt proofs, 0 helpers, 1 examples | EX: unconditional_is_failureDecision false |
| M67 | unionFull | last wins | 0 stmt proofs, 2 helpers, 1 examples | EX: union_needs_denyFaithful false |
| M68 | unionDomain | `∧`→`∨` | 0 stmt proofs, 2 helpers, 3 examples | W: ¬UnionLawful, failsClosed+strict (w/nv) |
| M69 | childrenRefine | drop stop clause | 0 stmt proofs, 6 helpers, 0 examples | W: ¬UnionSound with [allow, noOpinion] (w/un) |
| M70 | childrenRefine | [] case → True | 0 stmt proofs, 6 helpers, 0 examples | W: ¬UnionSound (extra tail child) (w/un) |
| M71 | unionRefinements | `buildUnion inner` → `.union inner` | 3 stmt proofs, 0 helpers, 0 examples | W: ¬UnionSound (w/un) |
| M72 | unionEvaluateConditions | last child wins | 0 stmt proofs, 3 helpers, 0 examples | PR2: us/su/Td eval, served false |
| M74 | unionAuthorize | [] → Deny | 0 stmt proofs, 2 helpers, 0 examples | PR: differingMembers fold false |
| M75 | unionFull | [] → Deny | 0 stmt proofs, 2 helpers, 0 examples | W+PR2: ¬UnionLawful [] (w/un); us/su eval false |
| M76 | unionDomain | [] → False | 0 stmt proofs, 0 helpers, 3 examples | examples lose their proof term only; statements stay true (Domain False is vacuous): UNPINNED by reading |
| M80 | served | no Allow possible → true | 2 stmt proofs, 0 helpers, 0 examples | PR: toy3, noop*.served false |
| M80b | served | drop 'Allow impossible → false' exit | 2 stmt proofs, 0 helpers, 0 examples | proof shape only (2); equivalent under Sound/Lawful by reading: UNPINNED |
| M81 | served | unconditional: `≠ Deny` for `= Allow` | 2 stmt proofs, 0 helpers, 0 examples | proof shape only (2); equivalent after the early exit by reading: UNPINNED |
| M82 | served | drop `guard` | 2 stmt proofs, 0 helpers, 0 examples | REPAIRED (2 lines): all green: UNPINNED |
| M83 | served | conditional: `≠ Deny` | 2 stmt proofs, 0 helpers, 2 examples | EX+PR: 2 examples, 7 served probes false |
| M84 | FailClosedIsDeny | drop conditional-Deny conjunct | 1 stmt proofs, 0 helpers, 0 examples | proof shape only (1); conclusion clause unconsumed: UNPINNED by reading |
| M85 | BooleanOrError.toConditionEvaluationResult | error → false | 2 stmt proofs, 1 helpers, 0 examples | W: ¬PartiallyEvaluateBooleanOrError (w/ev2) |
| M86 | DecisionSet.has | Deny reads Allow field | 6 stmt proofs, 6 helpers, 1 examples | EX + 6 statements: clamp example false |
| M87 | ConditionsMap.all | drop NoOpinion conditions | 1 stmt proofs, 0 helpers, 0 examples | W: ¬PartiallyEvaluateRefines (w/ev2) |

M-ids other than Sound/Lawful/Guarded rows are in `/home/luxask/.kiro/crew/scratch/c320b947/mutrev/muts.py`; edits are exact, one per row.

## Bridge mutations (full copy of `lean/`, `mb/`, built with `lake env` oleans)
| id | edit | what breaks | verdict |
|---|---|---|---|
| M05 | evaluate Deny: drop `isError` | `Bridge.evaluate_toConditionsMap` itself (type mismatch) | breaks |
| M06 | evaluate NoOpinion: drop `isError` | `Bridge.evaluate_toConditionsMap` | breaks |
| M07 | evaluate Allow also on error | `Bridge.evaluate_toConditionsMap` | breaks |
| M35 | partial eval, Deny error branch → NoOpinion | helper `partiallyEvaluate_toConditionsMap_unfold`; `w/br.lean` proves T5 false | breaks (T5 witnessed) |
| M39 | partial eval Allow error count → 0 | helper `errorCount_…_unfold`; `w/br2.lean` proves T8 (`error_partiallyEvaluate…`) false | breaks (T8 witnessed) |
| M40 | partial eval NoOpinion error count → 0 | same; `w/br2.lean` proves T8 false | breaks (T8 witnessed) |
| M37,M41,M50,M50b | partial eval branches (drop Allow, Allow→NoOpinion, error branches off) | helper `…_unfold` (and `errorCount_…_unfold`); T5/T8 false by reading | breaks (helper only) |
| M30 | `ofConditionsMap` not-wf → Deny | `ofConditionsMap_toConditionsMap_noOpinionOnly` | breaks (non-WF input only) |
| M49,M46,M47,M27 | union partial eval: no `buildUnion` / no stop / drop rest / `addUntil` never stops | `partiallyEvaluate_union_toConditionsAwareDecision`, `loopB_inner` | breaks (helper; T6 uses them) |
| M17,M18,M20,M32,M21,M23 | possibleDecisions / contains / failureDecision / wellFormed | `possibleDecisions_…`, `failureDecision_…`, `wellFormed_…` | breaks |
| M36 | Deny unevaluatable keeps all | helper `…_unfold` | breaks (helper) |
| M38 | Allow branch drops errored conditions | helper `…_unfold`; T5 true (case excluded by its premise) | **not detected by a statement** |
| M10-M13, M48, M28, M34, M03 | error counts of `evaluateErrorCount`; `buildUnion` invalid names; `rank`; map `failureDecision` | nothing | **bridge green** |

## What was checked and what was not
Checked: 109 Spec mutations (all listed definitions, including every branch of `ConditionsMap.evaluate`, the three effects of `partiallyEvaluateWithErrorCount`, each clause of `Sound` (8), `Lawful` (4), `Guarded` (3)); 33 bridge mutations
(`/home/luxask/.kiro/crew/scratch/c320b947/mutrev/bridge_results.txt`); of the four bridge theorems the brief names, `evaluate_toConditionsMap` breaks directly, `partiallyEvaluateConditionsMapInternal_toConditionsMap` and `error_partiallyEvaluateConditionsMapInternal` are witnessed false, `partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision` breaks only through its union helpers. Non-vacuity of the four required items and of every statement with premises. All injections of step 5
(sorry, axiom, native_decide, theorem, statement without proof, import) in 32 injections, `check.sh` with the cargo step replaced by a stub (cargo not run: 4 GB `target`).
Not checked: falsity for the 17 OPEN rows (Sound/Lawful/Guarded clauses S1-S4, S5b, S8a-c, L1, L2, L4, G1, G3: only the listed proofs break; S5a, S6, S7, L3, M26, M25 witnessed); M23 and M27 (helper only, no witness, no repair); M36 and M80b/M81 by reading;
the programmatic `addDecl` route to a theorem under `Spec/` (needs `import Lean`, which the audit rejects); `H4` (macro-hidden `theorem`) not exercised. `docs/*` and `PLAN.md` not read. Risk: a few EX results rely on `decide` over concrete data, which is sound; PR/W results are only as good as the clause I chose.

## FOLLOWUPS.md (`/local/home/luxask/code/wt/kca-2-interface/docs/reviews/lean-spec-update/FOLLOWUPS.md`)
M-1: partly recorded as FU-11 (only presence of errors is bridged; the `evaluateErrorCount` definition and M38 not recorded). M-2: FU-14 is related (accepted limit for `def … → Prop`); the anonymous-example, `admit`, mirror and unreachable-leaf gaps are not recorded.
m-1: not recorded. m-2: not recorded. m-3: not recorded. m-4: not recorded. m-5: FU-16 covers only the Sound-not-Lawful Deny example; the rest not recorded. m-6: not recorded. m-7: recorded as FU-14. m-8: not recorded.
