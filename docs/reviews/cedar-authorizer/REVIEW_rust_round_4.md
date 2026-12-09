# Blind review, round 4: Rust port (`crates/core`) against Lean, mutation-focused

Branch `5-rust-backport` at 3d9c664 (scratch worktree, detached). No file other than this report was kept.

## Verdict

No code defect found. Rust matches the Lean definitions branch by branch. 72 new mutants, 3 test gaps of which two matter for a
decision (N64, N60); the third (N25) is on a path this authorizer never issues. Tests below pass on the unmutated code and kill them.

## Baseline (`cargo test -p kca-core --no-fail-fast`, 86 tests, all pass)

| binary | passed |
|---|---|
| unit (src/lib.rs) | 36 |
| differential | 1 |
| fail_closed | 16 |
| kubernetes_builder | 6 |
| kubernetes_builder_details | 19 |
| kubernetes_shapes | 5 |
| lean_vectors | 3 |
| doc-tests | 0 |

## Mutation table (72 mutants of my own; N13 is a control that is equivalent by construction)

| file | mutants | killed | survived |
|---|---|---|---|
| authorizer.rs | 13 (N01-N13) | 11 | 2 (N10, N13) |
| conditions_map.rs | 11 (N14-N24) | 10 | 1 (N22) |
| conditions_aware_decision.rs | 4 (N25-N28) | 3 | 1 (N25) |
| decision.rs | 3 (N29-N31) | 3 | 0 |
| cedar_adapter.rs | 14 (N32-N45) | 9 | 5 (N35, N39, N42, N43, N45) |
| kubernetes.rs | 21 (N46-N64, N71, N72) | 19 | 2 (N60, N64) |
| object_converter.rs | 6 (N65-N70) | 5 | 1 (N66) |

Totals: 72 run, 0 did not compile, 60 killed, 12 survived (N10 N13 N22 N25 N35 N39 N42 N43 N45 N60 N64 N66).
After the three tests below, N25, N60, N64 are killed; 9 survivors remain, all equivalent or harmless.
(N71, N72 were added in a second batch: the whole `must be optional` guard removed, and the `request` half removed; both are killed by the existing test `a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object`.)

### Mutants (all one-hunk; "killed" = at least one test fails)

Security-relevant ones, with the first killer:
* N04 limit counts only deny conditions: killed (`over_the_condition_limit_the_decision_is_the_failure_decision`).
* N05 over the limit always Deny: killed (same test, `issued_decisions_agree_with_lean`).
* N07 unbuildable data with a decodable condition gives False (lost forbid): killed (`data_that_cannot_be_built_gives_the_failure_decision`).
* N08 unencodable condition's static result True (Allow for an unencodable permit): killed (`a_condition_that_is_no_residual_policy_is_an_error_in_both_functions`).
* N12 no `limit_conditions` at all: killed. N11 unencodable type carries the residual type: killed by `a_residual_with_an_error_node_inside_fails_closed`.
* N17 Allow on an unevaluatable allow condition (more permissive): killed (builder and lean tests).
* N19 `well_formed` with `&&` (a deny-only map collapses, lost Deny): killed. N20 `possible_decisions.deny` from allow list: killed. N26 `of_conditions_map` only deny: killed. N27 failure decision Deny for allow-only: killed.
* N23 true deny condition gives NoOpinion: killed. N24 error NoOpinion condition branch removed: killed.
* N37 `static_result` open residual reads False (lost Deny): killed.
* N33/N34 `mentions_action`/`has_error_node` lose their recursion: killed (adapter unit tests).
* N32 one error in a one-policy set not seen: killed. N38 `>=` on the 10240-byte limit: killed (`the_size_limit_of_one_condition_is_exact`).
* N40, N41, N44 residual classification sets lose the forbid half: killed (`residual_policies_classifies_true_false_error_and_open`).
* Kubernetes builder tells policies: N47 create name known, N48 deletecollection name known, N49 empty name known, N50 patch has no `request`, N51 `stored` marker, N52 namespace missing, N53 subresource missing, N54 name source for create, N55 apiVersion format, N56 request/stored swapped, N57 null object not skipped, N58 deletecollection out of scope, N59 subresource ignored in type lookup, N61 groups dropped from a user, N62 node name from the username, N63 create name from the request, N46 service-account prefix: all killed (shapes, builder, details tests).
* Converter: N65, N67, N68, N69, N70 killed.

Other killed: N01, N02, N03, N06, N09, N14, N15, N16, N18, N21, N28, N29, N30, N31, N36.

## Survivors

