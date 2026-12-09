# Blind review 2: Rust port (`crates/core`) against the Lean specification

Branch `5-rust-backport`, detached worktree at `cf03d33`. Read from code only. Scratch tests were written
in the worktree (not committed, worktree removed): `review2_namespace.rs`, `review2_roundtrip.rs`,
`review2_scope.rs`. Their results are quoted below.

## Verdict

The Rust authorizer is the Lean one. Every compared definition is SAME. The Rust-only parts (JSON codec,
`static_result` from JSON, `evaluate_one_policy`, `ToPartial::Failed`, the size limit) stay inside what
`ResidualCodec` / `CodecRoundTrip` / `EntityBuilder` allow, and each can only make the result stricter.
I found no input on which Rust is more permissive than Lean, or than `fullDecision`. I found no way, in
`kubernetes.rs` / `object_converter.rs`, for a registered resource to get a write whose phase-1 and phase-2
entities disagree such that a forbid is lost. Out-of-scope cases (below) are by design and are listed as notes.

## ACTIONABLE findings

None.

## Equivalence table

Lean paths: `K8sAuthz/Spec/*` = `lean/K8sAuthz/Spec/*`, `CA` = `lean/CedarK8s/Spec/Authorizer.lean`,
`AD` = `lean/CedarK8s/Adapter.lean`. Rust paths relative to `crates/core/src/`.

