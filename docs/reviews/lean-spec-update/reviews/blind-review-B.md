# Blind review B: statements, conformance to the owner's decisions, layout, naming, mutations

Reviewed: `/local/home/luxask/code/wt/kca-2-interface` (branch `2-lean-interface`, HEAD `296b67b`), read only.
Experiments: scratch copy of `Spec/`, `Proofs/`, `Examples/` under `$KIROCREW_SCRATCH` (`probe/`, `m_<n>/`, `lay/`), Lean v4.36.0.
Baseline in the scratch copy: `lake build` succeeds (38 jobs). The bridge was not built (needs the mirror); it was reviewed by reading.
Unavailable MCP server in this session: `chorus:chorus` (failed to start). It was not needed.

Result: no BLOCKER. 2 MAJOR, 8 MINOR. All six listed mutations break something.

## Ranked findings

### MAJOR

**M-1. `Sound` and `Lawful` say nothing about partially evaluated decisions unless `refinements` is chosen large; the weakest choice `{issued}` is always available.**
`lean/K8sAuthz/Spec/Authorizer.lean:53-100` (`Sound`, `Lawful`), `:132` (`plainRefinements`).
- `issued` rules out the empty set. Nothing rules out `refinements := fun a _ x => x = A.conditionsAwareAuthorize a`.
- Witness (compiled in scratch, axioms `propext`, `Classical.choice`, `Quot.sound`): for any `Lawful Domain full R A`, `Lawful Domain full (fun a _ x => x = A.conditionsAwareAuthorize a) A` holds. Every clause is `∀ x, refinements a d x → …` and `issued` supplies the one instance needed. So `Lawful` for any `R` implies `Lawful` for `{issued}`, and an authorizer whose `evaluateConditions` is wrong on every partially evaluated form (for example answers Allow on everything except its issued decision) is `Lawful` for `{issued}`.
- What protects: for a plain authorizer `plainRefinements A` is fixed by `interpretation`; a union composes the members' sets. For a webhook, or any authorizer with hand-chosen `refinements`, only the separate predicate `PartialEvaluationSafe` (`:120`) protects, and it has to be asked for with a large `R`. No theorem combines `Lawful R` with `PartialEvaluationSafe fn R` into "evaluate the partially evaluated decision gives `full`".
- The doc comments (`Authorizer.lean:8-13`, `:50`, `docs/properties.md` rows for `exactEvaluate`, KEP P-25/P-27) read as if `Lawful` guarantees this. Plan 2.11 admits only that `selfEvaluationSafe` is not a clause; it does not say the guarantee is vacuous for a chosen `R`.
- Why MAJOR: F-15 says the webhook should be `Lawful` by inheriting the remote's `refinements`. If the later webhook theorem takes `R` from a hypothesis, it can be discharged with `{issued}` and says nothing about partial evaluation.
- Fix suggestion: state in the docs that `Lawful`/`Sound` cover partial evaluation only together with `PartialEvaluationSafe R`; add one theorem `lawful_then_evaluate_partiallyEvaluate` (`Lawful`, `PartialEvaluationSafe fn R`, `Consistent`, `Domain` give `evaluateConditions (partiallyEvaluate (fn d) x₀) d = full a d` when the result is conditional).

