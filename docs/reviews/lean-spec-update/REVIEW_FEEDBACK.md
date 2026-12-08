# Review feedback (living document)

> **Rename landed 2026-12-08** (commit `dad145d` on `2-lean-interface`, then restacked: `2-lean-interface` f3e11b1, `viz-proofs` 73310b3 as of the last check). Entries F-1..F-3 below were written against the pre-rename names. Mapping: `Dec` -> `Decision`, `DS` -> `DecisionSet`, `CAD` -> `ConditionsAwareDecision` (constructors `un`/`cond`/`unil`/`ucons` -> `unconditional`/`conditionsMap`/`emptyUnion`/`unionCons`; `hd`/`ha` -> `hasDenyConditions`/`hasAllowConditions`), `M` -> `ConditionsMap`, `FD` -> `failureDecision`, `pd` -> `possibleDecisions`, `cua` -> `containsUnconditionalAllowOrDeny`, `isUn` -> `isUnconditional`, `wf` -> `wellFormed`, `sem` -> `referenceSemantics`, `caa` -> `conditionsAwareAuthorize`, `eval` -> `evaluateConditions`, `build` -> `buildUnion`, `chain2`/`chainN` -> `chainOfTwo`/`chainOfMembers`, `namesOk` -> `namesAreValid`, `firstNo` -> `firstNonNoOpinion`, `toCAD` -> `toConditionsAwareDecision`, `peval` -> `partiallyEvaluate`; modules `ChainN` -> `ChainOfMembers`, `BridgePeval` -> `BridgePartialEvaluation`. Line numbers in Spec/Core.lean are unchanged by the rename. New entries use the new names.

Line refs are on branch `viz-proofs` (top of stack). Post-rename names: TBD.

## F-1  `CAD.cond (hd ha : Bool) (m : M)`: flags should be inferred from the map
User: "What is K8sAuthz.CAD.cond {M : Type} (hd ha : Bool) (m : M) : K8sAuthz.CAD M? Is ha/hd 'has deny or allow conditions?' Shouldn't this be inferred from the conditionsmap itself?"

Concerns:
- `lean/K8sAuthz/Spec/Core.lean:26-31` (`inductive CAD`, `cond` at :28); consumers `info` :38 (`.cond hd ha _ => ⟨⟨ha, hd, true⟩ ...⟩`), `wf` :58 (`hd || ha`), `clamp` :64, `sem` :70, `cua_sem`, `pd_list`, `sem_mem`.
- `lean/K8sAuthz/Spec/Chain.lean` (~10 `cond hd ha id` case arms: lines 58, 65, 72, 82, 162, 182 ...).
- `lean/K8sAuthz/Bridge.lean:33` sets them: `.cond (!m.denyConditions.isEmpty) (!m.allowConditions.isEmpty) m`.
- Test data: `Spec/Examples.lean:55`, `Spec/Negative.lean:84,97` (`.cond false true n`).

Facts: yes, hd = "has Deny conditions", ha = "has Allow conditions" (hd -> PossibleDecisions.deny, ha -> .allow; `clamp` demotes an oracle Deny/Allow to NoOpinion if the flag is false). In the spec `M` is an abstract `Type` (toy model, "Lean core only"), so the flags cannot be derived from `m` inside `CAD`. Only the bridge knows `M = ConditionsMap` and computes them from `denyConditions`/`allowConditions`. Consequence: the spec permits inconsistent trees (flag disagrees with map); `Bridge.toCAD` is the only thing guaranteeing consistency, and `wf` only checks `hd || ha`.

Interpretation: remove the redundant, unchecked data from the spec constructor. Options:
 (a) `cond (m : M)` with `[HasConditions M]` class providing `hasDeny hasAllow : M -> Bool` (instance for mirror `ConditionsMap`); `info`/`clamp`/`wf` call the class.
 (b) Make the spec use the mirror `ConditionsMap` directly (drop `M`), so flags are `!m.denyConditions.isEmpty`.
 (c) Keep flags but add a coherence predicate to `wf`.
Open questions:
 - Q1: (a), (b) or (c)? (a) keeps toy tests with `Nat` (Examples/Negative) via an instance; (b) means those tests need real ConditionsMaps. Recommendation: (a).
 - Q2: does this conflict with PLAN.md 3.1 / docs/interface.md on keeping the spec parametric in `M`? (to check when planned)

## F-2  `CAD.unil`: what is it for?
User: "What is K8sAuthz.CAD.unil {M : Type} : K8sAuthz.CAD M for?"

