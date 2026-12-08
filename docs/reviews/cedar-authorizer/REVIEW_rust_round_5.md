# Blind review of the Rust port, round 5 (final confirmation)

Branch `5-rust-backport` at f65bf1f, scratch worktree `kca-rust-review-5`. MCP server `chorus:chorus` was unavailable (failed to start); nothing here needed it.

## Verdict

The Rust authorizer matches the Lean definitions I compared (Evaluate.lean `partiallyEvaluateWithErrorCount`, ConditionsMap `evaluate`, and the Authorizer chain), and I found no input on which it is more permissive than `fullDecision`, loses a Deny of `full`, or differs from Lean. The code has no defect. The mutation run found **three survivors that each change a decision on some input (GAPs, all test gaps in the Kubernetes builder)**: an empty namespace or subresource must leave the attribute absent, and no test checks that on a conditional path. Each has a test below that passes on the unmutated code and fails on the mutant (run).

## ACTIONABLE findings

**G-1 (M70)** `kubernetes.rs` `build_partial`: inserting `namespace` = "" at authorization time when the request has no namespace (cluster-scoped) is not caught. Input: policies `permit (principal, action == k8s::Action::"update", resource)` and `forbid (principal, action, resource) when { !(resource has namespace) }`, an update with namespace "". Unmutated: the forbid stays open (the resource entity is partial) and evaluates to Deny on data with namespace "". Mutant: `has namespace` is true at authorization, the forbid is dropped as false, Allow is issued: a lost Deny of `full`.

**G-2 (M84)** `build_concrete`: inserting `namespace` = "" into the concrete resource when the namespace is empty. Input: a conditional forbid `!(resource has namespace) && !(resource has subresource) && resource has request && resource.request has x && resource.request.x == "bad"` on an update with namespace "" and object `{"apiVersion":"v1","x":"bad"}`. Unmutated: Deny. Mutant: the data now has a namespace, the forbid evaluates false, Allow: a lost Deny (data inconsistent with the attributes, PLAN.md 1.3).

**G-3 (M85)** `build_concrete`: inserting `subresource` = "" into the concrete resource when there is none. Same shape as G-2 with `!(resource has subresource)` only, namespace "ns". Unmutated: Deny. Mutant: Allow.

Tests (also verified killing M70, M84, M85, and passing on the unmutated code), file to add: `/local/home/luxask/code/wt/kca-rust-review-5/crates/core/tests/review5_namespace.rs` (scratch copy removed at the end; the full text is below; the three tests are `a_request_without_a_namespace_has_no_namespace_attribute_at_authorization_time`, `data_without_a_namespace_or_subresource_has_no_such_attribute_when_conditions_are_evaluated`, `data_without_a_subresource_has_no_subresource_attribute_when_conditions_are_evaluated`).

Results: unmutated 3 passed. M70: 2 failed (the first two). M84: 2 failed (the first two). M85: 2 failed (the last two).