**M-2. The bridge covers only the no-error fragment, and the error count (the subject of F-10) is not bridged at all.**
`BridgePartialEvaluation.lean:111-113` (T5), `:359-362` (T6), `Bridge.lean:264-269` (T4); `Spec/Evaluate.lean:31-62`, `Spec/ConditionsMap.lean:78-87`.
- T5 and T6 take `hp : ∀ c, (p c).IsError = false`. So no theorem relates the mirror to the spec in the Deny and NoOpinion phases when a condition errors. That is exactly the region that F-10 declares correct and unchanged ("deciding early is more important"). The spec's choices there (decide Deny/NoOpinion on an error even with unevaluatable conditions left) are unchecked against the mirror.
- `partiallyEvaluateWithErrorCount`'s count component, `evaluateErrorCount` and `errorCountAfterPartialEvaluation` have no bridge statement. `PartiallyEvaluateDoesNotPreserveErrorCount` (F-10: "a property of the existing function is precisely that it does NOT preserve error counts") is therefore a statement about a Lean re-implementation of Go's error list length, not about the mirror.
- Disclosed in the docs only as "oracle that returns no error" and "Reason and error text are not modelled, except the number of errors". Not marked as unbridged.
- Also: `toCondition` sets `evaluate := none` (`Bridge.lean:36-38`), so `effectiveResult`/self-evaluation (Go `evalCond`) has no bridge either (MINOR m-7).
- Mutation 2 below shows the consequence: restoring Go's Allow order does not break T5 (no error premise); only T7 (`partiallyEvaluate_diverges_with_errors`) and `partiallyEvaluate_refines` would catch it.

### MINOR

**m-1. `Sound`/`Lawful` never mention `interpretation` (deviates from the wording of F-11/F-13).**
F-11: "the authorizer lawfulness can be expressed in terms of its output of evaluateConditions with regards to its interpretation". F-13: "IF [it issues a map], then the conditions in the given map have the following interpretation".
Implemented: `Sound.interpretationNone` (`Authorizer.lean:60`) only. The tie between `interpretation` and `evaluateConditions` exists only through `plainRefinements`, `LawfulOfPlain`, `ConditionsMapMeansFold`. With a chosen `R`, `interpretation` is a dead field (set it to a nonsense function with `R = {issued}`: still `Lawful`). `interpretationNone` is consumed by no theorem (plan 2.5 says so). This follows from the accepted design C (F-14/F-16), so it is not a contradiction, but it is the one place where the owner's sentence is not literally implemented. Also `interpretationNone` quantifies over all `a`, since `interpretation` does not depend on attributes (plan 2.2 gives the reason; it holds).

**m-2. The self-evaluation law of F-11 is a `def`, not required of any authorizer.**
`SelfEvaluationAgrees` (`Authorizer.lean:155`) is an assumption argument of `plain_partialEvaluationSafe`. Plan 2.6 put "each condition's `selfEvaluate` agrees with `f` wherever it answers" inside `LawfulOfPlain`. The implemented `LawfulOfPlain` (`:188`) dropped it. Plan 2.11 lists the deviations of the plan and does not list this one. `SelfEvaluationSafe` (plan 2.6) is also gone; `toyAuthorizer_selfEvaluationSafe` in the examples replaces it.

**m-3. Q11 (F-7) "the function must carry a proof of its soundness" is split over two hypotheses.**
There is no single theorem "a function that agrees with every member's interpretation is safe for the union". The user has to chain `plain_partialEvaluationSafe` per member and then `UnionPartialEvaluationSafe` (`Union.lean:140`), whose hypotheses are `PartialEvaluationSafe` per member plus `Sound`. The chain is exercised once (`threeMembers_selfEvaluationSafe`, `NonVacuity.lean:249`). The `Counterexamples` theorem `partialEvaluation_needs_agreement_with_every_member` shows the need for agreement.

**m-4. `LawfulOfPlain` ignores its `Domain` argument and demands too much.**
`Authorizer.lean:188-206`: all premises hold for every consistent request, so `Domain` plays no role, and the recipe cannot describe an authorizer that is exact only on a domain (failure, limits; Cedar C-1). It also demands `evaluateConditions (.conditionsMap m) d = m.evaluate f` for every map `m`, not only the refinements. The legacy `lawful_of_natural` ignored `Domain` too, so this is not a regression. There is no example of an authorizer that is `Sound` but not `Lawful` (all examples use `Domain := fun _ _ => True`, `NonVacuity.lean:56,154,181,...`), so the fail-closed side of `Sound` ("also where a remote fails") is never exercised by an instance.

