# Blind review C: the changes after reviews A and B

Range `296b67b..51f586e` on `/local/home/luxask/code/wt/kca-2-interface` (branch `2-lean-interface`), read only.
Lean v4.36.0. Experiments only in scratch copies under `$KIROCREW_SCRATCH` (`c/`: Spec/Proofs/Examples copy;
`lean2/`: full copy of `lean/` with the built mirror; `lean2/m/`: layout-step mutations).
MCP server `chorus:chorus` failed to start; not needed.

Result: 0 BLOCKER, 3 MAJOR, 8 MINOR.

## MAJOR

**M-1. The axiom-audit completeness check of `scripts/check.sh` is bypassed by a commented-out `#print axioms` line.**
`scripts/check.sh:129-137` (`printed = re.findall(r"^#print axioms (\S+)", axioms_text, flags=re.M)` runs on the raw
text, not on `code_only(...)`); `lean/scripts/Axioms.lean`.
Witness (scratch `lean2`): in `Proofs/Authorizer.lean` add `axiom cheatIssuedOnly : LawfulOfIssuedOnly`; in
`Proofs/Audit.lean` change the line to `example : LawfulOfIssuedOnly := @cheatIssuedOnly`; in `Axioms.lean` replace
`#print axioms K8sAuthz.lawful_of_issued_only` by
```
/-
#print axioms K8sAuthz.cheatIssuedOnly
-/
```
Result: the layout step prints `statements: 37, audited: 37` and no error; `lake build K8sAuthz` succeeds; the
axiom report has 75 "depends on axioms" lines and none mentions `cheat`, so the non-standard-axiom grep never sees it.
The `sorry` scan does not see an `axiom`. A statement under `Spec/` can therefore be "proved" by an axiom with the
whole check green. The script's comment (`check.sh:68-69`) admits only def-proofs and def-statements. WORK_LOG says
"every audited proof and every example theorem must be in the axiom audit"; that is false for this input.
Fix: take `printed` from `code_only(axioms_text)`; better, require a `'K8sAuthz.<proof>' depends on` / `does not depend` line for each wanted
name in `axioms.joined`, and compare the count of reports with `len(wanted)`.

**M-2. The "no import from `Spec/` to `Proofs/` or `Examples/`" rule (F-7, "enforced") is bypassed by two imports on one line.**
`scripts/check.sh:101` (`^\s*...import\s+(?:all\s+)?(\S+)` takes the first import of a line only).
Witness (`lean2/m`): `Spec/Union.lean` line 1 `import K8sAuthz.Spec.Authorizer import K8sAuthz.Proofs.Decision`. The layout
step reports nothing; with the bridge files removed `lake build K8sAuthz` succeeds (40 jobs), so Lean accepts it.
Not admitted by the script's comment. Fix: `re.finditer` for every `import` token on a line (or reject more than one `import` per line).

**M-3. The bridge premise is not as weak as it can be, and the docs say it is exactly the GO-1 divergence.**
`lean/K8sAuthz/BridgePartialEvaluation.lean:126-128` (T5), `:275-277` (T8), `:499-510` (`NoAllowErrorWithUnevaluatable`);
`docs/properties.md:60`, `PLAN.md` 3.1, `BridgePartialEvaluation.lean:8-14`, `:121-123`, WORK_LOG ("hold for every oracle except the GO-1 case").
The premise is `anyE A p = true → unevOf A p = []` on every map. The divergence (T7 `partiallyEvaluate_diverges_with_errors`) needs
the Allow phase to be reached and no Allow condition true: mirror `evaluate.go:171-188` returns `Allow` on a true condition
before it looks at errors, and a true or errored Deny/NoOpinion condition decides first.
Witness (compiled in `lean2`): T5 with premise `anyT A p = false → anyE A p = true → unevOf A p = []` proves unchanged;
the only proof edit is the use in case 9 (`hp (by simpa using h1) h`, line 181). The only error is the call at line 544 (T6), which still passes the old premise.
Concrete inputs the current statement excludes though both sides agree: `⟨[], [], [a1 err, a2 unev, a3 true]⟩` (Allow), and
`⟨[d1 true], [], [a1 err, a2 unev]⟩` (Deny). So "In the excepted case the two differ" (`:123`) and "for every oracle except the GO-1 case" are false as stated;
T5/T6/T8 are weaker than they could be.
Fix: use the premise above in T5, T6 (`NoAllowErrorWithUnevaluatable`) and T8, and reword the docs ("excluded: a superset of the divergence").

## MINOR