| Definition | Lean | Rust | Branches compared | Verdict |
|---|---|---|---|---|
| `Decision` | Decision.lean:21 | decision.rs:8 | allow/deny/noOpinion; `Hash` extra | SAME |
| `DecisionSet.has/singleton/union/empty` | Decision.lean:38-62 | decision.rs:24-53 | each of 3 cases; union is field-wise `or` | SAME |
| `DecisionSet.theOnly` | Decision.lean:64 | none | used only by `buildUnion`, which Rust does not port (Union never issued) | SAME (not needed) |
| `ConditionEvaluationResult` (`isTrue/isError/isUnevaluatable`) | Decision.lean:76-92 | decision.rs:59-76 | 4 variants, 3 predicates | SAME |
| `BooleanOrError` (+ `toConditionEvaluationResult`) | Decision.lean:96-112 | decision.rs:80-103 | 3 variants, map true/false/error | SAME |
| `ConditionsMap.all` | ConditionsMap.lean:54 | conditions_map.rs:33 | deny ++ noOpinion ++ allow order | SAME |
| `ConditionsMap.possibleDecisions` | ConditionsMap.lean:60 | conditions_map.rs:43 | allow = allow list non-empty, deny = deny list non-empty, noOpinion = true | SAME |
| `ConditionsMap.failureDecision` | ConditionsMap.lean:64 | conditions_map.rs:52 | deny iff deny possible | SAME |
| `ConditionsMap.wellFormed` | ConditionsMap.lean:76 | conditions_map.rs:61 | deny or allow non-empty (noOpinion list ignored) | SAME |
| `ConditionsMap.evaluate` | ConditionsMap.lean:87 | conditions_map.rs:69 | deny: true or error; noOpinion: true or error; allow: true only (error not); else NoOpinion | SAME |
| `ConditionsMap.partiallyEvaluate` | Evaluate.lean:34-52 | conditions_map.rs:94-136 | 9-way chain in the same order: deny true, deny error, deny unevaluatable (keep unevaluatable denies + noOpinion + allow lists whole, via `of_conditions_map`), noOpinion true, noOpinion error, noOpinion unevaluatable (denies dropped, keep unevaluatable, allow whole), allow true, allow unevaluatable (keep unevaluatable OR error), else NoOpinion. Allow effect: unevaluatable beats error, as in Lean (GO-1). Order inside kept lists preserved (`filter`). Error counts not ported (not an output) | SAME |
| `ConditionsAwareDecision.isUnconditional` | ConditionsAwareDecision.lean:47 | conditions_aware_decision.rs:26 | | SAME |
| `ofConditionsMap` | ConditionsAwareDecision.lean:52 | conditions_aware_decision.rs:32 | well-formed map stays, else Unconditional NoOpinion | SAME |
| `possibleDecisions` | ConditionsAwareDecision.lean:60-66 | conditions_aware_decision.rs:42 | unconditional singleton; map; union: allow/deny from children union, noOpinion = no child contains unconditional Allow/Deny | SAME |
| `containsUnconditionalAllowOrDeny` | ConditionsAwareDecision.lean:70 | conditions_aware_decision.rs:60 | 3 cases | SAME |
| `failureDecision` | ConditionsAwareDecision.lean:79 | conditions_aware_decision.rs:72 | deny iff deny possible; Unconditional(Allow) gives NoOpinion in both | SAME |
| `foldDown` | ConditionsAwareDecision.lean:84 | conditions_aware_decision.rs:82 | unconditional as is, else failureDecision | SAME |
| `EntityBuilder` | CA:66 | authorizer.rs:34-55 | `Option` becomes `OutOfScope`/`Built`; `Failed` extra (see Rust-only) | SAME + extra variant |
| `residualPolicyType`, `unencodableResidualPolicyType` | CA:126,129 | authorizer.rs:24,28 | same strings | SAME |
| `ResidualCodec.conditionId` | CA:93 (abstract) | authorizer.rs:69 | concrete (first 24 hex of SHA-256); injectivity not checked at load (note 5) | in `ResidualCodec` |
| `encodeResidualPolicy` | CA:133 | cedar_adapter.rs:349 (`encode`) | mentionsAction first, then codec; error node, size, round trip all give `None` | SAME or stricter |
| `conditionOf` | CA:137 | authorizer.rs:76 | `some` gives residual type with text; `none` gives unencodable type, empty text; id and description (policy id) in both | SAME |
| `decodeCondition` | CA:147 | authorizer.rs:94 | type check first, then codec decode; other type gives `None` (unencodable type too) | SAME |
| `conditionOutcome` | CA:153 | authorizer.rs:106 | concrete present and decodable gives outcome; any `none` gives Error | SAME |
| `staticResult` | CA:161 | cedar_adapter.rs:386 | true / false / (error impossible: no text) / unevaluatable, read from JSON `Value` | SAME for texts `encode` produced (see Rust-only) |
| `staticConditionResult` | CA:169 | authorizer.rs:115 | decodable gives `staticResult`; none gives Error | SAME |
| `conditionsMapOfResiduals` | CA:176 | authorizer.rs:124 | drop `isFalse`; forbid to Deny list, permit to Allow list, input order kept; noOpinion empty | SAME |
| `limitConditions` | CA:184 | authorizer.rs:152 | map with `all().len() <= limit` stays (`<=`), else `Unconditional(failureDecision)`; non-map untouched | SAME (mutation `<` caught by `fail_closed`) |
| `issueFromResiduals` | CA:192 | authorizer.rs:167 | `partiallyEvaluate staticConditionResult`, then limit | SAME |
| `conditionsAwareAuthorize` | CA:200 | authorizer.rs:174 | `toPartial none` gives NoOpinion; partial evaluation error gives Deny; ok gives issue. `Failed` gives Deny (extra) | SAME + stricter extra |
| `evaluateConditions` | CA:212 | authorizer.rs:195 | map folded with `conditionOutcome`; other decisions give `failureDecision`; `to_concrete` called once (pure) | SAME |
| `cedarAuthorizer.authorize` | CA:220 | authorizer.rs:188 | `foldDown` of issued | SAME |
| `policyOutcome` / `evaluationOutcome` | CA:231, AD:29 | cedar_adapter.rs:213 (`evaluate_one_policy`) | errors, then `reason`, else false; Lean: ok true, ok other = false, error | SAME for boolean policies (non-boolean cannot reach: TPE validates) |
| `fullDecision` | CA:237 | authorizer.rs:136 | forbid true or error gives Deny; else permit true gives Allow; else NoOpinion | SAME |
| `full` | CA:247 | authorizer.rs:212 | both builders succeed gives `fullDecision` with action of attributes; else NoOpinion. For `Failed` Rust gives NoOpinion where `authorize` gives Deny (Lean has no `Failed`) | SAME (+ note 6) |
| `Consistent` (`cedarWorld`) | CA:114 | cedar_adapter.rs:232 (`consistent`) | `isValidAndConsistent` with action of the attributes, via `reauthorize` with a schema-validated request; test-only. 1296 Lean vectors compare the boolean | SAME as far as observable |
| `Domain` | CA:257 | tests/differential.rs `in_domain` | same three conditions (partial evaluation ok; each non-false non-error residual encodable; limit) | SAME |

## Rust-only parts

* **`ToPartial::Failed`**: Lean has `none` or `some`. `Failed` is a request in scope that the builder could not
  express; the result is Deny. That is stricter than anything Lean allows, and it is the Lean "partial
  evaluation failed" branch. It can only add Deny. `full` returns NoOpinion for it (it is a test reference only).
* **JSON codec rejections** (`encode`, `decode`, `residual_body`): `encode` returns `None` for action
  mention, error node, text over 10240 bytes, text that does not decode to the same JSON, or a policy shape
  that is not scope-All plus one `when`. Each `None` is the unencodable condition: Error at evaluation, so a
  forbid denies and a permit never allows. Allowed by `ResidualCodec.encode : Option String`. A key named
  `error` anywhere in the JSON counts as an error node, including a record literal key: that over-denies,
  never under-denies.
