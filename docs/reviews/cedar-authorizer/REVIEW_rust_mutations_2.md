# Rust crate `crates/core`: mutation check 2 (worktree `5-rust-backport`, cf03d33)

Scratch worktree `kca-rust-mutation-2`, one mutant at a time, `cargo test -p kca-core --no-fail-fast`, `CARGO_TARGET_DIR` inside the worktree. Nothing committed. Lake not run.

## Baseline (all pass)

| test binary | passed |
|---|---|
| unit tests (`src/lib.rs`) | 32 |
| `tests/differential.rs` | 1 |
| `tests/fail_closed.rs` | 16 |
| `tests/kubernetes_builder.rs` | 5 |
| `tests/kubernetes_shapes.rs` | 5 |
| `tests/lean_vectors.rs` | 3 |
| doc tests | 0 |

## Result in one line

123 edits run (54 from the brief, 67 of my own M1-M50 and N1-N17, 2 no-op controls M51 and N18): 98 killed, 25 survived. All compiled (a first N9 edit failed to compile and was redone). Brief mutants: 51 killed, 3 survive and are equivalent (B3, B4, B13). Own mutants: 47 killed, 20 survive: 4 equivalent (M18, M30, M47, N17), 7 harmless details (M8, M19, M22, M25, M29, N14, N15), 9 GAPs from 8 root causes (M2, M12, M13 = N1, M15, M23, M37, M50, N5). The 2 controls survive as they must.

## Mutants

Each row: id, change, compiled, killing tests (first three; `unit:` = test inside `src/*.rs`).

