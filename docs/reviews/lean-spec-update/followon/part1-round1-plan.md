# Part 1, round 1, brief P: conformance to the plan and to the owner's decisions

Reviewed: worktree `/local/home/luxask/code/wt/kca-2-union-proofs` at `e4778d8` (clean, not modified).
All experiments ran in a scratch copy `$KIROCREW_SCRATCH/base` (full copy of the worktree with `.lake`,
a fresh `git init`, real `cargo`). Baseline: `scripts/check.sh` on the unmodified copy gives rc=0,
`environment audit: 1025 declarations ..., 9 modules under K8sAuthz.Spec, 37 statements, 0 violations`,
`statements: 37, audited: 37`.

Summary: no false theorem and no vacuous statement found. The plan is implemented, with a handful of
unrecorded small deviations. The layout rule of F-7 ("enforce no import path from spec -> examples",
and "Spec holds no proof") is true of the tree but **not enforced against a forgotten or hidden module**:
`scripts/check.sh` passes with an axiom, a `sorryAx` proof and an Examples import under `lean/`.

Count: BLOCKER 0, MAJOR 2, MINOR 12.

## Findings

### BLOCKER

None.

### MAJOR

**M-1. A module that `K8sAuthz.lean` does not import is invisible to every check, so the layout rule and
the axiom audit can be bypassed (F-7).**
`lean/lakefile.toml` builds every `K8sAuthz.+` module (`globs`), but the environment audit at the end of
`lean/scripts/Axioms.lean` only walks the modules in the import closure of `import K8sAuthz`
(`K8sAuthz.lean`: Spec, Proofs.Audit, Examples.Counterexamples, Bridge, BridgePartialEvaluation). The
text checks are weaker: the sorry scan matches `\bsorry\b` (so `sorryAx` is missed), the `axiom` ban
covers only `Spec/`, and the import regex is applied per line.
Witnesses (compiled and run, each with `scripts/check.sh` in the scratch copy):
- A. `lean/K8sAuthz/Proofs/Orphan.lean`: `axiom evil : False`, `theorem usesEvil : (1:Nat)=2 := evil.elim`,
  `theorem usesSorryAx : (1:Nat)=2 := sorryAx _ false`, `theorem usesNative : ... := by native_decide`, not imported
  anywhere. Result: `Build completed successfully (498 jobs)`, rc=0, `0 violations`, `sorry: 0`.
- B2. `lean/K8sAuthz/Examples/Tiny.lean` (`def tiny : Nat := 1`) and `lean/K8sAuthz/Spec/Orphan.lean` with
  `import` + newline + `  K8sAuthz.Examples.Tiny` (the module name on the next line), `def smuggled : (1:Nat)=1 := rfl`,
  `def unsound : False := sorryAx _ false`. Result: rc=0, `0 violations`. So a Spec module that imports an Examples
  module and holds a proof passes. (B1, the same file with a `abbrev ... : Prop` added, fails only because the statement has no
  Audit line.) Controls that do fail: same-line `import K8sAuthz.Examples.Tiny` in an imported Spec module (E1: source step and env audit
  both flag it); the multi-line form in an imported Spec module (E2: only the env audit flags it); `sorryAx` in an imported
  `Proofs/Decision.lean` (E3: env audit flags it).
Fix: make the audit see every file: generate, in `check.sh`, a scratch module that imports every `lean/K8sAuthz/**/*.lean`
(and `lean/CedarK8s/**`) and run the audit on that; and parse imports with Lean (`lake env lean --deps` or `Lean.parseImports`)
instead of a per-line regex; add `sorryAx` and `native_decide` to the text scan.
Recorded as: not recorded (FU-14 says the audit closes imports, proofs and axioms; it does not mention unimported modules).