Concerns: `Spec/Core.lean:29` (constructor), `info` :41, `isList` :57, `wf` :60, `sem` (:73), `Chain.lean` (all arms plus `step_unil_not_list` :303, `steps_unil` :307, route/build :44-45, 219-245), `Bridge.lean:36` (`toCADList [] = .unil`).

Facts: `unil` is the nil of an encoding of the union as a cons-list: `union [(n1,c1),(n2,c2)]` = `ucons n1 c1 (ucons n2 c2 unil)`. It stands for the empty union list: PossibleDecisions = {NoOpinion}, cua = false, `sem = noOp`. Its other role is the list terminator, so `isList` (builder invariant: the tail of every `ucons` is a list, not an `un`/`cond`) is checkable. `toCAD (.union [])` = `.unil`.
It is an artefact of the cons-list encoding, not a Go concept (Go has `union` holding a slice). Alternative: `union (l : List (String × CAD M))` (nested inductive; needs manual induction/`CAD_induct`-style recursor, termination via `sizeOf`), which would remove `unil`, `ucons`, `isList` and the `subPD`-vs-`info.sub` bookkeeping. Cost: larger proof rewrite.
Open questions:
 - Q3: is the concern that the cons-list encoding diverges from the mirror's `union (List ...)`? If so, switch to a nested list (big refactor of Chain.lean, Bridge*.lean), or keep and document? Recommendation: keep and document as "toy encoding" unless you want the spec to mirror the Go shape directly.

## F-3  Why is ConditionsMap parameterized (`M`) in the spec?
User: "Why is conditionsmap parameterized here?"

Findings (viz-proofs): `variable {M : Type}` in Spec/Core.lean:4; `World (M : Type)`, `Authorizer`, `Sound`, `Lawful`, `Guarded` (Spec/Authorizer.lean:17-64). Documented rationale (Authorizer.lean:10-12): "`M` is the type of condition maps (the leaves of a conditional decision); `Bridge.lean` instantiates it with the mirror's `authorizer.ConditionsMap`" (Bridge.lean:19 `abbrev CM`). Historical cause: the review sketch `docs/reviews/sketch/ReviewASketch.lean` used `cond (hd ha) (id : Nat)` (opaque id); `M` generalized `Nat`. No PLAN.md decision or docs/interface.md text mandates it. Uses at non-mirror instances: `CAD Nat` in Spec/Negative.lean:84,97,105 and Examples.lean. Spec theorems only use `M` through `World.truth : Data -> M -> Dec` and the flags `hd`/`ha`.
Interpretation: question, possibly implying `M` should be `ConditionsMap` directly (this is F-1 option (b)). Open: Q4 do you want `M` removed?

## F-4  Encode the union as a list of (String x ConditionsAwareDecision) pairs directly
User: "Would it be possible to encode the union as a list of string x cad pairs directly?"

Concerns (post-rename, viz-proofs 339ef10): `ConditionsAwareDecision` constructors `emptyUnion`, `unionCons` (Spec/Core.lean:29-30); `Info.childrenPossibleDecisions` and `info` (:33-47); `isList` (:57); `wellFormed` (:58-62); `referenceSemantics` (:70-74); `Step.truncate`/`head`/`tail` (:158-160). Mentions in lean/K8sAuthz: `unionCons` 62, `emptyUnion` 52, `isList` 32 (Chain.lean has 41 / 37 / 13 of them).

