# Blind review of the Rust port, round 3

Branch `5-rust-backport` at `f08dab7` ("crates/core: tests for the survivors of mutation check 2"), scratch worktree
`/local/home/luxask/code/wt/kca-rust-review-3` (removed at the end). The MCP server `chorus:chorus` failed to start; it was not needed.

## Verdict

The Rust authorizer is the Lean authorizer, branch by branch, and I found no input on which it is more permissive than
`fullDecision`. The trusted gap (`kubernetes.rs`, `object_converter.rs`) has no way I could find to lose a forbid on a real
write. The review gives **no actionable finding in the code**. Mutation testing gives **test gaps** that count as actionable
under the brief: four tests are missing (T1 to T4 below) and one low-priority test (T5), each shown to pass on the unmutated code and fail on the mutant.

## ACTIONABLE findings (test gaps; the code under test is correct)

All five tests were run in the scratch worktree: they pass on the unmutated code, and each fails on the mutant named.
The mutant is "wrong, and nothing in the 80 existing tests notices".

### T1. Principal attributes of service accounts and nodes are not tested (mutants G5, G6, G8 survive)

`crates/core/src/kubernetes.rs:107-117` (`principal_of`). Dropping `groups` of a `k8s::ServiceAccount` (G5), dropping `groups`
of a `k8s::Node` (G6), or setting the `name` of a Node to the node name instead of the username (G8) is not caught. The
shape corpus and `kubernetes_builder.rs` read `namespace`/`saName`/`nodeName` and the groups of a plain `User` only. A
`forbid` on `principal.groups` of a service account would silently never apply, in both phases (both phases use the same
function, so `Consistent` cannot catch it either). Add to `crates/core/tests/kubernetes_builder.rs` (uses its `configuration`
helper; the schema there needs `core::ConfigMap` as the resource, as it has):

```rust
#[test]
fn service_account_and_node_principals_carry_groups_and_names() {
    let configuration = configuration(&[
        ("permit", r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMap);"#),
        ("forbid-sa", r#"forbid (principal is k8s::ServiceAccount, action, resource) when { principal.groups.contains("system:serviceaccounts") && principal.name == "system:serviceaccount:ns:b" };"#),
        ("forbid-node", r#"forbid (principal is k8s::Node, action, resource) when { principal.groups.contains("system:nodes") && principal.name == "system:node:n1" && principal.nodeName == "n1" };"#),
    ]);
    let sa = UserInfo { username: "system:serviceaccount:ns:b".into(), uid: "u1".into(), groups: vec!["system:serviceaccounts".into()] };
    assert_eq!(configuration.authorize(&request("update", "", "cm", sa)), Decision::Deny);
    let node = UserInfo { username: "system:node:n1".into(), uid: "u2".into(), groups: vec!["system:nodes".into()] };
    assert_eq!(configuration.authorize(&request("update", "", "cm", node)), Decision::Deny);
    let other = UserInfo { username: "system:node:n2".into(), uid: "u3".into(), groups: vec!["system:nodes".into()] };
    assert_eq!(configuration.authorize(&request("update", "", "cm", other)), Decision::Allow);
}
```

(I ran it as `service_account_and_node_principals_carry_groups_and_names` in a scratch file with an equivalent schema and
`attrs()` helper. Result: baseline ok; G5, G6, G8 each FAILED.)

### T2. The converter does not show that strings keep their exact value (mutant H9 survives)

`crates/core/src/object_converter.rs:~150`, `(Some(string), _) => Ok(Some(json!(string)))`. Replacing `string` by
`string.trim()` is not caught: no test has a string with leading or trailing space, so a forbid on an exact value could be
bypassed or tripped by padding without any test failing. Add to `kubernetes_builder_details.rs` (schema there has
`request?: { x?: String }`):

```rust
#[test]
fn strings_of_the_object_are_converted_unchanged() {
    let configuration = configuration(true, &[("p", r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMap) when { resource has request && resource.request has x && resource.request.x == " padded " };"#)]);
    let issued = configuration.conditions_aware_authorize(&request("update", "", "cm"));
    assert!(is_map(&issued));
    let mut conditions_data = data("UPDATE", "", "cm", json!({"apiVersion": "v1", "x": " padded "}));
    conditions_data.request_kind_version = "v1".into();
    assert_eq!(configuration.evaluate_conditions(&issued, &conditions_data), Decision::Allow);
}
```