| id | mutant | class | why |
|---|---|---|---|
| N10 | `decode_condition` matches `ends_with("residual-policy")` | harmless | the only other type with that ending is the unencodable one, whose text is `""` and does not decode; conditions come from this authorizer only |
| N13 | dead match guard `Built(_) if false` | equivalent | never true |
| N22 | allow keep also keeps `is_true` | equivalent | an Allow condition that is true is handled by the branch before |
| N35 | effect check in `residual_body` weakened | harmless | the text goes on to `Policy::from_json`, which rejects other effects; texts come from `encode` |
| N39 | round-trip equality check in `encode` removed | equivalent | `decode(to_string(v))` is `v` for serde values |
| N42 | placeholder action type `k8s::Action` | harmless | the residual cannot read the action (`mentions_action` is refused at both ends) and the request is built without a schema |
| N43 | `Policies::outcomes`: unbuildable request is False | harmless | only the reference `full`; `Request::new` with valid uids does not fail |
| N45 | `encode` without its own `mentions_action` check | equivalent | `decode` (called by the round-trip check) refuses the same text |
| N66 | open record keeps no extra attributes | harmless | Cedar schema syntax cannot declare an open record; reachable only by calling `convert_object` directly |
| N25 | union `possible_decisions` swaps `allow` and `deny` | GAP (dead path) | the existing test uses a child set symmetric in allow/deny; only `evaluate_conditions` of a Union would show it (Deny lost: Union of a Deny gives NoOpinion). Cedar never issues a Union |
| N60 | the guard checks `request` but not `stored` for optionality | GAP | see below |
| N64 | concrete resource name `to_lowercase()` | GAP | see below |

## ACTIONABLE findings (test gaps, no code change needed)

All three tests are in the scratch file `crates/core/tests/review4_gaps.rs` (copied below). They pass on the unmutated code and fail on the mutant named.

1. **N64, the name of a create is not checked for case.** A create without a subresource takes its name from `object.metadata.name`
   (`kubernetes.rs`, `build_concrete`). Names with capitals exist (RBAC role names). Lowercasing the name loses a forbid on `resource.name == "Admin"`:
   the partial stage cannot know the name, the evaluation stage sees `admin`. Killed by `the_name_of_a_create_keeps_its_case`.
2. **N60, optionality of `stored` is not tested.** A required `stored` would have the builder upgrade the marker `unknown` to `present` for a
   create, so a forbid such as `when { !(resource has stored) }` is decided false at authorization time while the concrete entity without `stored`
   cannot be built. The `request` half and the whole guard are tested (N71, N72 killed); the `stored` half alone is not. Killed by
   `a_schema_with_a_required_request_or_stored_is_rejected`.
3. **N25, union possible decisions.** Low: Cedar never issues a Union. Killed by `a_union_of_one_unconditional_child_has_that_childs_possible_decisions`.

```rust
use kca_core::authorizer::CedarConfiguration;
use kca_core::cedar_adapter::{Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo};
use serde_json::json;

fn schema(request: &str, stored: &str) -> String {   // `request`/`stored` are "?" (optional) or "" (required)
    format!(r#"
namespace k8s {{
  entity User = {{ name: String, groups: Set<String> }};
  entity ServiceAccount = {{ name: String, groups: Set<String>, namespace: String, saName: String }};
  entity Node = {{ name: String, groups: Set<String>, nodeName: String }};
  action "create", "update", "delete" appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {{}} }};
  action "patch" in ["update"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {{}} }};
  action "deletecollection" in ["delete"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {{}} }};
}}
namespace core {{
  entity ConfigMap = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request{request}: {{ x?: String }}, stored{stored}: {{ x?: String }} }};
}}
"#)
}
fn types() -> Vec<ResourceType> {
    vec![ResourceType { api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), entity_type: "core::ConfigMap".into() }]
}

#[test]
fn a_schema_with_a_required_request_or_stored_is_rejected() {
    assert!(KubernetesEntityBuilder::new(&schema("?", "?"), types()).is_ok());
    assert!(KubernetesEntityBuilder::new(&schema("", "?"), types()).is_err());
    assert!(KubernetesEntityBuilder::new(&schema("?", ""), types()).is_err());
}

#[test]
fn the_name_of_a_create_keeps_its_case() {
    let schema_text = schema("?", "?");
    let policies = [("f", r#"forbid (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has name && resource.name == "Admin" };"#)];
    let configuration = CedarConfiguration {
        schema: Schema::parse(&schema_text).unwrap(),
        policies: Policies::parse(&policies).unwrap(),
        builder: KubernetesEntityBuilder::new(&schema_text, types()).unwrap(),
        condition_limit: 128,
    };
    let alice = UserInfo { username: "alice".into(), uid: String::new(), groups: vec![] };
    let attributes = Attributes { user: alice.clone(), verb: "create".into(), api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), name: "".into(), namespace: "ns".into() };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(matches!(issued, ConditionsAwareDecision::ConditionsMap(_)));
    let conditions_data = ConditionsData {
        user_info: alice, request_kind_group: "".into(), request_kind_version: "v1".into(), request_resource_group: "".into(),
        request_resource: "configmaps".into(), request_sub_resource: "".into(), name: "".into(), namespace: "ns".into(),
        operation: "CREATE".into(), object: json!({"apiVersion": "v1", "metadata": {"name": "Admin"}}), old_object: serde_json::Value::Null,
    };
    assert_eq!(configuration.evaluate_conditions(&issued, &conditions_data), Decision::Deny);
}

#[test]
fn a_union_of_one_unconditional_child_has_that_childs_possible_decisions() {
    let allow = ConditionsAwareDecision::Union(vec![("a".into(), ConditionsAwareDecision::Unconditional(Decision::Allow))]);
    assert!(allow.possible_decisions().allow && !allow.possible_decisions().deny);
    assert_eq!(allow.failure_decision(), Decision::NoOpinion);
    let deny = ConditionsAwareDecision::Union(vec![("a".into(), ConditionsAwareDecision::Unconditional(Decision::Deny))]);
    assert!(deny.possible_decisions().deny && !deny.possible_decisions().allow);
    assert_eq!(deny.failure_decision(), Decision::Deny);
}
```

