# Blind review: Rust port (`crates/core`, branch `5-rust-backport`, HEAD 5e06000) against the Lean specification

Reviewer scratch copy: `/local/home/luxask/code/wt/kca-rust-review-1` (removed after the review). Lean was read, not run.

## Verdict

The Rust authorizer is the Lean authorizer, branch by branch, in every definition on the list. I found no input on which it
is more permissive than `fullDecision`, and no input on which `fullDecision = Deny` is not a Deny. The tests run (54 tests,
none ignored), compare against Lean-computed vectors, and fail when I mutate the code.

One ACTIONABLE finding sits in the trusted gap (`kubernetes.rs` / `object_converter.rs`): a schema whose resource shape contains
any type the converter cannot resolve silently removes `resource.request` / `resource.stored` from BOTH phases. Forbid policies on
the object are then never effective, the Lean hypothesis `Consistent` still holds, and no test notices (finding A1).

## ACTIONABLE findings

### A1. Unresolvable attribute type in a resource shape silently drops `request`/`stored`: forbids on the object are lost

Evidence:

* `crates/core/src/object_converter.rs:61-99` `SchemaTypes::resolve` returns `Err` for any type other than String, Long, Bool,
  Set, Record and common types (an entity-typed attribute gives "cannot resolve type", an extension type such as `ipaddr` gives
  "unsupported schema type"). `resolve` of a Record fails as a whole if one attribute fails (`?` on each attribute), including
  nested attributes inside `request`.
* `entity_shape` (l.101) fails, then `attribute_type` (l.111-112) does `self.entity_shape(entity_type).ok()?`, which turns the
  failure into `None`.
* `kubernetes.rs:149` `declares()` is `attribute_type(..).is_some()`, so `build_partial` omits the `request` / `stored` markers
  (kubernetes.rs:172-177). `build_concrete` does `let Some(schema_type) = ... else { continue }` (kubernetes.rs:219), so the
  object is omitted in the data as well. The two phases agree with each other (both "absent"), so Cedar's TPE prunes
  `resource has request && ...` to `false` at authorization time and the forbid never reaches the map.
* `KubernetesEntityBuilder::new` (kubernetes.rs:134) only parses the schema; it does not check that every configured
  `ResourceType` resolves. PLAN.md D-12 says "a load-time check rejects schemas with entity-typed attributes reachable ..."; no
  such check exists in `crates/core`.

Why it matters: this is a forbid that is lost without any error, in the direction the task forbids. Lean's theorems cannot see
it, because `Consistent` is about partial vs concrete and both are wrong the same way.

Reproduction (test added in the scratch copy to `crates/core/tests/kubernetes_shapes.rs`; schema = the fixture schema with one
extra attribute on `core::ConfigMap`, policies = the fixture policies, request = shape `create-cm-owner` with the finalizer
`example.com/protected` and an `owner` label, user is not in `system:masters`, so the fixture policy `finalizer` must Deny):

```rust
for extra in ["owner?: k8s::User,", "addr?: ipaddr,", ""] {
    let schema = SCHEMA.replace("apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String,\n    request?: ConfigMapObj",
        &format!("{extra} apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String,\n    request?: ConfigMapObj"));
    // configuration = fixture policies + Schema::parse(&schema) + KubernetesEntityBuilder::new(&schema, resource_types())
    // data.object["metadata"]["finalizers"] = ["example.com/protected"]; labels.owner = user
    println!("extra={extra:?}: decision={:?} full={:?}", effective(..), configuration.full(..));
}
```

Output:

```
extra="owner?: k8s::User,": decision=NoOpinion full=NoOpinion
extra="addr?: ipaddr,":     decision=NoOpinion full=NoOpinion
extra="":                   decision=Deny      full=Deny
```

Fix: make the failure loud. In `KubernetesEntityBuilder::new`, for every `ResourceType` call `schema_types.entity_shape(&entity_type)`
and return `Err` if it fails (and if `request`/`stored` are declared, that their types resolve). Independently, in
`build_partial` / `build_concrete` replace `declares(..)` / `let Some(..) else { continue }` by: declared in the schema JSON but
unresolvable gives `ToPartial::Failed` / `to_concrete = None` (fail closed), not "undeclared". Add a test with the schema above
(expect `new` to return `Err`).

## Equivalence table