(Run as a scratch test with an equivalent schema: baseline ok, H9 FAILED.)

### T3. A JSON number that is not an integer is not shown to be an error for `Long` (mutant C10 survives)

`object_converter.rs`, `SchemaType::Long => object.as_i64()...`. A mutant that falls back to `as_f64() as i64` (1.5 becomes 1)
survives; the unit tests only feed `"three"` and `true`. Add to the unit tests of `object_converter.rs` (or
`kubernetes_builder_details.rs`):

```rust
#[test]
fn a_long_from_a_float_is_an_error() {
    for value in [json!(1.5), json!(3.0), json!(1e3)] {
        assert!(convert_object(&SchemaType::Long, &value, "p", &mut vec![]).is_err(), "{value}");
    }
}
```

(Baseline ok: all three are errors. C10 FAILED.)

### T4. `SchemaTypes::resolve` is not tested for `Set` element types (mutant C11 survives)

`object_converter.rs`, the `"Set"` arm of `resolve`. A mutant that makes every set a `Set<String>` survives: the corpus schema has
no set of `Long` or of records, and the existing key/value tests build `SchemaType` by hand. The effect of the mutant is
fail-closed (valid data becomes unbuildable), so this is availability, but the translation from the schema is unchecked.

```rust
#[test]
fn set_of_long_and_set_of_records_resolve_from_the_schema() {
    let schema_json = json!({"ns": {"entityTypes": {"E": {"shape": {"type": "Record", "attributes": {
        "ports": {"type": "Set", "element": {"type": "EntityOrCommon", "name": "Long"}, "required": false},
        "labels": {"type": "Set", "element": {"type": "Record", "attributes": {
            "key": {"type": "EntityOrCommon", "name": "String"}, "value": {"type": "EntityOrCommon", "name": "String"}}}, "required": false}}}}}}});
    let types = SchemaTypes::from_schema_json(&schema_json);
    let ports = types.attribute_type("ns::E", "ports").unwrap().unwrap();
    assert_eq!(ports, SchemaType::Set(Box::new(SchemaType::Long)));
    assert_eq!(convert_object(&ports, &json!([80, 443]), "p", &mut vec![]).unwrap(), Some(json!([80, 443])));
    let labels = types.attribute_type("ns::E", "labels").unwrap().unwrap();
    assert_eq!(convert_object(&labels, &json!({"a": "b"}), "l", &mut vec![]).unwrap(), Some(json!([{"key": "a", "value": "b"}])));
}
```

(Baseline ok; C11 FAILED.)

### T5. Global-namespace schemas and `DecisionSet::union` (mutants E1, D1 survive; low)

* `object_converter.rs`, `from_schema_json`: the closure `qualified` for the empty namespace. Every test schema uses a
  namespace. A mutant that always prefixes `"::"` makes a schema without namespaces unusable (`KubernetesEntityBuilder::new`
  fails at load: fail loud, no wrong decision). Test, run on baseline and E1:

```rust
#[test]
fn schema_in_the_global_namespace_resolves() {
    let schema_json = json!({"": {"commonTypes": {"C": {"type": "Record", "attributes": {"a": {"type": "EntityOrCommon", "name": "String"}}}},
        "entityTypes": {"E": {"shape": {"type": "Record", "attributes": {"c": {"type": "EntityOrCommon", "name": "C", "required": false}}}}}}});
    let types = SchemaTypes::from_schema_json(&schema_json);
    assert!(types.entity_shape("E").is_ok());
    assert!(types.attribute_type("E", "c").unwrap().is_some());
}
```

* `decision.rs:42`, `DecisionSet::union`, field `no_opinion` `||` to `&&`: the unit test only unions Allow with Deny. The field is
  overwritten in `ConditionsAwareDecision::possible_decisions` (so no decision changes), but the public function is wrong:

```rust
#[test]
fn decision_set_union_keeps_no_opinion_of_either_side() {
    let u = DecisionSet::singleton(Decision::NoOpinion).union(&DecisionSet::singleton(Decision::Allow));
    assert!(u.has(Decision::NoOpinion) && u.has(Decision::Allow));
    assert!(DecisionSet::singleton(Decision::Allow).union(&DecisionSet::singleton(Decision::NoOpinion)).has(Decision::NoOpinion));
}
```

