# Plan, stage 3 (Lean): Cedar as a lawful authorizer, Kubernetes fail-closed semantics

Branch `3-lean-cedar`, cut from `2-lean-interface` (51f586e). Replaces PLAN.md 3.2 and decision D-2
(see "Deviations" below). Owner of lean/K8sAuthz, lean/mirror, PLAN.md 3.1: the spec chat; not edited here.

## 0. The question settled first: does Cedar preserve the error outcome per policy?

Yes. `Cedar.Thm.partial_evaluate_policy_is_sound` (Thm/TPE/Policy.lean) gives, for one policy on a
valid and consistent request,
`(Spec.evaluate p.toExpr req es).toOption = (Residual.evaluate residual req es).toOption`
(hypotheses: `evaluatePolicy schema p preq pes = .ok residual`, `schema.environment? .. = some env`,
`InstanceOfWellFormedEnvironment req es env`, `RequestAndEntitiesRefine req es preq pes`).
`Except.toOption` sends `ok v` to `some v` and `error _` to `none`, so equality means: ok-true, ok-false
and error are each preserved (only the error payload is not). `Cedar.Thm.evaluatePolicies_residuals_equiv`
lifts it to the whole list as `Cedar.Thm.ResidualPoliciesEquiv policies rps req es` (`List.Forall₂`: same id,
same effect, `(rp.residual.evaluate req es).toOption = (Spec.evaluate p.toExpr req es).toOption`; note the
orientation is the reverse of the single-policy theorem), from the only two hypotheses
`Cedar.TPE.isValidAndConsistent schema req es preq pes = .ok ()` and
`Cedar.TPE.isAuthorized.evaluatePolicies schema policies preq pes = .ok rps` (the environment and the
well-formedness are derived inside; no `PolicyIdsUnique`, no extra validity premise). Preservation is per
policy: ok-true, ok-false, ok-nonbool and error each map to the same class, only the error payload differs.
`reauthorize_error_policies_equiv` is NOT a decision-level statement: it equates the sets of erroring policy
ids of `Response.reauthorize` and `Spec.errorPolicies`; it is not used. No new Cedar statement is needed. Everything below is built on
`ResidualPoliciesEquiv` and not on `reauthorize_is_sound`, because `reauthorize_is_sound` is about Cedar's
skip-on-error `isAuthorized`.

## 1. Semantics (Kubernetes, replaces D-2)

`fullDecision policies req es` (reference `full`, independent of the attributes):
Deny if some forbid policy is satisfied OR errors; else Allow if some permit policy is satisfied;
else NoOpinion. An erroring permit is ignored (it is not true, so `ConditionsMap.evaluate` gives
NoOpinion for it, the same as the spec).

Relation to Cedar's `Spec.isAuthorized` (proved):
(a) `full = allow → isAuthorized.decision = allow` (never more permissive);
(b) `isAuthorized.decision = allow → full = allow ∨ (full = deny ∧ some forbid errors)`;
(c) if no forbid errors: `full = allow ↔ isAuthorized.decision = allow`, and
    `full = deny ↔ some forbid is satisfied`, and `full = noOpinion` otherwise (Cedar says Deny there).

## 2. Layout (same rule as K8sAuthz)

```
lean/CedarK8s/Adapter.lean            only file importing Cedar.TPE / Cedar.Thm.TPE; names the Cedar API and the
                                      Cedar theorems used (`Cedar.Thm.ResidualPoliciesEquiv`,
                                      `evaluatePolicies_residuals_equiv`, `isValidAndConsistent`, `ResidualPolicy`,
                                      `Residual`, `isAuthorized.evaluatePolicies`, `Spec.isAuthorized`). Spec/ and Proofs/
                                      import Adapter (transitively Cedar) and use these names; check.sh only greps
                                      `import Cedar.(TPE|Thm.TPE)`.
lean/CedarK8s/Spec/Authorizer.lean    definitions + statements (abbrev ... : Prop); no theorem/lemma
lean/CedarK8s/Spec.lean               root of Spec/
lean/CedarK8s/Proofs/*.lean           proofs; Proofs/Audit.lean one line per statement
lean/CedarK8s/Examples/*.lean         non-vacuity (concrete schema, policies, requests)
lean/CedarK8s.lean                    imports Spec, Proofs, Examples roots
scripts/check.sh                      new section "CedarK8s layout" (own block, appended)
lean/scripts/Axioms.lean              appended #print axioms lines
```