* **`MAXIMUM_CONDITION_BYTES`**: inside the `Option` of `encode`; boundary 10240/10241 is tested.
* **`decode` shape check**: `decode` accepts only what `encode` produces (single `when`, All scopes, no
  action, no error node) and only Cedar-parsable policies. A text outside that shape is `None`, so Error.
  Can only turn a would-be evaluation into Error.
* **`static_result` from JSON**: reads `body.Value` as bool. It is called only by `static_condition_result`
  on conditions built in the same call chain by `condition_of`, never on wire text. For a text `encode`
  produced it gives True only for the literal `{"Value": true}` and False only for `{"Value": false}`,
  which is what `satisfied` and `isFalse` mean; everything else is Unevaluatable and goes to evaluation. A
  hostile text could only reach it through `evaluate_conditions`, which does not call it. Cannot be more
  permissive.
* **`evaluate_one_policy`**: one policy per set; `diagnostics().errors()` is checked first. Cedar's
  `Authorizer` records an evaluation error of any policy (permit or forbid) in `errors`, so an error is not
  hidden by a one-policy set (Cedar core `evaluate_policies`: `Err` pushes to errors, `Ok(true)` to the
  satisfied set). It cannot report False for an erroring policy, nor True for a non-satisfied one.
  `Request::new` with no schema means no validation, so a request build failure is Error.
* **JSON round trip**: tested on 528 (policy, data) pairs (below). `encode` also requires
  `decode(text).json == json`, and decode builds the policy with `Policy::from_json`.

## Counterexample hunt

1. **Round trip, 33 policy bodies x permit/forbid x 8 data sets** (`review2_roundtrip.rs`): entity uids (`==`,
   `in`, `is`), `ipaddr` and `decimal` extension values and methods, `has`, `like` with `*` and escapes,
   sets (`contains`, `containsAll`, `containsAny`, `isEmpty`), records, set of records, `if`, `!`, `-`,
   `+ - *` (including `i64::MAX`), unicode and escaped strings, `context has`. Compared
   `Policies::outcomes` (original policy) with `decode(encode(residual)).evaluation_outcome` on the concrete
   data. Output: `compared 528 unencodable 0`, no mismatch. Three body texts fail schema validation in TPE
   and give a TPE error (the whole request becomes Deny, same as the Lean `illTyped` vectors).
2. **Namespace create** (`review2_namespace.rs`): `POST /api/v1/namespaces` has authorization-time namespace
   empty, while the admission request has `namespace` = the name (apiserver `create.go`: `if
   len(namespace)==0 && scope.Resource == namespaceGVR { namespace = name }`). Policy
   `forbid ... when { resource has namespace && resource.namespace == "prod" }` plus a permit-all. Output:
   `consistent = true`, `authorize=Deny effective=Deny full=Deny`. The forbid is not lost, because
   `name: unknown` (create) makes the entity a partial record, so the missing `namespace` is not pruned as
   absent.
3. **Mutations** of the Rust to check test strength: Allow-effect residual `unevaluatable || error` changed to
   `unevaluatable` fails `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean`;
   limit `<=` changed to `<` fails `fail_closed::over_the_condition_limit_...`. Both restored.
4. **Scope** (`review2_scope.rs`, forbid on namespace `kube-system`, registered `configmaps` only):
   `update /configmaps/` gives Deny; `update /configmaps/status`, `patch /configmaps/finalize`, group
   `extra.io`, and resource `Configmaps` give NoOpinion. See note 1.

Not found: any input with Rust Allow while `fullDecision` is not Allow, or Rust not Deny while `fullDecision`
is Deny, on a request that is `Consistent`. Off `Consistent`, Rust is at most stricter (tested in
`differential.rs`: "off the domain, stricter than full").

## Tests

`cargo test -p kca-core` (log in the scratch copy, foreground): unit `lib.rs` 32 passed; `differential` 1
(22.9 s, 4 seeds x 500 cases); `fail_closed` 16; `kubernetes_builder` 5; `kubernetes_shapes` 5;
`lean_vectors` 3; doc-tests 0. Total 62, 0 failed.

* **Non-vacuous.** `lean_vectors` asserts equality against Lean's own output on 432 issued decisions (kind,
  Deny ids, Allow ids), 1296 (evaluated, full, consistent) triples, and 2205 `ConditionsMap` vectors
  (exhaustive over assignments; partial result and remaining ids, and `evaluate`). Exact counts are asserted
  (`assert_eq!(compared, ...)`), so a stale or truncated file fails. Mutation 3.1 above is caught there.
  For `issued`, deny and allow ids are compared separately; for the map vectors only `all()` ids are compared
  (note 4).
* **Vacuity guards** are meaningful: minimum counts per decision kind and per evaluated outcome, and
  "off the domain, stricter than full >= 5".
