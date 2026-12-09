# Blind review 3: Lean statements of the Cedar authorizer

Scope: `lean/CedarK8s/{Adapter,Spec/Authorizer,Proofs/*,Examples/*}.lean`, against `lean/K8sAuthz/Spec/*.lean`, the KEP and Cedar's TPE Lean. Judged from the code alone.

## Verdict

The development meets the stated requirements. I found no counterexample and no statement that is wrong, vacuous or misleading. Findings below are all non-actionable.

Build evidence, run in a copy of the branch:

- `cd lean && lake build` finished with "Build completed successfully (518 jobs)". The log has linter warnings only, no `declaration uses 'sorry'` and no errors.
- `lake env lean scripts/Axioms.lean`: 169 reports. Every `CedarK8s.*` and `K8sAuthz.*` report lists only subsets of `{propext, Classical.choice, Quot.sound}`. There is no `sorryAx` and no `ofReduceBool`. The two mirror axioms (`lean/mirror/cel/authorization_conditions_properties.lean:107,116`) and the mirror opaques are in the vendored Go model. None of them reaches a CedarK8s or K8sAuthz headline theorem.
- `scripts/check.sh` ended with "summary (PASS)": `sorry: 0`, "cedar statements: 19, audited: 19", Cedar import isolation OK, layout OK, 39 Rust tests passed.
- A grep over `lean/CedarK8s` and `lean/K8sAuthz` for `native_decide`, `sorry`, `axiom`, `unsafe`, `implemented_by`, `@[extern`, `csimp` and `opaque` found nothing, except the word "opaque" in a comment at `K8sAuthz/BridgePartialEvaluation.lean:265`.

## (1) Is `fullDecision` what Kubernetes semantics demand?

Yes. `Spec/Authorizer.lean:205-210`:

- It returns Deny if some `forbid` has outcome true or error.
- Otherwise it returns Allow if some `permit` is true.
- Otherwise it returns NoOpinion.

Details that hold:

- `policyOutcome` (`:199`) evaluates `Policy.toExpr`, the same expression Cedar's `satisfied` and `hasError` use. `satisfied_iff_isTrue` and `hasError_iff_isError` (`Proofs/Relation.lean:11-27`) tie the two together.
- An erroring `permit` never allows, because only `isTrue` counts for permits.
- A forbid whose scope is false does not error. This follows from Cedar's short-circuit `toExpr`.
- `full` is not Cedar's `isAuthorized`. `FullNotMorePermissiveThanIsAuthorized` (`:243`) and `FullEqIsAuthorizedWithoutErroringForbid` (`:253`) relate the two. Both are proved against Cedar's `allowed_iff_explicitly_permitted_and_not_denied` and `explicitly_forbidden_iff_satisfying_forbid` (`Proofs/Relation.lean:36-103`).
- `EndToEnd.lean` runs a policy set where Cedar says Allow on an erroring forbid and `full` says Deny, using `#guard cedarOn ⟨"default",2,true⟩ = .allow` against `fullOn … = .deny`.

## (2) Is `Domain` honest? Is `Consistent` satisfiable on real requests?

`Domain` (`:218-223`) has three conjuncts:

1. Cedar's partial evaluation succeeds.
2. Every residual that is neither `false` nor exactly `error` is encodable.
3. The map of non-false residuals fits `conditionLimit`.

`Domain` does not mention `d`.

- **Not vacuous.** `Examples/NonVacuity.lean:389` proves `domain_inhabited` in the kernel, but only for an empty policy set. The meaningful witnesses are in `Examples/EndToEnd.lean`: `inDomain` is `#guard`ed on 8 real requests (known and unknown objects, an overflowing forbid, an underflowing permit). `domain_of_inDomain` links the computed Bool to `Domain` by a kernel proof.
- **Narrowness.** What it excludes is:
  - Cedar partial-evaluation failure, for example an ill-typed policy.
  - A residual with an error node nested inside it. The codec cannot carry one (T-4).
  - Maps over the condition limit.
  
  Off the domain the authorizer is stricter, never looser. That direction is proved for every consistent request by `issued_faithful`. Nested error nodes are rare once policies are validated: strict validation rejects unguarded optional-attribute access, and what remains is overflow and `getTag` inside an unresolved branch.