## 3. Definitions (Spec/Authorizer.lean)

* `EntityBuilder`: `Attributes`, `ConditionsData`, `toPartial : Attributes → PartialRequest × PartialEntities`,
  `toConcrete : ConditionsData → Request × Entities`. This is the trusted gap of PLAN.md 3.3, the one
  named hypothesis about the object-JSON converter. Nothing about it is assumed beyond `Consistent`.
* `ResidualCodec`: `encode : ResidualPolicy → Option String` (none: error node inside, over a size
  limit, ...), `decode : String → Option ResidualPolicy`, `conditionId : PolicyID → String`, and the law
  `decode_encode : encode r = some s → decode s = some r`. Named hypothesis; Rust discharges it with Cedar JSON.
* `CedarConfiguration`: `schema`, `policies`, `builder`, `codec`, `conditionLimit : Nat`.
* `cedarWorld config : World` with
  `Consistent a d :≡ isValidAndConsistent schema (toConcrete d).1 (toConcrete d).2 (toPartial a).1 (toPartial a).2 = .ok ()`
  (Cedar's own checked relation, which implies `RequestAndEntitiesRefine`; Cedar's theorems apply directly).
* `conditionOf codec rp : Option (Condition D)`: `id := conditionId rp.id`, `type := residualPolicyType`
  (`kubernetes.cedarpolicy.com/residual-policy`), `condition := s`, `description := rp.id`, `evaluate := none`
  (self-contained: no in-process evaluator).
* `conditionOutcome` (the interpretation of one condition): decode; wrong type or undecodable → `.error`;
  else the residual evaluated on the concrete request: `ok true → .true`, `error → .error`, otherwise `.false`.
* classification of a `ResidualPolicy` by Cedar's own predicates `ResidualPolicy.satisfied` (= `Residual.isTrue`),
  `.isFalse` (= `Residual.isFalse`), `.hasError` (= `Residual.isError`, exactly `.error _`), `.isResidual`
  (defined as the complement of the three, so trichotomy is trivial). `Residual.isTrue/isFalse` live in
  `Cedar.Spec` (TPE/Authorizer.lean), `Residual.isError` in `Cedar.Spec` (TPE/Residual.lean), the
  `ResidualPolicy.*` predicates in `Cedar.TPE`.
* `conditionsAwareAuthorize a`:
  1. TPE fails → `unconditional deny` (fail closed, Deny is the only sound answer without knowing the forbids).
  2. some forbid residual that is exactly `true` or exactly `error` → `unconditional deny`.
  3. no undecided forbid and some permit residual exactly `true` → `unconditional allow`.
  4. otherwise: F = undecided forbids, A = permits that are `true` or undecided. If some member of F does
     not encode → `unconditional deny`. Let `deny` = encoded F; `allow` = encoded members of A (an unencodable
     permit is dropped: it can only lose an Allow). If `|deny| + |allow| > conditionLimit` →
     `unconditional (deny if F ≠ ∅ else noOpinion)`. Else `ConditionsAwareDecision.ofConditionsMap ⟨deny, [], allow⟩`.
* `authorize a := (conditionsAwareAuthorize a).foldDown`.
* `evaluateConditions x d`: `conditionsMap m → m.evaluate (conditionOutcomeFn d)`; anything else → `x.failureDecision`.
* `interpretation d`: `some (conditionOutcomeFn d)` if `∃ a m, conditionsAwareAuthorize a = .conditionsMap m`,
  else `none` (classical `if`, needs `Classical.choice`, allowed; this is what `Sound.interpretationNone` asks for).
  `conditionOutcomeFn d` must read only `c.type` and `c.condition` (not `id`, `description`, `evaluate`).