(Baseline ok; D1 FAILED, E1 FAILED.)

## Mutation checks

Baseline `cargo test -p kca-core` (foreground, log `/tmp/r3_base.log`): all pass; counts per binary:
unit tests (lib) 32, `differential` 1, `fail_closed` 16, `kubernetes_builder` 5, `kubernetes_builder_details` 18,
`kubernetes_shapes` 5, `lean_vectors` 3, doc-tests 0. Total 80, 0 failed.

Method: one one-hunk edit per mutant (`str.replace` after asserting exactly one occurrence), `cargo test -p kca-core
--no-fail-fast` over the lib and the six integration binaries other than `differential`, then `differential` only if nothing
failed, then `git checkout -- .`.

### Counts

| Group | Mutants | Compiled | Killed | Survived |
|---|---|---|---|---|
| Brief K1-K7, O1-O2, B1-B15 | 24 | 24 | 21 | 3 (all equivalent) |
| Own (kubernetes.rs, object_converter.rs, cedar_adapter.rs, `full`, `decision.rs`) | 89 | 89 | 69 | 20 |
| Total | 113 | 113 | 90 | 23 |

(One further own mutant, C9, did not compile and was redone as C9b, killed; A19 repeats B4 and is not counted.)
Of the 23 survivors: 12 equivalent or unreachable, 5 harmless detail (E1 and D1 get test T5), 6 GAP (G5/G6/G8 test T1; H9 T2;
C10 T3; C11 T4). One-line count: 113 mutants, 90 killed, 23 survived (12 equivalent/unreachable, 5 harmless, 6 GAP).

### Brief mutants

| Id | Change | Killed by |
|---|---|---|
| K1 | name known for create without subresource | `the_name_of_a_create_is_unknown_even_if_the_request_has_one` |
| K2 | `stored` absent for update | `an_update_has_a_stored_object`, `every_shape_is_consistent_...` |
| K3 | `request` present for delete | `a_delete_has_no_request_object`, `every_shape_...` |
| K4 | skip apiVersion check | `data_that_does_not_fit_fails_closed` |
| K5 | create name from `data.name` | `the_name_of_a_create_is_unknown_and_comes_from_the_object`, `every_shape_...` |
| K6 | reads in scope | `reads_and_resources_outside_the_schema_are_out_of_scope` |
| K7 | principal id ignores uid | `the_principal_id_is_the_uid_else_a_digest_of_the_username` |
| O1 | wrong-typed field dropped | `a_declared_field_of_the_wrong_type_is_an_error`, `data_that_does_not_fit_fails_closed` |
| O2 | missing required not an error | `a_missing_required_attribute_is_an_error_and_null_is_omitted` |
| B1 | errors not checked | 5 tests, e.g. `evaluation_outcome_tells_an_error_from_false_for_both_effects`, `a_forbid_that_errors_when_its_condition_is_evaluated_is_deny` |
| B2 | error counts True | `evaluation_outcome_tells_...`, `a_permit_that_errors_never_allows_...`, and 3 more |
| B3 | `encode` skips `has_error_node` | **survives, equivalent** (see below) |
| B4 | `encode` skips `mentions_action` | **survives, equivalent** |
| B5 | skip size check | `a_residual_over_the_size_of_one_condition_fails_closed`, `the_size_limit_of_one_condition_is_exact` |
| B6 | `decode` skips shape check | `decode_rejects_what_encode_does_not_produce`, `a_residual_policy_has_exactly_one_condition`, `a_condition_that_is_no_residual_policy_is_an_error_in_both_functions` |
| B7 | `decode` skips action/error check | `a_text_that_reads_the_action_is_not_a_residual_policy` |
| B8 | `Value true` gives Unevaluatable | 6+ tests, e.g. `encode_then_decode_gives_the_same_static_result_and_outcome`, `a_forbid_that_is_true_at_authorization_time_is_deny_...` |
| B9 | `Value false` gives True | `encode_then_decode_gives_the_same_static_result_and_outcome` |
| B10 | `has_error` always false | `residual_policies_classifies_true_false_error_and_open` |
| B11 | `satisfied` always false | `residual_policies_classifies_true_false_error_and_open` |
| B12 | ids in reverse | `residual_policies_keeps_the_order_of_the_policies` and 5 more |
| B13 | placeholder branch uses `Action::"create"` | **survives, equivalent** |
| B14 | `outcomes` uses the placeholder | `outcomes_of_the_original_policies_use_the_given_action` and 5 more |
| B15 | `consistent` always true | `consistent_holds_for_matching_data_only`, `data_that_does_not_fit_fails_closed`, `evaluated_decisions_full_and_consistent_agree_with_lean` |