```rust
//! Round 5: an empty namespace (a cluster-scoped request) leaves the `namespace` attribute of the resource ABSENT,
//! in both phases. Policies about the absence of a namespace must see it at authorization time.
use kca_core::authorizer::CedarConfiguration;
use kca_core::cedar_adapter::{Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo};

const SCHEMA: &str = r#"
namespace k8s {
  entity User = { name: String, groups: Set<String> };
  action "create", "update", "delete" appliesTo { principal: [User], resource: [core::ConfigMap], context: {} };
  action "patch" in ["update"] appliesTo { principal: [User], resource: [core::ConfigMap], context: {} };
  action "deletecollection" in ["delete"] appliesTo { principal: [User], resource: [core::ConfigMap], context: {} };
}
namespace core {
  entity ConfigMap = { apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: { apiVersion?: String, x?: String } };
}
"#;

fn configuration(policies: &[(&str, &str)]) -> CedarConfiguration<KubernetesEntityBuilder> {
    let resource_types = vec![ResourceType { api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), entity_type: "core::ConfigMap".into() }];
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).unwrap(),
        policies: Policies::parse(policies).unwrap(),
        builder: KubernetesEntityBuilder::new(SCHEMA, resource_types).unwrap(),
        condition_limit: 128,
    }
}

fn user() -> UserInfo { UserInfo { username: "alice".into(), uid: String::new(), groups: vec![] } }

#[test]
fn a_request_without_a_namespace_has_no_namespace_attribute_at_authorization_time() {
    let configuration = configuration(&[
        ("allow", r#"permit (principal, action == k8s::Action::"update", resource);"#),
        ("no-cluster-scoped", r#"forbid (principal, action, resource) when { !(resource has namespace) };"#),
    ]);
    let attributes = Attributes { user: user(), verb: "update".into(), api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), name: "cm".into(), namespace: "".into() };
    let issued = configuration.conditions_aware_authorize(&attributes);
    // the forbid is still open (the entity is partial), and it must not have been dropped as false
    assert!(matches!(issued, ConditionsAwareDecision::ConditionsMap(_)), "{issued:?}");
    assert_eq!(configuration.evaluate_conditions(&issued, &data("")), Decision::Deny);
    let with_namespace = Attributes { namespace: "ns".into(), ..attributes };
    let issued = configuration.conditions_aware_authorize(&with_namespace);
    let effective = match &issued {
        ConditionsAwareDecision::Unconditional(decision) => *decision,
        map => configuration.evaluate_conditions(map, &data("ns")),
    };
    assert_eq!(effective, Decision::Allow);
}

fn data(namespace: &str) -> ConditionsData {
    ConditionsData {
        user_info: user(), request_kind_group: "".into(), request_kind_version: "v1".into(), request_resource_group: "".into(),
        request_resource: "configmaps".into(), request_sub_resource: "".into(), name: "cm".into(), namespace: namespace.into(),
        operation: "UPDATE".into(), object: serde_json::json!({"apiVersion": "v1", "x": "bad"}), old_object: serde_json::Value::Null,
    }
}

/// The conditional forbids below are decided at evaluation time; the data of a request without namespace
/// (or subresource) must not gain an empty `namespace` (`subresource`) attribute either.
#[test]
fn data_without_a_namespace_or_subresource_has_no_such_attribute_when_conditions_are_evaluated() {
    let configuration = configuration(&[
        ("allow", r#"permit (principal, action == k8s::Action::"update", resource);"#),
        ("bad-cluster-scoped", r#"forbid (principal, action, resource) when { !(resource has namespace) && !(resource has subresource) && resource has request && resource.request has x && resource.request.x == "bad" };"#),
    ]);
    let attributes = Attributes { user: user(), verb: "update".into(), api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), name: "cm".into(), namespace: "".into() };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(matches!(issued, ConditionsAwareDecision::ConditionsMap(_)), "{issued:?}");
    assert_eq!(configuration.evaluate_conditions(&issued, &data("")), Decision::Deny);
    let with_namespace = Attributes { namespace: "ns".into(), ..attributes };
    assert_eq!(configuration.conditions_aware_authorize(&with_namespace), ConditionsAwareDecision::Unconditional(Decision::Allow));
}

#[test]
fn data_without_a_subresource_has_no_subresource_attribute_when_conditions_are_evaluated() {
    let configuration = configuration(&[
        ("allow", r#"permit (principal, action == k8s::Action::"update", resource);"#),
        ("bad-no-subresource", r#"forbid (principal, action, resource) when { !(resource has subresource) && resource has request && resource.request has x && resource.request.x == "bad" };"#),
    ]);
    let attributes = Attributes { user: user(), verb: "update".into(), api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), name: "cm".into(), namespace: "ns".into() };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(matches!(issued, ConditionsAwareDecision::ConditionsMap(_)), "{issued:?}");
    assert_eq!(configuration.evaluate_conditions(&issued, &data("ns")), Decision::Deny);
}

#[test]
```

## Mutation table