**m-1. `NoAllowErrorWithUnevaluatable.union` constrains children that partial evaluation never evaluates.** `BridgePartialEvaluation.lean:508-510`.
Go (`evaluate.go:246-278`) and `partiallyEvaluateChildren` leave every child after the first conditional child unevaluated (`addUntil...`), and stop after the
first child containing an unconditional Allow/Deny. The predicate demands the property of all children. Example: `[("a", Allow), ("b", map with err+unev Allow)]` is excluded
though `b` is never evaluated. (By reading; not compiled.) The predicate is otherwise correct for nested unions (recursive `union` case, `conditionsMap` leaf).
Fix: define the predicate by recursion along the evaluated prefix, or accept it and say so.

**m-2. "The mirror keeps only whether there is an error" is not accurate.** `BridgePartialEvaluation.lean:17, 273`; `docs/properties.md:107`; FU-11.
`lean/mirror/authorizer/interfaces.lean:99-110`: `Err := String`, `aggregate errs := some (String.intercalate ", " errs)`; the mirror keeps all messages joined, so a count is recoverable
unless messages contain the separator. What is true: the mirror has no count field and T8 compares only `isSome`.
`error_partiallyEvaluateConditionsMapInternal` itself says what the doc says (`.Error.isSome = decide (0 < count)`): Deny phase `some` iff errored non-empty, NoOpinion phase same,
Allow phase only in the final no-unevaluatable branch (plus the GO-1 case, see M-3). Fix: "the mirror has no error count; T8 compares presence".

**m-3. `UPDATE_PLAN.md:247` says "only the 36 statements are audited".** `docs/status.md:16` and the layout step say 37. Fix: 37, or drop the number.

**m-4. `docs/properties.md:77` lists `lawful_of_issued_only` under "Negative theorems (`Examples/Counterexamples.lean`, `Proofs/`)".** It is a positive implication (`Lawful R → Lawful {issued}`), not a counterexample. Fix: move it to the partial-evaluation rows.

**m-5. Layout-step statement and theorem forms that slip through (none admitted by the script comment except the `def` ones).** `scripts/check.sh:109-113`, `:133-134`. Each run on a scratch copy, no report:
`abbrev Hidden : (Prop) := True` and `abbrev Hidden2 : Sort 0 := True` in `Spec/` (never counted or audited);
`instance : Nonempty (1 = 1) := ⟨rfl⟩` and `def p1 : 1 = 1 := rfl` in `Spec/` (FU-14 and the comment mention `def` only; `instance` is unrecorded);
`elab "mkax" : command => ... addDecl (.axiomDecl ...)` in `Spec/` (no word `axiom` on a line);
in `Examples/`: `private theorem`, an indented `theorem`, and `/-- d -/ theorem x : True := by native_decide` on one line are not required to be in `Axioms.lean`, so `Lean.ofReduceBool` there is never reported;
any theorem in `Bridge*.lean` or `Proofs/` outside `Audit.lean` (helpers, bridge theorems) is audited only if somebody lists it by hand.
Fix: accept `Prop` in parentheses/`Sort 0`; scan all statements, not only `abbrev`; reject `instance`/`opaque`/`initialize`/`elab`/`macro` in `Spec/`; match `theorem` after modifiers and docstrings in `Examples/`.

**m-6. `failsClosedAuthorizer_lawful` never exercises a Deny.** `Examples/NonVacuity.lean:451-525`. `toyFull` is never `.deny` (`NonVacuity.lean:38`), so the `denyFaithful` clause is closed by `cases d <;> cases hfull`; the example shows exactness on a domain and fail-closed to NoOpinion where `full` allows, but not the fail-closed-to-Deny side of `Sound`. `failsClosedAuthorizer_not_lawful_everywhere` is correct: it is a true statement for every `refinements` (uses `issued`, `exactUnconditional`; `toyFull none true = allow`), and `union_needs_denyFaithful` (`Counterexamples.lean:86-102`) is correct and shows the other half: `unionFull = firstNonNoOpinion deny allow = deny` while the union issues unconditional Allow; its premise (unconditional-Allow members agree with `full`) is exactly what is claimed.

**m-7. New statements without a compiled instance in the repo.** `LawfulOfIssuedOnly`, `PartialEvaluationAllowSound`, `UnionEvaluateConditionsClamped`, `UnionOfPlainPartialEvaluationSafe` are applied nowhere in `Examples/`
(only `partialEvaluation_exact` is, in `threeMembers_partialEvaluationExact`, which is a direct instantiation and shows the premises hold for `threeMembers`).
I instantiated `unionOfPlain_partialEvaluationSafe` on `threeMembers` with `fun d c => c.selfEvaluate d` (scratch `c/K8sAuthz/Probe.lean`, compiles, ~25 lines using the same premises as `threeMembers_selfEvaluationSafe`), so that premise set is satisfiable. Fix: add it as an example.