**M-2. `CedarK8s` is not in the audited environment, although the summary line says it is.**
`lean/scripts/Axioms.lean` imports `K8sAuthz`, the mirror and `Cedar.Thm.TPE`, never `CedarK8s`. A Lean command run in the same
header lists 22 modules of roots `K8sAuthz`/`CedarK8s` and 0 `CedarK8s` modules, 0 `CedarK8s` declarations. The output
`environment audit: 1025 declarations of K8sAuthz and CedarK8s` (also copied into `docs/status.md:124`) and the docstring
"every declaration of a `K8sAuthz` or `CedarK8s` module" are therefore false for `CedarK8s`.
Witness (F): appended `axiom evilAxiom : False`, `theorem cedarUnsound : (1:Nat)=2 := evilAxiom.elim` and a `native_decide`
theorem to `lean/CedarK8s/Adapter.lean`: `check.sh` rc=0, `0 violations`, same 1025 declarations.
Fix: `import CedarK8s` in `lean/scripts/Axioms.lean` (the `K8sAuthz` header can stay), or drop `CedarK8s` from the sentence;
the same generated all-modules file as M-1 covers it.
Recorded as: not recorded.

### MINOR

**m-1. A proof can sit in `Spec/` as data, and two layers count statements differently without comparing.**
`lean/scripts/Axioms.lean` (audit) treats only `theorem`, and `def`/`opaque` whose type is a proposition, as a proof; the source
check looks for `theorem|lemma|example|axiom`. Witness (C, imported module `Spec/Hypotheses.lean`):
`def smuggledSubtype : { n : Nat // n > 0 ∧ 2 + 2 = 4 } := ⟨1, by omega, by decide⟩`,
`structure Smuggler where n : Nat := 1; h : n = 1 := by decide`, and a parameter-free `def UnauditedStatement : Prop := (2:Nat)+2=4`
with `theorem Examples.unauditedStatement_proof` and its `#print axioms` line. Result: rc=0; the env audit prints `38 statements`,
the source step prints `statements: 37, audited: 37`. So the plan rule "number of Prop statements under `Spec/` equals the
number of lines in `Proofs/Audit.lean`" (UPDATE_PLAN 2.1) is only checked for `abbrev`, and `status.md` reports the source count.
Fix: compare the env count with the Audit line count in `check.sh`; make the source step also count parameter-free `def ... : Prop`.
Recorded as: partly (FU-14 accepts `def ... → Prop`; the parameter-free `def` and the data-embedded proof are not mentioned).

**m-2. A false headline claim written as `def X (n) : Prop` or `abbrev X : T → Prop` is accepted with no proof and no Audit line.**
Witness (G): `def UnprovedClaim (n : Nat) : Prop := n = n + 1` and `abbrev UnprovedArrow : Nat → Prop := fun n => n = n + 1`
appended to `Spec/Hypotheses.lean`: rc=0, `37 statements`. By design (comment in `check.sh`, FU-14), but the plan rule is "a statement is a
`Prop` directly under the definitions it is about"; nothing separates a hypothesis from a statement except the convention.
Recorded as: recorded (FU-14, "accepted limit").