SAME = every branch compared, same result on every input of the shared domain. Line numbers: Lean file:line, Rust file:line.

| Definition | Lean | Rust | Branches compared | Verdict |
|---|---|---|---|---|
| `Decision` | K8sAuthz/Spec/Decision.lean:15 | decision.rs:8 | 3 constructors | SAME |
| `DecisionSet.has/singleton/union/empty` | Decision.lean:37-50 | decision.rs:24-52 | all 3 cases of `has`/`singleton`, field-wise `||`, empty. `theOnly`, `rank`, `firstNonNoOpinion` are not ported (used by the union builder only) | SAME |
| `ConditionEvaluationResult` (+`isTrue/isError/isUnevaluatable`) | Decision.lean:64-80 | decision.rs:59-76 | 4 constructors, 3 predicates | SAME |
| `BooleanOrError` (+`toConditionEvaluationResult`) | Decision.lean:85-102 | decision.rs:80-101 | 3 constructors, mapping | SAME |
| `ConditionsMap.all` | ConditionsMap.lean:45 | conditions_map.rs:161 | deny ++ noOpinion ++ allow | SAME |
| `ConditionsMap.possibleDecisions` | ConditionsMap.lean:50 | conditions_map.rs:171 | allow = allow list non-empty, deny = deny list non-empty, noOpinion = true | SAME |
| `ConditionsMap.failureDecision` | ConditionsMap.lean:54 | conditions_map.rs:180 | Deny iff deny possible | SAME |
| `ConditionsMap.wellFormed` | ConditionsMap.lean:60 | conditions_map.rs:189 | deny non-empty or allow non-empty | SAME |
| `ConditionsMap.evaluate` | ConditionsMap.lean:68 | conditions_map.rs:197 | Deny list: true or error gives Deny; NoOpinion list: true or error gives NoOpinion; Allow list: true gives Allow; else NoOpinion. Same order, `any` on each list | SAME |
| `ConditionsMap.partiallyEvaluate` | Evaluate.lean:31-54 (decision part) | conditions_map.rs:222-261 | 9-branch if-chain in the same order: deny true, deny error (both Deny), deny unevaluatable (keep unevaluatable denies + noOpinion + allow lists unfiltered, via `ofConditionsMap`), noOpinion true, noOpinion error (both NoOpinion), noOpinion unevaluatable (`[]`, kept, allow list unfiltered), allow true, allow unevaluatable (keeps unevaluatable OR error allows, `[]`, `[]`), else NoOpinion. Filter keeps list order. Error counts (`...WithErrorCount`, `evaluateErrorCount`) are not ported | SAME |
| `ConditionsAwareDecision` (3 constructors) | ConditionsAwareDecision.lean:16 | conditions_aware_decision.rs:403 | unconditional / map / union | SAME (union kept for `evaluate_conditions`/`fold_down`; `namesAreValid`, `wellFormed`, `good`, `addUntil..`, `buildUnion`, union `partiallyEvaluate` not ported, never issued) |
| `isUnconditional` | ConditionsAwareDecision.lean:35 | conditions_aware_decision.rs:414 | | SAME |
| `ofConditionsMap` | ConditionsAwareDecision.lean:41 | conditions_aware_decision.rs:420 | wellFormed: map; else unconditional NoOpinion | SAME |
| `possibleDecisions` | ConditionsAwareDecision.lean:48-57 | conditions_aware_decision.rs:430 | unconditional: singleton; map: map's; union: allow/deny of children's union, noOpinion = not any child contains unconditional Allow/Deny | SAME |
| `containsUnconditionalAllowOrDeny` | ConditionsAwareDecision.lean:59-65 | conditions_aware_decision.rs:448 | unconditional: `!= NoOpinion`; map: false; union: any child | SAME |
| `failureDecision` | ConditionsAwareDecision.lean:70 | conditions_aware_decision.rs:460 | Deny iff `possibleDecisions.deny` | SAME |
| `foldDown` | ConditionsAwareDecision.lean:75 | conditions_aware_decision.rs:470 | unconditional: itself; else failureDecision | SAME |
| `EntityBuilder` | Authorizer.lean:66 | authorizer.rs:44 (trait) + `ToPartial` authorizer.rs:35 | `Option` becomes OutOfScope / Built; Rust adds `Failed` (see Rust-only) | SAME + one extra variant that only denies |
| `residualPolicyType`, `unencodableResidualPolicyType` | Authorizer.lean:126,129 | authorizer.rs:25,29 | same strings | SAME |
| `encodeResidualPolicy` | Authorizer.lean:133 | cedar_adapter.rs:349 (`encode`) | mentionsAction: none; else codec.encode. Rust codec: JSON of the residual, none if action read, error node, text over 10240 bytes, or if decode fails/differs | SAME (plus codec rejections, see Rust-only) |
| `conditionOf` | Authorizer.lean:137 | authorizer.rs:76 | Some text: id = conditionId, type residual, condition text, description policy id; None: unencodable type, empty text, same id and description. `evaluate` field has no Rust counterpart (always none) | SAME |
| `decodeCondition` | Authorizer.lean:147 | authorizer.rs:94 | type must equal residualPolicyType, then decode; else none | SAME |
| `conditionOutcome` | Authorizer.lean:153 | authorizer.rs:106 | `toConcrete = none` or undecodable: Error; else outcome of residual evaluation. Rust takes the result of `to_concrete` once (pure) | SAME |
| `staticResult` | Authorizer.lean:161 | cedar_adapter.rs:386 (`static_result`) | Lean reads `satisfied/isFalse/hasError`; Rust reads body `Value` true/false from the JSON. `hasError` answers Error in Lean; in Rust a `hasError` residual is never encoded, so the condition decodes to none and `static_condition_result` gives Error. Same final answer for every issued condition | SAME on issued conditions (see Rust-only) |
| `staticConditionResult` | Authorizer.lean:169 | authorizer.rs:115 | decode some: staticResult; none: Error | SAME |
| `conditionsMapOfResiduals` | Authorizer.lean:176 | authorizer.rs:124 | filter `!isFalse` first, then split by effect, order of the residual list kept, noOpinion list empty | SAME |
| `limitConditions` | Authorizer.lean:184 | authorizer.rs:152 | map with `all.length <= limit` stays (non-strict, same), over: unconditional `failureDecision` of the map; non-map stays | SAME |
| `issueFromResiduals` | Authorizer.lean:192 | authorizer.rs:167 | `limit (partiallyEvaluate static)` | SAME |
| `conditionsAwareAuthorize` | Authorizer.lean:200 | authorizer.rs:174 | `toPartial = none`: NoOpinion; TPE error: Deny; ok: issueFromResiduals. Rust adds `Failed`: Deny | SAME + Failed (stricter) |
| `evaluateConditions` | Authorizer.lean:212 | authorizer.rs:195 | map: `evaluate conditionOutcome`; anything else: `failureDecision` (so an unconditional Allow gives NoOpinion in both) | SAME |
| `cedarAuthorizer.authorize` | Authorizer.lean:220 | authorizer.rs:188 | `foldDown (conditionsAwareAuthorize a)` | SAME |
| `policyOutcome` / `fullDecision` | Authorizer.lean:231,237 | authorizer.rs:136 (`full_decision`) + cedar_adapter.rs:125 (`outcomes`) | Deny if some forbid true or error; else Allow if some permit true; else NoOpinion. Rust gets outcomes from `evaluate_one_policy` instead of `Cedar.Spec.evaluate` | SAME |
| `full` | Authorizer.lean:247 | authorizer.rs:212 | built + concrete: fullDecision with the action of the attributes; else NoOpinion. Rust `Failed` also gives NoOpinion here while the authorizer Denies (stricter, fine) | SAME |
| `Consistent` (`cedarWorld`) | Authorizer.lean:114 | cedar_adapter.rs:232 (`consistent`) | both built, `isValidAndConsistent` on (concrete with action of the attributes, partial). Rust: `tpe` of an empty policy set then `reauthorize` with a request built with the attributes' action. Test-only | SAME in intent (same Cedar check); not executable against Lean here |
| `Adapter.residualPolicies` | Adapter.lean:23 | cedar_adapter.rs:264 | all policies, list order of the policies kept (Rust keeps its own id list); satisfied/false/error classified from Cedar's response sets | SAME |
| `Adapter.evaluationOutcome` | Adapter.lean:29 | cedar_adapter.rs:213 (`evaluate_one_policy`) | ok true: True; ok non-true: False; error: Error. Rust returns Error for a non-boolean body, Lean False (only reachable with hostile text; stricter for a forbid, equal for a permit) | SAME on well-typed policies |
| `Adapter.mentionsAction` | Adapter.lean:106 | cedar_adapter.rs:308 | Lean: `Var action` node anywhere; Rust: any JSON object `{"Var": "action"}` anywhere (also inside literal records, over-approximate, only fail-closed) | SAME or stricter |

