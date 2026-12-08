# Blind review: Lean statements of the Cedar authorizer (branch 3-lean-cedar, 4d4ac54)

Reviewer worked in a detached worktree copy (`/local/home/luxask/code/wt/kca-review-statements`); the
branch worktree was not touched. Paths below are relative to `lean/`.

Build and axioms (item 7): `lake build` completes (516 jobs, only `unusedSimpArgs` linter notes).
`lake env lean scripts/Axioms.lean` lists, over all 200+ `#print axioms` lines (Cedar, K8sAuthz,
CedarK8s, mirror), only `propext`, `Classical.choice`, `Quot.sound` (no `sorryAx`, no
`Lean.ofReduceBool`). `grep` in `CedarK8s/`, `K8sAuthz/` for `sorry|axiom|native_decide|unsafe|implemented_by|
extern|partial def|set_option|decide +kernel` finds nothing (one hit is the word "opaque" in a docstring,
`K8sAuthz/BridgePartialEvaluation.lean:206`). The only `@[simp]` lemmas are example-local in
`CedarK8s/Examples/NonVacuity.lean`; none in Spec/Proofs. The named hypotheses are exactly
`ResidualCodec.decode_encode` (`CedarK8s/Spec/Authorizer.lean:54`) and the abstract `EntityBuilder`;
`Consistent` (below) is the third, implicit one.

## Verdict

Two actionable findings (A1, A2), neither is a soundness hole. No input was found for which the
authorizer returns Allow while `full` is not Allow, or fails to return Deny while `full` is Deny, on a
`Consistent` request. The rest is non-actionable.

## Actionable

### A1. `Consistent` is never shown satisfiable; the examples' own `Consistent` is empty (vacuity guard missing)