| id | change | compiled | killed by |
|---|---|---|---|
| A1 | to_partial Failed -> NoOpinion | yes | fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny |
| A2 | partial-eval Err -> NoOpinion | yes | fail_closed::a_failure_of_partial_evaluation_is_deny; lean_vectors::issued_decisions_agree_with_lean |
| A3 | OutOfScope -> Deny | yes | fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny; kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full (+2 more) |
| A4 | limit <= -> < | yes | fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision; lean_vectors::issued_decisions_agree_with_lean |
| A5 | over limit -> NoOpinion always | yes | fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision; lean_vectors::issued_decisions_agree_with_lean |
| A6 | limit returns decision unchanged | yes | fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision; lean_vectors::issued_decisions_agree_with_lean |
| A7 | keep false residuals only | yes | differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_residual_with_an_error_node_inside_fails_closed; fail_closed::the_size_limit_of_one_condition_is_exact (+26 more) |
| A8 | drop errored residuals | yes | differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true; lean_vectors::issued_decisions_agree_with_lean (+1 more) |
| A9 | swap forbid/permit filters | yes | differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::the_size_limit_of_one_condition_is_exact; fail_closed::conditions_carry_the_policy_id_and_are_self_contained (+23 more) |
| A10 | no concrete input -> False | yes | unit:authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error; fail_closed::data_that_cannot_be_built_gives_the_failure_decision; kubernetes_shapes::data_that_does_not_fit_fails_closed (+1 more) |
| A11 | undecodable -> False | yes | unit:authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error; fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions |
| A12 | static undecodable -> Unevaluatable | yes | unit:authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error; fail_closed::a_residual_with_an_error_node_inside_fails_closed; fail_closed::a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit (+5 more) |
| A13 | static undecodable -> False | yes | unit:authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_residual_over_the_size_of_one_condition_fails_closed (+6 more) |
| A14 | decode ignores type | yes | fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions |
| A15 | non-map -> Allow | yes | fail_closed::a_decision_that_is_not_a_map_evaluates_to_its_failure_decision; lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean |
| A16 | non-map -> fold_down | yes | fail_closed::a_decision_that_is_not_a_map_evaluates_to_its_failure_decision; lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean |
| A17 | full: erroring forbid no deny | yes | unit:authorizer::tests::full_decision_is_kubernetes_semantics; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true (+1 more) |
| A18 | full: erroring permit allows | yes | unit:authorizer::tests::full_decision_is_kubernetes_semantics; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean |
| A19 | unencodable carries x | yes | fail_closed::a_residual_with_an_error_node_inside_fails_closed |
| A20 | description empty | yes | fail_closed::conditions_carry_the_policy_id_and_are_self_contained; fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny; fail_closed::data_that_cannot_be_built_gives_the_failure_decision (+5 more) |
| B1 | errors unchecked | yes | unit:cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action; unit:cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain (+3 more) |
| B2 | error counts True | yes | unit:cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action; unit:cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain (+3 more) |
| B3 | encode skips has_error_node | yes | SURVIVED |
| B4 | encode skips mentions_action | yes | SURVIVED |
| B5 | encode skips size | yes | fail_closed::a_residual_over_the_size_of_one_condition_fails_closed; fail_closed::the_size_limit_of_one_condition_is_exact |
| B6 | decode skips shape | yes | unit:cedar_adapter::tests::decode_rejects_what_encode_does_not_produce; fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions |
| B7 | decode skips action/error check | yes | unit:cedar_adapter::tests::a_text_that_reads_the_action_is_not_a_residual_policy |
| B8 | static true->Unevaluatable | yes | unit:cedar_adapter::tests::encode_then_decode_gives_the_same_static_result_and_outcome; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny (+11 more) |
| B9 | static false->True | yes | unit:cedar_adapter::tests::encode_then_decode_gives_the_same_static_result_and_outcome |
| B10 | has_error false | yes | unit:cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open |
| B11 | satisfied false | yes | unit:cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open |
| B12 | reverse ids | yes | unit:cedar_adapter::tests::residual_policies_keeps_the_order_of_the_policies; fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny; fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions (+4 more) |
| B13 | placeholder = Action::create | yes | SURVIVED |
| B14 | outcomes uses placeholder | yes | unit:cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_residual_with_an_error_node_inside_fails_closed (+5 more) |
| B15 | consistent always true | yes | unit:cedar_adapter::tests::consistent_holds_for_matching_data_only; kubernetes_shapes::data_that_does_not_fit_fails_closed; lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean |
| C1 | Deny error does not deny | yes | unit:conditions_map::tests::evaluate_deny_condition_that_errors_denies; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny (+5 more) |
| C2 | Allow error allows | yes | unit:conditions_map::tests::evaluate_allow_condition_that_errors_never_allows; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions (+5 more) |
| C3 | partial: drop deny error branch | yes | unit:conditions_map::tests::partially_evaluate_decides_early_on_deny; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_residual_with_an_error_node_inside_fails_closed (+6 more) |
| C4 | Allow error before unevaluatable | yes | unit:conditions_map::tests::partially_evaluate_allow_effect_unevaluatable_beats_error; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_residual_with_an_error_node_inside_fails_closed (+1 more) |
| C5 | allow map drops errored | yes | unit:conditions_map::tests::partially_evaluate_allow_effect_unevaluatable_beats_error; fail_closed::a_residual_with_an_error_node_inside_fails_closed; lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean |
| C6 | map failure_decision NoOpinion | yes | unit:conditions_map::tests::possible_decisions_and_failure_decision |
| C7 | well_formed true | yes | unit:conditions_aware_decision::tests::of_conditions_map_without_deny_and_allow_is_no_opinion; unit:conditions_map::tests::possible_decisions_and_failure_decision; unit:conditions_map::tests::partially_evaluate_no_opinion_effect (+1 more) |
| D1 | fold_down NoOpinion | yes | unit:conditions_aware_decision::tests::conditions_map_folds_down_to_its_failure_decision; unit:conditions_aware_decision::tests::union_possible_decisions |
| D2 | union no_opinion true | yes | unit:conditions_aware_decision::tests::union_possible_decisions |
| D3 | of_conditions_map never collapses | yes | unit:conditions_aware_decision::tests::of_conditions_map_without_deny_and_allow_is_no_opinion; unit:conditions_map::tests::partially_evaluate_no_opinion_effect; lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean |
| K1 | name_known for create w/o subresource | yes | kubernetes_builder::the_name_of_a_create_is_unknown_even_if_the_request_has_one; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full; kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object |
| K2 | stored absent for update | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| K3 | request present for delete | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| K4 | skip apiVersion check | yes | kubernetes_shapes::data_that_does_not_fit_fails_closed |
| K5 | create name from data.name | yes | kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| K6 | reads in scope | yes | kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope |
| K7 | principal id ignores uid | yes | kubernetes_builder::the_principal_id_is_the_uid_else_a_digest_of_the_username |
| O1 | wrong-typed field dropped | yes | unit:object_converter::tests::a_declared_field_of_the_wrong_type_is_an_error; kubernetes_shapes::data_that_does_not_fit_fails_closed |
| O2 | missing required not error | yes | unit:object_converter::tests::a_missing_required_attribute_is_an_error_and_null_is_omitted |
| M1 | deletecollection name_known | yes | kubernetes_builder::the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M2 | name_known for update/delete always | yes | SURVIVED |
| M3 | patch not writes_object | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M4 | deletecollection out of scope | yes | kubernetes_builder::the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M5 | SA namespace/name swapped | yes | kubernetes_builder::a_service_account_principal_has_its_namespace_and_name |
| M6 | node name full username | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M7 | SA without colon swap | yes | kubernetes_builder::a_service_account_principal_has_its_namespace_and_name |
| M8 | create subresource name from object | yes | SURVIVED |
| M9 | concrete namespace dropped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M10 | partial subresource dropped | yes | kubernetes_builder::the_subresource_is_known_at_authorization_time |
| M11 | apiVersion group/version swapped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M12 | no request marker | yes | SURVIVED |
| M13 | no stored marker | yes | SURVIVED |
| M14 | entity_type_of ignores subresource | yes | kubernetes_builder::the_subresource_is_known_at_authorization_time; kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M15 | entity_type_of ignores apiGroup | yes | SURVIVED |
| M16 | request/stored labels swapped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full; kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object; kubernetes_shapes::a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object |
| M17 | number as string is error | yes | unit:object_converter::tests::sets_strings_and_key_value_pairs |
| M18 | Bool alias unsupported | yes | SURVIVED |
| M19 | required default false | yes | SURVIVED |
| M20 | open flag inverted | yes | unit:object_converter::tests::undeclared_fields_are_dropped_and_recorded; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M21 | undeclared attribute kept | yes | unit:object_converter::tests::undeclared_fields_are_dropped_and_recorded; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| M22 | kv pair len >=2 | yes | SURVIVED |
| M23 | null map value is error | yes | SURVIVED |
| M24 | null set element skipped | yes | unit:object_converter::tests::sets_strings_and_key_value_pairs |
| M25 | kv pair key not required | yes | SURVIVED |
| M26 | decode forbid refused | yes | unit:cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::conditions_carry_the_policy_id_and_are_self_contained (+16 more) |
| M27 | scope op unchecked | yes | unit:cedar_adapter::tests::decode_rejects_what_encode_does_not_produce |
| M28 | condition kind unchecked | yes | unit:cedar_adapter::tests::decode_rejects_what_encode_does_not_produce; fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions |
| M29 | several conditions allowed | yes | SURVIVED |
| M30 | encode roundtrip unchecked | yes | SURVIVED |
| M31 | has_error_node no recursion in objects | yes | unit:cedar_adapter::tests::a_residual_that_is_an_error_or_has_an_error_node_is_not_encodable |
| M32 | has_error_node arrays | yes | unit:cedar_adapter::tests::a_residual_that_is_an_error_or_has_an_error_node_is_not_encodable |
| M33 | mentions_action arrays | yes | unit:cedar_adapter::tests::a_text_that_reads_the_action_is_not_a_residual_policy |
| M34 | mentions_action no recursion | yes | unit:cedar_adapter::tests::a_text_that_reads_the_action_is_not_a_residual_policy |
| M35 | outcome True when no reason | yes | unit:cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action; unit:cedar_adapter::tests::encode_then_decode_gives_the_same_static_result_and_outcome; unit:cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects (+13 more) |
| M36 | condition id 11 bytes | yes | unit:authorizer::tests::condition_id_is_a_fixed_digest_of_the_policy_id |
| M37 | condition id no zero pad | yes | SURVIVED |
| M38 | map possible no_opinion false | yes | differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain |
| M39 | map possible allow true | yes | unit:conditions_map::tests::possible_decisions_and_failure_decision |
| M40 | map possible deny true | yes | unit:conditions_aware_decision::tests::conditions_map_folds_down_to_its_failure_decision; unit:conditions_map::tests::possible_decisions_and_failure_decision; fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision (+1 more) |
| M41 | partial: deny true branch removed | yes | unit:conditions_map::tests::partially_evaluate_decides_early_on_deny; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny (+5 more) |
| M42 | deny map keeps all | yes | unit:conditions_map::tests::partially_evaluate_keeps_unevaluatable_deny_conditions_and_later_lists; lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean |
| M43 | partial: true allow -> NoOpinion | yes | unit:conditions_map::tests::partially_evaluate_allow_effect_unevaluatable_beats_error; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit (+10 more) |
| M44 | deny map drops allow conditions | yes | unit:conditions_map::tests::partially_evaluate_keeps_unevaluatable_deny_conditions_and_later_lists; differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain; fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny (+13 more) |
| M45 | contains_unconditional only Deny | yes | unit:conditions_aware_decision::tests::unconditional_failure_decision_is_never_allow; unit:conditions_aware_decision::tests::union_possible_decisions |
| M46 | authorize uses failure_decision | yes | kubernetes_builder::a_service_account_principal_has_its_namespace_and_name; kubernetes_builder::the_principal_id_is_the_uid_else_a_digest_of_the_username; lean_vectors::issued_decisions_agree_with_lean |
| M47 | policy add failure False (likely unreachable) | yes | SURVIVED |
| M48 | partial action always create | yes | kubernetes_builder::the_subresource_is_known_at_authorization_time; kubernetes_builder::a_service_account_principal_has_its_namespace_and_name; kubernetes_builder::the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one (+3 more) |
| M49 | partial name always known | yes | kubernetes_builder::the_name_of_a_create_is_unknown_even_if_the_request_has_one; kubernetes_builder::the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one; kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object (+1 more) |
| M50 | builder failure -> OutOfScope | yes | SURVIVED |
| M51 | noop (equivalent control) | yes | SURVIVED |
| N1 | stored always unknown | yes | SURVIVED |
| N2 | request always present | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| N3 | partial apiGroup dropped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| N4 | concrete apiGroup dropped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| N5 | concrete empty name inserted | yes | SURVIVED |
| N6 | concrete subresource dropped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| N7 | user groups dropped | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full |
| N8 | common type namespace ignored | yes | kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full; kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope; kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object (+2 more) |
| N9 | local-qualified common type lookup off | yes | kubernetes_shapes::data_that_does_not_fit_fails_closed; kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object; kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full (+2 more) |
| N10 | false forbids not is_false | yes | unit:cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open |
| N11 | error forbids not has_error | yes | unit:cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open |
| N12 | true forbids not satisfied | yes | unit:cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open |
| N13 | union deny false | yes | unit:conditions_aware_decision::tests::union_possible_decisions; fail_closed::a_decision_that_is_not_a_map_evaluates_to_its_failure_decision |
| N14 | kv pair ignores open | yes | SURVIVED |
| N15 | kv pair value not required | yes | SURVIVED |
| N16 | new() skips shape validation | yes | kubernetes_shapes::a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object |
| N17 | declares error -> false | yes | SURVIVED |
| N18 | noop control | yes | SURVIVED |

