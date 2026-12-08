# Plan, stage 5b (Rust): the Cedar authorizer in `crates/core`, mirroring `lean/CedarK8s`

Branch `5-rust-backport`, stacked on `3-lean-cedar` (6135c89). Lean is the specification: every Rust
function below names the Lean definition it mirrors, branch by branch. Not in this stage: the webhook
server, serde wire formats of SubjectAccessReview / AuthorizationConditionsReview (PLAN.md 5a/5c), read
requests, CEL, the Cedar text format, kind e2e, and the Lean parts that no Cedar authorizer reaches (F-9):
`ConditionsAwareDecision.{wellFormed, good, buildUnion, addUntilUnconditionalAllowOrDeny, partiallyEvaluate}`
of a `Union`, `Condition.selfEvaluate`/`effectiveResult`, `evaluateErrorCount`, `Refines`, `cedarUnionMember`
and `unionDomain`. The `Union` variant exists (with `possible_decisions`, `failure_decision`, `fold_down`) because
`evaluateConditions` and `foldDown` have a branch for it.

## 1. Modules (`crates/core/src`), each mirroring one Lean file

| Rust module | Lean | Contents |
|---|---|---|
| `decision.rs` | `K8sAuthz/Spec/Decision.lean` | `Decision`, `DecisionSet` (`has`, `singleton`, `union`, `empty`), `ConditionEvaluationResult`, `BooleanOrError` |
| `conditions_map.rs` | `K8sAuthz/Spec/ConditionsMap.lean`, `Spec/Evaluate.lean` (map part) | `Condition {id, type, condition, description}` (no `evaluate` field: a condition of this authorizer never carries one), `ConditionsMap`, `all`, `possible_decisions`, `failure_decision`, `well_formed`, `evaluate`, `partially_evaluate` (the spec's rule, with unevaluatable > error for Allow) |
| `conditions_aware_decision.rs` | `K8sAuthz/Spec/ConditionsAwareDecision.lean` | `ConditionsAwareDecision {Unconditional, ConditionsMap, Union}`, `is_unconditional`, `possible_decisions`, `contains_unconditional_allow_or_deny`, `failure_decision`, `fold_down`, `of_conditions_map` |
| `cedar_adapter.rs` | `CedarK8s/Adapter.lean` and the `ResidualCodec` | the only file under `crates/core` that contains the string `cedar_policy` (F-8; also in tests and comments). It names `serde_json` for policy JSON. Opaque wrappers `Schema` (`parse(cedarschema text)`), `Policies` (`parse(&[(id, text)])`: `Policy::parse(Some(PolicyId::new(id)), text)` in the given order; `PolicySet::from_str` ignores `@id`, F-5), `PartialInput`, `ConcreteInput`. The inputs are built from neutral data, not Cedar types: `PartialInput::new(&Schema, principal: Uid, action: Uid, resource: Uid, entities: serde_json::Value) -> Result<_, AdapterError>` (`PartialEntities::from_json_value`, `PartialContext::from_json_value(json!({}), ..)`, `PartialRequest::new`, F-1) and `ConcreteInput::new(&Schema, principal, resource, entities: serde_json::Value)`, with `Uid = (String, String)`. `residual_policies(&Schema, &Policies, &PartialInput) -> Result<Vec<ResidualPolicy {id, effect, class: True/False/Error/Open, json: Option<Value>}>, _>` in **input-policy order** (`PolicySet::policies()` is insertion ordered; `TpeResponse::policies()` is a `HashMap`, F-5); the class comes from `true_/false_/error_/residual_{permits,forbids}`, never from `decision()` or `reason()` (F-4). `encode` is `None` when `to_json` fails, the JSON has an `error` node anywhere, `Policy::from_json` does not accept it back, it contains `{"Var":"action"}`, or it is over 10240 bytes (F-2). `decode(text, id)`: the id is the condition's `description`, the JSON carries none. `static_result` from the decoded JSON: body `{"Value":true}` / `{"Value":false}` / else unevaluatable; an undecodable condition is `error`. `evaluation_outcome` (one residual policy on concrete data, F-6), `policy_outcome` (one original policy on a concrete request with a given action, for `full_decision`, F-7), `consistent` (`TpeResponse::reauthorize(..).is_ok()` with the real action, the counterpart of `isValidAndConsistent`, F-3), `condition_id` (sha256 of the policy id, prefixed) |
| `authorizer.rs` | `CedarK8s/Spec/Authorizer.lean` | `EntityBuilder` (trait: `Attributes`, `ConditionsData`, `to_partial -> ToPartial {OutOfScope, Built, Failed}`, `to_concrete -> Option<ConcreteInput>`), `CedarConfiguration`, `condition_of`, `decode_condition`, `condition_outcome`, `static_condition_result`, `conditions_map_of_residuals`, `limit_conditions`, `issue_from_residuals`, `conditions_aware_authorize`, `authorize`, `evaluate_conditions`, `full_decision`, `full` (reference, used by tests) |
| `kubernetes.rs` (+ `object_converter.rs`) | the `EntityBuilder` instance, PLAN.md 1.3 / 3.2 / 3.3 (trusted gap, no Lean counterpart). Names no Cedar type: it produces `serde_json::Value` entities and `Uid`s and calls `PartialInput::new` / `ConcreteInput::new` (F-8). | `Attributes`, `ConditionsData` (the fields of an AdmissionRequest the builder reads), `KubernetesEntityBuilder`: principal (D-12), verb -> action, resource entity with the reserved uid (D-11), `name` known/unknown, `request` present/absent, `stored` absent/unknown; `to_concrete` with the placeholder action (D-18), `requestKind` check, schema-directed object conversion. Ported from `spike/src/{engine,convert}.rs`. |

`ToPartial::Failed` has no constructor in Lean (`toPartial : Attributes → Option _`). It is mapped to Deny, as
a partial request that Cedar's partial evaluation rejects (`PartialEvaluationFailureIsDeny`): the builder met an
in-scope request it could not express. Concretely it is an `Err` from `PartialInput::new` (a partial entity or
request that does not fit the schema, F-1) or from `PolicySet::tpe` (a policy that does not validate against the
schema, F-4). `ConcreteInput::new` failing is `to_concrete = None` (every condition is an error).

## 2. Semantics to keep, each with a test that fails when it is broken

* a `forbid` that is true or errors when Cedar partially evaluates it: unconditional Deny;
* a Deny condition that errors in `evaluate_conditions`: Deny; an Allow condition that errors: never Allow;
* a `forbid` that cannot be encoded (error node inside, reads the action, too large): Deny;
* a `permit` that cannot be encoded: never Allow;
* over the condition limit: `failure_decision` (Deny if a Deny condition remains, else NoOpinion);
* failure of Cedar's partial evaluation, or `ToPartial::Failed`: Deny; out of scope: NoOpinion;
* data that cannot be built: `failure_decision`;
* a decision that is not a map: `failure_decision`;
* a condition of another type, or with text that does not decode: error, in `condition_outcome` and in
  `static_condition_result`;
* conditions are evaluated with the placeholder action (a `Request` built with no schema, F-6) and one
  `PolicySet` per condition (so that each condition gets its own true/false/error, whatever effect its policy
  text has);
* a residual that is open but has an `error` node inside (`public && error()`): not encodable, so a `forbid`
  denies and a `permit` never allows. Stricter than Lean's table codec, which would carry it if it were in the
  table; no Lean vector has such a policy, so it gets a test of its own (F-2);
* `TpeResponse::decision()` and `reason()` are never read: they skip an erroring `forbid` (F-4).

## 3. Agreement with Lean

* `lean/scripts/CedarVectors.lean` (run by `lake env lean --run`, after `lake build`, F-10) prints
  `conformance/cedar-authorizer/vectors.json` from the fixture of `Examples/EndToEnd.lean`: for a grid of
  attributes (verb, namespace, object known/unknown, sizes -1..2) and condition limits, the issued decision
  (kind, deny and allow policy ids); for attributes x data, `consistent`, the evaluated decision, `full`,
  Cedar's `isAuthorized`. And for the spec functions: `ConditionsMap.partiallyEvaluate` and `evaluate` on
  every map with up to two Deny, one NoOpinion and two Allow conditions and every assignment of results.
  Constraints from the Lean side (F-9, F-10): (a) Lean's codec is a table of the residuals of `tableAttributes`,
  so vectors carry `inDomain 128 a` and Rust compares issued and evaluated decisions only where it is true (off
  the domain Lean's answer is an artifact of the table: `knownObject "default" 1 true` has a true `forbid-large`
  that is not in the table); (b) vectors carry policy ids, never condition ids, types or texts (Lean's `p-<id>`
  ids and table text differ from Rust's digest and JSON); (c) id lists are in input-policy order; (d) `consistent`
  is compared with `PartialInput` + `reauthorize`; (e) print `Int64` with `.toInt`; (f) a limit other than 128
  needs `evaluateConditions (configuration n)`, since `evaluated` fixes 128.
* `scripts/check.sh` regenerates the file and fails if it differs from the committed one (added lines only).
* `crates/core/tests/lean_vectors.rs` builds the same schema, policies and builder in Rust (Cedar text
  syntax) and checks every vector; it asserts the number of vectors compared.

## 4. Other tests

* unit tests per module (spec functions against hand cases);
* `tests/fail_closed.rs`: section 2, one test per line;
* `tests/kubernetes_shapes.rs`: `conformance/shapes.json` (20 shapes, 21 admission requests) through
  `KubernetesEntityBuilder`: evaluated decision = expectation = `full`;
* `tests/differential.rs`: generated policies over the toy schema (comparisons, arithmetic that can overflow,
  `&&`, `||`, `!`), attributes and data from a fixed-seed generator (no new dependency): Sound (an Allow is an
  Allow of `full`; a Deny of `full` is a Deny) on every case, exactness on the domain; counts asserted per
  outcome so the test cannot pass vacuously.

## 5. Order of work

1. `decision.rs`, `conditions_map.rs`, `conditions_aware_decision.rs` + unit tests.
2. `cedar_adapter.rs` + `authorizer.rs` with the toy builder in tests; fail-closed tests.
3. Lean vector generator, vectors, `lean_vectors.rs`, check.sh lines.
4. `kubernetes.rs`, `object_converter.rs`, shapes test.
5. differential test.
6. blind review (equivalence with Lean, branch by branch), mutation checks, draft PR on base `3-lean-cedar`.

Dependencies of `kca-core`: `cedar-policy` (already), `serde_json` and `sha2` (both already in the lock file
through `spike`; `sha2` for the condition id of PLAN.md 3.2). Only `cedar_adapter.rs` names `cedar_policy`.

## 6. Open points for the plan check

All four were open in the first draft and are answered in section 7 (F-1 API, F-2 JSON shapes, F-6 placeholder
action, F-7 policy error vs false). The placeholder action need not be declared in the schema, so the spike's
declared `evaluate` action is not carried over.

## 7. Plan check findings

Evidence: Cedar source at `~/.cargo/git/checkouts/cedar-4eb620986d042f8b/99a88d5/` (paths relative to it) and
throwaway experiments over the toy schema and policies of `Examples/EndToEnd.lean` (policies parsed from text with
explicit ids; deleted afterwards, `git status` shows only this file).

### F-1 Public API at the pin (`cedar-policy/src/api/tpe.rs`, `cedar-policy/src/api.rs`)

```rust
PolicySet::tpe<'a>(&self, &'a PartialRequest, &'a PartialEntities, &'a Schema) -> Result<TpeResponse<'a>, tpe_err::TpeError>   // tpe.rs:874
PartialEntityUid::new(EntityTypeName, Option<EntityId>) -> Self;  PartialEntityUid::from_concrete(EntityUid) -> Self          // tpe.rs:55,63
PartialContext::from_json_value(serde_json::Value, &EntityUid /*action*/, &Schema) -> Result<_, tpe_err::JsonDeserializationError> // tpe.rs:141
PartialContext::unknown() -> Self
PartialRequest::new(PartialEntityUid, EntityUid /*action*/, PartialEntityUid, PartialContext, &Schema) -> Result<_, PartialRequestCreationError> // tpe.rs:153
PartialEntities::from_json_value(serde_json::Value, &Schema) -> Result<_, tpe_err::EntitiesError>                            // tpe.rs:503
TpeResponse::{true,false,error,residual}_{permits,forbids}(&self) -> impl Iterator<Item = &PolicyId>                          // tpe.rs:603-695
TpeResponse::get_policy(&self, &PolicyId) -> Option<Policy>          // residual of ONE id, any class, tpe.rs:798
TpeResponse::policies(&self) -> impl Iterator<Item = Policy>         // all residuals incl. true/false/error, tpe.rs:773
TpeResponse::residual_policies(&self)                                // only the open ones, tpe.rs:756
TpeResponse::reauthorize(&self, &Request, &Entities) -> Result<Response, TpeReauthorizationError>  // tpe.rs:708
Policy::to_json(&self) -> Result<serde_json::Value, PolicyToJsonError>;  Policy::from_json(Option<PolicyId>, Value) -> Result<Policy, _> // api.rs:4510 / 4394
```

* `PartialEntities::from_json_value` is in an `impl` marked `#[doc(hidden)]` (tpe.rs:475): public but undocumented,
  so it may move. Only `cedar_adapter.rs` calls it.
* Entity JSON takes the marker `{"__extn":{"fn":"partial","arg":"unknown"|"present"|"absent"}}` (tpe.rs:486-501).
  An attribute left out is unknown, not absent.
* `PartialRequest::new` rejects an action not in the schema; `PartialEntities::from_json_value` rejects an entity
  type not in the schema. Both are `Err`, the `ToPartial::Failed` cases.
* `TpeResponse` borrows request, entities and schema (`'a`); the adapter copies out owned `ResidualPolicy` values.

### F-2 JSON of a residual (`get_policy(id)` then `Policy::to_json`); scope is always `{"op":"All"}`

```json
true : {"effect":"forbid","principal":{"op":"All"},"action":{"op":"All"},"resource":{"op":"All"},"conditions":[{"kind":"when","body":{"Value":true}}]}
false: {... "conditions":[{"kind":"when","body":{"Value":false}}]}
error: {... "conditions":[{"kind":"when","body":{"error":[]}}]}
open : {... "body":{"<":{"left":{"Value":0},"right":{"*":{"left":{".":{"left":{"Value":{"__entity":{"type":"Secret","id":"@conditional-request"}}},"attr":"size"}},"right":{"Value":4611686018427387904}}}}}}
open, nested error: {... "body":{"&&":{"left":{".":{...,"attr":"public"}},"right":{"error":[]}}}}
action var (hand-written `action == Action::"create"`): "body":{"==":{"left":{"Var":"action"},"right":{"Value":{"__entity":{"type":"Action","id":"create"}}}}}
```

* The accessor class and the body shape agree in every case run. `true`, `false` and `error` are exactly the three
  bodies above (Lean `Residual.isTrue/isFalse/isError` are the same syntactic tests), so `static_result` can be
  computed from the JSON alone.
* An error residual serialises (`to_json` is `Ok`) and does not parse back: `Policy::from_json` returns `error
  deserializing a policy/template from JSON`, also for a nested `error` node. `encode` must try `from_json` (as the
  spike did) or scan for an `error` key. Expected "no" confirmed.
* True, false and open residuals parse back. The scope is unconstrained, so the placeholder action cannot fail a scope.
* A residual with `{"Var":"action"}` never came out of TPE: `action == Action::"create" && resource.public` and
  `action in [..] && ..` fold to `resource.public`, because the partial request's action is concrete.
  `mentionsAction` (JSON scan for `"Var":"action"`) is dead code on TPE output. Keep it, with a test on a
  hand-written policy.

### F-3 `Consistent` in Rust

`TpeResponse::reauthorize(&Request, &Entities)` (`cedar-policy-core/src/tpe/response.rs:344-362`) validates the
request and each entity against the schema, checks consistency with the partial entities and request, then runs the
authorizer over the residual set. Observed: consistent -> `Ok(Allow)`; other namespace -> `Err(concrete entity ...
has attribute values that do not match the partial entity)`; another verb -> `Err(partial request action ... does not
match concrete request action ...)`; placeholder action -> `Err(... not declared in the schema)`.
`Consistent` is therefore `reauthorize(request with the REAL action, es).is_ok()` (Lean: `withAction`, then
`isValidAndConsistent`), never with the placeholder. The draft had no Rust counterpart for `cedarWorld.Consistent`
or the `consistent` vector column; added to `cedar_adapter.rs` in section 1.

### F-4 TPE's own decision (do not use) and failure of TPE

* `(size 2, public true, create)`: `TpeResponse::decision() == Some(Allow)` while `forbid-large` is in
  `error_forbids()`. TPE skips an erroring forbid; the authorizer must Deny. So classify from the eight accessors.
* A policy that does not validate (`resource.missing`) makes `PolicySet::tpe` return `Err(TpeError)` ("policy failed
  to validate against the schema"): the Lean example's `policiesWithIllTyped`, Deny. The `fail_closed` test uses one
  valid and one ill-typed policy.

### F-5 Order and ids

* `TpeResponse::policies()` iterates a `HashMap` (`cedar-policy-core/src/tpe/response.rs:140,365`). Observed
  orders differ between runs. Lean's order is the input list order and vectors compare id lists.
  `PolicySet::policies()` is a `LinkedHashMap` (`cedar-policy-core/src/ast/policy_set.rs:38`), insertion ordered:
  iterate it and call `get_policy` per id. Sorting by id matches the fixture by luck only.
* `PolicySet::from_str(text)` ignores `@id("..")` (ids come out `policy0, ...`). Build with
  `Policy::parse(Some(PolicyId::new(id)), text)` + `add`, as `spike::engine::policy_set_from` does.

### F-6 A request whose action is not in the schema

* `Request::new(principal, Action::"@evaluate-conditions", resource, Context::empty(), None)` is `Ok`. With
  `Some(&schema)` it is `Err(request's action ... is not declared in the schema)`. Entities can still be built with
  `Entities::from_json_value(.., Some(&schema))`, with no action entities.
* `Authorizer::is_authorized` over a one-policy set with scope `(principal, action, resource)` and body `true`,
  `false` or `resource.size == 1`: same decision, `reason().count()` and `errors().count()` under the placeholder and
  under a second undeclared action (permit true: Allow/1/0 both; false: Deny/0/0 both).
* An original policy with scope `action == Action::"create"` gives Deny/0/0 under the placeholder. So originals are
  evaluated with the real action (`full`), residuals with the placeholder.
* The placeholder need not be declared. The spike declared `evaluate` and passed `Some(&schema)`
  (`spike/src/engine.rs`, `Engine::request`); that is not carried over.

### F-7 One policy at a time with the plain `Authorizer`

Rule over a `PolicySet` of ONE policy: `errors().next().is_some()` -> error; else `reason().next().is_some()` ->
true; else false. Checked for permit and forbid: true -> reason 1 (Allow / Deny); false -> reason 0, Deny, no error;
error -> `errors()` holds `PolicyEvaluationError { id, error: IntegerOverflow(BinaryOp(.. op: Mul ..)) }`
(`forbid-large`, size 2) or `op: Sub` (`permit-underflow`, size -1), reason empty. The effect only decides what
Allow/Deny means.
Per-original-policy outcomes (real action) give the reference `full_decision`. Rows (ns size public verb):
`default 0 true create` Allow; `default 1 true create` Deny; `default 2 true create` Deny (Cedar: Allow, skips the
erroring forbid); `default -1 false create` NoOpinion (Cedar: Deny); `default -1 true create` Allow;
`kube-system 0 true create` Deny; `default 0 false update` Allow; `default 1 true update` NoOpinion (Cedar: Deny).
All match the `fullOn`/`cedarOn` guards of `Examples/EndToEnd.lean`. Entities built with and without the schema gave
the same decisions. The same rule gives `evaluation_outcome` for a residual (one policy, one set). The whole-set
`Authorizer` cannot, since a skipped error is invisible in `decision()`.

### F-8 `scripts/check.sh` and "only `cedar_adapter.rs` names `cedar_policy`"

The check is `grep -rlE 'cedar_policy' crates/core --include='*.rs'` minus `cedar_adapter.rs`. It covers
`tests/*.rs`, doc comments and strings. It holds only if (a) `kubernetes.rs` and `object_converter.rs` build their
inputs from `serde_json::Value` and strings and call adapter constructors (`PartialInput::new`, `ConcreteInput::new`,
`Schema::parse`, `Policies::parse`, `AdapterError`, now in the table), since `PartialEntities`, `PartialRequest`,
`Request`, `Entities` are Cedar types; (b) every test under `crates/core/tests/` goes through the adapter's wrappers;
(c) no comment outside the adapter writes `cedar_policy` (`cedar-policy` with a hyphen, in `Cargo.toml`, is not
matched). The draft listed opaque wrappers but not how the builder fills them: impossible as written, possible with these constructors.

### F-9 Lean branches against the plan

* Covered 1:1: `conditionOf`, `decodeCondition`, `conditionOutcome`, `staticResult`/`staticConditionResult`,
  `conditionsMapOfResiduals` (drops `isFalse`, keeps true and error residuals), `limitConditions`,
  `issueFromResiduals`, `conditionsAwareAuthorize` (none -> NoOpinion; `.error` -> Deny), `evaluateConditions`,
  `fullDecision`/`full`, `ConditionsMap.{all, possibleDecisions, failureDecision, wellFormed, evaluate,
  partiallyEvaluate}`, `ofConditionsMap`, `foldDown`.
* Missing in the draft, now named: the two condition type constants and the text-less condition for an unencodable
  residual (`conditionOf`, second branch); `condition_id`; `encodeResidualPolicy` = `mentionsAction || codec.encode`.
* Not ported, now stated in section 1: Union builder and its partial evaluation, `wellFormed`/`good`,
  `evaluateErrorCount`, `Refines`, `selfEvaluate`/`effectiveResult`, `cedarUnionMember`, `unionDomain`.
* Rust only, no Lean counterpart: the 10240-byte limit (Lean says only "a size over the limit"), the `from_json`
  round trip, `ToPartial::Failed`, `AdapterError`.
* `lean/CedarK8s/Spec/Authorizer.lean` header says `Rust: crates/core/src/cedar.rs`; the files are `authorizer.rs`
  and `cedar_adapter.rs`. That file is on `3-lean-cedar`, not edited here.
* Lean's `tableCodec` carries only the residuals of `tableAttributes`. `inDomain 128 (knownObject ns 1 b)` is false
  for `default`, `kube-system` and `other` (a true `forbid-large` is not in the table; the issued answer is Deny
  anyway), and true for sizes -1, 0, 2. Vectors must carry `inDomain` (section 3).

### F-10 `lake env lean --run` with `import CedarK8s.Examples.EndToEnd`

Works. Tried in `kca-3-lean-cedar/lean` (built `.lake`, same commit 6135c89) with
`open CedarK8s.Examples.EndToEnd in def main : IO Unit := ..` printing `shape (issued (unknownObject "default"))`,
`repr (evaluated ..)`, `repr (fullOn ..)`. Output: `ConditionsMap(deny=[forbid-large], allow=[permit-public,
permit-underflow])`, `deny`, `deny`; 3 s. A 24-point grid over `knownObject` ran the same way.
Needs: (a) `lake build` first, so the module's `.olean` exists. This worktree has no `.lake`, and a fresh build
fetches and builds Cedar; `scripts/check.sh` already runs `lake build` first, so run the generator after it.
(b) The script under `lean/scripts/` (outside the lib roots, like `Axioms.lean`), so `lake build` does not compile it.
(c) `import Lean` for `Lean.Json`; `Decision` has no `ToString`, map it by hand. (d) Print `Int64` with `.toInt`:
interpolating it printed `-0.0001` for -1. (e) Use only computable functions (`issued`, `evaluated`, `fullOn`,
`cedarOn`, `consistent`, `inDomain`, `shape`); `cedarAuthorizer` is `noncomputable`.

## 8. As built

* Modules as in section 1. `Condition` has no `evaluate` field. `decode` accepts only the shape `encode`
  produces (any principal, action and resource; one `when`; no `error` node; no `action` variable), so a text
  that is no residual policy is `None` and the condition an error.
* `static_result` reads the JSON body (`{"Value": true}`, `{"Value": false}`, anything else is open), which is
  Lean's `staticResult` on the decoded residual; its `error` answer cannot occur, since an `error` residual has no
  text. `tests/lean_vectors.rs` shows the issued decisions equal Lean's on 432 attributes x limits x policy sets.
* One `PolicySet` per condition and per original policy (`evaluate_one_policy`): errors, then reason, else false.
* The vectors come from a configuration whose table codec carries the residuals of the whole grid
  (`vectorConfiguration`), so every grid point is in the domain as far as encoding goes and all vectors are compared.
  The Cedar `isAuthorized` column of the draft is not generated: Rust has no use for it.
* Not built: a load-time check that condition ids (24 hex digits of SHA-256) do not collide. It belongs to the
  policy store (stage 5c); `Policies::parse` already rejects duplicate policy ids.
* Not built: serde types for SubjectAccessReview and AuthorizationConditionsReview (5a/5c). The Kubernetes
  builder takes plain structs; the tests fill them from the JSON of the shape corpus.