**m-5. Weak or trivial statements and examples.**
- `FailClosedToNoOpinionIsFailOpen` (`Union.lean:172`) is an existential over four `Decision` values (`noOpinion`/`deny` and `allow`/`allow`); it mentions no authorizer, no `Sound`, no member. The doc and `docs/properties.md` (P-20, P-K1) present it as a statement about members that fail closed.
- `forwarding_lawful` (`NonVacuity.lean:307-310`) is `:= h`: `forwarding remote` is the identity record, so the webhook example proves nothing beyond definitional unfolding. No failure, no serialization (FU-8, disclosed in plan 2.8).
- `EvaluatorIsIssuer`, `CommittedIsValidated` (`Hypotheses.lean`) are named equalities; `FailClosedIsDenyOfSound` restates `denyFaithful` for the issued decision. All are documented as hypotheses; noted only for completeness.
- Examples exercise: conditional decisions (`toyAuthorizer`), an erroring condition (`strictAuthorizer`, `noOpinionErrors`), self-evaluation (`dataIsTrue`), unions of 2 and 3 members with a conditional middle member, a nested union, members with differing interpretation. They do not exercise: a non-trivial `Domain`, a `Sound`-only authorizer, a union decision whose partial evaluation collapses to unconditional, and no concrete refutation of Go's Allow order on the Lean side (only through the bridge).

**m-6. `check.sh` layout check can be bypassed.** `scripts/check.sh:66-96`. Tested by running the extracted Python on a scratch `Spec/Evil.lean` (`$KIROCREW_SCRATCH/lay`):
- not flagged as a proof under `Spec/`: `/-- doc -/ theorem t1 : True := trivial`; `set_option maxRecDepth 100 in theorem t2 …`; `nonrec theorem t3 …`; `example : True := trivial`; `instance …`; `def t4 : 1 = 1 := rfl`; `axiom t5 : False`.
- not counted as a statement (so no audit line is required): `abbrev T6 :⏎ Prop := …`; indented `abbrev`; `private abbrev T8 : Prop := …`; a parameterised statement `abbrev Foo (n : Nat) : Prop := …` (the regex needs `Name :` right after the name); any `def X : Prop := …` (the file `Spec/Hypotheses.lean` uses this on purpose, `Authorizer.lean` too for `PartialEvaluationSafe`, `SelfEvaluationAgrees`).
- Import rule: `public import K8sAuthz.Examples.X` is not matched by `^import`, but Lean refuses it (`cannot use 'public', 'meta', or 'all' without 'module'`; and a `module` file may not import a non-module file, tested). So the owner's rule (no import path from spec to examples) holds today; it would stop holding if the examples were converted to `module`. `import all …` is flagged.
- The three listed layout checks (import, theorem/lemma, count) match the plan; the equality `statements == audited` plus per-name match does work for what it counts (32 = 32 on the worktree).
- `lean/scripts/Axioms.lean` is a hand-kept list: three audited proofs have no `#print axioms` line (`ConditionsAwareDecision.failureDecision_ne_allow`, `ConditionsAwareDecision.possibleDecisions_of_containsUnconditionalAllowOrDeny`, `ConditionsMap.refines_refl`). `Examples/` theorems are never axiom-printed. `sorry` is caught by the text scan; `native_decide`/`axiom` in those would not be (none present: grepped).

**m-7. Statements are not all "next to their data types", and the bridge ignores self-evaluation.**
`Spec/Authorizer.lean` and `Spec/Union.lean` collect statements under a `## Statements` heading at the end of the file (F-7: "state theorems next to their data types"; plan 2.1: "directly under the definitions it is about"). `Spec/ConditionsMap.lean`, `Spec/Evaluate.lean`, `Spec/ConditionsAwareDecision.lean` follow the plan. See also M-2 for `evaluate := none` in the bridge.