## Survivors

* **B3** (encode skips has_error_node): equivalent: `encode` calls `decode(&text)` afterwards, and `decode` refuses error nodes.
* **B4** (encode skips mentions_action): equivalent: the same `decode` round trip refuses a text that reads `action`.
* **B13** (placeholder = Action::create): equivalent: the placeholder action never reaches a policy, because `decode` refuses any residual that mentions `action`, and the request is built without a schema.
* **M2** (name_known for update/delete always): GAP (weaker: a forbid on `resource.name` is decided early on an empty name). Killed by probe `p_m2_update_with_empty_name_has_unknown_name`.
* **M8** (create subresource name from object): harmless detail (differs only for a create on a subresource whose request name is empty, which the API server does not send); probe `p_m8b_...` kills it. Killed by probe `p_m8b_create_on_subresource_without_name_has_no_name`.
* **M12** (no request marker): GAP (stricter than the spec: delete gets an unknown `request`, so a policy over it leaves a condition that errors at evaluation). Killed by probe `p_m12_delete_has_no_request_object`.
* **M13** (no stored marker): GAP, same as N1 (update still unknown, so only create is observable). Killed by probe `p_n1_create_has_no_stored_object`.
* **M15** (entity_type_of ignores apiGroup): GAP (weaker: a permit on core `configmaps` applies to `other.io/configmaps`; out-of-scope resources are authorized). Killed by probe `p_m15_other_api_group_is_out_of_scope`.
* **M18** (Bool alias unsupported): equivalent: Cedar's JSON schema writer emits `EntityOrCommon` + name (checked: `{"type":"EntityOrCommon","name":"String"}`), never `type: Bool`; the alias is dead defensive code. Probe `p_m18_bool_type_name` kills it. Killed by probe `p_m18_bool_type_name`.
* **M19** (required default false): harmless detail in practice (Cedar omits `required` when true, so the converter then sees every attribute as optional; `Entities::from_json_value` with the schema is the second guard; not checked that it catches it). Probe `p_m19_...` kills it. Killed by probe `p_m19_attribute_without_required_flag_is_required`.
* **M22** (kv pair len >=2): harmless detail (a map is accepted for a set of 3-attribute records; schema validation downstream is the second guard). Killed by probe `p_m22_map_is_not_a_set_of_three_attribute_records`.
* **M23** (null map value is error): GAP (stricter and off spec: a null map value is dropped by the converter; the mutant fails the whole object, so the data gets the failure decision). Killed by probe `p_m23_null_map_value_is_dropped`.
* **M25** (kv pair key not required): harmless detail (same, record without `key`). Killed by probe `p_n15_m25_map_needs_key_and_value`.
* **M29** (several conditions allowed): harmless detail (only reachable with hand-written condition text; evaluation of a policy with two `when` clauses is still sound). Killed by probe `p_m29_a_residual_policy_has_exactly_one_condition`.
* **M30** (encode roundtrip unchecked): equivalent: `decoded.json` is `serde_json::from_str` of `to_string(json)`, equal for every value Cedar produces.
* **M37** (condition id no zero pad): GAP (condition id is specified as 24 hex digits; unpadded ids are shorter, and distinct digests can collide in text). Killed by probe `p_m37_condition_id_is_24_hex_digits`.
* **M47** (policy add failure False (likely unreachable)): equivalent: `add` of one policy to an empty `PolicySet` cannot fail.
* **M50** (builder failure -> OutOfScope): GAP (the only builder-failure test uses a stub builder; with `KubernetesEntityBuilder` a failure becoming `OutOfScope` gives NoOpinion instead of Deny). Killed by probe `p_m50_builder_failure_with_the_real_builder_is_deny`.
* **M51** (noop (equivalent control)): control (no-op edit), survives as it must.
* **N1** (stored always unknown): GAP (stricter: create has no stored object, but the policy stays conditional). Killed by probe `p_n1_create_has_no_stored_object`.
* **N5** (concrete empty name inserted): GAP (weaker: create without a name gets `name: ""`, so `permit ... when { resource has name }` allows). Killed by probe `p_n5_create_without_a_name_has_no_name_attribute`.
* **N14** (kv pair ignores open): harmless detail (same, open record). Killed by probe `p_n14_map_is_not_a_set_of_open_records`.
* **N15** (kv pair value not required): harmless detail (same, record without `value`). Killed by probe `p_n15_m25_map_needs_key_and_value`.
* **N17** (declares error -> false): equivalent: `new()` validates `entity_shape` of every resource type, so `attribute_type` cannot fail later.
* **N18** (noop control): control (no-op edit), survives as it must.