## Rust-only parts (do they stay inside `ResidualCodec` / `CodecRoundTrip` / `EntityBuilder`?)

* `ToPartial::Failed` (authorizer.rs:41): Deny. Lean has no such constructor, but `toPartial` returning `none` is NoOpinion there; Deny is below NoOpinion in permissiveness, `full` stays NoOpinion, so Sound (Allow implies full Allow; full Deny implies Deny) holds. Cannot make Rust more permissive. It turns "cannot build the partial request" into Deny for every request on that resource type (availability, not safety). Non-actionable.
* JSON codec rejections (cedar_adapter.rs:349-384): `encode` returns `None` for action reads, error nodes, text over `MAXIMUM_CONDITION_BYTES` (10240), and for a text whose decode fails. `None` is allowed by `ResidualCodec.encode`; an unencodable forbid denies, an unencodable permit errors. `decode` additionally rejects the same shapes and anything that is not "scope `All` x3 + one `when`". `CodecRoundTrip` only constrains what `encode` produced: satisfied for texts of this shape. Note the in-code check `decoded.json != json` (cedar_adapter.rs:365) compares the parsed text with the JSON it was serialised from, so it is nearly a tautology (it does not compare `decoded.policy.to_json()`); the real round-trip faithfulness is therefore carried by Cedar's JSON codec, which I tested (below). Non-actionable.
* Rejection is a little wider than needed: `has_error_node` rejects ANY JSON object with a key `"error"` (cedar_adapter.rs:299), so a record literal `{"error": ...}` in a policy makes the residual unencodable (forbid: always Deny, permit: never allows), and `mentions_action` any record with key `"Var"` whose value is the string `action`. Only fail-closed; the test `{"a": resource.size, "error": 3}["a"] == 1` and `{"error": resource.size}.error == 1` came out `encodable=false`. Non-actionable.
* `MAXIMUM_CONDITION_BYTES` (10240): `text.len()` bytes, as the Kubernetes limit. Tested by `a_residual_over_the_size_of_one_condition_fails_closed`.
* `decode`'s shape check (`residual_body`, cedar_adapter.rs:320): requires effect permit/forbid, principal/action/resource `All`, exactly one `when`. It cannot make a hostile text more permissive: anything else decodes to `None`, i.e. Error (a forbid in the Deny list denies, a permit in the Allow list never allows).
* `static_result` read from JSON (cedar_adapter.rs:386): True/False only when the body is exactly `{"Value": true|false}`. I fed 17 hostile texts through `static_condition_result` and `condition_outcome` (test `hostile_texts`): `Value true` gives (True, True), `Value false` gives (False, False), extra keys in the body, extra top-level keys, two conditions, `unless`, an `action` scope, an error node all give (Error, Error); `Value: 1`, `Value: "true"`, `==`, overflow and `false && overflow` give (Unevaluatable, Error/True/Error/False). In no case does a static True/False disagree with evaluation, and Unevaluatable lets evaluation decide. A decoded policy placed in the Allow list with a forbid effect (or the reverse) is evaluated by presence in `reason()`, so effect is irrelevant (also covered by `the_list_a_condition_is_in_decides_its_effect_not_its_text`).
* `evaluate_one_policy` (cedar_adapter.rs:213): one policy alone in a `PolicySet`; Error if `diagnostics().errors()` is non-empty, else True if `reason()` is non-empty, else False. Cedar records an evaluation error of a permit and of a forbid in `diagnostics.errors()`, and a satisfied policy of either effect in `reason()` (single-policy set, so no forbid/permit interaction). I did not find a case in which Cedar hides the error. Verified for both effects by `evaluation_outcome_tells_an_error_from_false_for_both_effects` and my own `roundtrip_values_kept_in_residual`.
* JSON round-trip fidelity: tested 25 expressions x {permit, forbid} that keep literals inside the residual (extension values ip/decimal in `if` branches, entity uids with quotes and non-ASCII, sets of sets, records with unicode keys, nested records, long min/max, `like` with an escaped `*`, 4-byte emoji, NUL, DEL/TAB/CR, `is`, `in`, `has` on attribute): each was encodable and matched `full` on all 8 consistent data points (`differs=0`, no MORE PERMISSIVE, no LOST DENY). Two expressions (`has x` on a record literal, `.a.b.contains(2)` on a nested if) are ill-typed by Cedar's validator, so TPE fails and the authorizer Denies, as in Lean.

