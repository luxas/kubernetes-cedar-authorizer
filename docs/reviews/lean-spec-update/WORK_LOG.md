# Work log

Dated notes on what was decided and what is knowingly still to do. Newest first.

## 2026-12-08, implementation

Implemented on `2-lean-interface` in the order of `UPDATE_PLAN.md` revision 13, section 3:

| Stage | Commits | Content |
|---|---|---|
| 0 | `670bbe9`, `aede855` | plan and records in the repository; old spec moved to `Legacy/` |
| 1 | `0da7af3`, `da03497` | `Spec/Decision`, `ConditionsMap`, `ConditionsAwareDecision`, `Evaluate` with proofs; layout checks in `scripts/check.sh` |
| 2 | `ab2df1a` | `Spec/Authorizer`: the contract with refinements as a parameter, guard theorems, recipe for plain authorizers |
| 3 | `9a3e120` | `Spec/Union`, `Enforcement`, `Hypotheses`: flat n-member union, `union_sound`, `union_lawful`, `union_partialEvaluationSafe` |
| 4 | `81366a2` | `Examples/NonVacuity`, `Examples/Counterexamples` |
| 5 | `c370c2f` | bridge to the mirror re-targeted as equalities of results; `Legacy/` deleted; axiom audit updated |

Deviations from the plan as written before implementation are listed in `UPDATE_PLAN.md` section 2.11.

Blind review (two independent reviewers, reports and briefs under `reviews/`): A compared every reference function with the Go source (no blocker, no major, 3 minor); B checked statement strength, conformance to F-1..F-16, layout, naming and mutations (no blocker, 2 major, 8 minor). Answered in one commit after stage 5:

- `LawfulOfIssuedOnly`, `PartialEvaluationExact`, `PartialEvaluationAllowSound`, `UnionOfPlainPartialEvaluationSafe` added as statements with proofs (B M-1, m-3).
- Bridge theorems for partial evaluation no longer need an oracle without errors; error presence bridged (B M-2). Sharpened after review C, below.
- Examples: an authorizer that is exact only on a domain, a union whose partial evaluation is evaluated back to `full`, a union that needs `denyFaithful` (B m-4, m-5).
- `scripts/check.sh`: the layout check no longer misses a theorem behind a docstring or modifier, an `example`, an `axiom`, a multi-line, indented, private or parameterised statement; every audited proof and every example theorem must be in the axiom audit (B m-6).
- Statements in `Spec/Authorizer.lean` and `Spec/Union.lean` moved under the definitions they are about (B m-7). Renames: `union_exact_of_childrenRefine`, `union_sound_of_childrenRefine`, `maybeEvaluateConditionFunc`, `toMaybeEvaluateConditionFunc`, `toEvaluateConditionFunc` (B m-8). `guard` doc corrected for the enforcer's clamp (A MINOR-1).
- Recorded as follow-ups FU-9 to FU-14 in `FOLLOWUPS.md`.
- Blind review C checked these answers (no blocker, 3 major, 8 minor) and was answered in a third commit:
  - `scripts/check.sh` could still be dodged by spelling (a commented-out `#print axioms` line with an axiom standing in for a proof, two imports on one line, `(Prop)`, an `instance` or `def` as a proof, `native_decide` in an example). Now `lean/scripts/Axioms.lean` ends with an audit of the compiled environment: no own declaration is an axiom or depends on one beyond the standard three, modules under `K8sAuthz.Spec` import only each other and hold no proof, and every statement is the type of a theorem. All six dodges are reported by it (`mutations/environment-audit.sh`). The earlier sentence above, "no longer misses", was too strong for the source-text step alone.
  - The bridge premise is now the exact case `Bridge.AllowErrorWithUnevaluatable` for a map, with the converse `Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable`; for a decision it is a sufficient condition (FU-17). The docs no longer say "every oracle except the GO-1 case" for decisions.
  - The mirror has no error count but does keep the joined messages; wording fixed (FU-11).
  - Examples for `lawful_of_issued_only`, `partialEvaluation_allowSound`, `unionOfPlain_partialEvaluationSafe`, `union_evaluateConditions_clamped`.
  - Recorded: FU-15 (limits of the partial-evaluation statements), FU-16, FU-17; the conservative union domain in `docs/properties.md`.
- `UnionEvaluateConditionsClamped` added after the mutation checks showed that no statement depended on `guard` in `evaluateChild` (mutation 4). Harness, witnesses and results: `mutations/`.

## 2026-12-08

Decided (details in `REVIEW_FEEDBACK.md` F-4 to F-7, plan in `UPDATE_PLAN.md` revision 4):
- Union as a nested list; concrete reference `ConditionsMap`; four-variant `ConditionEvaluationResult`; three-variant `BooleanOrError`; per-authorizer interpretation; authorizer without a name; flat union; statements in `Spec/`, proofs in `Proofs/`, examples in `Examples/`; everything as additional commits on `2-lean-interface`.