**m-8. Naming (`CLAUDE.md`: no abbreviated identifiers).** `scripts/check-names.sh` passes (it is a denylist). Violations found by reading declared names in the new files:
- `union_exact_aux`, `union_sound_aux` (`Proofs/Union.lean:293,339`): `aux` is an abbreviation of "auxiliary".
- `maybeEvaluateConditionFn` (Spec/Evaluate.lean and others, plus `toMaybeEvaluateConditionFn`, `toEvaluateConditionFn` in `Bridge.lean:69,74`): the Go type is `MaybeEvaluateConditionFunc`; `Fn` abbreviates `Func`. Go's own parameter name is `evaluateConditionFn`, so this is allowed for that one, not for the invented `maybeEvaluateConditionFn`.
- Binders `a`, `d`, `x`, `m`, `r`, `W`, `A` in statements (`r` in `PartiallyEvaluateDecidesEarly`, `PartiallyEvaluateDoesNotPreserveErrorCount` uses `m`). They are not declarations; reported because the doc-level rule says "every ... identifier we write".
- Stale doc names: `docs/reviews/lean-spec-update/FOLLOWUPS.md` GO-1c names `Bridge.partiallyEvaluateConditionsAwareDecision_is_refinement`, which does not exist now (the theorems are T5/T6).

Other notes (not findings): `UnionLawful`'s domain is the conjunction over all members, including members after a cut (`unionDomain`, `Union.lean`), so one member outside its domain voids exactness of the union even when that member is never consulted (conservative, matches plan 2.7). Go-fidelity of the reference functions against the `kubernetes` branch was not checked (no Go checkout read in this review); only the Lean side and the mirror via the bridge text.

## 1. Strength and vacuity, statement by statement

| Statement | Verdict |
|---|---|
| `Sound` (`Authorizer.lean:53`) | Not vacuous: `issued` forces a non-empty `refinements`; `denyFaithful`, `allowSound*` constrain `evaluateConditions` on the issued decision. Weak on partial evaluation: see M-1. Over-restrictive authorizers are `Sound` by design ("may be stricter"). Compared with the legacy `Sound` (`f3e11b1`): S3/S4 on the reference semantics of the whole decision are replaced by clauses on `evaluateConditions` of refinements including the issued decision (equivalent for plain authorizers). Nothing else dropped; `Lawful.rename` and `name` removed on purpose. |
| `Lawful` (`:83`) | As `Sound`. Downward closed in `refinements` (M-1). |
| `plainRefinements` (`:132`) | Contains the issued decision (needs `m.wellFormed`, which `good` gives, via `refines_refl`), the map's meaning, every `Refines`. Large enough for what `partiallyEvaluate` returns (`PlainPartialEvaluationSafe`); small enough for `exactEvaluate` (the recipe proves it). A conditional refinement not a sublist (for example reordered conditions) is outside, which is right. Third-party results outside it get no guarantee. |
| `unionRefinements` / `childrenRefine` (`Union.lean:106-125`) | Follows members in order; cut after a child with an unconditional Allow or Deny; each child accepted by its member. Mutation 3 shows the cut is load-bearing for the proofs. Contains `buildUnion` collapses. |
| `UnionSound`, `UnionLawful` | Proved by composition from members; non-trivially instantiated by `twoMembers`, `threeMembers`, `nestedMembers`, `differingMembers` in `NonVacuity`. Premises: valid names (only non-empty and distinct; DNS-1123 not modelled, disclosed). |
| `UnionPartialEvaluationSafe` | Hypotheses are the members' `PartialEvaluationSafe` and `Sound`; see m-3. |
| `EnforcementForward` | Needs only `Sound` and `Consistent`; uses `issued` for the unconditional Allow. Correct and non-vacuous. |
| `EnforcementExact` | Needs `Lawful`, `Consistent`, `Domain`. Instances: `toyAuthorizer_enforcement`, `twoMembers_enforcement`, `served … = true/false` examples by `decide`. |
| `ConditionsMap.PartiallyEvaluateRefines` | Substantive: mutation 2 and 15 break it. No error premise, as decided in F-10. |
| `PartiallyEvaluateDecidesEarly` | Three implications with the right premises; mutation 15 breaks it. |
| `PartiallyEvaluateDoesNotPreserveErrorCount` | A true existential about a Lean model of the count (M-2). The witness conditions are consistent with the doc (`n1` errors, `n2` unevaluatable). |
| `PartiallyEvaluateBooleanOrError` | Substantive (equality, not only "not unevaluatable"). |
| `LawfulOfPlain` | m-4. |
| `ConditionsMapMeansFold` | Substantive: derived from `exactUnconditional` with the `unconditional (m.evaluate f)` member of `plainRefinements`. |
| `PlainPartialEvaluationSafe` | Hypotheses (no union, map interpretation exists, agreement) are what the statement needs. |
| `EffectiveResultIsInterpretation` | Non-trivial: if the condition answers, it agrees with `f`, so Go's order cannot change the result. |
| Bridge T3, T4, T5, T6 | Premises: mirror `WF` (T3, T5, T6), total oracle (T4), no-error oracle (T5, T6). Narrow in the sense of M-2; not vacuous (T7 shows the premise is sharp). |

