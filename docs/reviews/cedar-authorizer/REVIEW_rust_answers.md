# Answers to the blind reviews of the Rust stage

## Round 1

Reports: `REVIEW_rust_equivalence_1.md`, `REVIEW_rust_mutations_1.md` (on 5e06000).

| Finding | Answer |
|---|---|
| Equivalence 1, A1 (trusted gap): a resource shape with a type the object converter cannot resolve (an entity-typed or extension-typed attribute) made `request` and `stored` look undeclared in both phases, so a `forbid` about the object never applied, without any error | Fixed. `SchemaTypes::attribute_type` returns `Result<Option<_>, _>`: "the shape cannot be resolved" is no longer "not declared". `KubernetesEntityBuilder::new` resolves the shape of every configured resource type and fails if one does not resolve (PLAN.md D-12, the load-time check that was missing); `build_partial` and `build_concrete` propagate the error (`ToPartial::Failed` is Deny, `to_concrete = None` is the failure decision). Tests: `a_shape_with_a_type_the_converter_cannot_resolve_is_an_error_not_undeclared` (unit), `a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object` (the reviewer's reproduction). |
| Equivalence 1: the Lean vectors use Lean's table codec, so the JSON codec is exercised only by `differential.rs`, whose grammar had only Booleans and arithmetic | Taken: seven more atoms in `differential.rs` (`like`, a set, a record, an entity literal, `is`, an extension value in an `if`, strings with a quote and a non-ASCII character), so those literals are kept in residual texts and round trip. |
| Equivalence 1, notes: `encode`'s `decoded.json != json` is close to a tautology; `has_error_node` and `mentions_action` reject a record literal with a key `error` or a `Var` entry | Kept. The first is the cheap half of the round-trip check (the text parses, has the shape of a residual policy, and Cedar accepts it); fidelity of Cedar's JSON codec is the named hypothesis `CodecRoundTrip` and is tested, not proved. The second only fails closed. |
| Equivalence 1, notes: a write on a subresource that is not in the `ResourceType` list is out of scope; `principal_of` carries no `extra`; no collision check of condition ids | Recorded in the report as limits: the list of resource types and the policy store belong to stage 5c. |
| Mutations 1: 72 mutants, 60 killed, 12 survived (4 equivalent: B3, B4, B13, S17; 3 harmless: S1, S8, S10; 5 gaps: K1, K7, S2, S5, S13) | Each gap now has a test, and S1 and S8 too; re-run of the seven mutants against the new tests (scratch worktree): all killed. K1 `the_name_of_a_create_is_unknown_even_if_the_request_has_one`, K7 `the_principal_id_is_the_uid_else_a_digest_of_the_username`, S5 `the_subresource_is_known_at_authorization_time`, S8 `a_service_account_principal_has_its_namespace_and_name`, S13 `the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one` (new `tests/kubernetes_builder.rs`); S2 the exact digest in `condition_id_is_a_fixed_digest_of_the_policy_id`; S1 `the_size_limit_of_one_condition_is_exact` (10240 bytes is a condition, 10241 is not). B3, B4, B13, S17 are equivalent (the round trip in `encode` rejects what the skipped checks would). S10 (a null map value) only fails closed; no test. |

## Round 2

Reports: `REVIEW_rust_equivalence_2.md`, `REVIEW_rust_mutations_2.md` (on cf03d33).

| Finding | Answer |
|---|---|
| Equivalence 2: NO ACTIONABLE FINDINGS; 528 policy x data round trips of the JSON codec, namespace create, scopes, two mutations: nothing found | - |
| Equivalence 2, note 3: a schema that declares `request` or `stored` required fails only at request time | Taken: `KubernetesEntityBuilder::new` rejects it (one of the two is absent on every write); test in `a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object`. |
| Equivalence 2, note 4: the map vectors compare the ids of `all()`, not each list | Taken: `lean_vectors.rs` also checks that each remaining condition stays in its own list. |
| Equivalence 2, notes 1, 2, 5, 7: unlisted subresources are out of scope; no `extra` in the principal; description and condition-id limits; one ill-typed policy denies all | Recorded as limits in the report (operator configuration and the policy store, stage 5c). |
| Mutations 2: 123 edits (54 of the brief, 67 own, 2 controls), 98 killed, 25 survived: 7 equivalent (B3, B4, B13, M18, M30, M47, N17), 7 harmless details, 9 gaps from 8 root causes (M2, M12, M13 = N1, M15, M23, M37, M50, N5), the 2 controls | All gaps are test gaps, not wrong code: the reviewer's probe tests pass on the unmutated code. They are committed as `tests/kubernetes_builder_details.rs` (18 tests, full names), which also cover the harmless details M8, M19, M22, M25/N15, M29, N14. Re-run in a scratch worktree with the eight gap mutants spelled independently from their descriptions: all killed (M2 `an_update_without_a_name_has_an_unknown_name`, M12 `a_delete_has_no_request_object`, N1 `a_create_has_no_stored_object`, M15 `a_resource_of_another_api_group_is_out_of_scope`, M23 `a_null_map_value_is_dropped`, M37 `a_condition_id_has_24_hex_digits`, M50 `a_failure_of_the_kubernetes_builder_is_deny`, N5 `a_create_without_a_name_has_no_name_attribute`). |

## Round 3

Report: `REVIEW_rust_round_3.md` (review and mutations, on f08dab7, the same code as cdfd8f7 before the rebase onto 7f5df1a).

| Finding | Answer |
|---|---|
| No code defect; equivalence table SAME throughout; counterexample hunt (namespace create, 20 hostile texts, 36 rows of `static_result` against Cedar's classification, floats): nothing | - |
| 113 mutants, 90 killed, 23 survived: 12 equivalent or unreachable, 5 harmless, 6 test gaps (T1: G5, G6, G8; T2: H9; T3: C10; T4: C11), and T5 offered for E1, D1 | All six gaps and both T5 cases now have the reviewer's test (names spelled out): `service_account_and_node_principals_carry_groups_and_names`, `strings_of_the_object_are_converted_unchanged`, `a_long_from_a_float_is_an_error`, `set_of_long_and_set_of_records_resolve_from_the_schema`, `a_schema_in_the_global_namespace_resolves`, `decision_set_union_keeps_no_opinion_of_either_side`. Re-run with the eight mutants spelled independently, in a scratch worktree: all killed. |

## Round 4

Report: `REVIEW_rust_round_4.md` (72 new mutants, on 3d9c664).

| Finding | Answer |
|---|---|
| No code defect; no Rust branch differs from Lean; 24192 generated cases (18 policy bodies x effects x set sizes x data, `i64::MIN`/`MAX`) all equal `full` | - |
| 72 mutants, 60 killed, 12 survived: 4 equivalent, 5 harmless, 3 test gaps: N64 (the concrete name of a create lowercased: a forbid on `resource.name == "Admin"` lost), N60 (the check that `stored` is optional), N25 (union possible decisions, a path this authorizer never issues) | The reviewer's tests are committed: `the_name_of_a_create_keeps_its_case` and `a_schema_with_a_required_request_or_stored_is_rejected` (`tests/kubernetes_builder_name_and_schema.rs`), `a_union_of_one_unconditional_child_has_that_childs_possible_decisions` (unit). Re-run with the three mutants spelled independently, in a scratch worktree: all killed. |

## Round 5

Report: `REVIEW_rust_round_5.md` (93 new mutants of decision-changing kinds, on f65bf1f).

| Finding | Answer |
|---|---|
| No code defect; 478891 conditions maps against an independent rewrite of Lean's `evaluate` and `partiallyEvaluate`, 16000 random worlds through the real builder: no mismatch, no soundness violation, every difference from `full` off the domain and stricter | - |
| 92 mutants ran, 84 killed, 8 survived: 5 equivalent, 3 gaps that change a decision: M70 (`build_partial` writes `namespace: ""` for a cluster-scoped request), M84 (`build_concrete` the same), M85 (`build_concrete` writes `subresource: ""`): a `forbid` on `!(resource has namespace)` would be lost | The reviewer's tests are committed as `tests/kubernetes_builder_absent_attributes.rs` (3 tests). Re-run with the three mutants spelled independently, in a scratch worktree: all killed. The code was right; the tests pin it. |
| Note: a record literal with the key `error` makes a residual unencodable (a permit of that kind never allows) | Fail closed, inside what the Lean codec allows; recorded in the report. |