## Counterexample hunt (what I tried, results)

1. `hunt` (scratch test `crates/core/tests/review_hunt.rs`, seeds 11-14, 400 cases each, linear congruential generator): 40 atoms (the 10 of `differential.rs` plus `like`, `has`, `is`, `in`, sets, records, ip/decimal, entity literals, odd strings), depth 2, policy scopes `principal`, `principal is User`, `principal == User::"alice"`, `resource is Secret`, actions `action`, `== create`, `in [create, update]`. Checks: Allow implies `full` Allow, `full` Deny implies Deny, exact on the domain. Output: 0 violations. Counts: full Allow 180, full Deny 717, full NoOpinion 401, in domain 1096, off domain 202 (60 differ, all stricter), 340 issued maps, 302 skipped as inconsistent (empty namespace data).
2. Hostile condition texts (above): no disagreement between `static_condition_result` and `condition_outcome`.
3. Round-trip of kept literals (above): no disagreement.
4. Action entity literals inside a residual evaluated at condition time with the placeholder action: a forbid `(if resource has stored then action else k8s::Action::"create") in k8s::Action::"update"` on `patch` (residual keeps `k8s::Action::"patch"` as a literal): `decision=Deny full=Deny` for `update` and `patch`; the concrete entity store has the schema's action hierarchy.
5. Mutation tests (kept out of the tree): 7 mutations of `conditions_map.rs`, `conditions_aware_decision.rs`, `authorizer.rs`. Result: allow-effect `|| is_error` dropped, `<=` to `<` in the limit, no `is_false` filter, deny-error branch removed, `failure_decision` Deny to NoOpinion, `evaluate` ignoring errors, `to_concrete = None` as False: each makes `lean_vectors` FAIL (and mostly `fail_closed`/`differential` as well). The vectors catch what the unit tests catch and more.
6. Trusted-gap hunt: A1 above (found); the others below came out clean.