## 2. Conformance to F-1 to F-16

| Entry | Decision | Implemented? |
|---|---|---|
| F-1, F-3 | no flags, no abstract map parameter | Yes (concrete `ConditionsMap`; no flags). |
| F-2, F-4 | union as `List (String × ConditionsAwareDecision)` | Yes (`ConditionsAwareDecision.union`). |
| F-5 | concrete reference `ConditionsMap`, interpretation per condition | Yes. |
| F-6 Q6 | interpretation per authorizer | Yes (`Authorizer.interpretation`), but see m-1. |
| F-6 Q7 | four-variant `ConditionEvaluationResult`, three-variant function, prove no unevaluatable | Yes (`PartiallyEvaluateBooleanOrError`). |
| F-6 Q8 | `evaluateConditionFn` as in Go | Yes. |
| F-6 Q9 | core packages and union first | Yes. Webhook and enforcer bridging in `WORK_LOG.md`. |
| F-6 | drop `name` from the authorizer; additional commits on `2-lean-interface` | Yes (`NamedAuthorizer`; commits `670bbe9`..`296b67b`, each of the last nine carries `Co-authored-by`). |
| F-7 layout | statements next to data types as `Prop`; proofs elsewhere; examples a sibling; no import spec to examples, enforced | Mostly. m-6 (bypasses), m-7 (statements grouped at file end in two files). Import rule holds. |
| F-7 followups document | `FOLLOWUPS.md`, `WORK_LOG.md` | Yes. FU-1..4, 7 now marked closed with reasons that hold (the design changed). |
| F-7 Q11 | cross-authorizer function carries proof it agrees | Split over two hypotheses (m-3). |
| F-7 Q12 | note bridge still to do in the work log | Yes (`WORK_LOG.md`). |
| F-8 | Lean uses the fixed rule; layout split first | Yes (`partiallyEvaluate`); the "layout first" order became "new spec beside the old one", plan section 3. |
| F-9 | errored Allow conditions count as unevaluated; follow-ups GO-1a/b/c | Yes (`Spec/Evaluate.lean` Allow phase; `FOLLOWUPS.md`). GO-1c has a stale theorem name (m-8). |
| F-10 | error counts not preserved, as a counterexample proved in `Proofs/`; deciding early a separate theorem | Yes, both (`PartiallyEvaluateDoesNotPreserveErrorCount`, `PartiallyEvaluateDecidesEarly`). Count not bridged (M-2). |
| F-11 | statements as `Prop` definitions in the spec; `Condition` as data with optional evaluate; theorem about condition evaluate vs interpretation; interpretation on the authorizer | Yes, with m-1 and m-2. `abbrev` rather than `def` (plan 2.1 says `abbrev`). |
| F-12 | stronger `Sound` intended; keep both evaluation clauses; drop `List String` | Yes. |
| F-13 | interpretation is an option, `none` when no map issued | Yes (`interpretationNone`), dead in proofs. |
| F-14 | union proves the properties itself from members' lawfulness | Yes (`union_sound`, `union_lawful`). |
| F-15 | webhook within `Lawful`, inheriting from a lawful remote | Only an example (`forwarding_lawful := h`); the real webhook theorem is a follow-up (plan 2.8, FU-8). See M-1 for the risk. |
| F-16 | implement, commit the plan, blind review | Done; this is the review. |