Facts:
- Yes. The vendored mirror already does it: `lean/mirror/authorizer/conditions.lean:23-34`, `| union (inner : List (String × ConditionsAwareDecision))`, with mutual functions (`PossibleDecisions`/`subPD`, :110-122) and a hand-written induction principle `CAD_induct` (`evaluate_properties.lean:39-52`).
- Probed on the pinned toolchain (Lean v4.36.0) in `probes/NestedUnionProbe.lean` (outside the repo): the nested inductive, mutual structural definitions of `possibleDecisions`, `containsUnconditionalAllowOrDeny`, `wellFormed`, `referenceSemantics`, `by decide` examples, and one real lemma (the analogue of `containsUnconditionalAllowOrDeny_referenceSemantics`) all compile; axioms: `propext` only.
- Two costs seen in the probe: (1) `deriving DecidableEq` fails on the nested type in v4.36.0, a hand-written mutual instance (about 25 lines, in the probe) works; (2) `induction x with` does not work on nested inductives, proofs become mutual theorem pairs (tree + list) or use a custom induction principle like the mirror's.
- Gains: `emptyUnion`, `unionCons`, `isList`, the `isList` clause of `wellFormed`, `Info.childrenPossibleDecisions` bookkeeping and the `isList` side condition of `Step.tail` disappear; ill-formed trees such as `unionCons "a" x (unconditional allow)` become unrepresentable; `Bridge.toConditionsAwareDecision` becomes a plain map over the mirror's list (`toConditionsAwareDecisionList` and `isList_toConditionsAwareDecisionList` go away).
- Not measured: the proof rewrite size. Spec/Core.lean (247 lines) and Spec/Chain.lean (685 lines) pattern-match on the cons cells throughout; `Step` needs list-position constructors; `steps_ucons` inversion (Chain.lean:319) must be restated.
- Follow-up (user asked for practical examples of the three costs; probe extended, `probes/NestedUnionProbe.lean`, compiles on v4.36.0 except one deliberate `induction` error demo):
  - `DecidableEq`: NOT needed by the spec. A scratch copy of `lean/K8sAuthz/Spec/*` at viz-proofs 339ef10 with `DecidableEq` removed from the tree's `deriving` clause (Core.lean:31) still builds (`lake build K8sAuthz.Spec`, 19 jobs). Bridge.lean and BridgePartialEvaluation.lean were not built in the probe (they import the mirror); grep shows no equality test on trees there. So the hand-written instance is only needed if someone wants `decide` on tree equality later.
  - `induction`: error text is "The `induction` tactic does not support the type `ConditionsAwareDecision` because it is a nested inductive type". Two working styles shown: mutual theorem pair (`cua_sem`/`cua_semList`), or `induction x using ConditionsAwareDecision.induct` plus a list lemma by ordinary list induction (`cua_sem'`/`cua_semList'`).
  - `Step`: restated as a mutual pair `Step`/`StepList`; `truncate`, `head`, `tail` move to `StepList` almost verbatim, the `isList r'` side condition of `tail` disappears, one new constructor `Step.union` connects them. The semantic half of `step_referenceSemantics` is proved in the probe for this shape (`step_sem`/`stepList_sem`, with `referenceSemantics_mem` assumed as a hypothesis for the `normalize` case; `wellFormed` preservation not probed).
Interpretation: resolves F-2/Q3 towards the nested list.
DECISION (user, 2026-12-08): "Plan the switch to a nested list". Q3 and Q5 closed. Planned as U-2 in UPDATE_PLAN.md.

## F-5  Concrete reference `ConditionsMap` in the spec, semantics via a per-condition interpretation; the Go mirror is proved against it
User: "Would it make sense to build the reference semantics in spec, with a concrete ConditionsMap type that is "just data" (but which take in a Condition type which actually possible can self-evaluate), and then the authorizer assigns the semantics through a Condition/String -> ConditionsEvaluationResult interpretation. Then, for the Go mirror (whether that comes from golean or a hand-written transliteration), the goal becomes to prove that the Go data types and function outputs actually map to the reference semantics of the reference data types?"

Concerns (73310b3):
- Spec today: `ConditionsMap` is an abstract type parameter; `World.truth : ConditionsData → ConditionsMap → Decision` (Spec/Authorizer.lean:19-25) gives each whole map an opaque meaning; `clamp` (Spec/Core.lean:64) forces it into the flags; `Step.shrink` (Spec/Core.lean:152) is abstract ("another map with the same clamped value").
- Mirror: `authorizer.ConditionsMap` is three lists of `Condition` (mirror/authorizer/conditionsmap.lean:19-23); `Condition` is ID/CondType/Condition/Description strings, its Go `Evaluate` method folded into the oracle (interfaces.lean:116-128); `ConditionEvaluationResult` = true_/false_/error/unevaluatable (evaluate.lean:23-28); `MaybeEvaluateConditionFunc := Condition → ConditionEvaluationResult` (:52).
- Mirror `refSem` (evaluate.lean, "Reference semantics") defines the meaning of a map BY RUNNING the transliterated Go function `partiallyEvaluateConditionsMapInternal` under a total oracle. So for maps "Go equals the reference" holds by definition.
- A declarative formula exists only as a mirror lemma: `decSpec` (mirror/authorizer/evaluate_internal_properties.lean:256-259: Deny if any deny condition is true or errors; else NoOpinion if any NoOpinion condition is true or errors; else Allow if any allow condition is true; else NoOpinion) with `pmap_total` (:261) proving the Go function's decision equals it for a total oracle.
- Bridge: `mapOracle o m := toDecision (refSem o (.conditionsMap m))` (Bridge.lean:154), i.e. the spec's map meaning is again the Go function.
- PLAN.md: C-3 `map_agrees_with_fold` (line 420) already plans "Cedar reauthorize on a map's residuals equals the K8s Deny > NoOpinion > Allow fold"; the status row (line 745) lists as gaps: "the mirror's union handler, webhook and enforcer are not shown equal to the spec, only decisions and the partial evaluator are bridged".