**m-8. Naming.** No new abbreviated declaration name in the range: the new/renamed declarations are `union_exact_of_childrenRefine`, `union_sound_of_childrenRefine`, `toMaybeEvaluateConditionFunc`, `toEvaluateConditionFunc`,
`NoAllowErrorWithUnevaluatable`, `noAllowErrorWithUnevaluatable_of_noError`, `errorCount_toConditionsMap_unfold`, `countP_isError_pos` (`countP` is core Lean), `snd_ite`/`fst_ite` (core `ite`), and the statements. `grep` for `maybeEvaluateConditionFn`, `MaybeEvaluateConditionFn`, `_aux` outside `docs/reviews`, `docs/legacy`, `lean/mirror`: nothing. `evaluateConditionFn` stays: it is Go's own parameter name. `scripts/check-names.sh`: ok.
Only binder names: `fn` in the three new proofs (`Proofs/Authorizer.lean:228,235`, `Proofs/Union.lean:823ff`), as in older proofs (`Proofs/Union.lean:705`, a named theorem argument).

## Answers to the questions

**Q1. Statements.** All five compile with standard axioms only and none is vacuous or true by definition.
- `LawfulOfIssuedOnly` (`Spec/Authorizer.lean:125`): says what the doc says (implication, premise satisfiable: every `*_lawful` example). It documents the weakness, it does not remove it (see Q2).
- `PartialEvaluationExact` (`:186`): the conclusion is `exactUnconditional`/`exactEvaluate` of `Lawful` read at the partially evaluated decision; all content is in `PartialEvaluationSafe` as premise. Not superfluous: without `Safe` the decision need not be in `refinements`. `Domain` is needed. Instantiated: `threeMembers_partialEvaluationExact`.
- `PartialEvaluationAllowSound` (`:201`): same with `allowSoundUnconditional`/`allowSoundEvaluate`; `Sound` and `Consistent` suffice; correct.
- `UnionOfPlainPartialEvaluationSafe` (`Spec/Union.lean:193`): premises are what `union_partialEvaluationSafe` + `plain_partialEvaluationSafe` need; `Sound` per member is needed by the first; satisfiable (m-7). It excludes members that issue a union (nested union members have to use `UnionPartialEvaluationSafe`); the doc says "members that define their own conditions", which implies it.
- `UnionEvaluateConditionsClamped` (`:113`): no premise on members, only `child.2.good`; the conclusion is not by definition (`evaluateChild_possible` uses `guard_guarded`; mutation 4 witness `Witness4.lean`). The needed `good` is shown necessary by `good_needs_more_than_wellFormed`.
I found no instance that refutes any of them.

**Q2. Does M-1 of review B remain?** The statement of M-1 (an authorizer with wrong `evaluateConditions` on partially evaluated forms is `Lawful` for `{issued}`) is still true and is now a theorem (`lawful_of_issued_only`); what changed is that
`partialEvaluation_exact`/`_allowSound` state precisely what `Lawful`/`Sound` give for a partially evaluated decision, with `PartialEvaluationSafe` for the same `refinements`. Not guaranteed by anything:
(a) `PartialEvaluationSafe fn R` is not a clause of `Sound`/`Lawful` and no theorem derives it except for `plainRefinements` (`plain_partialEvaluationSafe`) and unions of safe members; for a webhook or any hand-chosen `R` it is a separate obligation (recorded as FU-10 for the webhook only).
(b) `Safe` covers one round: `partiallyEvaluate` of the issued decision. A second partial evaluation of an already partially evaluated decision (or a result of a different `fn`) is in `R` only if `R` is closed under it; no statement says so.
(c) Partial evaluation and evaluation use the same `d` (`Safe` indexes `R` and `fn` by one `d`); a decision partially evaluated under data `d1` and evaluated under `d2` is outside the statements.
(d) Outside `Domain` only `PartialEvaluationAllowSound` holds (Allow soundness and `denyFaithful`), not exactness.
(e) Nothing connects a concrete `fn` of the Go enforcer/CEL evaluator to `AgreesWithInterpretation`; that is a hypothesis.
These are limits of the design, not defects; (b), (c), (e) are not written down anywhere (`FOLLOWUPS.md`, `UPDATE_PLAN.md` 2.11).

**Q3. Bridge.** Premise: no, see M-3. Predicate for nested unions: correct recursion, too strong on unevaluated children (m-1). Error theorem: statement matches its doc; the "keeps only whether" claim is inaccurate (m-2).
Spec `Evaluate.lean` against Go `evaluate.go:121-192` (read again, HEAD `f6cd4fef63d`, branch `impl-conditional-authz-review`): Deny: true gives Deny with nil error; any error gives Deny with the error aggregate even when unevaluatable conditions exist; unevaluatable gives map `(unev, N, A)`. NoOpinion: true; error gives NoOpinion with errors; unevaluatable gives `(nil, unev, A)` (folded to NoOpinion when `A` is empty, `ofConditionsMap`). Allow: true; error gives NoOpinion before unevaluatable (the GO-1 divergence, intended); unevaluatable gives `(nil, nil, unev)`; else NoOpinion. The Spec matches Go in the Deny and NoOpinion phases and the final branch (`Spec/Evaluate.lean:31-50`; the range changes there only rename `Fn` to `Func`). Union partial evaluation (`evaluate.go:235-282`) matches `partiallyEvaluateChildren`. Union `EvaluateConditions` (`union.go:131-170`): clamp per conditional child with `FailureDecision`, unconditional children give their decision, as `evaluateChild`.