**m-3. Planned statement `ConditionsMap.PartiallyEvaluateIsRefinement` (UPDATE_PLAN 2.4 table, "not probed") does not exist, and the
section 2.11 list of deviations does not say so.** `Spec/Evaluate.lean` has `PartiallyEvaluateRefines` (the disjunction "meaning or a
`Refines`"), which implies it under the agreement premise. `Spec/ConditionsMap.lean` has an unplanned `RefinesRefl`.
Fix: one line in 2.11 (or add the statement). Recorded as: not recorded.

**m-4. `buildUnion` does not truncate, contrary to the plan table 2.3.** UPDATE_PLAN 2.3: "`buildUnion` ... stop adding after a child that
contains an unconditional Allow or Deny; invalid names fail closed; a single possible decision collapses". `Spec/ConditionsAwareDecision.lean`
splits it: `addUntilUnconditionalAllowOrDeny` truncates, `buildUnion` only checks names and collapses. `Spec/Union.lean`
`unionConditionsAwareAuthorize` re-implements the truncation inline (tied to `addUntil...` by a proof helper). Consequence: `GoodBuildUnion`
and `FoldDownBuildUnion` quantify over untruncated lists and check the names of children that Go's `Add` would never add
(`conditionsunion.go:58-62`). Harmless for the callers (they truncate first) but the statement is about a function that differs from the
plan's. Fix: note in 2.11 or in the doc of `buildUnion`. Recorded as: not recorded.

**m-5. `Sound.issuedGood` is not in the plan's clause table (2.5) and 2.11 does not list it.** It is `∀ a` without `Consistent`
(stronger than `refinementsGood` + `issued`, which are under `Consistent`). It is documented in `PLAN.md` 3.1 and `docs/properties.md`.
Recorded as: not recorded as a deviation from 2.5.

**m-6. F-11 ("state some theorem about any condition returned from an authorizer ... evaluate function ... matches the authorizer's
own interpretation") is a `def`, not a statement about authorizers.** `SelfEvaluationAgrees` (Spec/Authorizer.lean) is only a premise of
`PlainPartialEvaluationSafe`; no clause of `Sound`/`Lawful` requires it and nothing says a union or forwarding authorizer has it. Admitted in
2.11 (it is "a separate predicate"); the reason given ("it concerns partial evaluation, not `Lawful`") is true: `Lawful` constrains
`evaluateConditions`, not the conditions' own function. Remaining gap: the F-11 wording asks for a theorem about authorizers; the implemented
form is a hypothesis (FU-15 (3) records it). Recorded as: partly (FU-15).

**m-7. `LawfulOfPlain` premise 7 quantifies over every map and every datum**, not only consistent refinements of the issued decision:
`∀ d f m, A.interpretation d = some f → A.evaluateConditions (.conditionsMap m) d = m.evaluate f` (Spec/Authorizer.lean, `LawfulOfPlain`).
`Domain` is ignored (FU-9 records that). The premise is stronger than the conclusion needs, so an evaluator that fails closed on a map with
too many conditions or on non-consistent data cannot use the recipe; `docs/properties.md` ("asks for exactness on every consistent request")
understates it. Recorded as: partly (FU-9 for `Domain`).

**m-8. `Examples.forwarding_lawful` is `:= h`.** `forwarding remote` copies all four fields of `remote`, so it equals `remote` by structure eta;
the "webhook in front of a union" non-vacuity (plan stage 4, `docs/properties.md` A-8 `forwardingMembers_lawful`) shows `union_lawful` applied to
a copied record, nothing about forwarding. Plan 2.8 says the webhook theorem is a follow-up, so no plan breach; the NonVacuity docstring
("a forwarding authorizer in front of a union") reads stronger. Recorded as: recorded as scope (FU-8), not as a weak example.

**m-9. `Examples.union_needs_denyFaithful` does not state what its doc says.** Doc (`Examples/Counterexamples.lean`, `docs/properties.md`):
"two members that each allow only what their `full` allows ... the union allows what its `full` denies ... This is why `Sound` has
`denyFaithful`". The statement gives members with only the hypothesis "unconditional Allow issued implies `full = allow`" and
`unionFull = deny` with an issued unconditional Allow; it does not say the members satisfy the other `Sound` clauses, so it is not literally
"`UnionSound` fails when `denyFaithful` is dropped". (The witness does satisfy them, by reading: unconditional NoOpinion/Allow, no conditional
refinements.) `FailClosedToNoOpinionIsFailOpen` is the four-decision version. Fix: state `Sound` minus the last clause for both members.
Recorded as: partly (FU-16 mentions the clause is exercised by this example).

**m-10. Stale names in documents.** (a) `docs/interface.md:83` and `:140`: `Hypotheses.EvalSnapshotIndependent` (code:
`EvaluateConditionsSnapshotIndependent`), `full_chain` (code: `unionFull`). (b) `docs/reviews/lean-spec-update/FOLLOWUPS.md` GO-1c: "drop the premise
`Bridge.NoAllowErrorWithUnevaluatable` of ... `partiallyEvaluateConditionsMapInternal_toConditionsMap`" (since `e4778d8` that premise is
`¬ AllowErrorWithUnevaluatable m p`; `NoAllowErrorWithUnevaluatable` is only the decision-level premise) and "delete the divergence theorem
`partiallyEvaluate_diverges_with_errors`" (there are now two divergence theorems and the def `AllowErrorWithUnevaluatable`).
(c) UPDATE_PLAN 2.7 "decision-level facts kept: `chain_sound_of_deny_faithful`, `firstNonNoOpinion_S2`": `git grep` finds neither in the tree
(they are `firstNonNoOpinion_allowSound` and `firstNonNoOpinion_notMorePermissive`). A mechanical check of every back-ticked identifier in
`docs/properties.md` and `PLAN.md` 3.1 finds no name that is absent from the code. Recorded as: not recorded.

**m-11. Naming rule (CLAUDE.md).** `scripts/check-names.sh` is a denylist, so new abbreviations pass. Declarations in `lean/K8sAuthz` that embed
abbreviations: `BridgePartialEvaluation.lean:27` `any_isError_eq_anyE`, `any_isTrue_eq_anyT`, `loopB_inner`, `loopB_inner_of_contains`
(they carry the mirror's `anyE`, `anyT`, `loopB`; the mirror itself is exempt, the K8sAuthz theorem names are not), and the pattern name `hnoOp`
(mirror constructor). In `Spec/`, `Proofs/`, `Examples/` all declaration, field and constructor names are full words or exact Go names
(`maybeEvaluateConditionFunc`, `evaluateConditionFn`, `authorizerName`, `ConditionsMap`, ...); invented names (`Refines`, `AgreesOn`,
`plainRefinements`, `unionFull`, `UnionMember`, `evaluateErrorCount`) are English. Recorded as: not recorded.

**m-12. `docs/properties.md` A-4 lists "enforcer present" among the hypotheses in `Spec/Hypotheses.lean`; no such hypothesis is defined there
(`served` has the enforcer built in).** Recorded as: not recorded.

## 1. UPDATE_PLAN sections 1, 2, 3: item by item

Section 1 (decisions), all implemented as written unless stated: union `List (String × ConditionsAwareDecision)`, concrete data, `Condition` as
data with optional `evaluate`, four-variant `ConditionEvaluationResult` and three-variant `BooleanOrError` (theorem
`PartiallyEvaluateBooleanOrError`), per-authorizer `interpretation : ConditionsData → Option (...)`, no name on `Authorizer`, union carries
`UnionSound`/`UnionLawful`, forwarding authorizer in `Examples`, fixed Allow rule in `ConditionsMap.partiallyEvaluate`, deciding early separate
(`PartiallyEvaluateDecidesEarly`, `PartiallyEvaluateDoesNotPreserveErrorCount`), cross-authorizer function
(`UnionPartialEvaluationSafe`, `UnionOfPlainPartialEvaluationSafe`; the premise is `AgreesWithInterpretation` over the maps the member issues,
not "carry a proof for every authorizer's interpretation", which is narrower and fine). Layout: statements are `abbrev ... : Prop` in `Spec/`,
proofs in `Proofs/`, examples sibling, `Spec` imports only `K8sAuthz.Spec.*` (true of the tree; enforcement gaps M-1, m-1).
Ground rules: every commit in `f3e11b1..e4778d8` has `Co-authored-by: Claude <noreply@anthropic.com>`. Not checked: that each of the 12 commits builds
and passes `check.sh`.

Section 2.1 layout: `Spec/` has Decision, ConditionsMap, ConditionsAwareDecision, Evaluate, Authorizer, Union, Enforcement, Hypotheses;
`Proofs/` has the same names except `Hypotheses` (its one statement, `FailClosedIsDenyOfSound`, is proved in `Proofs/Enforcement.lean:87`) plus
`Audit.lean`. `Spec.lean` imports only `Spec/*`; `K8sAuthz.lean` imports Spec, `Proofs.Audit`, `Examples.Counterexamples` (which imports `NonVacuity`),
both bridge modules. The three layout checks are in `check.sh` (imports; theorem/lemma/example/axiom; statement count vs Audit lines).
Audit lines: 37, one per statement. All "Proof: `name`" doc references in `Spec/` resolve to an existing theorem (script run).

Section 2.2 types: as written (`Condition` has defaults for `type`, `condition`, `description`: harmless). Section 2.3 functions: all present;
differences: m-4 (`buildUnion`), `evaluateChild` plus `guard` implement the union's routing and clamp. Section 2.4: all except
`PartiallyEvaluateIsRefinement` (m-3). Section 2.5: clauses as in the table plus `issuedGood` (m-5); `interpretationNone` is per authorizer
("never issues a map implies `interpretation d = none`"), the only reading possible since `interpretation` does not take attributes.
Section 2.6: `LawfulOfPlain` without the `selfEvaluate` premise (admitted in 2.11), `ConditionsMapMeansFold`, `EffectiveResultIsInterpretation`,
`PlainPartialEvaluationSafe`, `SelfEvaluationAgrees` present; `SelfEvaluationSafe` is not defined (admitted in 2.11 as an instance). Section 2.7: `unionRefinements`
defined child by child, `UnionSound`, `UnionLawful`, `UnionPartialEvaluationSafe`; `chain_sound_of_deny_faithful` and `firstNonNoOpinion_S2`
renamed (m-10c). Section 2.8: design only; `Examples.forwarding` (m-8). Section 2.9: `served`, `EnforcementForward`, `EnforcementExact`,
`UnawareFailClosed`, `UnawareAllowIsFull` plus union variants. Section 2.10: `git grep` over `lean/K8sAuthz` finds no `emptyUnion`, `unionCons`, `isList`, `chainOfTwo`, `chainOfMembers`,
`referenceSemantics`, `Steps`. Section 2.11: all four bullets are true of the code (checked the bridge premise
`¬ AllowErrorWithUnevaluatable`, `Proofs/` helper lemmas, name validity non-empty and distinct, `Spec/Evaluate.lean` location, `wellFormed` union requires valid names).
Section 3 stages 0 to 6: Legacy deleted, bridge moved over (`possibleDecisions_toConditionsAwareDecision`, `good_toConditionsAwareDecision`,
`evaluate_toConditionsMap`, T5, T6), docs rewritten, `viz-proofs` has three proof-site commits on top of `e4778d8`. The plan's section 6 mutation checks and the
theorem-count table were not examined (the mutation README and log are excluded from this review).

## 2. F-1 to F-16 against the code

F-1/F-2/F-3/F-4: no flags, no `M`, no cons encoding; union is a nested list (checked in `Spec/ConditionsAwareDecision.lean`). F-5: `ConditionsMap` is three lists of data,
the interpretation is an authorizer field, the bridge proves map evaluation and partial evaluation against the mirror. F-6: four-variant result, three-variant function, theorem
`PartiallyEvaluateBooleanOrError`, no name on `Authorizer`, work on `2-lean-union-proofs` = `2-lean-interface` at `e4778d8`. F-7: layout as asked (enforcement gaps M-1, M-2, m-1),
`FOLLOWUPS.md` exists. F-8/F-9: the reference function keeps errored Allow conditions in the residual map when something is unevaluatable (`Spec/Evaluate.lean`
`partiallyEvaluateWithErrorCount`, last two Allow branches); Go equivalence confirmed by reading `evaluate.go:121-195` (Deny and NoOpinion phases decide on error, Allow phase differs only as recorded in GO-1).
F-10: counterexample and "decides early" are separate statements. F-11: m-6. F-12: both `allowSoundEvaluate` and `exactEvaluate` exist. F-13: implemented as
`interpretationNone` (literal wording "none if conditionsAwareAuthorize gives something that is not a conditionsMap" is only expressible as "never gives a map", since `interpretation` has no `a`). F-14, F-15: union proves
`Sound`/`Lawful` from members; forwarding example (m-8). F-16: plan committed, review records present.
No deviation of a user decision was found that is not recorded, except the unrecorded plan-level items m-3, m-4, m-5.

## 3. Statements: does the formal statement say what the doc says

Checked every `abbrev ... : Prop` under `Spec/` and every clause of `Sound`, `Lawful`, `Guarded` by reading, plus the compiled non-vacuity instances. No statement is vacuous,
trivially true or has a missing premise that makes it false (each is proved; the toy instances `toyAuthorizer_lawful`, `strictAuthorizer_lawful`, `threeMembers_lawful`, `differingMembers_lawful` show premises are satisfiable).
Remarks:
- `PartiallyEvaluateDecidesEarly`: three conjuncts match the doc and plan (NoOpinion clause premised on Deny conditions being false, true, error and unevaluatable all excluded).
- `PartiallyEvaluateDoesNotPreserveErrorCount`: existential over `Unit`, includes the agreement premise and equal decisions; real counterexample (NoOpinion `n1` errors, `n2` true but unevaluatable).
- `LawfulOfIssuedOnly`, `PartialEvaluationExact`, `PartialEvaluationAllowSound`: premises (`Lawful`/`Sound` plus `PartialEvaluationSafe` for the same refinements) are all needed; `LawfulOfIssuedOnly` is the honest statement that `refinements` is part of the claim.
- `UnionEvaluateConditionsClamped`: premise `∀ child ∈ inner, child.2.good`, none on members; the new instance in `NonVacuity.lean` (an Allow-everything member, a Deny-only child, result Deny by `decide`) fits the doc.
- `FailClosedIsDenyOfSound` is implied by `Sound`, so the named hypothesis `FailClosedIsDeny` is redundant as a hypothesis (harmless).
- `EvaluateConditionsSnapshotIndependent` quantifies over all `x`, not only issued decisions: stronger than the doc ("reads nothing but the decision and the data"), fine for a hypothesis.
- `Bridge.AllowErrorWithUnevaluatable m p` is `allF denyConditions ∧ allF noOpinionConditions ∧ anyT allow = false ∧ anyE allow = true ∧ unevOf allow ≠ []` with `allF` = no true, no error, no unevaluatable; this is exactly the Allow-phase reach-and-diverge case in Go (`evaluate.go:171-188`). `partiallyEvaluateConditionsMapInternal_toConditionsMap` (premise `¬ ...`) and `partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable` together make it "exactly when" for a map; the divergence theorem needs no `WF` premise, the doc says "well-formed map" (the case forces non-empty Allow, so no gap). `NoAllowErrorWithUnevaluatable` "sufficient, not necessary": true (a union whose later child is in the bad case after an unconditional Allow).
- `Bridge.toEvaluateConditionFunc` maps every non-true, non-false oracle answer (error and unevaluatable) to `error`; `evaluate_toConditionsMap` needs `o.Total`, so the unevaluatable case does not occur.
- New examples in `NonVacuity.lean` (`lawful_of_issued_only` instance, `threeMembers_partialEvaluationAllowSound`, `threeMembers_selfEvaluationSafe` now via `unionOfPlain_partialEvaluationSafe`, clamp instance) compile and match the commit message; weak spots m-8, m-9.
No concrete refutation of a statement was found; no scratch `.lean` file was needed for that.

## 4. F-7 layout enforcement experiments (scratch copy, `scripts/check.sh` rc and verdict)

| # | Violation | Result |
|---|---|---|
| A | unimported `Proofs/Orphan.lean` with `axiom`, `sorryAx`, `native_decide` | rc=0 (M-1) |
| B2 | unimported `Spec/Orphan.lean`, `import` newline `K8sAuthz.Examples.Tiny`, `def ... : True`/`False` proofs | rc=0 (M-1) |
| C | in imported `Spec/Hypotheses.lean`: subtype with proof, structure default proof, parameter-free `def X : Prop` with proof in Examples and its `#print axioms` line | rc=0, env 38 vs source 37 statements (m-1) |
| E1 | imported `Spec/Decision.lean` with `import K8sAuthz.Examples.Tiny` (same line) | rc=1, both layers flag it |
| E2 | same, with the newline form | rc=1, env audit only |
| E3 | `theorem ... := sorryAx _ false` in imported `Proofs/Decision.lean` | rc=1, env audit (`depends on the axiom sorryAx`) |
| F | `axiom` + `native_decide` in `CedarK8s/Adapter.lean` | rc=0 (M-2) |
| G | `def UnprovedClaim (n : Nat) : Prop := n = n + 1`, `abbrev UnprovedArrow : Nat → Prop` in Spec | rc=0 (m-2, by design) |
Not tried: `set_option debug.skipKernelTC true`; a `'"'` character literal that makes the source scanner treat later text as a string (by reading, `code_only` has no char-literal case, so it
would hide a following `theorem`/`abbrev` from the source step; the env audit still sees them in an imported module).

## 5. Naming rule and 6. documents

See m-11 and m-10. `scripts/check-names.sh` passes on the tree. `docs/properties.md` and `PLAN.md` 3.1: no false sentence found other than m-12; all back-ticked names exist
except the ones in m-10 (interface.md). `PLAN.md` 3.1 table A-1 to A-9 matches the code; "the enforcer's clamp returns Deny instead of the failure decision" is true
(`conditionsenforcer.go` `evaluateWithReturnGuard`).

## What was checked and what was not

Checked: UPDATE_PLAN 1, 2.1-2.11, 3 against `lean/K8sAuthz/Spec/*` (read in full), `Proofs/Audit.lean`, `Bridge*.lean` diff of `e4778d8`, `Examples/Counterexamples.lean`, the new
parts of `Examples/NonVacuity.lean`, `scripts/check.sh`, `scripts/check-names.sh`, `lean/scripts/Axioms.lean`, `docs/properties.md`, `docs/interface.md`, `PLAN.md` 3.1; F-1 to F-16;
Go `evaluate.go`, `conditionsunion.go` `Add`/`ToDecision`, `union.go` `ConditionsAwareAuthorize`/`EvaluateConditions`, enforcer guard (reading only); about ten `check.sh` runs on scratch copies.
Not checked: the proofs themselves beyond the Bridge diff (the build and audit say they are complete); `Proofs/*.lean` internals; each earlier commit builds; the plan's section 6 mutation list and theorem count
(excluded files); KEP property numbers (`P-n`) in `docs/properties.md`; `docs/proof-site` and `viz-proofs` content; Cedar adapter; Go-equivalence of `buildUnion`'s `ToDecision` reason/error text (not modelled).

## FOLLOWUPS.md cross-reference (read after the findings were written)

| Finding | Status |
|---|---|
| M-1 | not recorded |
| M-2 | not recorded |
| m-1 | recorded partly as FU-14 (the `def ... → Prop` form only) |
| m-2 | recorded as FU-14 |
| m-3 | not recorded |
| m-4 | not recorded |
| m-5 | not recorded |
| m-6 | recorded partly as FU-15 (3) |
| m-7 | recorded partly as FU-9 (`Domain`) |
| m-8 | recorded as scope in FU-8, weak example not recorded |
| m-9 | recorded partly (FU-16 touches the example) |
| m-10 | not recorded |
| m-11 | not recorded |
| m-12 | not recorded |
