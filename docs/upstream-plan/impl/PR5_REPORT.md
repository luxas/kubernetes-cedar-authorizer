# PR 5 report: `upstream-5-switch`

Date 2026-12-15. Base: `upstream-4-kubernetes-builder` at `9eea13b` (PR 4). cvc5 1.3.1 throughout.

## Branch and PR

| Branch | Head | PR |
|---|---|---|
| `upstream-5-switch` | `9c3febe` | [#23](https://github.com/luxas/kubernetes-cedar-authorizer/pull/23), draft, base `upstream-4-kubernetes-builder` |

Worktree: `/local/home/luxask/code/wt/kca-upstream-5`. Workflow copies: `impl/workflows/upstream-5-switch/.github/workflows/{ci.yml,e2e.yml}`, unchanged from PR 4. `e2e.yml` still runs the e2e of #18, which does not work against this webhook (see "e2e"). Its `make node-image K8S_SRC=...` step still works: `K8S_SRC` is now ignored and the node image is built from the rc.0 tarball. Nothing under `.github/workflows` was pushed.

## Scope change during the PR (conductor, 18:xx)

The e2e harness is being ported from Python to Rust, with the case files moving from JSON to YAML, in #18 by another chat. I had not touched the harness. So PR 5 has **no harness or case-file commits**: the rc.0 move of `e2e/` and the v1.38 cases wait for #18 and will be done on the Rust harness when restacking. Tests that run the webhook in process are called integration tests.

## Commits (Co-authored-by trailer, `git commit -F`)

| Commit | What | stable | 1.89.0 | check-test-targets | fmt |
|---|---|---|---|---|---|
| `bcfc88f` | Add the v1.38 review handlers on kca-core, with the resource mapping from schema annotations (`wire.rs`, `service.rs`, `config.rs`; integration tests `mapping` 7, `service` 16, `annotations` 4, `read_pins` 2; the binary does not use them yet) | 159 passed, 0 failed, 0 ignored, 0 warnings | 159 / 0 / 0, 0 warnings | exit 0 | clean |
| `2ad22a9` | Switch the webhook to kca-core and the v1.38 wire; remove the CEL response type (`main.rs`, the case table on the new fixture, `AUTHORIZATION_RESPONSE_TYPE` out of the Makefile and the static pod, README webhook section) | 158 / 0 / 0, 0 warnings | 158 / 0 / 0 | exit 0 | clean |
| `9c3febe` | Move the local development cluster to Kubernetes v1.38.0-rc.0 (`localdev/`, `make node-image` from the tarball, demo command 5 skipped, README Quickstart) | 158 / 0 / 0, 0 warnings | 158 / 0 / 0 | exit 0 | clean |

158 vs 159: the table had two tests (default and CEL response type); now it has one.

## Tests run per target (tip `9c3febe`)

| Crate | Target | Passed |
|---|---|---|
| kca-core | lib 39, `differential` 1, `extra_closed_record` 1, `fail_closed` 16, `kubernetes_builder` 6, `_absent_attributes` 3, `_details` 19, `_name_and_schema` 2, `kubernetes_principal_version_verbs` 7, `kubernetes_shapes` 5, `kubernetes_to_concrete` 2, `model_decoding` 3, `reference_vectors` 3 | 107 |
| kca-schema | lib 8 (`schema_gen` bin 0) | 8 |
| kca-webhook | lib 8 (bin 0), `authorize_cases` 1, `http_contract` 4, `symcc_smoke` 1, `mapping` 7 (new), `service` 16 (new), `annotations` 4 (new), `read_pins` 2 (new) | 43 |

0 ignored in the workspace.

## The case table (`authorize_cases.rs`, 33 cases)

Each case has a `status` in `tests/data/authorize_cases.json`:

| Status | Count | Which |
|---|---|---|
| live | **6** | the 3 `create` cases (service account in its own namespace: conditional; another namespace: no_opinion; supersecret namespace: **deny**), the 3 `impersonate` cases (users with `oidc:`: allow; users without, groups: no_opinion) |
| ignored, with reason | **12** | allow or conditional on verbs answered NoOpinion: resource reads 7, non-resource 2, `*` 1, constrained impersonation 2 |
| vacuous, with reason | **15** | no_opinion on those verbs: resource reads 10, non-resource 2, `*` 2, constrained impersonation 1 |

The test prints `cases: live 6, ignored 12, vacuous 15; detail rows: 2` and asserts those counts. The 33rd case (admin, `*`, supersecret, added in the PR 1 fix round) is vacuous. The plan counted 14 vacuous over 32 cases, so this is plus 1.

**Changed expected outcome** (conductor's decision): `serviceaccount-cannot-create-pods-in-the-supersecret-namespace`, `no_opinion` -> `deny`, with a `note` in the JSON: a matching forbid is Deny; the earlier authorizer answered it NoOpinion. **Mutant**: the webhook answering Deny as NoOpinion (the earlier fold, in `wire::unconditional_status`) fails exactly that table case ("expected deny, got no_opinion"), and also 1 mapping and 5 service tests.
The PR 1 e2e case `rbac-forbid-beats-rbac-grant` is not made live here. It stays pending, because the rc.0 port of the e2e harness and its case files is held for the Rust harness of #18. It should be made live when that port lands.

Fixture: `tests/data/table.cedarschema` and `table.cedar` translate `simple.cedar` to the new schema shape with annotations, including `authentication::ImpersonatedUser` (`@resource("users")`) and `ImpersonatedGroup` (`@resource("groups")`). One translation is not literal. The service-account create permit asked a label of the **namespace** object, which the builder does not show to policies, so the translation asks the same label of the **pod** in the request (`serviceaccounts-allowed=true`). The answer stays conditional. Policies on non-resource paths and constrained impersonation have no counterpart (the verbs are answered NoOpinion).

Detail rows: the conditional row checks `status.conditionalDecision` (type `ConditionsMap`, one Allow condition of type `kubernetes.cedarpolicy.com/residual-policy` whose text contains `serviceaccounts-allowed`, and top-level `allowed` false, `denied` and `reason` unset). The allow row now uses a live case (the `oidc:` impersonate allow), because its old case (superadmin, `*`) is now ignored. The 3 CEL rows are removed. The reviews are sent with `authorizationOptions.handledDecisionTypes` of all five types, as a v1.38 API server sends them.

## Mutants (deterministic, scratch worktree, each reverted; `impl/PR5_mutants.log`)

| Mutant | Tests that fail |
|---|---|
| W1 the conditions route accepts any apiVersion and kind | `service::what_is_no_review_is_a_400_and_echoes_nothing` |
| W2 an undecodable decision is answered Allow | `service::a_decision_that_cannot_be_read_is_answered_deny` (added in `bcfc88f`: the first run showed W2 survived) |
| W3 the conditions route always answers Allow | 8 (service 3, mapping 5) |
| W4 the fold removed (conditions sent to every client) | `service::a_conditional_decision_goes_only_to_a_client_that_handles_all_five_types`, `mapping::every_subject_access_review_field_...` |
| W5 a panic answered Allow | `service::a_panic_in_the_evaluation_fails_closed_on_both_endpoints` |
| W6 the SubjectAccessReview route accepts any apiVersion and kind | `service::what_is_no_review_is_a_400_...` |
| W7 a `@resource` without `@apiGroup` accepted | `annotations::a_resource_in_a_namespace_without_api_group_stops_the_start` |
| W8 duplicate resources accepted | `annotations::two_entity_types_for_one_resource_stop_the_start` |
| W9 policies not validated against the schema | `service::a_policy_that_does_not_fit_the_schema_stops_the_start_and_is_named` |
| W10 `@id` ignored | `service::policy_ids_are_the_id_annotation_or_the_position` |
| Deny answered as NoOpinion | table case above, plus 6 integration tests |

**Not run:** the e2e mutants (always-Allow, always-Deny, always-NoOpinion, flipped expectation each failing the e2e), because the e2e for rc.0 is held (see below). The always-Allow and always-NoOpinion behaviour of the routes is covered at the integration level by W3 and the table.

## e2e

**Not run.** The kind e2e of #18 (Python, `conditional_authz_4`, CEL) does not work against this webhook, and its rc.0 port is held for the Rust harness of #18. Because of that, the plan's profiles (`active`, `gate-off`, `enforcer-off`) were not run. As a substitute I ran the local development flow on rc.0, in the next section.

## Local development flow on v1.38.0-rc.0 (cgroup v1 host)

`make kind demo KIND_CONFIG=localdev/kind-cgroupv1.yaml` with the node image `kindest/node:v1.38.0-rc.0-conditional-authorization` (already present; `make node-image` would rebuild it from the tarball and was not run). I checked `docker ps` first: other chats had `kca-pr1-owner-control-plane` and `wp-e2e-control-plane`, which I did not touch. Log: `impl/PR5_make_kind_demo.log`.
- The first run failed command 1: `kubectl create -f` validates client-side by listing CRDs. That is a read, now NoOpinion, and with `failurePolicy: Deny` and no RBAC it is forbidden. The old policy file had a "temporary hack" permit for that list. Fix: `--validate=false` on command 1 (demo and README).
- Second run: commands 1 to 4 PASS; command 3 (basic-auth secret create) is allowed through the conditions enforcer, so `/conditionsreview` works; command 5 SKIPPED; `demo: all checks passed`.

## Scrub

Sources: `wire.rs`, `service.rs` and the integration tests from `5-rust-webhook`; `config.rs` and the read pins are new. Removed: README/E-11 references, "blind review N, MINOR/NIT" notes in test docs, the `kca_webhook` crate name (now `kubernetes_cedar_authorizer`, the lib name kept from before). The widened gate (`impl/tools/scrub_gate.sh`) over `9eea13b..9c3febe`: **0 hits**. Commit messages and PR text: 0 hits (gate plus "stack", "plan", "spike").

## Deviations from plan 6.6

1. **No harness or case-file commits** (conductor's change of plan): `e2e/` is untouched, the 45 v1.38 cases, `pending-on-reads`/`pending-on-fixture`, `e2e_policies.rs` and the commit order "harness first" wait for #18. Consequence: the e2e of #18 does not pass at this tip.
2. **One table expectation changed** (forbid -> deny), on the conductor's decision.
3. **`config.rs`** reads one policy file (`CEDAR_POLICY_FILE`, ids from `@id`), not a directory, and no resource-types file: the plan's annotations replace it. The env checks of `5-rust-webhook`'s `config.rs` (`LISTEN_ADDR`, client CA) are left for PR 7. Their 3 tests and the test-directory test are not brought, and 3 new tests are added (empty file, invalid policy named, `@id`), so `service` has 16 tests, not 18. One of the 16 is new: the undecodable-decision test.
4. **`KubernetesAuthorizer` does not validate policies against the schema**, so `config.rs` validates them before building it (two parses at start). The core is unchanged, as the plan asks.
5. **`wire.rs`**: `into_attributes` fills `..Default::default()` for the version and selectors, which only reads use.
6. **Annotation parsing**: about 90 lines in `config.rs` with the policy-file reading, plus 4 tests (plan ≈ 40 + 4).
7. **localdev**: `build-node-image.sh` and `versions.env` live in `localdev/`, not `e2e/`. `failurePolicy` is `Deny`. The authorization config is `apiserver.config.k8s.io/v1`. The kind feature gates `AuthorizeNodeWithSelectors` and `AuthorizeWithSelectors` are dropped: the rc.0 kubelet rejects them as unknown.
8. Size: 2,302 lines added and 335 deleted, measured with `git diff --numstat 9eea13b..9c3febe`. JSON, `Cargo.lock` and the localdev schema are excluded; the 5,500-line old localdev schema is replaced by 45 lines. The plan estimated about 2,050 with the harness.

## Follow-ups

- The rc.0 harness, the 45 v1.38 cases and the translated `old/*` cases, `e2e_policies.rs`, and the e2e mutants and profiles: on the Rust harness after #18.
- `FOLLOWUPS.md` 16 (policy ids per group vs the earlier harness) changes: ids now come from `@id`.

## Not run or not checked

The kind e2e (all profiles), e2e mutants, `--repeat 5`, GitHub Actions, cgroup v2, arm64, `make node-image` (the tarball download), `make local-docker`.