Run: unmutated, `cargo test -p kca-core --test review4_gaps`: 3 passed. With N64: `the_name_of_a_create_keeps_its_case` fails. With N60:
`a_schema_with_a_required_request_or_stored_is_rejected` fails. With N25: the union test fails.

## Lean against Rust (read of `Authorizer.lean`, `ConditionsMap.lean`, `Evaluate.lean` `partiallyEvaluateWithErrorCount`, `ConditionsAwareDecision.lean`)

No Rust branch differs.
* `ConditionsMap.{all, possibleDecisions, failureDecision, wellFormed, evaluate}`: same order (deny, no-opinion, allow), `true || error` fires for Deny and NoOpinion, only `true` allows.
* `partiallyEvaluate`: the 9-branch chain is in the same order; deny keeps only unevaluatable (and the other two lists whole), NoOpinion keeps `[]` deny, Allow keeps unevaluatable or error; the final else is NoOpinion.
* `ConditionsAwareDecision.{ofConditionsMap, possibleDecisions, containsUnconditionalAllowOrDeny, failureDecision, foldDown}`: same.
* `conditionOf`, `decodeCondition` (type check, then decode), `conditionOutcome` (`_ , _ => error`), `staticConditionResult` (none => error), `conditionsMapOfResiduals` (drop `isFalse`, forbid to deny, permit to allow, order kept), `limitConditions` (`<=` on `all.length`, failure decision of the map), `conditionsAwareAuthorize` (none => NoOpinion; failed partial evaluation => Deny), `evaluateConditions` (non-map => failure decision), `fullDecision`, `full`: same.
* Rust-only: `ToPartial::Failed` gives Deny (stricter than any Lean branch, allowed: a builder failure is Deny). `static_result` is read from the text's `Value` node; `satisfied`/`has_error` are not read by it. This agrees with Lean's `staticResult` because a satisfied residual is exactly `{"Value": true}`, a false one is filtered before encoding, an exactly-error residual has no text (decode gives none, static result is error as in Lean's `hasError`), and an open residual cannot be a bare boolean value.

## Counterexample hunt

Tried, in `tests/review4_hunt.rs` (scratch, deleted): 18 Cedar bodies (`like` with wildcards, `has`, `is`, `in`, set `contains`, record literal and lookup,
`ip` and `decimal` extension calls, `if`/`then`/`else`, overflow add and mul, context `has`, entity equality) as forbid or permit, in 4 effect pairings and 3 policy-set sizes,
over 4 namespaces, 7 sizes (including `i64::MIN` and `i64::MAX`) and both `public` values, each with attributes unknown and known:
24192 cases of `evaluate_conditions` (or `authorize` when no map is issued) against `full`. Result: 24192 equal, 0 more permissive, 0 stricter.
Also read: hostile `static_result` text (needs a `Value` node at the body, which `encode` produces only for a literal), and the order dependence of `residual_policies` (ids in policy order).