## Tests

`cargo test -p kca-core` (log in the scratch copy, foreground), counts per binary:

| Binary | Tests | Time |
|---|---|---|
| unit tests `src/lib.rs` | 31 passed | 0.14s |
| `tests/differential.rs` | 1 passed (2000 generated cases) | 36.2s (debug) |
| `tests/fail_closed.rs` | 15 passed | 0.5s |
| `tests/kubernetes_shapes.rs` | 4 passed | 0.9s |
| `tests/lean_vectors.rs` | 3 passed (432 issued, 1296 evaluated, 2205 map vectors) | 8.7s |
| doc tests | 0 | |

Total 54 passed, 0 failed, 0 ignored.

* Non-vacuous: `lean_vectors.rs` asserts exact vector counts (432 / 1296 / 2205), compares kind and Deny/Allow policy ids for issued decisions, `evaluated` and `full` per grid pair, and `consistent` against Lean's `consistent`. The grid is the Lean fixture (toy schema, 5 policies, plus an ill-typed one, limits 128/3/2/1/0). The map vectors enumerate every assignment up to 2/1/2 conditions. Mutations show they fail when the authorizer is wrong (item 5 above). `scripts/check.sh:164-171` regenerates the vectors with `lake` and `cmp`s them to the committed file, and fails on 0 vectors / 0 Rust tests (`:23`). I could not run `lake`, so I did not re-derive `vectors.json` from Lean.
* Limit: Lean's vectors use the table codec (`tableCodec`), so they never exercise the Rust JSON codec. The JSON codec is exercised by `differential.rs` against Rust's `full` (the original policies through Cedar), and by my hunts. The expression grammar of `differential.rs` has no `like`/`has`/`is`/`in`/sets/records/extensions/entity literals, so round-trip fidelity is only covered for booleans and arithmetic there; the cedar_adapter unit tests cover a few more. Non-actionable (my hunts found nothing), but a richer atom list in `differential.rs` would pin it.
* Vacuity guards in `differential.rs` are meaningful (in domain >= 1000, off domain >= 20, stricter than full >= 5, every issued kind and every full decision >= 100, evaluated maps of each decision >= 20, "a policy errors on the data" >= 100). The total `in the domain + off the domain == 2000` pins the case count.
* Seeds are fixed: LCG with seeds `[1, 2, 3, 5681]` (`differential.rs:189`); no `rand`, no clock; the other tests use no randomness.
* `fail_closed.rs` covers the requirement: forbid true at authorization time (l.44), forbid errors at authorization time (l.27), forbid errors at condition time (l.54), erroring permit never allows and takes nothing from a true permit (l.68), forbid or permit unencodable by error node (l.88) and by size (l.126), condition limit (l.160), failure of partial evaluation (l.183), builder out of scope / failed (l.240), data that cannot be built (l.265), non-map decision (l.278), condition of another type / bad text / type-swapped list (l.296, l.334), conditions evaluated without the verb (l.353).
* `cedar_policy` appears in `crates/core` only in `src/cedar_adapter.rs` (grep over `crates/core`; `scripts/check.sh:71` enforces it).