### Own mutants (id: change, result)

kubernetes.rs: N1 deletecollection name known (killed, `the_name_of_a_deletecollection_...`); N2 partial drops namespace (killed,
`data_that_does_not_fit_fails_closed`); N3 concrete drops namespace (killed, shapes); N4 concrete drops subresource (killed, shapes);
N5 partial drops subresource (killed, `the_subresource_is_known_at_authorization_time`); N6 service-account split swapped (killed);
N7 nodeName = username (killed, shapes); N8 apiVersion ignores group (killed, shapes); N9 request/stored swapped (killed, 4 tests);
N10 resource type lookup ignores subresource (killed, 5 tests); N11 `request`/`stored` required check removed (killed,
`a_schema_the_converter_cannot_read_...`); N12 `patch` has no request (killed, shapes); N13 `Failed` becomes `OutOfScope` (killed,
`a_failure_of_the_kubernetes_builder_is_deny`); N14 `declares` always true (killed, 6 tests); N15 name "" inserted (killed,
`a_create_without_a_name_has_no_name_attribute`); N16 User groups empty (killed, shapes); N18 `deletecollection` not a write verb
(killed); N19 SA prefix without colon (killed); N20 node prefix without colon (killed, shapes); G1 `_ => true` name known (killed,
`an_update_without_a_name_has_an_unknown_name`); G3 name from object for subresource create (killed); G4 null object not skipped
(killed); G7 SA `name` = saName (killed, shapes); G13/G14/G15/G16 apiGroup/resource of partial and concrete emptied (all killed, shapes);
G17 unknown name replaced by "" (killed, 4 tests); G18 SA namespace/name swapped (killed). **Survivors:** G2, G5, G6, G8, E26.

object_converter.rs: C1 int-or-string removed (killed); C2 null set element dropped (killed); C4 undeclared field not recorded (killed);
C5 `required` default false (killed); C7 common type resolved in wrong namespace (killed, 5 tests); C9b common type global fallback
removed (killed); C13 all attributes optional (killed); H7 null no longer omitted (killed); H8 bool coerced (killed); H10 key/value
detection `>= 2` (killed). **Survivors:** C3, C6, C8, C10, C11, E1, E2, H9.

cedar_adapter.rs: A1 `is_false` always false (killed); A2/A16/A17 one chain dropped in `is_false`/`satisfied`/`has_error` (killed);
A3 arrays not searched for error nodes (killed); A4/A5 `mentions_action` not searching arrays/objects (killed); A7 scope check removed
(killed); A8 `when` check removed (killed); A11 `reason` check removed (killed, 6 tests); E23 `error` key not detected (killed);
E27 entities not checked against the schema (killed). **Survivors:** A6, A9, A10, A12, A14, E15.

`full` / authorizer.rs: F1 `full` gives Deny where the builder says no (killed, `evaluated_decisions_full_and_consistent_agree_with_lean`);
F2 `full` never Built (killed); F3 `full` uses another action (killed); F5 permit counts when not an error (killed); F6 forbid check
on Permit (killed); F7 `Failed` gives NoOpinion (killed). No survivors.

decision.rs: D2 `has(Deny)` reads allow; D3 singleton NoOpinion also deny; D4 `empty` has no_opinion; D5 Error maps to Unevaluatable;
D6 `is_unevaluatable` reads False; D7 `is_error` false; D8 `BooleanOrError::is_error` reads False; D9 deny `&&`; D10 singleton Allow
has no_opinion; D11 `has(NoOpinion)` false; D12 `is_true` also Error; D13 False maps to Unevaluatable: all killed. **Survivor:** D1.

### Survivors, classified