* `cedarAuthorizer config : Authorizer (cedarWorld config)`; `full`, `Domain`; refinements `plainRefinements`.
* `Domain a d :≡` TPE succeeds, every member of F and A encodes, and `|deny| + |allow| ≤ conditionLimit`
  (`Fits ∧ NoErrorNodes` of the old plan, as one definition about the codec). F, A are defined from the
  TPE residuals and do not depend on which branch of `conditionsAwareAuthorize` is taken. `Domain` does not
  mention `d` except through `Consistent` (it is a property of `a`).

## 4. Statements and proofs (Spec/ statement, Proofs/ proof)

| ID | Statement |
|---|---|
| K-1 `ResidualPoliciesEquivalent` re-export | Cedar theorem the rest is built on (Adapter) |
| K-2 `full_le_isAuthorized`, `full_eq_isAuthorized_without_erroring_forbid` | section 1 (a)-(c) |
| K-3 `cedarAuthorizer_sound` | `Sound full (plainRefinements A) A` on every consistent request (fail closed branches included) |
| K-4 `cedarAuthorizer_lawful` | `Lawful Domain full (plainRefinements A) A` |
| K-5 `cedarAuthorizer_guarded` | `Guarded A` (evaluateConditions is clamped, unconditional fails closed) |
| K-6 `cedarAuthorizer_partialEvaluationSafe`, `_exact`, `_allowSound` | `PartialEvaluationSafe (selfEvaluate)` and the two consequences from the spec. Also export the four premises of `unionOfPlain_partialEvaluationSafe` for a Cedar member (`refinements = plainRefinements`, never `.union`, `interpretation = some` on issued maps, `SelfEvaluationAgrees`), since K-8 needs them |
| K-7 `erroring_forbid_is_deny_authorization`, `erroring_forbid_is_deny_evaluation` | an erroring forbid gives Deny in each phase (a `true`/`error` residual forbid: unconditional Deny; an undecided forbid whose condition errors: `evaluateConditions` = Deny). Corollary of K-3 `denyFaithful` + `full = deny` + `authorize = foldDown` (map with Deny possible has `failureDecision = deny`); no separate case analysis |
| K-8 `union_with_cedar_sound`, `union_with_cedar_lawful` | the spec's `union_sound`/`union_lawful` instantiated with a Cedar member |
| K-9 `invalid_data_fails_closed` | `evaluateConditions` on an unconditional input is its `failureDecision` (never Allow), on a good conditional input it is one of its possible decisions (both from `Guarded`), and TPE failure issues unconditional Deny. (The earlier wording "never exceeds failureDecision" is false for a map with Allow conditions.) |

Proof structure (lemmas to write: `isTrue_evaluate`, `isFalse_evaluate`, `isError_evaluate` (Cedar has only
`Cedar.Thm.isError_evaluate_err`, `isError_true`, `asValue_some`), `good_ofConditionsMap`, `conditionOf_evaluate_none`,
`conditionOutcomeFn_conditionOf`; reuse list in section 8): one lemma `ResidualPoliciesEquiv` ⟹ for a residual list paired with the policies,
"some forbid fires" and "some permit is satisfied" agree between policy list and residual list
(classification lemma: `isTrue → evaluates ok true`, `isFalse → ok false`, `isError → error`).
Then `issuedKinds` (the case split gives one of the five shapes with the stated properties) and
`full` computed per shape. The spec's `lawful_of_plain` is NOT used: its premises are not restricted
to a Domain, and this authorizer is exact only on its Domain; Lawful is proved clause by clause from
the shape lemmas (suggestion for the spec chat: a Domain-restricted `lawful_of_plain`).

## 5. Examples (Examples/NonVacuity.lean)

A concrete schema (one principal type, one resource type with optional record attribute `request`), a
policy set, and `EntityBuilder` instance with concrete `Attributes`/`ConditionsData`, and a concrete
`ResidualCodec` (a table codec over a finite list of residual policies, `decode_encode` by `simp`).
Cedar's evaluators are well-founded recursion: `rfl`, `decide` and `decide +kernel` do NOT reduce them (checked
on `Residual.evaluate`, also on `.error _`); `simp [Residual.evaluate]` works. Spike this first (see section 8, F-12).
Goals: Allow, Deny, NoOpinion and a `ConditionsMap` each issued; a forbid that
errors gives Deny in `authorize` and in `evaluateConditions`; `Consistent` and `Domain` inhabited.