## The trusted gap (`kubernetes.rs`, `object_converter.rs`) against PLAN.md 1.3

Matches the PLAN table for attributes: `name` unknown for create without subresource and for deletecollection, value otherwise (kubernetes.rs:~160); `request` present for create/update/patch and absent for delete/deletecollection; `stored` absent for create and unknown otherwise; resource id fixed `@conditional-request`; principal id from uid or SHA-256 of the username. For data: `requestResource`/`requestSubResource`/`requestKind` are used (not the storage resource), and the create name comes from `object.metadata.name`. Verified on the 20-shape corpus: all `consistent`.

* A1 (actionable): unresolvable types silently drop `request`/`stored`.
* Real write ends as NoOpinion: any request whose (group, resource, subresource) is not in the configured `ResourceType` list, for example `update pods/status` when only `pods` is configured (asserted by `reads_and_resources_outside_the_schema_are_out_of_scope`, `subresource: "status"`). PLAN.md l.213 says subresources are writes and (resource, subresource) comes from discovery, so the list is the operator's responsibility; the Rust only provides the lookup. Non-actionable, but it is a place where a forbid on `core::Pod` does not cover `pods/status`.
* Data unbuildable: apiVersion of `object`/`oldObject` different from `requestKind`, a declared attribute of the wrong JSON type (including float for Long and a bool for String), a missing required attribute, an attribute that fails schema validation of `Entities::from_json_value`: all give `to_concrete = None`, so every condition is an Error: forbid denies, permit never allows (tests `data_that_does_not_fit_fails_closed`). Fail closed. The cost is availability if `object.apiVersion` is absent in real admission traffic.
* Inconsistency with a forbid lost: only through the schema/converter gap of A1. For known attributes the forbid is decided at authorization time from the same data, so a mismatch in a known attribute cannot hide it; for unknown attributes (`name` on create, `request`, `stored`) a mismatch makes the attribute absent, which for a forbid that needs the attribute fails to fire. Cases: `request` converted away (A1); `create` with `generateName` only gives `name` absent (correct: the name does not exist yet); `stored` present on a create (not produced by the API server).
* `principal_of` does not carry `extra`; if the schema's principal types require it, `PartialInput::new` fails and every in-scope request is Denied (`Failed`). Non-actionable.

## NON-ACTIONABLE notes

* `Failed` is Deny, `toPartial = none` is NoOpinion in Lean: documented in the code; Rust stricter.
* `conditionId` injectivity is a load-time check in Lean; Rust uses 96 bits of SHA-256 of the policy id with no collision check (authorizer.rs:69). Evaluation does not read condition ids.
* Non-boolean body of a decoded text: Lean `evaluationOutcome` says False, Rust says Error. Not reachable from encode (type-checked policies); stricter for a forbid.
* `static_condition_result` re-parses and re-decodes the JSON on every call, up to several times per condition in the `partially_evaluate` if-chain. Performance only.
* `kubernetes_shapes` / `fail_closed` use debug builds of Cedar; `differential` takes 36 s.
* Union builder, `theOnly`, error counts, `wellFormed`/`good` of decisions are not ported; the Cedar authorizer never issues a union (F-9 in the code comment). `evaluate_conditions` on a union gives its failure decision as in Lean.

ACTIONABLE FINDINGS: 1 (A1)