* **Seeds**: `differential.rs` uses one LCG with seeds `[1, 2, 3, 5681]`; no `rand`, no clock.
* **`fail_closed.rs`** covers each requirement case: forbid errors at authorization, forbid satisfied, forbid
  errors at evaluation, erroring permit never allows (and takes nothing from a true permit), error-node
  residual, oversized residual, exact size limit, over the condition limit, partial evaluation failure,
  out of scope / `Failed`, unbuildable data, non-map decision, non-residual condition, list decides effect,
  action independence, condition content.
* Only `cedar_adapter.rs` names `cedar_policy` in `crates/core` (grep). `crates/schema` uses `cedar_policy_core`
  and is not in scope.

## The trusted gap (`kubernetes.rs`, `object_converter.rs`)

Compared with PLAN.md 1.3, the table in the `kubernetes.rs` header is implemented as written
(name unknown for create without subresource and for deletecollection; `request` present for
create/update/patch and absent for delete/deletecollection; `stored` absent for create, unknown otherwise;
apiGroup, resource, subresource, namespace as values).

Checked for lost forbids and found consistent:

* Phase 2 name: create without subresource reads `object.metadata.name` (matches apiserver `create.go`, where
  the name of a create comes from the object); other operations read `AdmissionRequest.name`. `update` that
  becomes a CREATE (update-to-create) reads the object name, equal to the URL name by the apiserver's name check.
* Phase 2 namespace: `AdmissionRequest.namespace`; same string as authorization time for every namespaced
  and cluster-scoped resource; Namespace create is the one exception and is covered by the partial `name`
  marker (hunt 2).
* Principal: same `principal_of` in both phases; id is uid, else SHA-256 of the username; type by prefix.
* Unbuildable data (`apiVersion` not equal to `requestKind`, wrong JSON type, missing required attribute,
  entity does not fit the schema, resource not registered) gives `to_concrete = None`, so every condition is
  an Error: a forbid denies, a permit never allows. Unbuildable partial request gives `Failed`, so Deny.
* `object_converter`: undeclared object fields are dropped (policies cannot name them: the schema validates
  policies in TPE). Open records cannot occur (the schema JSON comes from Cedar schema syntax, which has no
  `additionalAttributes`), so no `__entity`/`__extn` smuggling from object JSON. Extension-typed and
  entity-typed attributes are rejected when the builder is created.
* Data is converted after the `apiVersion` check, so a stored or request object in another version is an
  error, not a silent mismatch.

## NON-ACTIONABLE notes

1. **Out of scope by design.** `to_partial` returns `OutOfScope` (NoOpinion) for any (group, resource,
   subresource) not listed in `resource_types`, including every unlisted subresource of a listed resource
   (`status`, `scale`, `finalize`, `ephemeralcontainers`) and any unlisted CRD, and for verbs other than the 5
   write verbs. A forbid written for `core::ConfigMap` does not cover `configmaps/status` unless that pair is
   registered with an entity type (hunt 4). That is Lean's `toPartial = none`, and the PLAN scopes the schema to
   the resources it describes. A load-time warning for subresources of registered resources, or documentation
   of it, would help operators; no code is wrong.
2. **Principal fields.** The principal carries name, groups, and the SA/node parts. `UserInfo` has no `extra`
   and `uid` is not an attribute (it only picks the entity id). A policy cannot see `extra`, and a schema that
   declares a required principal attribute the builder does not fill makes every request `Failed` (Deny),
   not a lost forbid.
3. **Optional `request`/`stored`.** PLAN requires them to be optional record attributes. `KubernetesEntityBuilder::new`
   only checks that the shape resolves; a schema that declares them required fails at request time (Deny,
   or `unknown` upgraded to present). Fail closed, but a load-time check would find it earlier.
4. **`lean_vectors` map vectors compare `all()` ids, not the three lists.** A mutation that moved kept
   conditions between lists with the same overall order would pass that one test; the unit tests in
   `conditions_map.rs` check each list, and `issued` vectors compare deny and allow ids separately.
5. **K8s limits not modelled in Lean or Rust:** description at most 1024 bytes (the description is the
   policy id), unique condition ids (24 hex digits of SHA-256, no load-time injectivity check), total
   bytes. A policy id over 1024 bytes would make the map invalid on the Kubernetes side. A load-time check of
   policy ids belongs to the webhook crate.
6. **`full` for `Failed`** is NoOpinion while `authorize` is Deny. `full` is a test reference and `Failed` has
   no Lean counterpart; the authorizer side is the stricter one.
7. **One ill-typed policy denies every in-scope write** (TPE validates the whole set and fails). Same as the
   Lean `illTyped` vectors. Availability, not safety.
8. **Unencodable permit** that is true is lost (Error at evaluation). Same as Lean; stricter than `full`.

NO ACTIONABLE FINDINGS