Interpretation: move the map-level semantics (the `decSpec` formula) into the spec as the definition, over a spec-owned `ConditionsMap (Condition : Type)` with three lists; replace `World.truth` by a per-condition interpretation `Condition → ConditionEvaluationResult` (the shape of Go's `EvaluateConditionFunc`); delete flags, `clamp`, abstract `ConditionsMap`; restate the bridge as "mirror types map to spec types and mirror functions compute the spec's reference semantics". Subsumes F-1 and F-3, composes with F-4/U-2. Assessment given to user: yes, recommended. Not probed in Lean.
- Follow-up (user: "expand on what this means in practice", about restating S3, S3e, S4, S4e, L3, L4). Probe `probes/ConcreteConditionsMapProbe.lean`, built on Lean v4.36.0 against an unmodified scratch copy of Spec/* at 73310b3:
  - A concrete `ConditionsMap Condition` with `ConditionsMap.referenceSemantics interpret` can be layered on the UNCHANGED spec: `World.truth := fun d m => m.referenceSemantics (interpret d)`, leaf built by a smart constructor that computes the flags. `clamp_referenceSemantics` proves the clamp is then the identity. A toy authorizer with a real condition is `Lawful` via `lawful_of_natural`, and `enforcement_exact` applies verbatim (axioms: propext, Quot.sound).
  - So the per-World variant of F-5 is an INSTANCE of today's contract; my earlier "highest-risk change so far" was overstated for that variant. Corrected to the user.
  - What is not an instance: a per-Authorizer interpretation (Q6). Today both members of `chainOfTwo` share one `World.truth`, so "the same map from two authorizers means the same thing" is already an implicit assumption of the spec.
  - Two routes: (A) layer the concrete map on top and keep the abstract core; (B) replace the abstract core (delete flags, `clamp`, abstract parameter; substitute `W.interpret d` for `W.truth d` in the six clauses). Open: Q10 route A or B.
  - Not probed: the bridge lemma "mirror `mapOracle o m` equals the spec map semantics" (needs the mirror build), and the Cedar obligation.
Open questions:
- Q6: is the interpretation per World (one for all authorizers, as `truth` is today) or per Authorizer (the Go union routes each child to its authorizer by name, so identical conditions from two authorizers may mean different things)?
- Q7: does the spec's `ConditionEvaluationResult` include `error` (KEP rule: a Deny-condition error is Deny, an Allow-condition error is NoOpinion)? Recommendation: yes, three values true/false/error; `unevaluatable` only in the partial-evaluation oracle.
- Q8: meaning of "Condition/String": a typed `Condition` parameter, or interpretation of the opaque condition string (`GetCondition()`)?
- Q9: which Go functions are in scope of "function outputs": today derived facts and the partial evaluator are bridged; the union handler, webhook and enforcer are not (PLAN.md:745). Should bridging those become goals?

## F-6  Decisions on Q6-Q9, order of work, authorizer without a name
User (verbatim):
- On Q6: "The interpretation is per authorizer, by definition of the KEP."
- On Q7: "Model as the four-variant ConditionEvaluationResult. For ConditionsMap.Evaluate, a smaller three-variant enum is taken in, so we should be able to prove there that the output is never unevaluatable in that case."
- On Q8: "With this I meant evaluateConditionFn EvaluateConditionFunc in `func (c ConditionsMap) Evaluate(ctx context.Context, data ConditionsData, evaluateConditionFn EvaluateConditionFunc) (Decision, string, error) {` in the Go code."
- On Q9: "Start with the core packages for now (including union), but the webhook and enforcer can be followups. The goal here is to make the core Lean spec really solid and true to the semantics, and then later we prove the more Go-like (generated or hand-written) lean to match the reference semantics."
- Task: "With these guidelines, make a plan for first changing the ConditionsAwareDecision to use the List String x ConditionsAwareDecision, then make these refinements. Drop name from the authorizer, it does not know it. Add all of this work on top of the 2-lean-interface branch by making additional commits."

Concerns (f3e11b1): `Authorizer.name` (Spec/Authorizer.lean:28), `Lawful.rename` (end of Authorizer.lean), `namesAreValid`/`route`/`chainOfTwo` (Spec/Chain.lean:21-47), `nilAuth`-style fixed name "chain" and `MemberNamesAreValid` (Spec/ChainOfMembers.lean), `World.truth` (Spec/Authorizer.lean:25).
Go facts read for the plan (kubernetes branch impl-conditional-authz-review): `EvaluateConditionFunc` returns `(bool, error)` (interfaces.go:299); `MaybeEvaluateConditionFunc` returns `ConditionEvaluationResult` (:302); `Condition.Evaluate(ctx, data) ConditionEvaluationResult` is consulted first, the function only when that is unevaluatable (evaluate.go:122-131); `union.New(...NamedAuthorizer)` with `NamedAuthorizer{AuthorizerName, Authorizer}` rejects empty and duplicate names (union.go:48-73); the builder `ConditionsAwareDecisionUnion.Add` additionally requires a DNS-1123 subdomain and fails closed in `ToDecision` (conditionsunion.go); `EvaluateConditions` routes by name and clamps into `PossibleDecisions` (union.go:131-193); `PartiallyEvaluateConditionsAwareDecision` applies ONE `MaybeEvaluateConditionFunc` to all maps of a tree (evaluate.go:235).
Interpretation: planned as stages 1-6 in UPDATE_PLAN.md revision 3. Q6-Q10 closed (Q10: replace, not layer, follows from "really solid" and the per-authorizer decision; the layer probe remains as evidence). Probe: `probes/ReferenceSemanticsProbe.lean`.
Plan-level choices made by the agent, to be confirmed: C-1..C-5 in UPDATE_PLAN.md section 1; open points N-1, Q11, Q12 in section 7.
Reading of "Add all of this work on top of the 2-lean-interface branch by making additional commits": a constraint on where the implementation lands. This session stays planning-only and changed nothing in the repository.

## F-7  Layout, follow-up records, answers to N-1, Q11, Q12
User (verbatim):
- "Also, state theorems next to their data types, but move the proofs to files in separate directories to not distract the reading flow. Put examples not in the spec directory but as a sibling to the spec, and enforce no import path from spec -> examples."
- On the three unprobed items (n-member refinement inversion; `wellFormed` preservation by `StepList`; path-indexed oracle inside `Refines`): "Remember these as followups for later in a document."
- On N-1: "BooleanOrError is ok."
- On Q11: "The function that works across any authorizer must carry a proof of its soundness: whenever it returns a non-unevaluatable result, that must agree with any other authorizer's interpretation in the union. Then one can show soundness that it is safe to refine with such a function."
- On Q12: "That is ok, but note in a work log that this is still to do."

Concerns (f3e11b1): `lean/K8sAuthz/Spec.lean` imports `Spec.Negative` and `Spec.Examples` today; `Spec/Examples.lean`, `Spec/Negative.lean` live inside the spec directory; all 128 theorems are proved inline in the spec files; `scripts/check.sh` has an import-isolation check for Cedar that the new rule can copy.
Interpretation and findings:
- A Lean theorem and its proof are one declaration, and a spec file cannot import its proof file. Planned mechanism: statement as `abbrev … : Prop` in the spec file, proof as a `theorem` of that type in `Proofs/`; `Proofs/Audit.lean` ties each statement to a proof. Probed in `probes/LayoutProbe/` (apply, projection, `rw`, `simp` work). Alternative recorded as O-3.
- Spec-to-examples rule: every import under `Spec/` must name a `K8sAuthz.Spec.` module. Planned as stage 0.
- Q11: `SoundMaybeEvaluateConditionFunc` bundles the function with its soundness proof, ranging over the paths that occur in the decision. Finding: with errors, "safe to refine" holds only one-sidedly (never more permissive); equality of the reference semantics needs the no-error premise, by the Go "true > error" counterexample (mirror `P_27_counterexample`). Raised to the user as O-1.
- Records created: `FOLLOWUPS.md` (FU-1..FU-4), `WORK_LOG.md` (bridge work still to do).
Open: O-1, O-2 (stage 0 before or after the list change), O-3.

## F-8  Go logic bug in partial evaluation; reproducer; layout split first
User (verbatim):
- "This indeed seems like a logic bug in partiallyEvaluateConditionsMapInternal. Make a standalone reproducer using the Go code to show how refinement does not hold using the current code, but if the function was fixed, that soundness would hold."
- "Layout split can happen as the first next step"

Concerns: Go `staging/src/k8s.io/apiserver/pkg/authorization/authorizer/evaluate.go:171-188` (Allow phase of `partiallyEvaluateConditionsMapInternal`), comment at :133 ("Within a set of same-effect conditions true > error > unevaluatable > false"); mirror `lean/mirror/authorizer/evaluate.lean` (`partiallyEvaluateConditionsMapInternal`, allow phase) and `P_27_counterexample`; planned spec `ConditionsMap.partiallyEvaluate`.
Done: `reproducer-partial-evaluation/` (README.md, run.sh, refinement_reproducer_test.go, evaluate_fix.patch). Uses the real package through `go test -overlay`; the Kubernetes checkout is not modified. Results on `f6cd4fef63d`: current code 4 of 4 tests fail (18 of 79,507 single-map cases, 238 of 14,400 union cases, all losing an Allow; 0 cases more permissive); with the fix 4 of 4 pass, 0 violations. With the fix one existing Go sub-case fails because it pins the current behaviour (`evaluate_internal_test.go:386-395`); the rest of the `authorizer` and `union` package tests pass.
Interpretation: decisions 14 and 15 in UPDATE_PLAN.md revision 5. Open: O-1 (spec follows the fixed rule), O-4 (keep errored conditions in the residual map).

## F-9  Lean uses the fixed partial evaluation; errored Allow conditions count as unevaluated
User (verbatim):
- "Lean should use the fixed version which proves correctly. Go will be fixed later."
- "Fix this by treating the conditions that evaluated to an error as unevaluated (with the cost those will be evaluated again later) to keep the same error outputs. Mark this as another followup for the Go code, and to update the pinned test that is wrong, and add one for this case too. In the future we can consider carrying errors as-is on a ConditionsMap"

Concerns: Go `evaluate.go:171-188` and `conditionsToAppliedErroredUnevaluated` (:197); Go test `evaluate_internal_test.go:378-395`; planned Lean `ConditionsMap.partiallyEvaluate`, `PartiallyEvaluateIsRefinement`.
Done: `reproducer-partial-evaluation/evaluate_fix.patch` now implements the decided fix (helper returns the unevaluatable-or-errored conditions in order; the Allow phase returns them as the residual map when something is unevaluatable). New test `TestRefinementAllowErrorIsStillReported`. Run on `f6cd4fef63d`: current code 4 of 5 fail, fixed 5 of 5 pass. With the fix the only failing existing sub-case is the pinned one, now returning `ConditionsMap(allows=2)`.
Finding raised to the user (plan O-5, GO-2): error output still differs in the Deny and NoOpinion phases, which the fix does not touch (7,396 Deny and 524 NoOpinion cases of 79,507; 542 NoOpinion on the current code).
Recorded: plan decisions 16 and 17 (revision 6); FOLLOWUPS GO-1, GO-1a, GO-1b, GO-1c, GO-2, GO-3.

## F-10  Error counts are not preserved, by design; deciding early is its own theorem
User (verbatim): "This is ok, note that a property of the existing function is precisely that it does NOT preserve error counts always through a counterexample on the Lean code in the proofs folder. Deciding early is more important, and should be written as a separate theorem"

Concerns: planned `Spec/ConditionsMap.lean` and `Proofs/ConditionsMap.lean`; Go `evaluate.go:134-169` (Deny and NoOpinion phases decide on an error before looking at unevaluated conditions).
Interpretation: (1) no Go change for the Deny and NoOpinion phases (GO-2 closed); (2) a negative statement in the spec with its counterexample proof in `Proofs/`; (3) a separate positive theorem that partial evaluation decides early. To state (2) the spec must count reported errors, so the plan adds `ConditionsMap.evaluateErrorCount` and `ConditionsMap.partiallyEvaluateWithErrorCount` (count only, no error text).
Done: `probes/FixedPartialEvaluationProbe.lean` proves on Lean v4.36.0, without `sorry`: `partiallyEvaluate_refines` (sound function, no error premise), `partiallyEvaluate_decides_early`, `partiallyEvaluate_does_not_preserve_errorCount`, `partiallyEvaluate_booleanOrError`. Plan decision 18, revision 7.
Open: none from this entry.

## F-11  Statements as Prop definitions; Condition as data; interpretation on the authorizer
User (verbatim):
- "Keep statements as Prop definitions in the spec file."
- "I'm not sure whether Condition needs to be a parameterized type, maybe it can be just data, a struct with an optional evaluate function for ready evaluation? We should probably state some theorem about any condition returned from an authorizer must supply an evaluate function (if some) that matches the authorizer's own interpretation."
- "Why is conditionEvaluate on the World? Shouldn't it be possible for varying authorizer to technically define varying semantics for the same condition? Maybe the authorizer lawfulness can be expressed in terms of its output of evaluateConditions with regards to its interpretation and the reference conditions evaluation semantics. Cannot the interpretation be a field on the authorizer?"

Concerns: plan revision 7 section 1.2 (`ConditionsMap (Condition : Type)`, `World.conditionEvaluate`, interpretation as a parameter of `Sound`/`Lawful`, clauses S3e, S4e, L4); Go `Condition` interface and `GenericCondition` (interfaces.go:262-296, conditionsmap.go:224-254), `evalCond` (evaluate.go:122-131).
Answers given:
- `conditionEvaluate` was on `World` only because `Condition` was an abstract type there, so its evaluate method had to live where the type lived. It modelled the condition's own function, not a per-authorizer meaning. With `Condition` as a struct carrying `evaluate`, the field goes away.
- Varying meanings per authorizer: yes, through the per-authorizer interpretation. Probe has two authorizers giving the same serialized condition different meanings.
- `Condition` still names the type of data its evaluate function takes, so `Condition ConditionsData`; no other parameter.
Planned (revision 8): decisions 19 to 23; law S1b `selfEvaluationAgrees`; theorem `EffectiveResultIsInterpretation`; `Authorizer.interpretation` field; S5 `evaluateConditionsSound`, L5 `evaluateConditionsExact`; S3e, S4e, L4 derived. Probe: `probes/ConcreteConditionProbe.lean` (compiles on Lean v4.36.0, axioms `propext`).
Open: O-6 (S5 makes `Sound` slightly stronger than the old S3e); FU-5 (interpretation should ignore the `evaluate` field, needed for serialization).

## F-12  Stronger Sound intended; are both evaluation clauses needed; drop `List String`
User (verbatim):
- "Yes, the stronger Sound is intended"
- "Do we need both evaluateConditionsSound and evaluateConditionsExact, seems like the latter subsumes the former?"
- On `abbrev Interpretation (ConditionsData : Type) := List String -> Condition ConditionsData -> BooleanOrError`: "the List String can be dropped now, right?"

Answers given:
- Both clauses are needed. `evaluateConditionsExact` holds only on `Domain`; `evaluateConditionsSound` must hold on every consistent pair, including failures where the authorizer fails closed (`Spec/Authorizer.lean:33`: "`Sound full A` ... holds even when a remote fails"; `enforcement_forward` in `Spec/Enforcement.lean` needs only `Sound`). Same relation as S3/S4 to L3. An always-exact authorizer proves only the exact clauses via `lawful_of_natural`.
- The information behind `List String` cannot be dropped: a union's decision holds maps from several members, and members may give one condition different meanings (decision 22). The list itself can go by making `Interpretation` data: `evaluateConditionFunc f | union members`. Probed in `probes/InterpretationAsDataProbe.lean`.
Planned: decisions 24 and 25, plan revision 9. `conditionsMapsWithPath` is replaced by the recursive predicate `Agrees`.
Open: O-7 (confirm the data form of `Interpretation`).

## F-13  Guard: the interpretation is an option, none unless the authorizer issues a ConditionsMap
User (verbatim, replying to "The list was there to say which member of a union issued a given map. That information has to stay. ..."): "Guard this by an assumption that interpretation returns an option, and always none if conditionsAwareAuthorize gives something that is not a condionsmap. IF that is the case, then the conditions in the given map have the following interpretation."

Concerns: plan decision 25 (`Interpretation` as data), `Authorizer.interpretation`, `Lawful`/`Sound` clauses S1b, S3, S4, S5, L3, L5, `union_lawful`, `guard` (Spec/Authorizer.lean:66-103 today).
Interpretation: an authorizer has at most one function `Condition → BooleanOrError`, and only for a ConditionsMap it issues itself; unconditional and union outputs have no interpretation; a union authorizer therefore has none, and a child map of a union decision is read with the interpretation of the member that issued it.
Finding: on a flat record this cannot state the union's clauses, because `Lawful` of a union must speak about maps of its members and a record gives no way from the union to its members. Two realizations probed (plan section 1.3): A, authorizer as data (`plain` or `union members`; `probes/AuthorizerAsDataProbe.lean`); B, interpretation as data (`probes/InterpretationAsDataProbe.lean`). Recommended A; cost: `guard` becomes a function on evaluation; limit: a plain authorizer returning a union decision (possible on the wire for a webhook) has no meaning, FU-6.
Open: O-7 (A or B).

## F-14  The union should prove the authorizer properties itself, from its members' lawfulness
User (verbatim, replying to "So the clauses for a union have to reach the members' interpretations. With a flat record holding only an optional function, they can't: there is no way from the union's record back to its members."): "Expand on this. It should be the burden of the union authorizer to prove that it satisfies the authorizer interface/properties. Cannot the union authorizer use the lawful predicate of the sub-authorizer(s)?"

Concerns: plan section 1.3; today's `chain_lawful` (Spec/Chain.lean:672), which already has this shape for `full` and `Domain`.
Answer given: the proof can use the members' predicates; the obstacle was the statement. `Lawful (union)` is the same predicate applied to the union, and a clause such as "evaluateConditions is correct on every correctly partially evaluated form of my decision" must say what "correctly" means for each child, which is the issuing member's interpretation. My claim "there is no way" was too strong: it holds only if the predicate has to derive that set from the authorizer record alone. If the set of refined decisions is a parameter of the predicate, like `full` and `Domain`, the union theorem composes it from the members' parameters.
Done: realization C in plan section 1.3; probe `probes/RefinementsAsParameterProbe.lean` (flat record, optional interpretation, `none` for the union; `exact_of_plain`, `unionOfTwo_exact`, nested union; compiles on Lean v4.36.0, axioms `propext`). Simplifications of the probe's union: two members, no truncation, no collapse, no clamp, routing by position.
Consequences noted: tree-level `referenceSemantics` and the generic `Step`/`StepList`/`Refines` become unnecessary; FU-1 is replaced by FU-7.
Open: O-7 (C recommended; A, B remain as alternatives).

## F-15  A webhook in front of a remote union is within Lawful
User (verbatim, replying to "One limit remains. A plain authorizer that returns a union decision, such as a webhook in front of a remote union, has no refinements and so is outside Lawful. This is FU-6."): "This should still be within Lawful (we want to prove the webhook authorizer indeed correct later too). However, we can just rest on the fact that the SubjectAccessReview and AuthorizationConditionsReview implementations of conditionsAwareAuthorize and evaluateConditions come from another authorizer which implements Lawful"

Concerns: plan section 1.3 option C (revision 11), FU-6; later `lean/mirror/webhook`.
Interpretation: the webhook does not define conditions of its own, so it does not use the recipe for plain authorizers. It inherits `full` and the refinements parameter from the remote authorizer, whose lawfulness is the hypothesis of the webhook theorem.
Done: `webhook` and `webhook_exact` added to `probes/RefinementsAsParameterProbe.lean`, with a webhook in front of a union and that webhook as a member of a local union (compiles on Lean v4.36.0). My stated limit applied only to `plainRefinements`, not to the predicate; corrected to the user. Plan consolidated as revision 12 (section 2.8); FU-6 resolved in design; FU-8 added (failures and serialization).
Treated as confirming the refinements-as-parameter design (O-7 stays open for an explicit yes).
Open: O-7, O-8 (stage order).

## F-16  Go-ahead to implement
User (verbatim): "Implement the order that you see fit. Commit the plan, push the PR and then start implementing the plan until done. Use a blind review agent to check the work before returning."

Interpretation: this ends the planning-only phase of this session. O-7 (refinements as a parameter) and O-8 (order) are closed by it. Order used: plan revision 13, section 3. The living copies of these documents are committed under `docs/reviews/lean-spec-update/` on `2-lean-interface`.

## Walkthrough log (user asked 2026-12-08 for a piece-by-piece walkthrough of the whole Lean spec)
Order: 1 decision data (Core.lean:6-31) -> 2 derived facts and well-formedness (Core.lean:33-62, 225-247) -> 3 reference semantics `sem` (Core.lean:64-138) -> 4 partial evaluation `Step`/`Steps`/`Refines` (Core.lean:140-221) -> 5 authorizer contract (Authorizer.lean) -> 6 union (Chain.lean, ChainN.lean) -> 7 enforcement (Enforcement.lean) -> 8 named hypotheses (Hypotheses.lean) -> 9 negative results and non-vacuity (Negative.lean, Examples.lean) -> 10 bridge to the Go mirror (Bridge.lean, BridgePeval.lean) -> 11 CedarK8s/Adapter.lean.
Status: pieces 1 and 2 presented; pieces 3-11 pending (user switched to planning after piece 2). Feedback raised during the walkthrough gets its own F-n entry above this log.
