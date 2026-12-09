# Mutation checks of `crates/core` (Rust)

Scratch worktree `/local/home/luxask/code/wt/kca-rust-mutation-1` at `5e06000` (`5-rust-backport`), one mutant at a time,
`cargo test -p kca-core --no-fail-fast`, the working tree restored with `git checkout -- .` after each. Runner:
`/tmp/kcam/run.py`, logs `/tmp/kcam/<id>.log`, raw results `/tmp/kcam/results_all.json`.

## Baseline

Every test binary passes.

| binary | passed | failed |
|---|---|---|
| unit tests (`src/lib.rs`, called `lib` below) | 31 | 0 |
| `tests/differential.rs` | 1 | 0 |
| `tests/fail_closed.rs` | 15 | 0 |
| `tests/kubernetes_shapes.rs` | 4 | 0 |
| `tests/lean_vectors.rs` | 3 | 0 |
| doc tests | 0 | 0 |

## Mutants

All 72 mutants compiled (54 of the brief, S1 to S18 mine). "Killed by" lists the failing tests as `binary::test` (a `lib::` prefix is a unit test); for long lists the
first ones are shown and the total is given.

| id | change | compiled | result | killed by |
|---|---|---|---|---|
| A1 | ToPartial::Failed -> NoOpinion | yes | killed | `fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny` |
| A2 | partial-eval Err -> NoOpinion | yes | killed | `fail_closed::a_failure_of_partial_evaluation_is_deny`, `lean_vectors::issued_decisions_agree_with_lean` |
| A3 | OutOfScope -> Deny | yes | killed | `fail_closed::out_of_scope_is_no_opinion_and_a_builder_failure_is_deny`, `kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope`, `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full`, `lean_vectors::issued_decisions_agree_with_lean` (+1 more, 5 in all) |
| A4 | limit <= -> < | yes | killed | `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `lean_vectors::issued_decisions_agree_with_lean` |
| A5 | over limit -> Unconditional(NoOpinion) | yes | killed | `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `lean_vectors::issued_decisions_agree_with_lean` |
| A6 | limit_conditions returns decision unchanged | yes | killed | `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `lean_vectors::issued_decisions_agree_with_lean` |
| A7 | keep false residuals | yes | killed | `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny`, `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `fail_closed::conditions_carry_the_policy_id_and_are_self_contained`, `lean_vectors::issued_decisions_agree_with_lean` |
| A8 | drop residuals with error | yes | killed | `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true`, `lean_vectors::issued_decisions_agree_with_lean`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A9 | swap Forbid/Permit filters | yes | killed | `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit`, `fail_closed::conditions_carry_the_policy_id_and_are_self_contained`, `fail_closed::a_forbid_that_is_true_at_authorization_time_is_deny_whatever_is_unknown` (+16 more, 20 in all) |
| A10 | condition_outcome: no concrete input -> False | yes | killed | `lib::authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error`, `fail_closed::data_that_cannot_be_built_gives_the_failure_decision`, `kubernetes_shapes::data_that_does_not_fit_fails_closed`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A11 | condition_outcome: undecodable -> False | yes | killed | `lib::authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error`, `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions` |
| A12 | static_condition_result undecodable -> Unevaluatable | yes | killed | `lib::authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error`, `fail_closed::a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `fail_closed::a_residual_over_the_size_of_one_condition_fails_closed` (+3 more, 7 in all) |
| A13 | static_condition_result undecodable -> False | yes | killed | `lib::authorizer::tests::a_condition_of_another_type_or_with_bad_text_is_an_error`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions` (+4 more, 8 in all) |
| A14 | decode_condition ignores type | yes | killed | `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions` |
| A15 | evaluate_conditions non-map -> Allow | yes | killed | `fail_closed::a_decision_that_is_not_a_map_evaluates_to_its_failure_decision`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A16 | evaluate_conditions non-map -> fold_down | yes | killed | `fail_closed::a_decision_that_is_not_a_map_evaluates_to_its_failure_decision`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A17 | full_decision: erroring forbid does not deny | yes | killed | `lib::authorizer::tests::full_decision_is_kubernetes_semantics`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A18 | full_decision: erroring permit allows | yes | killed | `lib::authorizer::tests::full_decision_is_kubernetes_semantics`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| A19 | condition_of unencodable carries text x | yes | killed | `fail_closed::a_residual_with_an_error_node_inside_fails_closed` |
| A20 | condition_of description empty | yes | killed | `fail_closed::a_residual_over_the_size_of_one_condition_fails_closed`, `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny`, `fail_closed::data_that_cannot_be_built_gives_the_failure_decision`, `fail_closed::conditions_carry_the_policy_id_and_are_self_contained` (+3 more, 7 in all) |
| B1 | evaluate_one_policy: errors unchecked | yes | killed | `lib::cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action`, `lib::cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny` (+2 more, 6 in all) |
| B2 | evaluate_one_policy: error counts True | yes | killed | `lib::cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action`, `lib::cedar_adapter::tests::evaluation_outcome_tells_an_error_from_false_for_both_effects`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit` (+2 more, 6 in all) |
| B3 | encode: skip has_error_node | yes | SURVIVED | - |
| B4 | encode: skip mentions_action | yes | SURVIVED | - |
| B5 | encode: skip size check | yes | killed | `fail_closed::a_residual_over_the_size_of_one_condition_fails_closed` |
| B6 | decode: skip residual_body shape check | yes | killed | `lib::cedar_adapter::tests::decode_rejects_what_encode_does_not_produce`, `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions` |
| B7 | decode: skip mentions_action/has_error_node | yes | killed | `lib::cedar_adapter::tests::a_text_that_reads_the_action_is_not_a_residual_policy` |
| B8 | static_result Value true -> Unevaluatable | yes | killed | `lib::cedar_adapter::tests::encode_then_decode_gives_the_same_static_result_and_outcome`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true`, `fail_closed::a_failure_of_partial_evaluation_is_deny` (+6 more, 10 in all) |
| B9 | static_result Value false -> True | yes | killed | `lib::cedar_adapter::tests::encode_then_decode_gives_the_same_static_result_and_outcome` |
| B10 | residual_policies has_error false | yes | killed | `lib::cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open` |
| B11 | residual_policies satisfied false | yes | killed | `lib::cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open` |
| B12 | residual_policies ids reversed | yes | killed | `lib::cedar_adapter::tests::residual_policies_keeps_the_order_of_the_policies`, `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions`, `fail_closed::conditions_carry_the_policy_id_and_are_self_contained`, `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny` (+3 more, 7 in all) |
| B13 | placeholder action = Action::"create" | yes | SURVIVED | - |
| B14 | outcomes uses placeholder action | yes | killed | `lib::cedar_adapter::tests::outcomes_of_the_original_policies_use_the_given_action`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `fail_closed::a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true` (+4 more, 8 in all) |
| B15 | consistent always true | yes | killed | `lib::cedar_adapter::tests::consistent_holds_for_matching_data_only`, `kubernetes_shapes::data_that_does_not_fit_fails_closed`, `lean_vectors::evaluated_decisions_full_and_consistent_agree_with_lean` |
| C1 | evaluate: erroring Deny cond does not deny | yes | killed | `lib::conditions_map::tests::evaluate_deny_condition_that_errors_denies`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny`, `fail_closed::data_that_cannot_be_built_gives_the_failure_decision` (+4 more, 8 in all) |
| C2 | evaluate: erroring Allow cond allows | yes | killed | `lib::conditions_map::tests::evaluate_allow_condition_that_errors_never_allows`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_condition_that_is_no_residual_policy_is_an_error_in_both_functions`, `fail_closed::data_that_cannot_be_built_gives_the_failure_decision` (+4 more, 8 in all) |
| C3 | partially_evaluate: drop Deny error branch | yes | killed | `lib::conditions_map::tests::partially_evaluate_decides_early_on_deny`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `fail_closed::a_residual_over_the_size_of_one_condition_fails_closed` (+4 more, 8 in all) |
| C4 | partially_evaluate: Allow error before unevaluatable -> NoOpinion | yes | killed | `lib::conditions_map::tests::partially_evaluate_allow_effect_unevaluatable_beats_error`, `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |
| C5 | Allow map keeps only unevaluatable | yes | killed | `lib::conditions_map::tests::partially_evaluate_allow_effect_unevaluatable_beats_error`, `fail_closed::a_residual_with_an_error_node_inside_fails_closed`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |
| C6 | ConditionsMap.failure_decision always NoOpinion | yes | killed | `lib::conditions_map::tests::possible_decisions_and_failure_decision` |
| C7 | well_formed always true | yes | killed | `lib::conditions_aware_decision::tests::of_conditions_map_without_deny_and_allow_is_no_opinion`, `lib::conditions_map::tests::possible_decisions_and_failure_decision`, `lib::conditions_map::tests::partially_evaluate_no_opinion_effect`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |
| D1 | fold_down conditional -> NoOpinion | yes | killed | `lib::conditions_aware_decision::tests::conditions_map_folds_down_to_its_failure_decision`, `lib::conditions_aware_decision::tests::union_possible_decisions` |
| D2 | union possible_decisions no_opinion true | yes | killed | `lib::conditions_aware_decision::tests::union_possible_decisions` |
| D3 | of_conditions_map never collapses | yes | killed | `lib::conditions_aware_decision::tests::of_conditions_map_without_deny_and_allow_is_no_opinion`, `lib::conditions_map::tests::partially_evaluate_no_opinion_effect`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |
| K1 | name_known true for create w/o subresource | yes | SURVIVED | - |
| K2 | stored marker absent for update | yes | killed | `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| K3 | request marker present for delete | yes | killed | `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| K4 | build_concrete skips apiVersion check | yes | killed | `kubernetes_shapes::data_that_does_not_fit_fails_closed` |
| K5 | create name from data.name | yes | killed | `kubernetes_shapes::the_name_of_a_create_is_unknown_and_comes_from_the_object`, `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| K6 | reads in scope | yes | killed | `kubernetes_shapes::reads_and_resources_outside_the_schema_are_out_of_scope` |
| K7 | principal id ignores uid | yes | SURVIVED | - |
| O1 | wrong-type field silently dropped | yes | killed | `lib::object_converter::tests::a_declared_field_of_the_wrong_type_is_an_error`, `kubernetes_shapes::data_that_does_not_fit_fails_closed` |
| O2 | missing required attribute not an error | yes | killed | `lib::object_converter::tests::a_missing_required_attribute_is_an_error_and_null_is_omitted` |
| S1 | encode size boundary > -> >= | yes | SURVIVED | - |
| S2 | condition_id digest skips first byte | yes | SURVIVED | - |
| S3 | ConditionsMap.possible_decisions no_opinion false | yes | killed | `differential::the_authorizer_is_sound_everywhere_and_exact_on_the_domain` |
| S4 | evaluate: no_opinion conditions fire only if true | yes | killed | `lib::conditions_map::tests::evaluate_allow_condition_that_errors_never_allows`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |
| S5 | build_partial omits subresource | yes | SURVIVED | - |
| S6 | build_concrete omits namespace | yes | killed | `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| S7 | principal: node prefix typo | yes | killed | `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| S8 | principal: sa split_once fallback swapped | yes | SURVIVED | - |
| S9 | String conversion rejects int-or-string | yes | killed | `lib::object_converter::tests::sets_strings_and_key_value_pairs` |
| S10 | null map value is an error | yes | SURVIVED | - |
| S11 | null set element is skipped | yes | killed | `lib::object_converter::tests::sets_strings_and_key_value_pairs` |
| S12 | deletecollection not a write verb | yes | killed | `kubernetes_shapes::every_shape_is_consistent_and_decides_as_expected_and_as_full` |
| S13 | deletecollection name known when name given | yes | SURVIVED | - |
| S14 | residual_policies is_false always false | yes | killed | `lib::cedar_adapter::tests::residual_policies_classifies_true_false_error_and_open`, `fail_closed::conditions_carry_the_policy_id_and_are_self_contained`, `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `fail_closed::a_forbid_that_errors_when_its_condition_is_evaluated_is_deny` (+1 more, 5 in all) |
| S15 | limit counts only deny conditions | yes | killed | `fail_closed::over_the_condition_limit_the_decision_is_the_failure_decision`, `lean_vectors::issued_decisions_agree_with_lean` |
| S16 | mentions_action reads wrong var | yes | killed | `lib::cedar_adapter::tests::a_text_that_reads_the_action_is_not_a_residual_policy` |
| S17 | placeholder action = k8s::Action::create | yes | SURVIVED | - |
| S18 | Allow deciding set drops NoOpinion-first order (no_opinion branch skipped) | yes | killed | `lib::conditions_map::tests::partially_evaluate_no_opinion_effect`, `lean_vectors::conditions_map_partial_evaluation_and_evaluation_agree_with_lean` |

S12 and B15 use several hunks (S12 edits the array length with the list, B15 returns early and wraps the
tail), A9 swaps both filters.

## Survivors

| id | class | reason |
|---|---|---|
| B3 | equivalent | encode: skip has_error_node: `decode` (called by `encode`'s round-trip check) rejects an error node, so `encode` returns None anyway |
| B4 | equivalent | encode: skip mentions_action: `decode` rejects a text that mentions the action, so the round-trip check in `encode` returns None anyway |
| B13 | equivalent | placeholder action = Action::"create": `encode`/`decode` reject every residual that reads `action`, so a condition cannot observe the placeholder action |
| S17 | equivalent | placeholder action = k8s::Action::create: same reason as B13 |
| K1 | GAP | name_known true for create w/o subresource |
| K7 | GAP | principal id ignores uid |
| S2 | GAP | condition_id digest skips first byte |
| S5 | GAP | build_partial omits subresource |
| S13 | GAP | deletecollection name known when name given |
| S8 | harmless detail | principal: sa split_once fallback swapped  (malformed service account name `system:serviceaccount:x` only) |
| S10 | harmless detail | null map value is an error: it fails closed on a null map value) |
| S1 | harmless detail | encode size boundary > -> >=  (boundary of exactly 10240 bytes) |

## Tests that would kill the GAPs

Use the existing test schema/builder of `tests/kubernetes_shapes.rs`; the policy text is `forbid`/`permit` over `resource` attributes.

* **K1** (`name_known` true for a create without a subresource). Attributes: verb `create`, `name: "a"`, no subresource, on a resource type of the
  schema, with `permit(principal, action, resource) when { resource.name == "a" };`. Expected: `conditions_aware_authorize` is a
  `ConditionsMap` with one Allow condition (the name of a create is unknown at authorization time, `NoOpinion`/`Allow` must not be decided
  from the attribute). The mutant returns `Unconditional(Allow)`.
* **K7** (principal id ignores the uid). `UserInfo { username: "alice", uid: "u-1", .. }` and `forbid(principal == k8s::User::"u-1", action, resource);`
  with a matching create. Expected: `authorize` is `Deny`. The mutant makes the id the digest of the username, so it is `NoOpinion` (or `Allow` if a permit exists).
* **S2** (`condition_id` digest). `assert_eq!(condition_id("forbid-large"), "kubernetes.cedarpolicy.com/p-bc5cdaad1539bbc5e9bbd6b4")`
  (the first 24 hex digits of SHA-256 of `forbid-large`, computed with `sha256sum`). The unit test `condition_id_is_a_fixed_digest_of_the_policy_id` has a comment that says this but only checks the shape.
* **S5** (partial request omits `subresource`). Attributes: verb `update`, resource with subresource `status` (a resource type with that subresource in the schema),
  `permit(principal, action, resource) when { resource.subresource == "status" };`. Expected: `Unconditional(Allow)` at authorization time.
  The mutant leaves the attribute out, the permit errors, and the result is `NoOpinion`.
* **S13** (`deletecollection` name known when given). Attributes: verb `deletecollection`, `name: "x"`, `forbid(principal, action, resource) when { resource.name == "x" };`.
  Expected: a `ConditionsMap` with one Deny condition (the name of a collection is unknown). The mutant gives `Unconditional(Deny)`.

S1 would be killed by a residual whose JSON text is exactly 10240 bytes (accepted, so a `ConditionsMap` with one condition) next to one of 10241 bytes
(`Unconditional` failure decision). S8 by `username: "system:serviceaccount:solo"` with a policy on `principal.saName == "solo"` and `principal.namespace == ""`.
S10 by `convert_object` of `{"a": null}` into a key/value set: `Ok(Some([]))`, with the path in `dropped`.

## Count

72 mutants, 60 killed, 12 survived (4 equivalent: B3, B4, B13, S17; 3 harmless detail: S1, S8, S10; 5 GAP: K1, K7, S2, S5, S13). The 54 mutants of the brief (A1-A20, B1-B15, C1-C7, D1-D3, K1-K7, O1-O2): 49 killed, 5 survived (B3, B4, B13 equivalent; K1, K7 GAP).
Of my 18: 11 killed, 7 survived (S17 equivalent; S2, S5, S13 GAP; S1, S8, S10 harmless).