| Mutant | Classification | Reason |
|---|---|---|
| B3, B4, A19 | equivalent | `encode` calls `decode(&text)?`, and `decode` rejects an error node and a read of the action itself. Lean's `encodeResidualPolicy` has the explicit `mentionsAction` check; Rust gets it through decode. Same result. |
| B13 | equivalent | A decoded residual cannot read the action (`decode` rejects `Var action`), and TPE put the literal action in already, so every action gives the same outcome (Lean `evaluate_withAction`). |
| A6 | equivalent | `decoded.json != json`: `decode` keeps the parsed text; serde round trip of the text just produced is the same value. Defence only. |
| A9, A10, A12 | equivalent (unreachable) | `Request::new` without a schema and with empty context does not fail; the action uid was already validated in `PartialInput::new`; `PolicySet::add` into an empty set cannot clash. These branches say Error and are fail-closed. |
| A14 | equivalent | `Policy::from_json` rejects an unknown effect itself. |
| E15 | equivalent | `consistent` with `Some(schema)` vs `None`: `reauthorize` compares the request to the partial one, which was validated at construction. |
| E2 | equivalent | the fallback `common_types.get(name)` finds the same type. |
| E26 | equivalent | the reserved resource id is the same constant in both phases and policies cannot name it. |
| G2 | equivalent | the object name of an update-to-create equals the URL name (apiserver `checkName`), so reading it from the object gives the same name. |
| C3 | harmless detail | `open` records cannot come from Cedar schema text (no syntax); only hand-made JSON. |
| C6 | harmless detail | top-level `"Boolean"` spelling is not what `to_json` emits; `"Bool"` is covered. |
| C8 | harmless detail | an entity shape that is not a record cannot occur in Cedar. |
| E1, D1 | harmless detail, test T5 offered | fail-loud at load; a field that is overwritten. |
| G5, G6, G8, H9, C10, C11 | **GAP**, tests T1 to T4 | |

## Counterexample hunt

Tests run in the scratch worktree (files `crates/core/tests/hunt_round3.rs` and `hunt_static.rs`, deleted with the worktree).

1. **Create of a Namespace.** In current Kubernetes the admission request of `POST /api/v1/namespaces` has `namespace` = the
   object name (apiserver `handlers/create.go`: `if len(namespace) == 0 && scope.Resource == namespaceGVR { namespace = name }`),
   while the SubjectAccessReview has namespace "". I built a schema with `core::Namespace`, policies `permit create` and `forbid
   when { resource has namespace && resource.namespace == "kube-system" }`, attributes with namespace "", data with namespace
   `kube-system`. Result: issued a `ConditionsMap` (the forbid stays open, because an optional entity attribute that the partial
   entity omits is unknown, not absent), `consistent: true`, `full: Deny`, effective decision after `evaluate_conditions`: Deny.
   No loss. (Only the explicit `absent` markers, which the builder sets for `request`/`stored` only, prune.)
2. **Hostile condition texts for `static_result`** (20 combinations: permit and forbid, bodies `{"Value":true}`, `{"Value":false}`,
   `Value` plus a second key, nested `!`, `Value` 1 and `"true"`, `&&` of true and false, a bare `Var`). Two-key bodies are
   rejected by `decode` (Cedar's JSON parser refuses them); non-boolean `Value` gives Unevaluatable and then Error at
   evaluation (Cedar reports a type error). In no case does `static_result` say True or False while the evaluation differs.
3. **`static_result` against Cedar's own classification.** 18 policy forms (`when {true}`, `unless {false}`, empty scope, scope on
   another action, `is`, `1 == 1`, open on unknown `size`) on a request with known and unknown object, each residual through
   `encode`, `decode`, `static_result`: True exactly when Cedar says satisfied, False exactly when false, Unevaluatable otherwise.
   36 rows, no difference.