- **Consistent.** `cedarWorld.Consistent` (`:93-99`) is `isValidAndConsistent … = .ok ()`. This is Cedar's checked relation, and it implies `RequestAndEntitiesRefine`.
- **Evidence for satisfiability.** `EndToEnd.lean` has `#guard consistent …` on 8 consistent pairs and 2 inconsistent pairs. It also has `consistent_iff`, a kernel proof that the computed Bool equals `Consistent`.
- **The `#guard` caveat is stated.** The file header says "tests by evaluation, not kernel proofs" and explains why: Cedar's functions are defined by well-founded recursion. Judged against the requirement, this is honest.

## (3) Statement by statement (`Spec/Authorizer.lean`)

| Statement | Line | Verdict |
|---|---|---|
| `ConditionOfCarriesPolicy` | 230 | Says what it says. The type iff `encode.isSome`, the `unencodable` type with empty text, and `evaluate = none` (self-contained) are all stated. |
| `FullNotMorePermissiveThanIsAuthorized` | 243 | Correct. The second conjunct is stated against `satisfiedPolicies .forbid`. |
| `FullEqIsAuthorizedWithoutErroringForbid` | 253 | Correct. The hypothesis is `hasError = false` for forbids. Both iffs are stated. NoOpinion versus Cedar's deny-for-lack-of-permit follows from the two iffs. |
| `CedarAuthorizerSound` | 261 | Quantifies over all configurations, including the codec. Nothing is assumed beyond `configuration.codec.roundTrip`, which is a structure field. |
| `CedarAuthorizerLawful` | 266 | Lawful on `Domain`. |
| `CedarAuthorizerGuarded` | 272 | `Guarded` holds without the wrapper. |
| `StaticConditionResultAgrees` | 278 | A real statement. It is proved from `staticConditionResult_agreesOn`, which uses only the decoded residual's own structure (`outcome_of_satisfied`, `outcome_of_isFalse`, `outcome_of_hasError`). It does not depend on the codec law. |
| `CedarSelfEvaluationAgrees` | 284 | Holds because every issued condition has `evaluate = none` (`issued_condition_evaluate_none`). The docstring says so ("nothing that could disagree"), so it is not misleading. |
| `CedarPartialEvaluationSafe`, `…Exact`, `…AllowSound` | 288, 300, 311 | Instances of the generic K8sAuthz theorems. `Exact` needs `Consistent` and `Domain`. `AllowSound` needs only `Consistent`. |
| `ErroringForbidIsDenyAtAuthorization` | 322 | Correct for a TPE-`error` or TPE-`true` forbid, whatever else is undecided and whatever the codec does. The proof routes through `staticConditionResult_conditionOf` (an unencodable condition is static `error`). |
| `ErroringDenyConditionIsDenyAtEvaluation` | 332 | About Deny *conditions* of any map, not about forbid policies. The link to forbid policies is `Sound.denyFaithful` with `full`, which is Deny on an erroring forbid by definition (`:205`). Examples `evaluation_of_erroring_forbid_denies` and the `#guard evaluated … = .deny` cases cover the policy-level fact. |
| `PartialEvaluationFailureIsDeny` | 339 | By definition, as stated. |
| `CedarEnforcementForward`, `…Exact` | 348, 358 | Hypotheses are the named `ConsistencyEstablished` (`Hypotheses.lean:21`) and `Domain`. Nothing is smuggled. |
| `CedarUnionMemberIs`, `CedarUnionSound`, `CedarUnionLawful` | 377, 386, 394 | `MemberIs` is five `rfl`s. It is a definitional pin, not a theorem about behaviour, and the docstring says "is … under the given name". The two union statements apply `union_sound` and `union_lawful`. |

### Codec hypothesis (`SameResidualPolicy` at `:56`, `CodecRoundTrip` at `:65`)