## GAPs and the test that kills each

All use the fixture in the appendix (schema with `request?: {x?: String}`, `stored?: {x?: String}` on `core::ConfigMap`; resource types `("", configmaps, "")` and `("", configmaps, "status")`; user alice). The tests pass on the unmutated code and fail on the mutant.

* **N5** `build_concrete` inserts an empty name. Test: policy `permit (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has name };`; authorize `create` with name ""; expect a ConditionsMap; `evaluate_conditions` with data (operation CREATE, name "", object `{"apiVersion":"v1"}`) expects NoOpinion (mutant: Allow). Name: `p_n5_create_without_a_name_has_no_name_attribute`.
* **M15** `entity_type_of` ignores the API group. Test: same configuration, attributes with `api_group = "other.io"`, resource configmaps, verb create, policy `permit (principal, action, resource is core::ConfigMap);`; expect `ToPartial::OutOfScope` and `Unconditional(NoOpinion)` (mutant: Allow). Name: `p_m15_other_api_group_is_out_of_scope`.
* **M50** builder failure turns into OutOfScope. Test: schema without action `deletecollection`, `KubernetesEntityBuilder` over it, request verb `deletecollection`; expect `ToPartial::Failed` and `authorize == Deny` (mutant: NoOpinion). Name: `p_m50_builder_failure_with_the_real_builder_is_deny`.
* **M2** update/patch/delete with an empty name treated as known. Test: update, name "", policy `forbid (...update...) when { resource has name && resource.name == "x" }`; expect a ConditionsMap (mutant: Unconditional NoOpinion). Name: `p_m2_update_with_empty_name_has_unknown_name`.
* **M12** delete gets an unknown `request`. Test: delete, name "a", policy `forbid (...delete...) when { resource has request && resource.request has x && resource.request.x == "bad" }`; expect `Unconditional(NoOpinion)` (mutant: ConditionsMap). Name: `p_m12_delete_has_no_request_object`.
* **N1 / M13** create gets an unknown `stored`. Test: create, policy `forbid (...create...) when { resource has stored && resource.stored has x && resource.stored.x == "bad" }`; expect `Unconditional(NoOpinion)`. Name: `p_n1_create_has_no_stored_object`.
* **M23** a null map value fails the object. Test: `convert_object(Set<{key,value}>, {"a": null, "b": "x"})` expects `[{"key":"b","value":"x"}]` and one dropped entry. Name: `p_m23_null_map_value_is_dropped`.
* **M37** unpadded hex. Test: for 400 ids `condition_id` has length `len("kubernetes.cedarpolicy.com/p-") + 24`. Name: `p_m37_condition_id_is_24_hex_digits`.