4. **Float to `Long`**: `1.5`, `3.0`, `1e3` all errors (so only T3's mutant is wrong).
5. **`ToPartial::Failed`.** A verb in `WRITE_VERBS` that the schema has no action for gives Deny at authorization and
   NoOpinion in `full` (Lean has no `Failed`). That is stricter than `full`, outside `Consistent`; no Allow can come from it.

Nothing found in which Rust allows where `fullDecision` does not, or fails to deny where it denies.

## Equivalence table (Lean to Rust)

Earlier rounds covered this; each row was re-read this round. SAME unless stated.

| Lean | Rust | Branches compared | Verdict |
|---|---|---|---|
| `Decision`, `rank`, `firstNonNoOpinion` (`Decision.lean`) | `decision.rs:6` | three constructors; `rank`/`firstNonNoOpinion` are not used by the authorizer and not ported | SAME |
| `DecisionSet.{has,singleton,union,empty}` (`Decision.lean:37-50`) | `decision.rs:24,33,42,51` | all arms, field order allow/deny/noOpinion; `theOnly` not ported (union builder not ported) | SAME |
| `ConditionEvaluationResult`, `isTrue/isError/isUnevaluatable` (`Decision.lean:69-79`) | `decision.rs:57-76` | four constructors | SAME |
| `BooleanOrError`, `toConditionEvaluationResult` (`Decision.lean:90-102`) | `decision.rs:80-100` | three constructors | SAME |
| `ConditionsMap.all` (`ConditionsMap.lean:45`) | `conditions_map.rs:33` | deny ++ noOpinion ++ allow | SAME |
| `possibleDecisions` (`:50`) | `:43` | allow = non-empty allow list, deny = non-empty deny list, noOpinion true | SAME |
| `failureDecision` (`:54`) | `:52` | Deny iff deny possible | SAME |
| `wellFormed` (`:61`) | `:61` | deny or allow non-empty | SAME |
| `evaluate` (`:69`) | `:69` | deny (true or error) > noOpinion list (true or error) > allow (true only) > NoOpinion | SAME |
| `partiallyEvaluate` (`Evaluate.lean:34`) | `:94` | 9-branch chain in the same order: deny true, deny error, deny unevaluatable (keeps unevaluatable deny, both later lists), noOpinion true, error, unevaluatable (keeps unevaluatable noOpinion, allow list), allow true, allow unevaluatable (keeps unevaluatable or error), else NoOpinion; the error count is dropped | SAME |
| `ConditionsAwareDecision.{isUnconditional, ofConditionsMap}` (`:36,41`) | `conditions_aware_decision.rs:26,32` | | SAME |
| `possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision`, `foldDown` (`:48-77`) | `:42,60,72,82` | union: allow/deny of children, noOpinion iff no child contains unconditional Allow/Deny; others as above | SAME |
| `cedarWorld`, `Consistent` (`Authorizer.lean:114`) | `cedar_adapter.rs:232` `consistent` | both builders succeed and `reauthorize` accepts: same relation, test oracle only | SAME |
| `encodeResidualPolicy` (`:133`) | `cedar_adapter.rs:349` `encode` | none if mentions action; codec none for error node, size over 10240, or no round trip | SAME (order of checks differs, result the same: B3, B4) |
| `conditionOf` (`:137`) | `authorizer.rs:76` | id by digest, type, text, description = policy id; unencodable: other type, empty text | SAME |
| `decodeCondition` (`:147`) | `authorizer.rs:94` | type equality then decode | SAME |
| `conditionOutcome` (`:153`) | `authorizer.rs:106` | both Some: evaluate decoded policy on the placeholder-action request; else Error | SAME |
| `staticResult` (`:161`) | `cedar_adapter.rs:386` | satisfied True, isFalse False, hasError Error, else Unevaluatable; Rust reads the JSON body and has no Error answer (an erroring residual has no text, hence Error through `decode_condition` = None) | SAME on every residual tried (hunt 3) |
| `staticConditionResult` (`:169`) | `authorizer.rs:115` | decode none gives Error | SAME |
| `conditionsMapOfResiduals` (`:176`) | `authorizer.rs:124` | drop `isFalse`, forbid to Deny, permit to Allow, order kept, noOpinion empty | SAME |
| `limitConditions` (`:184`) | `authorizer.rs:152` | `all.length <= limit` keeps; else `failureDecision` of the map; non-maps unchanged | SAME |
| `issueFromResiduals` (`:192`) | `authorizer.rs:167` | limit of partial evaluation | SAME |
| `conditionsAwareAuthorize` (`:200`) | `authorizer.rs:174` | none: NoOpinion; TPE error: Deny; ok: issue. Rust adds `Failed`: Deny | SAME (plus `Failed`) |
| `evaluateConditions` (`:212`) | `authorizer.rs:195` | map: fold under outcome; others: failure decision. `to_concrete` once, `None` means every condition is Error | SAME |
| `cedarAuthorizer.authorize` (`:220`) | `authorizer.rs:188` | `foldDown` of the issued decision | SAME |
| `policyOutcome`, `fullDecision` (`:231,237`) | `authorizer.rs:136`, `cedar_adapter.rs:125` | forbid true or error: Deny; permit true: Allow; else NoOpinion; placeholder replaced by the action of the attributes | SAME |
| `full` (`:247`) | `authorizer.rs:212` | both Some: `fullDecision`; anything else NoOpinion (Rust: `Failed` also NoOpinion) | SAME |
| `Adapter.residualPolicies` (`Adapter.lean`) | `cedar_adapter.rs:264` | policy order kept; true/false/error from Cedar's lists; no residual is an error (Deny) | SAME |
| `Adapter.evaluationOutcome` | `cedar_adapter.rs:213` | true, error, else false; a non-boolean value is an error in Rust (Cedar type error), false in Lean; stricter, and unreachable for type-checked policies | SAME in effect |
| `Adapter.mentionsAction` | `cedar_adapter.rs:308` | `Var action` anywhere in the JSON, arrays included | SAME |

## Rust-only parts

* `ToPartial::Failed`: maps to Deny at authorization; in `full` to NoOpinion. Outside `Consistent`, never Allow. Within what
  Lean's abstract `EntityBuilder` allows (a builder may return anything; here it is stricter than `none`).
* JSON codec: `encode` accepts only what `decode` accepts and what round-trips to the same JSON; the law `CodecRoundTrip` holds
  for the texts encoded (checked per text). `decode` rejects anything that is not one `when` body over all scopes, that reads the
  action, has an error node, or that Cedar's `Policy::from_json` refuses. It cannot make Rust more permissive: an undecodable
  condition is Error, which denies as a forbid and never allows as a permit.
* `MAXIMUM_CONDITION_BYTES`: exact (test `the_size_limit_of_one_condition_is_exact`); over the limit is unencodable (fail closed).
* `static_result` from the JSON: hunts 2 and 3 above.
* `evaluate_one_policy`: one-policy set, `errors()` checked first, then `reason()`; B1, B2, A11 are killed, tests cover permit and
  forbid. Cedar's authorizer does not hide an error in a one-policy set (it is in `diagnostics().errors()`).
* JSON round trip fidelity: entity uids, `like`, `is`, sets, records, ip/decimal calls and string escapes are in the generated
  differential corpus (four fixed seeds, 2000 cases), which passes.

## Tests

* They run: counts above, total 80, none ignored.
* Non-vacuous: `lean_vectors.rs` compares kinds and policy ids (432 issued, 1296 evaluated, 2205 map vectors) with Lean's file and
  guards on counts and kinds; `decision`, `full` and `consistent` are compared too. Mutants of `full`, `consistent`, `partially_evaluate`
  and the outcomes are killed by it (F1 to F6, B14, B15). The vacuity guards have lower bounds that the corpus meets by a wide margin.
* Seeds: fixed, `[1, 2, 3, 5681]`, one LCG in the file.
* `fail_closed.rs` covers each case of the requirement: forbid true or error at authorization and at evaluation, permit error never
  allows, unencodable forbid and permit (error node, size), over the limit, TPE failure, builder failure, out of scope, unbuildable
  data, non-map decisions, tampered conditions.
* The shape corpus (`kubernetes_shapes.rs`) is the only test of the principal attributes (apart from the `User` case) and of the
  concrete resource attributes; T1 closes the remaining hole.

## NON-ACTIONABLE notes

* The comment in `kubernetes.rs` ("the admission request's [name] is empty") is no longer true for current Kubernetes (`create.go`
  fills the name from the object when the URL has none). The code reads the object's name anyway, so the result is the same; only the
  comment and the shapes fixture (`conditions_data.name == ""`) describe the older behaviour.
* The Lean comment on `ResidualCodec.conditionId` says injectivity is a load-time check. Rust has none (a 96-bit prefix collision
  between two policy ids is needed; the API server would reject the duplicate id).
* `ConditionsData.operation == "CREATE"` decides where the name comes from, not the verb. An update-to-create therefore reads the
  name from the object; the apiserver forces it equal to the URL name, and the name is known at authorization time for updates
  (residuals cannot refer to it), so there is nothing to lose.
* The hunt tests are not committed; T1 to T5 are the ones to add.

ACTIONABLE: T1 to T4 (test gaps, no code change), T5 optional. Not "NO ACTIONABLE FINDINGS".