**Realistic.**
- Types are not compared. `Residual.evaluate` (`TPE/Residual.lean:176`) ignores the type annotations. `satisfied`, `isFalse` and `hasError` are pattern matches that ignore them too (`Residual.isTrue`, `isFalse`, `isError`).
- A structure-preserving JSON codec therefore satisfies the law. That means one that does not constant-fold on decode, and that encodes entity, set, record and ext values as expressions that evaluate to the same bool.
- Anything it cannot carry returns `none` (error nodes, size), and then the condition is unencodable and means `error`.
- `Examples/EndToEnd.lean:108` proves the law for a table codec. `Examples/NonVacuity.lean:57` proves it for another.

**Strong enough.** The proofs use:
- Only the outcome clause (`hsame.2.2.2.2.2`) in `conditionOutcome_conditionOf` (`Proofs/Residuals.lean:57-60`).
- The three flag clauses in `staticResult_of_same`. These are needed so that `ErroringForbidIsDenyAtAuthorization` can say "unconditional".

Together these give `conditionOutcome (conditionOf r) = residualOutcome r` for every encodable `r`. That is exactly what `map_faithful` needs for Sound.

**Too strong anywhere?**
- The `id` and `effect` equalities (`:57`) are never used by a proof. They are realistic for a JSON policy, which carries both. They could be dropped, but they cost nothing and the claim is not weakened by keeping them.
- The `∀ req es` quantification is stronger than needed, which is the safe direction for the law.

**Too weak?** I tried to build a law-abiding unsound codec and could not:
- The outcome clause forces every decoded policy to evaluate to the same true, false or error as the residual on every concrete input.
- The static result of an issued condition equals `staticResult r`.
- `decodeCondition` reads only conditions of type `residualPolicyType`.
- Text collisions between two residuals would require both to have the same effect and outcome, so no unsoundness comes from them.
- Texts the authorizer did not issue are never relied on. Sound and Lawful speak only of `plainRefinements` of the issued decision. `ErroringDenyConditionIsDenyAtEvaluation` and `evaluateConditions` do not depend on the codec.

## (4) Counterexample hunt

- **Allow while `full` is not Allow.**
  - `issued_faithful` (`Proofs/Decision.lean:101`) is proved for all `Consistent a d`, with or without `Domain`. It uses `map_faithful`: a true permit under the interpretation implies a true residual, but a forbid that fires under the residual also fires in the map, because an unencodable condition is `error` (Deny fires).
  - The `Faithful` shape `v = allow → f = allow` and `f = deny → v = deny` is exactly what Sound's `allowSoundUnconditional`, `allowSoundEvaluate` and `denyFaithful` need.
  - The `limitConditions` branch is covered. `issued_faithful` proves that a refined map evaluating to Deny has a Deny condition, so `failureDecision = Deny`.
  - `refinement_cases` covers refinements of the issued map.
- **Not Deny while `full` is Deny.** The same lemma. Partial-evaluation failure gives an unconditional Deny. A non-bool value of a forbid maps to `false` in `evaluationOutcome`, the same as Cedar's `satisfied`, and a policy's `toExpr` is bool or error.
- **Off Domain.** The authorizer is stricter than `full`, never looser. Concretely, an unencodable forbid that would evaluate to false on concrete data denies (static `error`). This matches the requirement "a forbid that cannot be encoded fails closed to Deny".
- **Hostile law-abiding codec.** See (3). The codec can only choose `conditionId` and the text. Neither affects outcomes, because outcomes come from `decode (encode r)`.
- **Duplicate policy ids.**
  - Cedar's `evaluatePolicies` is a `mapM` over the list, and `ResidualPoliciesEquiv` is a `Forall₂` pairing, so duplicates do not disturb `full_eq_fullOfResiduals`.
  - `conditionOutcome` is keyed by the whole `Condition`, not by id.
  - Real constraint: the KEP (`kep.md:515, 1414`) requires unique condition ids across the map, and the Go constructor fails closed (Deny if any Deny condition, else NoOpinion) on a duplicate.
  - The Lean spec does not model id validation (`ConditionsMap.wellFormed` says so). In the model a duplicate is accepted and exact. In the real system a duplicate fails closed, which is stricter. A forbid that fires always has a Deny condition, so Deny is preserved.
  - Cedar's `PolicySet` cannot hold duplicate ids anyway. The `conditionId` injectivity note at `:76` is a load-time check, not a hypothesis of any theorem.
  - This is a modelling gap in the shared spec, not an error in the Cedar development.