Later the same day:
- Layout split confirmed as the first step (stage 0).
- Built `reproducer-partial-evaluation/` against the real Go package with `go test -overlay` (no file written into the Kubernetes checkout). Result: 4 tests fail on the current code, 4 pass with `evaluate_fix.patch`. Recorded as GO-1 in `FOLLOWUPS.md`.

- Decided: Lean uses the fixed partial evaluation; Go is fixed later. The reproducer's `evaluate_fix.patch` now keeps errored Allow conditions in the residual map; 5 of 5 tests pass with it, and one existing Go sub-case needs its expectation changed.
- Probed the fixed map-level partial evaluation in Lean (`probes/FixedPartialEvaluationProbe.lean`): refinement without an error premise, decides-early, the error-count counterexample and the three-variant totality theorem all compile without `sorry`.
- Design refined (plan revision 8): `Condition` is a concrete struct with an optional evaluate function; the interpretation is a field of the authorizer; new law S1b (self-evaluation agrees with the interpretation); evaluation clauses S5 and L5 replace S3e, S4e and L4. Probe: `probes/ConcreteConditionProbe.lean`.
- Plan consolidated as revision 12 around one design: a flat authorizer record with an optional interpretation, and the set of refined decisions as a parameter of `Sound` and `Lawful`. The union and the webhook both get their lawfulness from other authorizers' lawfulness. Probe: `probes/RefinementsAsParameterProbe.lean`.

Still to do, not part of the planned commit series:
- [ ] GO-1: fix the Allow phase of Go `partiallyEvaluateConditionsMapInternal` (errored Allow conditions count as unevaluated); GO-1a update the pinned test; GO-1b add a test for the error-retention case; GO-1c re-vendor `lean/mirror`. Details in `FOLLOWUPS.md`.
- [x] GO-2: decided, no Go change. Deciding early stays; the error-count difference is recorded as a Lean counterexample (plan decision 18).
- [x] Bridge the mirror's union handler (`lean/mirror/union/union.lean`: `New`, `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions`) to the spec `union`. User, F-7: stage 5 keeping only today's bridge theorems "is ok, but note in a work log that this is still to do". Done on `2-lean-union-proofs` (follow-on, below): `lean/K8sAuthz/BridgeUnion.lean`.
- [ ] Bridge the webhook (`lean/mirror/webhook`) to the spec, and prove `webhook_lawful` from a `Lawful` remote authorizer (user, F-15; FU-8).
- [ ] Bridge the enforcer and filter (`lean/mirror/conditionsenforcer`, `lean/mirror/filters`) to `Spec/Enforcement.lean`.
- [ ] Replace or complement the hand-written mirror with golean output and re-prove the bridge against the reference semantics.
- [ ] Walkthrough of the Lean spec: pieces 3 to 11 not presented yet (order in `REVIEW_FEEDBACK.md`, walkthrough log).

## 2026-12-08, follow-on (`2-lean-union-proofs`, PR #9)

Six parts, on a new branch cut from `2-lean-interface` at `e4778d8` (reports and briefs under `followon/`):

1. Blind review of the update (plan conformance, Go equivalence, mutation and non-vacuity), answered and re-reviewed.
2. Holistic audit, report only (`followon/part2-audit.md`).
3. Conformance against the Go code and the KEP, item by item (`followon/part3-conformance.md`): one spec defect (SD-1, a condition's own `Evaluate` asked first; added as `effectiveConditionEvaluationResult`), five Go defects (GO-1, GO-4 to GO-7), four KEP text defects (KEP-1 to KEP-4), gaps recorded as FU-20.
4. Proofs: the missing planned theorems (`SoundOfPlain`, `LawfulOfPlainOn`, `unaware`, `servedWith`, decision-level P-25, P-28, P-31); the mirror union handler equal to the spec union under translation (`BridgeUnion.lean`, with converses, counterexamples and instances of three members with a conditional middle member); the Go-port theorems restated on the new spec (`BridgeUnionTheorems.lean`, related to the mirror's, not the same); spec changes listed in `SPEC_CHANGES.md`.
5. Blind review of part 4 (bridge, spec, mutations), answered, then re-reviews in rounds 2 to 5 that also re-checked part 1 and hardened `scripts/check.sh` (environment audit over all modules, build-log rule, text step on `scripts/code_only.py`, kernel replay `lean/scripts/KernelReplay.lean`, attacks `mutations/check-attacks.sh`).

Still to do after the follow-on:
- [ ] Webhook bridge and `webhook_lawful` (FU-8, FU-10); enforcer and filter bridges to `Spec/Enforcement.lean`; `Bridge.mirrorWorld` with a real consistency relation (FU-23).
- [ ] GO-1 Go fix (still open above); GO-4 to GO-7 and KEP-1 to KEP-4 to raise upstream (`FOLLOWUPS.md`).
- [ ] FU-9 and FU-19: largely answered by `LawfulOfPlainOn` (a domain-restricted recipe); close or narrow them.
- [ ] FU-20 (KEP duties not specified), FU-24 (instances conditional on opaque mirror facts), FU-25 to FU-30.
- [ ] Cedar statements C-1 to C-9 (`PLAN.md`), built by the `3-lean-cedar` work on top of this branch.
- [ ] golean mirror (above).