Deviations admitted in plan 2.11: (1) `selfEvaluationSafe` not a `Sound` clause: reason holds (union's `Sound` should not depend on the least-probed proof) but see M-1. (2) Name validity = non-empty and distinct, no DNS-1123: holds (today's spec the same; `Bridge.namesAreValid_of_nodup` goes from the mirror's stronger WF). (3) Evaluation functions in `Spec/Evaluate.lean`: harmless. (4) A union decision is `wellFormed` only with valid names: holds (the Go builder fails closed otherwise; `buildUnion`). Not admitted but found: m-2 (self-evaluation law left out of `LawfulOfPlain`), unused `Domain` in the recipe (m-4, same as legacy).

## 3. Layout

Statement/proof/example separation is real: `Spec/*.lean` has no theorem or lemma under the check's regex, `Proofs/Audit.lean` has 32 `example` lines for 32 statements, and `K8sAuthz.lean` imports `Spec`, `Proofs.Audit`, `Examples.Counterexamples`, both bridge modules. Bypasses: m-6.

## 4. Naming

m-8.

## 5. Mutation checks

Setup: `export PATH="$HOME/.elan/bin:$PATH"`; copy of `Spec`, `Proofs`, `Examples` to `$KIROCREW_SCRATCH/m_<n>/`, one edit (Python, `$KIROCREW_SCRATCH/e<n>.py`), then `lake build`. "Isolated" means: the failing proofs were replaced by `by sorry` one by one (`iso.py`) to see whether anything else (other proofs, `Audit`, `Examples`) still breaks. A broken proof script does not always mean the statement is false; the table says which.

| # | Mutation | Command | Broke (first compile errors) | After isolating |
|---|---|---|---|---|
| 1 | Swap Deny and NoOpinion precedence in `ConditionsMap.evaluate` (`Spec/ConditionsMap.lean`) | `lake build` in `m_1` | `Proofs.ConditionsMap`: `ConditionsMap.evaluate_mem_possibleDecisions` (proof script; the statement stays true since NoOpinion is always possible) | Also `ConditionsMap.partiallyEvaluate_refines`, and `Examples.NonVacuity` line 164 (`strictAuthorizer_lawful`, `rfl` fails). Not caught by any statement-level `Audit` line other than `PartiallyEvaluateRefines`; the semantic catch is `PartiallyEvaluateRefines` and the example. T4 (`evaluate_toConditionsMap`) would also fail (by reading). |
| 2 | In `ConditionsMap.partiallyEvaluateWithErrorCount` test the Allow error before the Allow unevaluatable case (Go's order: error gives `noOpinion` with the error count; unevaluatable then keeps only unevaluatable conditions) | `lake build` in `m_2` | `Proofs.Evaluate`: `ConditionsMap.partiallyEvaluate_refines` (lines 66 and 133) | Nothing else breaks (`Examples` clean). T5/T6 in the bridge stay true (no-error premise); T7 would break (by reading). M-2. |
| 3 | In `childrenRefine` (`Spec/Union.lean`) drop the "ends after the first child with an unconditional Allow or Deny" requirement | `lake build` in `m_3` | `Proofs.Union`: `childrenRefine_names`, `childrenRefine_wellFormed`, `childrenRefine_unionConditionsAwareAuthorize`, `union_exact_aux`, `union_sound_aux`, `childrenRefine_partiallyEvaluateChildren` (dozens of errors); hence `union_sound`, `union_lawful`, `union_partialEvaluationSafe` and everything downstream do not build | not isolated (too many helpers) |
| 4 | In `evaluateChild` call `A.evaluateConditions` without `guard` | `lake build` in `m_4` | `Proofs.Union`: `evaluateChild_conditional` (lines 71-72), which `union_sound`/`union_lawful` depend on | With that helper sorried, nothing else fails. So no example and no audited statement fails on its own; the statements break only through the helper they use. |
| 5 | In `buildUnion` drop the name check | `lake build` in `m_5` | `Proofs.ConditionsAwareDecision`: `good_buildUnion`, `foldDown_buildUnion` (and helper `buildUnion_cases`) | Also `Examples.Counterexamples` line 39 (`union_needs_valid_names`, `decide` now proves the opposite). |
| 6 | In `plainRefinements` accept any map (drop `Refines`) | `lake build` in `m_6` | `Proofs.Authorizer`: `lawful_of_plain` (lines 105, 120, 183), `plain_partialEvaluationSafe` | Nothing else breaks. No example fails: no instance depends on `Refines` being checked. |

Additional mutations (not requested), same method:

| # | Mutation | Broke |
|---|---|---|
| 7 | `Refines` without `refined.wellFormed = true` | `ConditionsMap.refines_refl` (statement `RefinesRefl`), `ofConditionsMap_refines`, `lawful_of_plain`; examples clean |
| 8 | `unionDomain` without the head member's domain | `union_exact_aux`, `unionAuthorize_eq_unionFoldDown` |
| 9 | `served` without the "Allow possible" test | `enforcement_forward`, `enforcement_exact`; examples clean |
| 10 | `buildUnion` without the collapse to unconditional | `good_buildUnion`, `foldDown_buildUnion`, and `Examples.Counterexamples` line 77 |
| 11 | union `possibleDecisions.noOpinion := true` | `possibleDecisions_of_containsUnconditionalAllowOrDeny'`, `union_allow_of_not_deny_not_noOpinion` (not isolated further) |
| 12 | partial evaluation of a union: rebuild the rest instead of adding it unevaluated | `partiallyEvaluateChildren_names`, `childrenContain_partiallyEvaluateChildren`, `childrenRefine_partiallyEvaluateChildren` (not isolated further) |
| 13 | `childrenRefine` without `member.refinements` | `childrenRefine_wellFormed`, `…_unionConditionsAwareAuthorize`, `union_exact_aux`, `union_sound_aux`, `childrenRefine_partiallyEvaluateChildren` |
| 14 | `guard` without the unconditional clause | `guard_guarded`; nothing else after isolating |
| 15 | Deny phase of partial evaluation without the error branch | `partiallyEvaluate_refines`, `partiallyEvaluate_decides_early` |

No mutation survived with everything green. Two (4 and 6) are caught by a proof of an audited statement or a helper only, with no example failing, and mutation 2 is caught only by the map-level statement (the bridge T5/T6 do not see it).

## What was checked

All of `Spec/*.lean`, `Proofs/Audit.lean`, `Proofs/ConditionsMap`/`Authorizer` heads, `Examples/Counterexamples.lean`, `Examples/NonVacuity.lean` (lines 1-330 read, rest skimmed), `Bridge.lean` and `BridgePartialEvaluation.lean` statements and docstrings (proof bodies not reviewed), `scripts/check.sh` layout block (executed on crafted input), `lean/scripts/Axioms.lean`, `docs/properties.md`, `PLAN.md` 3.1, `REVIEW_FEEDBACK.md` F-1 to F-16, `UPDATE_PLAN.md` sections 1, 2, 2.11, 3, `FOLLOWUPS.md`, `WORK_LOG.md`, legacy `Spec/Authorizer.lean` at `f3e11b1` (via `git show`). Not checked: proofs of `Proofs/Union.lean` line by line; the bridge by building; Go equivalence of any reference function; `scripts/check.sh` end to end (needs cargo and the full Lake project).