Baseline `cargo test -p kca-core`, counts per binary: unit 37, differential 1, fail_closed 16, kubernetes_builder 6, kubernetes_builder_details 19, kubernetes_builder_name_and_schema 2, kubernetes_shapes 5, lean_vectors 3, doc-tests 0; all pass. Each mutant is one hunk, run with `--no-fail-fast`, reverted with `git checkout -- .`. Killers are named by test (first two shown). Only kinds that can change a decision (or its count against the condition limit) are included.

Counts: 93 mutants made, 1 did not compile (M66, replaced by M78), 92 ran: **84 killed, 8 survived**. Of the 8: 3 GAPs (M70, M84, M85), 5 equivalent (M44, M45, M57, M61, M75).

| id | file | change | result |
|---|---|---|---|
| M01 | authorizer.rs | `:Unconditional(Decision::[Deny ⇒ NoOpinion]` | killed by 2: a_failure_of_the_kubernetes_builder_is_deny, out_of_scope_is_no_opinion_and_a_builder_failure_is_deny |
| M02 | authorizer.rs | `:Unconditional(Decision::[Deny ⇒ NoOpinion]` | killed by 2: a_failure_of_partial_evaluation_is_deny, issued_decisions_agree_with_lean |
| M03 | authorizer.rs | `ditions_map.all().len() <[= ⇒ ]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M04 | authorizer.rs | `) <= self.condition_limit[ ⇒  + 1]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M05 | authorizer.rs | `eDecision::Unconditional([decision.failure_decision() ⇒ Decision::NoOpinion]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M06 | authorizer.rs | `eDecision::Unconditional([decision.failure_decision() ⇒ Decision::Deny]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M07 | authorizer.rs | `filter(\|r\| !r.is_false[ ⇒  && !r.has_error]` | killed by 4: a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true, evaluated_decisions_full_and_consistent_agree_with_lean |
| M08 | authorizer.rs | `filter(\|r\| !r.is_false[ ⇒  && !r.satisfied]` | killed by 15: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M09 | authorizer.rs | `(\|r\| r.effect == Effect::[Forbid ⇒ Permit]` | killed by 32: a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object, a_create_on_a_subresource_without_a_name_has_no_name |
| M10 | authorizer.rs | `    _ => BooleanOrError::[Error ⇒ False]` | killed by 5: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_condition_of_another_type_or_with_bad_text_is_an_error |
| M11 | authorizer.rs | `nditionEvaluationResult::[Error ⇒ Unevaluatable]` | killed by 8: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M12 | authorizer.rs | `nditionEvaluationResult::[Error ⇒ False]` | killed by 9: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M13 | authorizer.rs | `if [condition.r#type == RESIDUAL_POLICY_TYPE ⇒ true]` | killed by 1: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions |
| M14 | authorizer.rs | `other => [other.failure_decision() ⇒ Decision::Allow]` | killed by 2: a_decision_that_is_not_a_map_evaluates_to_its_failure_decision, evaluated_decisions_full_and_consistent_agree_with_lean |
| M15 | authorizer.rs | `other => [other.failure_decision() ⇒ Decision::NoOpinion]` | killed by 2: a_decision_that_is_not_a_map_evaluates_to_its_failure_decision, evaluated_decisions_full_and_consistent_agree_with_lean |
| M16 | authorizer.rs | `condition_outcome([concrete_input.as_ref() ⇒ None]` | killed by 17: a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object, a_create_on_a_subresource_without_a_name_has_no_name |
| M17 | authorizer.rs | `ect == Effect::Forbid && [(outcome.is_true() \|\| outcome.is_error() ⇒ outcome.is_true(]` | killed by 4: a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true, full_decision_is_kubernetes_semantics |
| M18 | authorizer.rs | `ect == Effect::Permit && [outcome.is_true( ⇒ (outcome.is_true() \|\| outcome.is_error()]` | killed by 3: full_decision_is_kubernetes_semantics, evaluated_decisions_full_and_consistent_agree_with_lean |
| M19 | authorizer.rs | `r#type: [UNENCODABLE_ ⇒ ]` | killed by 1: a_residual_with_an_error_node_inside_fails_closed |
| M20 | authorizer.rs | `e_authorize(attributes).f[old_dow ⇒ ailure_decisio]` | killed by 4: a_service_account_principal_has_its_namespace_and_name, issued_decisions_agree_with_lean |
| M21 | authorizer.rs | `partially_evaluate([static_condition_result ⇒ \|_\| ConditionEvaluationResult::Unevaluatable]` | killed by 17: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M22 | authorizer.rs | `:Unconditional(Decision::[NoOpinion ⇒ Deny]` | killed by 6: a_resource_of_another_api_group_is_out_of_scope, evaluated_decisions_full_and_consistent_agree_with_lean |
| M23 | authorizer.rs | `Some([residual_policy) => residual_policy.static_result() ⇒ _) => ConditionEvaluationResult::Unevaluatable]` | killed by 14: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M24 | authorizer.rs | `ome(residual_policy)) => [residual_policy.evaluation_outcome(concrete_input), ⇒ { let _ = residual_policy.evaluation_outcome(concrete_input); BooleanOrError::True }]` | killed by 16: a_create_on_a_subresource_without_a_name_has_no_name, a_create_without_a_name_has_no_name_attribute |
| M25 | conditions_map.rs | `elf.possible_decisions().[deny ⇒ allow]` | killed by 1: possible_decisions_and_failure_decision |
| M26 | conditions_map.rs | `allow: [!self.allow_conditions.is_empty() ⇒ true]` | killed by 1: possible_decisions_and_failure_decision |
| M27 | conditions_map.rs | `low_conditions.is_empty()[ ⇒  \|\| !self.no_opinion_conditions.is_empty()]` | killed by 3: partially_evaluate_no_opinion_effect, possible_decisions_and_failure_decision |
| M28 | conditions_map.rs | `ny_conditions.is_empty() [\|\| ⇒ &&]` | killed by 23: a_create_has_a_request_object, a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object |
| M29 | conditions_map.rs | `result.is_true()[ \|\| result.is_error() ⇒ ]` | killed by 9: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_forbid_that_errors_when_its_condition_is_evaluated_is_deny |
| M30 | conditions_map.rs | `condition_fn(c).is_true()[ ⇒  \|\| evaluate_condition_fn(c).is_error()]` | killed by 8: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit |
| M31 | conditions_map.rs | ` {             Decision::[NoOpinion ⇒ Allow]` | killed by 2: evaluate_allow_condition_that_errors_never_allows, conditions_map_partial_evaluation_and_evaluation_agree_with_lean |
| M32 | conditions_map.rs | `(\|c\| result(c).is_error()[ ⇒  && false]` | killed by 9: a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true, a_residual_over_the_size_of_one_condition_fails_closed |
| M33 | conditions_map.rs | `&self.deny_conditions, &\|[r\| r.is_unevaluatable() ⇒ _\| true]` | killed by 2: partially_evaluate_keeps_unevaluatable_deny_conditions_and_later_lists, conditions_map_partial_evaluation_and_evaluation_agree_with_lean |
| M34 | conditions_map.rs | `ny_conditions, &\|r\| r.is_[unevaluatable ⇒ error]` | killed by 21: a_create_on_a_subresource_without_a_name_has_no_name, a_decision_that_is_not_a_map_evaluates_to_its_failure_decision |
| M35 | conditions_map.rs | `y(\|c\| result(c).is_true()[ ⇒  \|\| result(c).is_error()]` | killed by 8: a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit, a_residual_over_the_size_of_one_condition_fails_closed |
| M36 | conditions_map.rs | `&\|r\| r.is_unevaluatable()[ \|\| r.is_error() ⇒ ]` | killed by 3: a_residual_with_an_error_node_inside_fails_closed, partially_evaluate_allow_effect_unevaluatable_beats_error |
| M37 | conditions_map.rs | `ult(c).is_unevaluatable()[ ⇒  \|\| result(c).is_error()]` | killed by 6: a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit, a_residual_over_the_size_of_one_condition_fails_closed |
| M38 | conditions_aware_decision.rs | `if [conditions_map.well_formed() ⇒ true]` | killed by 3: of_conditions_map_without_deny_and_allow_is_no_opinion, partially_evaluate_no_opinion_effect |
| M39 | conditions_aware_decision.rs | `ossible_decisions().deny [ ⇒ \|\| self.possible_decisions().allow ]` | killed by 7: a_decision_that_is_not_a_map_evaluates_to_its_failure_decision, a_union_of_one_unconditional_child_has_that_childs_possible_decisions |
| M40 | conditions_aware_decision.rs | `other => [other.failure_decision() ⇒ Decision::NoOpinion]` | killed by 2: conditions_map_folds_down_to_its_failure_decision, union_possible_decisions |
| M41 | cedar_adapter.rs | `if [response.diagnostics().errors().next().is_some() ⇒ false]` | killed by 6: a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true, a_forbid_that_errors_when_its_condition_is_evaluated_is_deny |
| M42 | cedar_adapter.rs | `         BooleanOrError::[Error ⇒ True]` | killed by 6: a_forbid_that_errors_when_its_condition_is_evaluated_is_deny, a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit |
| M43 | cedar_adapter.rs | `ics().reason().next().is_[som ⇒ non]` | killed by 24: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object |
| M44 | cedar_adapter.rs | `    [if has_error_node(&json) {         return None;     }      ⇒ ]` | SURVIVED |
| M45 | cedar_adapter.rs | `    if [mentions_action(&json) {         return None;     }     if  ⇒ ]` | SURVIVED |
| M46 | cedar_adapter.rs | `if text.len() >[ ⇒ =]` | killed by 1: the_size_limit_of_one_condition_is_exact |
| M47 | cedar_adapter.rs | `if [text.len() > MAXIMUM_CONDITION_BYTES ⇒ false]` | killed by 2: a_residual_over_the_size_of_one_condition_fails_closed, the_size_limit_of_one_condition_is_exact |
| M48 | cedar_adapter.rs | `    [residual_body(&json)?;      ⇒ ]` | killed by 3: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_residual_policy_has_exactly_one_condition |
| M49 | cedar_adapter.rs | `  residual_body(&json)?; [    if mentions_action(&json) \|\| has_error_node(&json) {         return None;     }  ⇒ ]` | killed by 1: a_text_that_reads_the_action_is_not_a_residual_policy |
| M50 | cedar_adapter.rs | `nditionEvaluationResult::[Tru ⇒ Unevaluatabl]` | killed by 15: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M51 | cedar_adapter.rs | `nditionEvaluationResult::[Fals ⇒ Tru]` | killed by 1: encode_then_decode_gives_the_same_static_result_and_outcome |
| M52 | cedar_adapter.rs | `nditionEvaluationResult::[Tru ⇒ Fals]` | killed by 15: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |
| M53 | cedar_adapter.rs | `has_error: [has_error.contains(&id) ⇒ false]` | killed by 1: residual_policies_classifies_true_false_error_and_open |
| M54 | cedar_adapter.rs | `satisfied: [satisfied.contains(&id) ⇒ false]` | killed by 1: residual_policies_classifies_true_false_error_and_open |
| M55 | cedar_adapter.rs | `is_false: [is_false.contains(&id) ⇒ false]` | killed by 5: a_forbid_that_errors_when_its_condition_is_evaluated_is_deny, residual_policies_classifies_true_false_error_and_open |
| M56 | cedar_adapter.rs | `for policy_id in [&policies.ids ⇒ policies.ids.iter().rev()]` | killed by 7: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_forbid_that_errors_when_its_condition_is_evaluated_is_deny |
| M57 | cedar_adapter.rs | `None => Uid::new([PLACEHOLDER_ACTION_TYPE, PLACEHOLDER_ACTION_ID ⇒ "Action", "create"]` | SURVIVED |
| M58 | cedar_adapter.rs | `= concrete_input.request([Some(action) ⇒ None]` | killed by 8: a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true, a_residual_over_the_size_of_one_condition_fails_closed |
| M59 | cedar_adapter.rs | `(Value::as_str) == Some("[action ⇒ principal]` | killed by 1: a_text_that_reads_the_action_is_not_a_residual_policy |
| M60 | cedar_adapter.rs | `rom_json_value(entities, [Some(&schema.0) ⇒ None]` | killed by 5: consistent_holds_for_matching_data_only, inputs_that_do_not_fit_the_schema_are_errors |
| M61 | cedar_adapter.rs | `    [if decoded.json != json {         return None;     } ⇒ let _ = &decoded;]` | SURVIVED |
| M62 | cedar_adapter.rs | `object.[contains_key("error") \|\| object. ⇒ ]` | killed by 1: a_residual_that_is_an_error_or_has_an_error_node_is_not_encodable |
| M63 | kubernetes.rs | `"create" => !attributes.[subresource.is_empty() && !attributes. ⇒ ]` | killed by 1: the_name_of_a_create_is_unknown_even_if_the_request_has_one |
| M64 | kubernetes.rs | `verb, "create" \| "update"[ \| "patch" ⇒ ]` | killed by 1: every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M65 | kubernetes.rs | `"deletecollection" => [false ⇒ !attributes.name.is_empty()]` | killed by 1: the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one |
| M66 | kubernetes.rs | `pdate", "patch", "delete"[, "deletecollection" ⇒ ]` | does not compile (type error); redone as M78 |
| M67 | kubernetes.rs | `if [object["apiVersion"].as_str() != Some(api_version.as_str()) ⇒ false]` | killed by 1: data_that_does_not_fit_fails_closed |
| M68 | kubernetes.rs | `data.operation == "[ ⇒ X]` | killed by 3: every_shape_is_consistent_and_decides_as_expected_and_as_full, the_name_of_a_create_is_unknown_and_comes_from_the_object |
| M69 | kubernetes.rs | `if verb == "create" [ ⇒ \|\| verb == "delete" ]` | killed by 1: every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M70 | kubernetes.rs | `        [if !attributes.namespace.is_empty() {             fields.insert("namespace".into(), json!(attributes.namespace));         } ⇒ fields.insert("namespace".into(), json!(attributes.namespace));]` | SURVIVED |
| M71 | kubernetes.rs | `if [user.uid.is_empty() ⇒ true]` | killed by 1: the_principal_id_is_the_uid_else_a_digest_of_the_username |
| M72 | object_converter.rs | `alue::as_bool).unwrap_or([tru ⇒ fals]` | killed by 3: a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object, a_schema_with_a_required_request_or_stored_is_rejected |
| M73 | object_converter.rs | `(None, Some([number)) => Ok(Some(json!(number.to_string()) ⇒ _)) => Err(mismatch("string"]` | killed by 1: sets_strings_and_key_value_pairs |
| M74 | object_converter.rs | `None => [return Err(mismatch("non-null set element")), ⇒ {}]` | killed by 1: sets_strings_and_key_value_pairs |
| M75 | object_converter.rs | `None if *open => {[                         record.insert(name.clone(), value.clone());                      ⇒ ]` | SURVIVED |
| M76 | object_converter.rs | `{path}.{name}"), dropped)[? ⇒ .ok().flatten()]` | killed by 2: data_that_does_not_fit_fails_closed, a_declared_field_of_the_wrong_type_is_an_error |
| M77 | object_converter.rs | `if [*required && !record.contains_key(name) ⇒ false]` | killed by 1: a_missing_required_attribute_is_an_error_and_null_is_omitted |
| M78 | kubernetes.rs | `patch", "delete", "delete[collection ⇒ ]` | killed by 3: a_failure_of_the_kubernetes_builder_is_deny, every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M80 | kubernetes.rs | `if [self.declares(entity_type, "request")? ⇒ false]` | killed by 1: a_delete_has_no_request_object |
| M81 | kubernetes.rs | `if [self.declares(entity_type, "stored")? ⇒ false]` | killed by 1: a_create_has_no_stored_object |
| M82 | kubernetes.rs | `            _ => [!attributes.name.is_empty() ⇒ true]` | killed by 1: an_update_without_a_name_has_an_unknown_name |
| M83 | kubernetes.rs | `        [if !name.is_empty() {             fields.insert("name".into(), json!(name));         } ⇒ fields.insert("name".into(), json!(name));]` | killed by 1: a_create_without_a_name_has_no_name_attribute |
| M84 | kubernetes.rs | `        [if !data.namespace.is_empty() {             fields.insert("namespace".into(), json!(data.namespace));         } ⇒ fields.insert("namespace".into(), json!(data.namespace));]` | SURVIVED |
| M85 | kubernetes.rs | `        [if !data.request_sub_resource.is_empty() {             fields.insert("subresource".into(), json!(data.request_sub_resource));         } ⇒ fields.insert("subresource".into(), json!(data.request_sub_resource));]` | SURVIVED |
| M86 | kubernetes.rs | `        [if !attributes.subresource.is_empty() {             fields.insert("subresource".into(), json!(attributes.subresource));         } ⇒ fields.insert("subresource".into(), json!(attributes.subresource));]` | killed by 1: every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M88 | kubernetes.rs | `[(&data.o[bject, "request"), (&data.old_ ⇒ ld_object, "request"), (&data.]` | killed by 5: a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object, a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object |
| M91 | authorizer.rs | `conditions_map.all[() ⇒ ow_conditions]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M92 | authorizer.rs | `[self.limit_conditions(conditions_map_of_residuals(residual_policies).partially_evaluate(static_condition_result) ⇒ conditions_map_of_residuals(residual_policies).partially_evaluate(static_condition_result]` | killed by 2: issued_decisions_agree_with_lean, over_the_condition_limit_the_decision_is_the_failure_decision |
| M93 | authorizer.rs | `(\|r\| r.effect == Effect::[Permit ⇒ Forbid]` | killed by 29: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_create_has_a_request_object |
| M95 | cedar_adapter.rs | `ffect::Permit => Effect::[Permit ⇒ Forbid]` | killed by 28: a_condition_that_is_no_residual_policy_is_an_error_in_both_functions, a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object |
| M96 | cedar_adapter.rs | `as_str) == Some("action")[ \|\| object.values().any(mentions_action) ⇒ ]` | killed by 1: a_text_that_reads_the_action_is_not_a_residual_policy |
| M97 | cedar_adapter.rs | `        [Value::Array(array) => array.iter().any(has_error_node),          ⇒ ]` | killed by 1: a_residual_that_is_an_error_or_has_an_error_node_is_not_encodable |
| M100 | cedar_adapter.rs | `match [residual_body(&self.json).and_then(\|body\| body.get("Value") ⇒ self.json.get("Value"]` | killed by 15: a_failure_of_partial_evaluation_is_deny, a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true |

## Survivors

* **M44, M45** (`encode` without its own `has_error_node` / `mentions_action` check): equivalent. `encode` ends with `decode(&text)?`, and `decode` runs both checks on the same JSON and returns `None`; the result is `None` either way.
* **M57** (placeholder action `Action::"create"` instead of `Action::"@evaluate-conditions"`): equivalent. A condition that reads `action` is not encodable and not decodable (`mentions_action`, killed by M59/M96/M49), so no evaluated residual contains the action, and the policy scope is checked to be `All` (`residual_body`).
* **M61** (drop the `decoded.json != json` check in `encode`): equivalent. `decoded.json` is `serde_json::from_str` of `serde_json::to_string(&json)`; serde_json's `Value` (sorted maps, i64 numbers, Cedar has no floats) round-trips to an equal value, so the check never fires.
* **M75** (open records drop undeclared fields): equivalent in production. `open` is read from `additionalAttributes` of the JSON schema, which Cedar's schema syntax cannot produce (`SchemaType::Record { open: true }` exists only if a test builds it). Not reachable through `KubernetesEntityBuilder::new`.
* **M70, M84, M85**: GAPs, see above.

## Counterexample hunt

1. `crates/core/tests/review5_hunt_map.rs` (scratch, own design). Exhaustive: every `ConditionsMap` with 0..2 Deny, 0..2 NoOpinion and 0..3 Allow conditions, each condition one of six (static, concrete) pairs that agree (U/True, U/False, U/Error, True/True, False/False, Error/Error). For each of **478,891 maps**: `evaluate` equals an independent rewrite of Lean `ConditionsMap.evaluate`; `partially_evaluate` is either unconditional with the meaning of the map (263,224 cases), or a well-formed map whose lists are sublists and that evaluates to the same decision and whose `possible_decisions` contain it (215,667 cases); `fold_down` is Allow only if the meaning is Allow, and Deny whenever the meaning is Deny. Passed (1.5 s). This is `PartiallyEvaluateRefines` plus `Lawful` at the map level.
2. `crates/core/tests/review5_hunt_k8s.rs` (scratch, own design, real `KubernetesEntityBuilder`, `example::Widget` from the fixture schema). Own LCG, fixed seeds. Per case: 1 to 5 policies, 1 to 2 `when` clauses, optional `unless`, scopes with action/principal types, atoms with `has` guards, `like`, `contains`, `in`, `is`, record literal with key "error", overflow/underflow on `request`/`stored` sizes, name/namespace/subresource/finalizers/labels; condition limit 128, 128, 3 or 1; all five write verbs; users with and without uid, service account and node principals; objects with absent/odd fields, 4% objects with a wrong-typed field. Checks: attributes and data `Consistent` (when data builds); issued-then-evaluated decision is Allow only if `full` is Allow; a Deny of `full` is Deny; `authorize` Allow implies evaluated Allow; exact equality with `full` when every non-false non-error residual encodes and limit is 128 (in-domain); unbuildable data never gives Allow when the issue was conditional.
   * 4 seeds x 400 = 1,600 cases: pass.
   * 40 seeds x 400 = 16,000 cases (15,250 buildable): **0 violations**. full: Allow 798, Deny 1,436, NoOpinion 13,016; effective: Allow 711, Deny 1,802, NoOpinion 12,737; conditional issues 3,395; unbuildable data 750 (541 of them unconditional issues, which never read the data, as designed; 583 not Deny: NoOpinion when no Deny was possible). Off-domain or limit-induced differences, all stricter than `full` in the Allow direction: Deny vs full Allow 38, Deny vs full NoOpinion 328, NoOpinion vs full Allow 49. No in-domain difference.
3. Probes: (a) a permit whose residual has a record literal with the key `"error"` (`{"error": resource.request.x}.error == "bad"`) is NoOpinion where `full` is Allow (see note N-1); the same policy with key `"err"` is Allow. (b) `when` + `unless` + two `when` clauses encode and decide as `full` (hunt 2, in-domain exact). (c) A forbid whose request data is unbuildable denies; an unconditional Allow does not read the data (so does not become Deny), which matches Lean (`evaluateConditions` is only reached for a map).
4. Reading comparison against Lean `Evaluate.lean` / `ConditionsMap.lean` for `partially_evaluate` (branch order, Allow effect keeps unevaluatable and errored, unevaluatable beats error), `evaluate`, and the Rust chain (`ToPartial::Failed` and TPE `Err` give Deny, `OutOfScope` NoOpinion, limit comparison `<=`, failure decision) found no difference.

## NON-ACTIONABLE notes

* **N-1** `has_error_node` looks for the JSON key `"error"` anywhere. A policy with a record literal with a key named `error` becomes unencodable: a forbid of that kind denies (more than `full` when it does not match), a permit is never allowed (NoOpinion where `full` is Allow). This is fail-closed, never more permissive, and Lean's codec may return `none` anywhere (`CodecRoundTrip` only constrains `some`), so it stays inside the spec; it is off the Lean `Domain`. A precise fix would match the error node by its shape instead of any key named `error`.
* Unbuildable data after an unconditional Allow does not deny (the data is never read); consistent with Lean.

Actionable findings exist (G-1, G-2, G-3: test gaps, no code defect), so the closing line is not given.