- **Off `Consistent`.** Nothing is claimed, as in the spec. `full` is defined through `builder.toConcrete d`. `ConsistencyEstablished` states consistency only, so correspondence of `toConcrete d` with the real request is the trusted gap named in the `EntityBuilder` docstring (`:36-45`).

## (5) `conditionsAwareAuthorize` and partial evaluation

`conditionsAwareAuthorize` (`:170`) calls `issueFromResiduals` (`:163`). That function applies `ConditionsMap.partiallyEvaluate (staticConditionResult configuration)` to `conditionsMapOfResiduals`, then applies `limitConditions`. This is the spec's `ConditionsMap.partiallyEvaluate` (`K8sAuthz/Spec/Evaluate.lean:51`), not a bespoke function.

The function passed in agrees with the interpretation:

- `staticConditionResult_agreesOn` (`Proofs/Residuals.lean:132`) shows the static result is `unevaluatable` or equals the interpretation, per condition.
- `staticConditionResult_agrees` (`Proofs/Authorizer.lean`) lifts this to all issued maps. `cedarPartialEvaluationSafe` follows.
- A `satisfied` residual gives `.true`. An `isFalse` residual gives `.false`. A `hasError` residual gives `.error`. Anything else gives `.unevaluatable`.
- An undecodable or unencodable condition gives `.error` in both functions.

## (6) Anything in Proofs/ that weakens the claim?

No. Points checked:

- `Proofs/Audit.lean` pins each of the 19 statements to a proof of exactly its type. `check.sh` verifies that none is missing.
- Proofs use `Cedar.Thm.evaluatePolicies_residuals_equiv` (via `Adapter.residualPolicies_equivalent`) and the `Cedar.Thm.TPE` machinery behind it. `Adapter.lean` is the only file that imports `Cedar.TPE` and `Cedar.Thm.TPE`. `check.sh` checks this isolation.
- No proof assumes `Domain` where only `Consistent` is stated. `issued_exact` is used only for exactness clauses.
- Non-vacuity theorems exercise residual shapes through `issueFromResiduals` with a table codec. Cedar's TPE cannot be kernel-reduced on non-empty policy sets, and the file says so. `EndToEnd.lean` covers the real TPE by `#guard`.
- Kernel-proved non-vacuity: `issues_allow` (`:279`), `issues_deny_for_erroring_forbid` (`:285`), `issues_noOpinion` (`:293`), `issues_conditionsMap_that_denies` (`:305`), `issues_conditionsMap_that_allows` (`:313`), `evaluation_of_erroring_forbid_denies`, `issues_deny_for_unencodable_forbid` (`:363`), `issues_noOpinion_for_unencodable_permit` (`:368`), and `domain_inhabited` (`:389`).

## Non-actionable notes

1. **`Domain` docstring (`:213-216`).** It says "every residual policy that is still open is encodable". The formula (`:221`) requires encodability of every residual that is neither `false` nor `error`, including `satisfied` ones. This is needed (a satisfied permit that cannot be encoded would not allow). The docstring wording is loose in the safe direction. A reader should take "not false and not error".
2. **`def full` (`:212`)** has no docstring of its own. The `fullDecision` docstring above it covers it.
3. **`SameResidualPolicy` `id` and `effect` clauses** (`:57`) are unused by the proofs.
4. **`CedarUnionMemberIs`** is a set of `rfl`s. Its value is as a pin, not as a theorem about behaviour.
5. **`domain_inhabited`** is kernel-checked only for the empty policy set. Domain on real requests is established by `inDomain` plus `domain_of_inDomain`, by `#guard` evaluation.
6. **Unique condition ids** (KEP) are not modelled in the shared spec. See (4).
7. **Real JSON codec.** Whether Cedar's JSON policy format can carry `extHasAttr` and ext-function residuals with identical evaluation is a property of the Rust codec. The Lean side requires only the named law. If the codec cannot carry one, the residual is unencodable and fails closed.
8. **Warnings.** `lake build` emits 263 linter warnings (unused simp args and similar). They do not affect soundness.

NO ACTIONABLE FINDINGS