## 6. Gates

`scripts/check.sh` passes at every commit; `lean/scripts/Axioms.lean` lists every headline theorem
(propext, Classical.choice, Quot.sound only); naming lint; blind review; mutation checks in a scratch worktree.

## 7. Deviations from PLAN.md 3.2

* D-2 replaced: forbid errors fail closed (user decision for this branch).
* A forbid residual that is exactly `error` is an unconditional Deny (3.2 dropped it).
* A forbid that cannot be encoded (error nodes, limits) gives Deny (3.2: fail closed with the constructor's result).
* `Consistent` is Cedar's `isValidAndConsistent = ok ()`, not bare `RequestAndEntitiesRefine`: Cedar's
  theorems require the former.
* Conditions are decoded by an abstract codec with a round-trip law instead of a Lean `Residual` JSON model.
* No theorem C-3 oracle: the oracle is the interpretation, under Kubernetes semantics.

## 8. Plan check findings

Checked against the code at 51f586e + Cedar `7d6298b` (Lean v4.36.0). `lake env lean` on scratch files only; no `lake build`.

**F-1 Cedar preservation (§0) holds, with corrections.** `Cedar.Thm.evaluatePolicies_residuals_equiv` needs exactly
`isValidAndConsistent .. = ok ()` and `isAuthorized.evaluatePolicies .. = ok rps`; axioms: propext, Classical.choice,
Quot.sound. It gives `ResidualPoliciesEquiv` (id, effect, `toOption` equal, residual on the left). The single-policy
`partial_evaluate_policy_is_sound` needs env + `InstanceOfWellFormedEnvironment` + `RequestAndEntitiesRefine`, not
`isValidAndConsistent`. Changed §0: hypotheses, orientation; the name in §2/K-1 was `ResidualPoliciesEquivalent`, the
real name is `Cedar.Thm.ResidualPoliciesEquiv`; `reauthorize_error_policies_equiv` is a set equality of erroring
ids, not a decision-level corollary (removed that claim). Cedar's `residuals_decision_agrees`, `reauthorize_is_sound`
and `isAuthorizedFromResiduals.decision` follow skip-on-error semantics and must not be reused for `full`.

**F-2 `evaluatePolicies` is all-or-nothing** (`mapM`): one policy that fails `checkEntities`/`typeOf` makes TPE fail
for every request, hence unconditional Deny everywhere (sound, fail closed, but a deployment hazard). Domain excludes
it. Added as a Rust/ops risk; no change to Lean statements.

**F-3 Sound, clause by clause, for the §3 authorizer with `plainRefinements`: all clauses hold.**
Branches: (1) TPE fails, (2) true/error forbid, deny-on-unencodable-F, over-limit with F≠∅: issued `unconditional deny`;
`allowSound*` vacuous (refinement set is `{unconditional deny}`), `denyFaithful` trivial. (3) all forbids false + true
permit: issued Allow; `denyFaithful` needs `full ≠ deny`, which follows from "no forbid true or error" via Equiv.
(4) map, or `unconditional noOpinion` (F=∅ and over limit / all permits dropped): `full ≠ deny` because every forbid is
false when F=∅. Map case uses `m.evaluate f ≤ full` (dropped permits only lose Allow) for `allowSound*` and
`m.evaluate f = deny ↔ full = deny` for `denyFaithful` (all F encoded, round trip `decode_encode`).
`issuedGood`, `refinementsGood`: need `good_ofConditionsMap` (missing, 3 lines: split on `wellFormed`, use
`good_unconditional`/`good_conditionsMap`). `authorizeNotMorePermissive`: `authorize := foldDown`, `Nat.le_refl`.
`interpretationNone`: by the classical `if`.

**F-4 Lawful**: `authorizeFoldDown` rfl; `exactUnconditional`/`exactEvaluate`/`fullPossible` need
`m.evaluate f = full a d` on Domain (all F and A encode, within limit) and exactness of branches (2),(3). All hold.
`lawful_of_plain` cannot be used (its premises `unconditional → full` and `map → full = m.evaluate f` are for every
consistent request, false for fail-closed branches): the plan was right. Missing from §3: `interpretation d = some
(conditionOutcomeFn d)` must be what `evaluateConditions` folds with, otherwise `exactEvaluate` fails; stated now.

**F-5 `Guarded`** holds for any input, not only issued ones: map: `evaluate_mem_possibleDecisions`; non-map:
`failureDecision` (+`good_failureDecision`, `failureDecision_ne_allow`). K-9 wording was wrong (fixed).

**F-6 `plain_partialEvaluationSafe` premises** are met: never `.union`; `interpretation = some` on issued maps;
`AgreesWithInterpretation selfEvaluate` because `conditionOf` sets `evaluate := none` (`selfEvaluate = .unevaluatable`,
left disjunct of `AgreesOn`); needs lemma that every condition of the issued map is a `conditionOf`.

**F-7 Residual classification.** `Residual.evaluate (.val v _) = .ok v`, `(.error _) = .error .extensionError`
(by `simp [Residual.evaluate]`, not by `rfl`). Names: `Cedar.Spec.Residual.isTrue/isFalse/isError`,
`Cedar.TPE.ResidualPolicy.satisfied/hasError/isFalse/isResidual`. `isError` is exactly the `.error` constructor; an
erroring residual that is not syntactically `.error` is `isResidual`, handled by the undecided path. Cedar has
`isError_evaluate_err`; `isTrue`/`isFalse` evaluation lemmas must be written.

**F-8 Reusable lemma names (K8sAuthz/Proofs, all `K8sAuthz.` namespace unless noted):**
`ConditionsMap.evaluate_mem_possibleDecisions`, `ConditionsMap.refines_refl`, `ConditionsMap.evaluate_of_not_wellFormed`,
top-level list lemmas `any_congr_filter`, `any_false_of`, `any_true_of`, `any_or`, `all_false_of_any`, `ne_nil_of_any`;
`ConditionsAwareDecision.good_unconditional`, `good_conditionsMap`, `good_failureDecision`,
`failureDecision_ne_allow`, `possibleDecisions_unconditional_has`; `plain_partialEvaluationSafe`,
`partialEvaluation_exact`, `partialEvaluation_allowSound`, `conditionsMap_means_fold`, `lawful_of_issued_only`,
`union_sound`, `union_lawful`, `unionOfPlain_partialEvaluationSafe`; `Decision` lemmas `has_singleton`. Not reusable:
`lawful_of_plain`, `guard_*` (not needed). Cedar: `Cedar.Thm.to_option_left_ok/right_ok/left_err/right_err`,
`to_option_some/none`, `isError_evaluate_err`, `List.forall₂_implies_all_left/right`,
`no_satisfied_effect_if_empty_satisfied_and_residual_policies`, `satisfied_effect_if_non_empty_satisfied_policies`
(use `HasSatisfiedEffect` for the satisfied-forbid/permit side; errors need the `Forall₂` directly).

**F-9 `conditionLimit` is sound**: the fallback is Deny iff F≠∅ else NoOpinion, and `full = deny` is impossible when
F=∅ (F-3). Domain requires `≤ limit`. Not modelled: Go's per-condition size limits and condition-id uniqueness
(Go may key conditions by id; `conditionId` must be injective on policy ids, so Rust must require `PolicyIdsUnique`
or reject). Lean `ConditionsMap` is lists, so this is outside the Lean claim: named as a trusted point in the codec.

**F-10 Vacuity.** `Domain` and `Consistent` are inhabitable only if a concrete `EntityBuilder` and `ResidualCodec`
exist; `ResidualCodec.decode_encode` is an assumption on a structure field, so Examples must supply an instance
(table codec; `ResidualPolicy` has no `DecidableEq`, compare `id`, `effect` and `residual` (`DecidableEq Residual`
exists)). `Sound` is vacuous where `Consistent` is empty (`lawful_of_empty_consistent`), hence the non-vacuity
example for `Consistent` is part of the claim. Examples must show an issued `.conditionsMap` with Deny and Allow
conditions, because that is where `interpretation = some`.

**F-11 Name clash**: `Cedar.Spec.Decision` (allow/deny) vs `K8sAuthz.Decision` (allow/deny/noOpinion). Adapter exposes
`Cedar.Spec.Decision` under another name; K-2 states the relation through an explicit map.

**F-12 Examples cost (largest risk).** `rfl`, `decide`, `decide +kernel` fail on `Residual.evaluate` (well-founded
recursion). `isValidAndConsistent`, `evaluatePolicy` (`typeOf`) are unlikely to reduce either; proofs go through
`simp` with equation lemmas. Unverified whether that scales to a schema with a record attribute and an undecided
residual. Plan: spike one policy first; fallback: Examples for `Consistent`/TPE success stated with the concrete
run as a `#guard` check plus hypotheses (named, not axioms), and the K-3..K-9 theorems unaffected.

**F-13 Build wiring.** `lakefile.toml` `CedarK8s` has no `globs`, so modules not imported by `CedarK8s.lean` are not
built (K8sAuthz has `globs = ["K8sAuthz", "K8sAuthz.+"]`). Add the same to `CedarK8s`. `scripts/check.sh` line 29
already scans `lean/CedarK8s`; the Adapter-only rule is a grep for `^import Cedar.(TPE|Thm.TPE)`.

Changes made in this file: §0 (hypotheses, orientation, error corollary claim), §2 (Adapter names), §3 (classification
names, interpretation, Domain), §4 (K-6, K-7, K-9, proof-structure lemma list), §5 (codec, `rfl` caveat), this section.

## 9. Design change after the plan check (user steering, 2026-12-08)

"Use partial evaluation in conditionsAwareAuthorize, and decide based on that whether to respond with Allow, Deny,
NoOpinion or ConditionsMap. Make this function align with the interpretation of the authorizer."

Section 3's hand-written case split is replaced by the spec's own partial evaluation:

* `conditionsMapOfResiduals`: every residual policy that is not `false`: `forbid` becomes a Deny condition,
  `permit` an Allow condition (`conditionOf`, self-contained).
* `conditionsAwareAuthorize` = `limitConditions (ConditionsMap.partiallyEvaluate staticConditionResult map)`;
  `staticConditionResult` is what Cedar's partial evaluation decided (true, false, error) and `unevaluatable`
  for an open residual. Allow, Deny, NoOpinion or a smaller map are whatever the spec's partial evaluation returns.
* The interpretation `conditionOutcome` evaluates the residual a condition carries on the concrete data; a condition
  that cannot be decoded means `error` in both the interpretation and `staticConditionResult`. So an unencodable
  forbid denies and an unencodable permit never allows, without a separate branch, and the two functions agree
  (`staticConditionResult_agrees`), which is what `ConditionsMap.partiallyEvaluate_refines` needs.
* `Domain` is smaller: partial evaluation succeeds, every residual that is not `false` encodes, and the map fits
  the limit.
* The TPE-failure Deny stays (nothing is known about which forbid it hides).

## 10. After review round 2, and the next spec change (2026-12-08)

* **Codec hypothesis** (review 2, finding 1): `ResidualCodec.decode_encode` (exact equality of the decoded
  residual, which the Cedar JSON format cannot give: it carries no type annotations) is replaced by the named
  definition `CodecRoundTrip`: what is encoded decodes to a residual policy that is `SameResidualPolicy` (same id,
  effect, answer of partial evaluation, and outcome on every concrete request). The mentions of `decode_encode`
  in sections 3, 5 and 8 above are superseded by this.
* **`Sound` gets a clause `selfEvaluationAgrees`** on `2-lean-union-proofs` (10d4800, read-only for this branch;
  `docs/reviews/lean-spec-update/SPEC_CHANGES.md` there). The Cedar authorizer satisfies it with what it has: no
  condition it issues carries an evaluate function. Proved already on this branch as the statement
  `CedarSelfEvaluationAgrees` (`cedar_selfEvaluationAgrees`, from `issued_condition_evaluate_none`). At the rebase
  onto that branch: add `cedar_selfEvaluationAgrees configuration` as the fifth component of the anonymous
  constructor in `cedarAuthorizer_sound`. `lawful_of_plain` is not used here, so its new premise changes nothing.
  No new hypothesis is needed.

## 11. Amendment found while planning the Rust stage (2026-12-08)

Checking the Lean model against what the Rust side can do at `evaluateConditions` time showed three places
where the model, as reviewed in round 3, could not be met by any implementation, or left a Rust branch without
a Lean counterpart. All three are in `lean/CedarK8s` only.

1. **The data does not say the verb.** `AuthorizationConditionsReview` carries the admission operation, not the
   verb, so the concrete request of `toConcrete d` cannot have the action of the attributes. With `Consistent`
   defined as Cedar's `isValidAndConsistent` on that request, which compares the actions, `Consistent` would be
   false on every real request and the theorems vacuous in deployment. Now: `toConcrete` returns a request with
   a **placeholder action**; `Consistent` and `full` put the action of the attributes back
   (`Adapter.withAction`); conditions are evaluated with the placeholder. The bridge is proved, not assumed:
   `Adapter.mentionsAction` (a residual reads the action), `Adapter.evaluate_withAction` (one that does not
   evaluates the same under every action), `encodeResidualPolicy` (a residual policy that reads the action is not
   encodable), statement `ConditionOutcomeIndependentOfAction`. Cedar's partial evaluation substitutes the action
   into every policy, so its residuals do not read it; that is checked by evaluation in `Examples/EndToEnd.lean`
   and enforced by `encodeResidualPolicy` either way. This is PLAN.md D-13, restated.
2. **Out of scope.** `toPartial : Attributes → Option _`. `none` is a request the schema does not describe (a
   read, a resource it does not have): the authorizer has no opinion (`OutOfScopeIsNoOpinion`), `Consistent` is
   false and the theorems say nothing about it. Without this the Rust authorizer would have to answer Deny for
   every resource outside its schema.
3. **Data that cannot be built.** `toConcrete : ConditionsData → Option _`. `none` makes every condition an error,
   so every decision evaluates to its failure decision (`UnbuildableDataFailsClosed`).

`Domain` now also says the request is in scope. Statements: 22 (three new). The proofs thread the builder's
answers through (`builder_of_consistent`); `full_eq_fullOfResiduals` is unchanged in substance.

## 12. Rebased onto `2-lean-union-proofs` (0c50abd, 2026-12-08)

`Sound` has the clause `selfEvaluationAgrees`; `cedarAuthorizer_sound` gives it `cedar_selfEvaluationAgrees`, as
planned in section 10. No other change was needed. `scripts/check.sh` PASS: environment audit 2183 declarations in
39 modules, 54 spec statements, 0 violations; 22 CedarK8s statements, 88 evaluated checks, 0 `sorry`.

Then onto `d7ab7e4` (the next tip of that branch: residual, error-count, `buildUnion` and enforcement statements,
mirror audit). No change to `lean/CedarK8s` was needed. `scripts/check.sh` PASS: environment audit 2279
declarations in 39 modules of K8sAuthz and CedarK8s and 2357 in 21 mirror modules, 61 spec statements, 0
violations; 22 CedarK8s statements, 88 evaluated checks, 0 `sorry`.

Then onto `7f5df1a` (stricter check: metaprogramming and kernel options rejected by text, kernel replay, `sorry`
warnings). No change to `lean/CedarK8s` was needed. `scripts/check.sh` PASS: environment audit 2305 declarations in
40 modules of K8sAuthz and CedarK8s and 2357 in 21 mirror modules, 61 spec statements, 0 violations; kernel replay
4662 declarations of 55 modules, 0 metaprograms; 22 CedarK8s statements, 88 evaluated checks, 0 `sorry`.