**Q4. Examples.** `failsClosedAuthorizer_lawful`: shows Lawful on `a ≠ none`, hence Sound everywhere (m-6 for the limits). `failsClosedAuthorizer_not_lawful_everywhere`: true, universal in `refinements`. `threeMembers_partialEvaluationExact`: instantiation (non-vacuity of both premises); the three `decide` examples show the unconditional and the conditional case (data bit set/unset). `union_needs_denyFaithful`: as its doc.

**Q5. check.sh.** Bypasses that work: M-1, M-2, m-5 (all unadmitted by the comment at `check.sh:68-69`; `def`-proofs and `def ... : Prop` statements are admitted). Verified blocked: `/-- doc -/ theorem`, `set_option .. in theorem`, `nonrec theorem`, `example`, `axiom` and a macro quoting `theorem` in `Spec/`, import of `Examples`/`Proofs` as first import on a line, `private`/parameterised/indented/multi-line `abbrev ... : Prop`, deleting a `#print axioms` line (all 17 cases of `layout-mutations.sh` give the documented result; the baseline is `statements: 37, audited: 37` with no error).

**Q6. Answers to A and B.**
Fixed and checked: A MINOR-1 (`guard` doc; Go `conditionsenforcer.go:145-153` returns Deny, confirmed), B M-1 (partly, see Q2), B m-1/m-2 (recorded UPDATE_PLAN 2.11), m-3 (`unionOfPlain_...`), m-4 (`failsClosedAuthorizer`), m-5 (examples; `forwarding_lawful := h` and `FailClosedToNoOpinionIsFailOpen` stay trivial, the latter now says so), m-7 (statements moved), m-8 (renames; stale GO-1c name fixed).
Recorded: B M-2 (FU-11, FU-12, partly bridged), A MINOR-2 (FU-13), A MINOR-3 (nil panic in PLAN 3.1 and properties.md), B m-6 (FU-14 for `def` only).
Not recorded or recorded wrongly: B m-6's `instance` case and the new bypasses (M-1, M-2, m-5) while WORK_LOG says the layout check "no longer misses" these classes and every example theorem is audited (false for M-1 and m-5); UPDATE_PLAN "36 statements" (m-3); "bridged for every oracle except the GO-1 case" (M-3); FU-11 "optional aggregate, so only presence" (m-2). B's remark that one member outside its domain voids exactness of the union (conservative `unionDomain`) is not recorded as a limit anywhere in the range.

**Q7. Consistency.** Every backticked identifier in `docs/properties.md` and `PLAN.md` section 3.1 that looks like a Lean name was looked up as a whole word in `lean/K8sAuthz` and `lean/mirror`: none is missing (heuristic: camelCase, underscore or capitalised, at least 4 characters; not a check of namespaces). False statements: M-3 wording (`properties.md:60`, PLAN 3.1 bridge paragraph), m-2 (`properties.md:107`), m-4 (`properties.md:77`). PLAN.md:47 says the mirror is "Lean 4.35.0" (upstream description; row 733 says 4.36.0; outside the range).

**Q8.** See m-8: none abbreviated among declarations.

## What was checked and what was not
Checked: the whole range for `lean/K8sAuthz` (Spec, Proofs, Examples, Bridge diff), `scripts/check.sh` (layout step run on 12 scratch mutations of my own plus the baseline; axiom step re-run on a scratch copy), `lean/scripts/Axioms.lean`, the three bridge theorems T5/T6/T8 (statement read, T5 premise change compiled), Go `evaluate.go`, `union.go` and `conditionsenforcer.go` at the cited lines, docs diffs.
Compiled in scratch: `Probe.lean` (instance of `unionOfPlain_partialEvaluationSafe`), the weaker T5 premise, the axiom and same-line-import bypasses (build succeeds).
Not checked: proof bodies of the Union and Bridge proofs line by line; the weakened T6 and T8 (only T5 compiled); m-1 (by reading); `cargo test`, the Rust side, `lean/CedarK8s`; the full `scripts/check.sh` run end to end (only its layout and axiom steps, extracted); mutations 1-8 of `mutations/run.sh` re-run (not re-run; `results.log` not re-verified); `docs/interface.md`.