Evidence
- `CedarK8s/Spec/Authorizer.lean:69-75`: `Consistent a d := isValidAndConsistent schema (toConcrete d) (toPartial a) = .ok ()`.
  Every Sound/Lawful/Exact/AllowSound clause is guarded by it (`K8sAuthz/Spec/Authorizer.lean:77-98`), so if it
  is empty the whole development is true for any authorizer (`LawfulOfEmptyConsistent`,
  `K8sAuthz/Spec/Authorizer.lean:111-120`, whose docstring says "`Consistent` must be shown non-empty on real
  requests").
- `grep -rn Consistent CedarK8s/Examples` returns nothing. `domain_inhabited`
  (`CedarK8s/Examples/NonVacuity.lean:337-338`) builds `Domain (toyConfiguration 128) () ()` but never
  `Consistent () ()`. The toy builder uses `schema := default` and `toPartial _ := (default, default)`
  (`NonVacuity.lean:70-80`). With the default (empty) schema `Cedar.TPE.validatePartialRequest` needs
  `schema.environment? ...` to return `some`, which an empty schema cannot, so `isValidAndConsistent` is
  `.error .invalidEnvironment` and the toy `Consistent` is empty (I unfolded it to the `environment?` match; I did
  not close the goal). The issued-decision examples (`issues_*`) call `issueFromResiduals` directly, so they do not
  need `Consistent`, but nothing connects them to a request the theorems actually cover.
- `evaluateConditions` (`Spec/Authorizer.lean:158-161`) does not and cannot re-check consistency (it only gets
  `x` and `d`). Safety of Allow therefore rests on the Kubernetes side always producing a `Consistent` pair. In
  the Lean this is the premise `Consistent a d` of each theorem, not a named hypothesis on `EntityBuilder`.

Why it matters: the user's headline claim ("proofs that the Cedar authorizer satisfies the requirements") is
only as strong as `Consistent` is inhabited by the real builder.

Fix
1. Add one non-vacuity theorem with a real (small) schema and request, `Consistent a d` for a concrete builder,
   plus a `Domain` witness with a non-empty policy list if the kernel can run it (the NonVacuity header says TPE
   uses well-founded recursion, so at least `Consistent` itself, or the `isValidAndConsistent = .ok ()` check, should
   be evaluable with `decide`/`native`-free `simp`; if not, state it as an explicit open obligation).
2. Reuse `K8sAuthz.ConsistencyEstablished` (`K8sAuthz/Spec/Hypotheses.lean:15-18`) for the builder and mention it
   next to `EntityBuilder` (`Spec/Authorizer.lean:35-43`), so the list of unproved premises is explicit: decode_encode,
   builder, consistency of builder output.

### A2. `Domain` excludes every request with a statically erroring policy, so `Lawful`/exactness says nothing exactly where the user's main case lives

Evidence
- `Spec/Authorizer.lean:187-192`: `Domain` requires `∀ r ∈ residuals, r.isFalse = false → (encode r).isSome = true`.
- `ResidualCodec.encode` is documented to return `none` for "an error node inside it (T-4)"
  (`Spec/Authorizer.lean:47-48`). A residual that is exactly `.error` (e.g. a forbid or permit whose condition
  errors at partial-evaluation time, such as a missing attribute of a fully known object) is not `isFalse`, so
  `Domain` fails whenever any policy errors statically. For those requests `Lawful.exactUnconditional`,
  `fullPossible`, `exactEvaluate`, `CedarPartialEvaluationExact` give no information (only `Sound`/Faithful holds).
- The exact answer is in fact available and already proved piecewise: for `hasError` the condition is `unencodable`,
  `conditionOutcome = .error` (`Proofs/Residuals.lean:194-199`) and `residualOutcome = .error`
  (`Adapter.outcome_of_hasError`, `Adapter.lean:77-83`); both fire for a forbid and neither is true for a permit.
  `ErroringForbidIsDenyAtAuthorization` (`Spec/Authorizer.lean:272-278`) covers the Deny direction separately but
  not exactness of the whole decision (e.g. that an erroring permit next to a true permit still yields Allow).
- This also makes `Domain` codec-dependent: it is false for exactly the `.error` residual only because the codec
  contract says so, which is not a Lean fact.

Fix: weaken the clause to `r.isFalse = false → r.hasError = true ∨ (encode r).isSome = true`, and adapt
`fires_of_fires_conditionOutcome` and `isTrue_conditionOutcome_of_isTrue` (`Proofs/Residuals.lean:211-231`) and
`map_exact` (`Proofs/Issued.lean:180-190`) with the `hasError` case (`outcome_of_hasError`; a `hasError` residual is
never `isTrue`). A residual with a nested (non-top-level) error node still stays outside `Domain`; that one needs the
over-denial and is correct to exclude.

## Answers to the questions

### (1) `fullDecision` versus Kubernetes semantics — matches
`fullDecision` (`Spec/Authorizer.lean:175-180`): Deny if some forbid is true or errors; else Allow if some permit
is true; else NoOpinion. An erroring permit never allows. `ConditionsMap.evaluate`
(`K8sAuthz/Spec/ConditionsMap.lean:68-73`) has the same shape on the Deny and Allow lists (any true or error in
Deny, any true in Allow, else NoOpinion); the NoOpinion list is always `[]` here. `policyOutcome` maps a non-bool OK
value to `false`, which is harmless because `policy.toExpr` is Boolean. The relation to Cedar is correctly stated
and proved: `FullNotMorePermissiveThanIsAuthorized` (`:198-203`, proof `Proofs/Relation.lean:36-66`) and
`FullEqIsAuthorizedWithoutErroringForbid` (`:208-213`, `Relation.lean:68-102`). The docstring claims
"NoOpinion where Cedar denies for lack of a permit"; the statement does not say that directly (it says allow-iff and
deny-iff-satisfied-forbid, from which it follows). Fine.

### (2) `Domain` and `Consistent`
`Domain` is not empty in the examples (`domain_inhabited` for the empty policy list) and not too weak on the
claim it makes (it only contains the cases where the map evaluates exactly to `full`, proved in `issued_exact`,
`Proofs/Decision.lean:134-150`). Its weakness is the opposite (too strong, A2). The limit clause counts the
unreduced map (`:192`), a safe over-approximation of the reduced map that `limitConditions` counts
(`refined_all_length_le`, `Decision.lean:128-133`). `Consistent` is a real Cedar check, not `True`; it is not shown
inhabited (A1). Nothing in Sound/Lawful is vacuous beyond that, apart from `Sound.authorizeNotMorePermissive` and
`Lawful.authorizeFoldDown` which hold by `rfl` because `authorize := foldDown` (`Spec/Authorizer.lean:156`); that is
by design, not a defect.

### (3) Statements versus docstrings, smuggled hypotheses
Each `abbrev` statement matches its docstring. `CedarAuthorizerSound/Lawful/Guarded` quantify over every
configuration, so `decode_encode` is carried by the structure field and the builder by the config (no extra
hypotheses). `CedarPartialEvaluationAllowSound` is stated with `Consistent` only, `CedarPartialEvaluationExact` with
`Consistent` and `Domain`, as in the spec. `interpretation` uses `Classical` `if ∃ a m, conditionsAwareAuthorize a = .conditionsMap m`
(`:162-164`): it is `some conditionOutcome` for every `d` once any attribute issues a map, else `none`. That does
not make `plainRefinements` trivially true: for an issued map the refinements are `unconditional (m.evaluate
conditionOutcome)` or a map `Refines` it (`K8sAuthz/Spec/Authorizer.lean:219-229`), and `conditionOutcome` is
defined from the decoded residual and the concrete data, not from `full`. `full` is related to the issued decision only
through Cedar's `residualPolicies_equivalent` (`Adapter.lean:35-43`) and `full_eq_fullOfResiduals`
(`Proofs/Issued.lean:35-59`). Non-actionable remark: the `Cedar` equivalence preserves outcomes up to
`toOption` (error payload dropped); the proofs use `evaluationOutcome_congr`, so only the outcome kind matters, as intended.

### (4) Fail-closed audit
- TPE failure: `.unconditional .deny` (`:150`, `partial_evaluation_failure_is_deny`). See N1.
- Forbid residual exactly error: `staticResult = .error`; `partiallyEvaluate` returns `unconditional .deny` on a Deny
  condition with `isError` (`Evaluate.lean:34-35`); `erroring_forbid_is_deny_at_authorization` proves it, also when
  the codec returns `none` (the `none` branch makes the condition `unencodable`, whose `staticConditionResult = .error`).
- Forbid not encodable (not `isFalse`): same path, `conditionOf` marks `unencodableResidualPolicyType`, `decodeCondition`
  gives `none` (type mismatch), static and interpretation both `.error`, so Deny at authorization. Unencodable permit:
  `.error`, never Allow.
- Over the limit: `limitConditions` (`:131-135`) folds to `failureDecision` (Deny iff a Deny condition remains).
  `issued_faithful` (`Decision.lean:60-90`) proves a full Deny always leaves a Deny condition, so no lost Deny.
- Erroring forbid during `evaluateConditions`: `ErroringDenyConditionIsDenyAtEvaluation` (`:282-286`), proof
  `Proofs/Statements.lean:44-52`, directly from `ConditionsMap.evaluate`.
- No input found giving Allow with `full ≠ Allow`: `issued_faithful` (`Proofs/Decision.lean:60-90`) and
  `map_faithful` (`Proofs/Issued.lean:169-177`) cover all shapes. No input found giving non-Deny with `full = Deny`
  on a `Consistent` pair. Both depend on `Consistent` (A1).

### (5) Spec's `partiallyEvaluate` and agreement
`conditionsAwareAuthorize` -> `issueFromResiduals` (`:139-142`) calls `ConditionsMap.partiallyEvaluate
(staticConditionResult)` from `K8sAuthz/Spec/Evaluate.lean:52`. `staticConditionResult_agrees`
(`Proofs/Authorizer.lean:141-147`) is stated against `AgreesWithInterpretation` and proved via
`staticResult_agrees` (`Proofs/Residuals.lean:235-246`), using `outcome_of_satisfied/isFalse/hasError`
(`Adapter.lean:55-83`). The three cases (true, false, error) agree with `conditionOutcome`; everything else is
`unevaluatable`. Both read the same decoded residual, which requires `decode_encode`.

### (6) Dropped silently
- Residuals that are `false` are dropped from the map (`conditionsMapOfResiduals`, `:125`). This is justified:
  `outcome_of_isFalse` shows they evaluate to `false` on any data; `not_isFalse_of_fires`/`not_isFalse_of_isTrue`
  (`Issued.lean:122-132`) are the proof that no fired or true policy is dropped.
- Permits that are `error` are kept (as Allow conditions with static `.error`) and never allow; examples
  `issues_noOpinion_for_erroring_permit`.
- Not modelled, not dropped by the Lean: policy ids are assumed unique (the injectivity of `conditionId`,
  `Spec/Authorizer.lean:52`, is "a load-time check", not a field), whereas the KEP's constructor fails closed on duplicate
  IDs across the three lists (kep.md around line 1440-1447). Also, the KEP fails the whole map closed on an oversized
  condition; here an unencodable permit only becomes an error condition and an unencodable forbid a Deny
  condition. Both are equal or more permissive-looking but still safe (never more Allow than `full`); see N2.

### (7) Hidden assumptions
None found, see the top section.

## Non-actionable

- N1. TPE failure denies the whole request even if the failing policy is a permit (`:148-150`; Cedar's
  `evaluatePolicies` is a `mapM`, `.lake/packages/Cedar/cedar-lean/Cedar/TPE/Authorizer.lean:146-148`). Fail-closed and
  correct per the user's rule, but it can turn a mis-typed permit into a union-wide Deny that blocks other
  authorizers' Allow. If wanted, evaluate policies one by one and map a failing permit to an error residual and a
  failing forbid to Deny; this needs a new statement and is a design choice, not a defect.
- N2. Duplicate or non-injective `conditionId`s and the 128-in-total / per-condition size limits of the Go constructor
  (the spec's `wellFormed` models only the NoOpinion-only shape) are outside the Lean model; keep the load-time check
  and note it in the hypotheses list. The condition limit is a plain `Nat` field.
- N3. Residuals with a nested error node are encoded as `unencodable` and treated as `error`: a forbid like
  `unknown && <error>` denies even when the concrete data would make it false (over-deny, not covered by `Domain`;
  matches the KEP's pruning note at kep.md:1530-1540).
- N4. `Lawful.authorizeFoldDown` and `Sound.authorizeNotMorePermissive` are `rfl`/`id` for this authorizer by construction.
- N5. `NonVacuity.lean` exercises `issueFromResiduals` with hand-written residuals; Cedar's partial evaluator is not
  run in Lean for a non-empty policy set (acknowledged in the file header).

NOT CHECKED: the Rust implementation, the exact behaviour of Cedar's `validatePartialRequest` on a non-default
schema, and whether `Consistent` can be computed in the Lean kernel.