Harmless details also have probes in the appendix: M8 `p_m8b_create_on_subresource_without_name_has_no_name`, M19, M22, M25/N15, N14, M29.

Not checked: whether `Entities::from_json_value` really catches the harmless-detail cases (M19, M22, N14, N15, M25); the `full` function body (`authorizer.rs` after line 210) and `decision.rs` were not mutated; the Lean side was not consulted.

## Appendix: probe tests (`crates/core/tests/probe.rs` in the scratch worktree, 19 tests, all pass on the baseline, removed with the worktree)

```rust
use kca_core::authorizer::{condition_id, CedarConfiguration, EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{decode, Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo};
use kca_core::object_converter::{convert_object, SchemaType, SchemaTypes};
use serde_json::json;

fn schema(with_dc: bool) -> String {
    let dc = if with_dc { r#"action "deletecollection" in ["delete"] appliesTo { principal: [User], resource: [core::ConfigMap, core::ConfigMapStatus], context: {} };"# } else { "" };
    format!(r#"
namespace k8s {{
  entity User = {{ name: String, groups: Set<String> }};
  entity ServiceAccount = {{ name: String, groups: Set<String>, namespace: String, saName: String }};
  entity Node = {{ name: String, groups: Set<String>, nodeName: String }};
  action "create", "update", "delete" appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::ConfigMap, core::ConfigMapStatus], context: {{}} }};
  action "patch" in ["update"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::ConfigMap, core::ConfigMapStatus], context: {{}} }};
  {dc}
}}
namespace core {{
  entity ConfigMap = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: {{ x?: String }}, stored?: {{ x?: String }} }};
  entity ConfigMapStatus = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: {{ x?: String }}, stored?: {{ x?: String }} }};
}}
"#)
}

fn cfg(with_dc: bool, policies: &[(&str, &str)]) -> CedarConfiguration<KubernetesEntityBuilder> {
    let s = schema(with_dc);
    let rt = vec![
        ResourceType { api_group: "".into(), resource: "configmaps".into(), subresource: "".into(), entity_type: "core::ConfigMap".into() },
        ResourceType { api_group: "".into(), resource: "configmaps".into(), subresource: "status".into(), entity_type: "core::ConfigMapStatus".into() },
    ];
    CedarConfiguration { schema: Schema::parse(&s).unwrap(), policies: Policies::parse(policies).unwrap(), builder: KubernetesEntityBuilder::new(&s, rt).unwrap(), condition_limit: 128 }
}
fn alice() -> UserInfo { UserInfo { username: "alice".into(), uid: String::new(), groups: vec![] } }
fn req(verb: &str, sub: &str, name: &str) -> Attributes {
    Attributes { user: alice(), verb: verb.into(), api_group: "".into(), resource: "configmaps".into(), subresource: sub.into(), name: name.into(), namespace: "ns".into() }
}
fn data(op: &str, sub: &str, name: &str, object: serde_json::Value) -> ConditionsData {
    ConditionsData { user_info: alice(), request_kind_group: "".into(), request_kind_version: "v1".into(), request_resource_group: "".into(), request_resource: "configmaps".into(), request_sub_resource: sub.into(), name: name.into(), namespace: "ns".into(), operation: op.into(), object, old_object: serde_json::Value::Null }
}
fn is_map(d: &ConditionsAwareDecision) -> bool { matches!(d, ConditionsAwareDecision::ConditionsMap(_)) }

#[test]
fn p_m2_update_with_empty_name_has_unknown_name() {
    let c = cfg(true, &[("f", r#"forbid (principal, action == k8s::Action::"update", resource is core::ConfigMap) when { resource has name && resource.name == "x" };"#)]);
    assert!(is_map(&c.conditions_aware_authorize(&req("update", "", ""))));
}
#[test]
fn p_m8_create_on_subresource_takes_name_from_request_not_object() {
    let c = cfg(true, &[("p", r#"permit (principal, action == k8s::Action::"create", resource is core::ConfigMapStatus) when { resource has name && resource.name == "p1" && resource has request && resource.request has x && resource.request.x == "ok" };"#)]);
    let issued = c.conditions_aware_authorize(&req("create", "status", "p1"));
    assert!(is_map(&issued));
    let d = data("CREATE", "status", "p1", json!({"apiVersion":"v1","metadata":{"name":"other"},"x":"ok"}));
    assert_eq!(c.evaluate_conditions(&issued, &d), Decision::Allow);
}
#[test]
fn p_m12_create_has_request_marker() {
    let c = cfg(true, &[("p", r#"permit (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has request && resource.request has x && resource.request.x == "ok" };"#)]);
    assert!(is_map(&c.conditions_aware_authorize(&req("create", "", ""))));
}
#[test]
fn p_m13_update_has_stored_marker() {
    let c = cfg(true, &[("f", r#"forbid (principal, action == k8s::Action::"update", resource is core::ConfigMap) when { resource has stored && resource.stored has x && resource.stored.x == "bad" };"#)]);
    assert!(is_map(&c.conditions_aware_authorize(&req("update", "", "a"))));
}
#[test]
fn p_n1_create_has_no_stored_object() {
    let c = cfg(true, &[("f", r#"forbid (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has stored && resource.stored has x && resource.stored.x == "bad" };"#)]);
    assert_eq!(c.conditions_aware_authorize(&req("create", "", "")), ConditionsAwareDecision::Unconditional(Decision::NoOpinion));
}
#[test]
fn p_m15_other_api_group_is_out_of_scope() {
    let c = cfg(true, &[("p", "permit (principal, action, resource is core::ConfigMap);")]);
    let mut a = req("create", "", "");
    a.api_group = "other.io".into();
    assert_eq!(c.conditions_aware_authorize(&a), ConditionsAwareDecision::Unconditional(Decision::NoOpinion));
    assert!(matches!(c.builder.to_partial(&a), ToPartial::OutOfScope));
}
#[test]
fn p_n5_create_without_a_name_has_no_name_attribute() {
    let c = cfg(true, &[("p", r#"permit (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has name };"#)]);
    let issued = c.conditions_aware_authorize(&req("create", "", ""));
    assert!(is_map(&issued));
    assert_eq!(c.evaluate_conditions(&issued, &data("CREATE", "", "", json!({"apiVersion":"v1"}))), Decision::NoOpinion);
}
#[test]
fn p_m37_condition_id_is_24_hex_digits() {
    for i in 0..400 {
        let id = condition_id(&format!("p{i}"));
        assert_eq!(id.len(), "kubernetes.cedarpolicy.com/p-".len() + 24, "{id}");
    }
}
#[test]
fn p_m50_builder_failure_with_the_real_builder_is_deny() {
    // the schema has no action "deletecollection": the partial request cannot be built
    let c = cfg(false, &[("p", "permit (principal, action, resource);")]);
    let a = req("deletecollection", "", "");
    assert!(matches!(c.builder.to_partial(&a), ToPartial::Failed(_)));
    assert_eq!(c.authorize(&a), Decision::Deny);
}
fn kv(extra: bool, open: bool) -> SchemaType {
    let mut attrs = vec![("key".to_string(), SchemaType::String, true), ("value".to_string(), SchemaType::String, true)];
    if extra { attrs.push(("extra".to_string(), SchemaType::String, false)); }
    SchemaType::Set(Box::new(SchemaType::Record { attributes: attrs, open }))
}
#[test]
fn p_m23_null_map_value_is_dropped() {
    let mut dropped = vec![];
    let r = convert_object(&kv(false, false), &json!({"a": null, "b": "x"}), "labels", &mut dropped).unwrap().unwrap();
    assert_eq!(r, json!([{"key":"b","value":"x"}]));
    assert_eq!(dropped.len(), 1);
}
#[test]
fn p_m22_map_is_not_a_set_of_three_attribute_records() {
    assert!(convert_object(&kv(true, false), &json!({"a": "x"}), "p", &mut vec![]).is_err());
}
#[test]
fn p_n14_map_is_not_a_set_of_open_records() {
    assert!(convert_object(&kv(false, true), &json!({"a": "x"}), "p", &mut vec![]).is_err());
}
#[test]
fn p_n15_m25_map_needs_key_and_value() {
    for names in [("key", "other"), ("other", "value")] {
        let t = SchemaType::Set(Box::new(SchemaType::Record { attributes: vec![(names.0.into(), SchemaType::String, true), (names.1.into(), SchemaType::String, true)], open: false }));
        assert!(convert_object(&t, &json!({"a": "x"}), "p", &mut vec![]).is_err(), "{names:?}");
    }
}
#[test]
fn p_m29_a_residual_policy_has_exactly_one_condition() {
    let one = json!({"effect":"permit","principal":{"op":"All"},"action":{"op":"All"},"resource":{"op":"All"},"conditions":[{"kind":"when","body":{"Value":true}}]});
    let two = json!({"effect":"permit","principal":{"op":"All"},"action":{"op":"All"},"resource":{"op":"All"},"conditions":[{"kind":"when","body":{"Value":true}},{"kind":"when","body":{"Value":true}}]});
    assert!(decode(&one.to_string()).is_some());
    assert!(decode(&two.to_string()).is_none());
}
#[test]
fn p_m19_attribute_without_required_flag_is_required() {
    let j = json!({"ns":{"entityTypes":{"E":{"shape":{"type":"Record","attributes":{"a":{"type":"String"}}}}}}});
    let t = SchemaTypes::from_schema_json(&j);
    assert_eq!(t.entity_shape("ns::E").unwrap(), SchemaType::Record { attributes: vec![("a".into(), SchemaType::String, true)], open: false });
}
#[test]
fn p_m18_bool_type_name() {
    let j = json!({"ns":{"entityTypes":{"E":{"shape":{"type":"Record","attributes":{"a":{"type":"Bool"}}}}}}});
    assert!(SchemaTypes::from_schema_json(&j).entity_shape("ns::E").is_ok());
}
#[test]
fn p_cedar_json_emits_required() {
    let j = Schema::to_json("entity E = { a: String, b?: String };").unwrap();
    eprintln!("SCHEMAJSON {j}");
}
fn _unused(_: &dyn EntityBuilder<Attributes = Attributes, ConditionsData = ConditionsData>) {}
#[test]
fn p_m12_delete_has_no_request_object() {
    let c = cfg(true, &[("f", r#"forbid (principal, action == k8s::Action::"delete", resource is core::ConfigMap) when { resource has request && resource.request has x && resource.request.x == "bad" };"#)]);
    assert_eq!(c.conditions_aware_authorize(&req("delete", "", "a")), ConditionsAwareDecision::Unconditional(Decision::NoOpinion));
}
#[test]
fn p_m8b_create_on_subresource_without_name_has_no_name() {
    let c = cfg(true, &[("f", r#"forbid (principal, action == k8s::Action::"create", resource is core::ConfigMapStatus) when { resource has name && resource.name == "o" };"#)]);
    let issued = c.conditions_aware_authorize(&req("create", "status", ""));
    assert!(is_map(&issued));
    assert_eq!(c.evaluate_conditions(&issued, &data("CREATE", "status", "", json!({"apiVersion":"v1","metadata":{"name":"o"}}))), Decision::NoOpinion);
}

```
