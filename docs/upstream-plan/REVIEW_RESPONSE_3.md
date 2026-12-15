# Response to PLAN_REVIEW_3.md (plan rev 5)

2026-12-15. Applies the conductor's rulings and the owner's decisions of 16:00. Rev 5 uses the new numbers: old 3a/3b/3c are PR 3/4/5; old 4 (remove legacy), 5 (hardening) and 6 (reads, solver pool) are PR 6/7/8. Where this file cites the review, it gives the review's own rev-4 number in brackets.

Checked in scratch (deleted afterwards):
- F6: the existing annotations on `0543dde`.
- F11: a Docker context probe of `.dockerignore`.

The other new facts are the reviewer's measurements, cited as such.

## Findings

**F1 [major] Façade over legacy is dead code: applied (ruling).**
- PR 2's façade is a fail-closed stub with the final signatures:
  - `new(…)` → `Ok`
  - `authorize` → `NoOpinion`
  - `conditions_aware_authorize` → `Unconditional(NoOpinion)`
  - `evaluate_conditions` → `Deny`
- There is no `kca-core → old code` edge. `kca-core` is Cedar-free and I/O-free in PR 2.
- One live test (`tests/facade_stub.rs`) pins the three answers.
- PR 4 makes the façade real (≈ 40 lines) and deletes the stub and its test.
- The 18 interface tests stay ignored in PR 2 exactly as before.
- Since nothing outside the webhook calls the old code any more, the separate `kca-legacy` crate is dropped: the old code moves into `crates/webhook/src`. PR 2 shrinks from ≈ 1,600 to ≈ 1,460 lines. See plan 6.3.

**F2 [major] Two Cedar sources need lock bumps: applied (ruling).**
- "Not measured" is replaced by the reviewer's measurement in plan sections 2 and 6.4. The lock resolves after `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize`, and then holds `cedar-policy 4.5.1` (fork) and `4.15.0` (`ea938ca`).
- New PR 3 check: the 17 old tests pass on the bumped lock.
- The PR 3 text says these bumps reach the old code and the shipped binary.
- `FOLLOWUPS.md` 15 records that the list is not known to be minimal.
- The PR 2 claim "third-party versions unchanged" still holds, because PR 2 adds no Cedar.

**F3 [major] Closed-record fix: applied (ruling).**
- Plan sections 2 and 6.5 use the reviewer's wording: the principal's `extra` is the only record in the partial input, and `request`/`stored` are opaque markers (measured).
- The fix is ≈ 12 lines, in `build_partial` only.
- New PR 4 test `extra_closed_record.rs`: `extra = {b}` with `!(principal.extra has a)` gives Allow unconditionally.
- New mutant: "markers only when `extra` is empty". It is killed by that test (the reviewer's probe).
- No `absent` markers for `uid`, `subresource` or `namespace`. The PR 4 text names this as a precision limit on both pins, not a regression (`FOLLOWUPS.md` 8).

**F4 [major] "Server and contract unchanged" overclaimed: applied (ruling).**
- The plan now says "the launch contract is unchanged through PR 6": binary, image, axum/`axum_server` on `0.0.0.0:$PORT`, TLS env, probes, OpenTelemetry, `CEDAR_SCHEMA_FILE` and `CEDAR_POLICY_FILE`.
- PR 5 (6.6) has an explicit seven-item contract-delta list:
  1. response body (`conditionsChain` → `conditionalDecision`)
  2. `/conditionsreview`
  3. counters with `CEDAR_DEBUG_COUNTERS`
  4. new schema shape
  5. annotations
  6. `AUTHORIZATION_RESPONSE_TYPE` deleted
  7. reads and three verbs answered NoOpinion, with lost support named
- The reviewer's note that contract test (4) is inference stays in the plan as "checked in PR 5".

**F5 [minor] CEL env var vs the owner's rule: applied (ruling + owner decision 6).**
- CEL support stops in PR 5. `AUTHORIZATION_RESPONSE_TYPE` and its read are deleted there, with no warning.
- PR 6 deletes only the dead translation code (`cel.rs`, the CEL parts of `kube_invariants`).
- PR 7 no longer mentions the variable.
- Q3 is closed.

**F6 [minor] Annotations: applied (ruling), with one adjustment.**
- Parsing lives in `crates/webhook/src/config.rs`, which builds the `Vec<ResourceType>` for the façade. The core and the 18 tests are untouched.
- The annotation set:
  - namespace-level `@apiGroup("<group>")`
  - entity-level `@resource("<plural>")`, required for a mapped type
  - entity-level `@subresource("<name>")`, optional, default `""`
- Clash check, on `0543dde`: the generator already writes `@apiGroup` on **namespaces** (`schema/discovery.rs:37-49`) and `@kind` on entity types (`:149-160`). The old authorizer reads the namespace `apiGroup` to find a group (`cedar_authorizer/authorizer.rs:34,383`).
  - The adjustment: I kept `@apiGroup` at the namespace level, with the same key and meaning as today, instead of the reviewer's example of putting it on the entity type. This avoids a second meaning and a possible clash, and it matches what the generator already emits.
  - `@kind` is left alone and ignored by the webhook.
- Validation: `@resource` in a namespace without `@apiGroup`, or a duplicate `(group, resource, subresource)`, is a start-up error.
- Issue #16 is named as the consumer: the generator must emit `@resource`/`@subresource` (`FOLLOWUPS.md` 1).
- `e2e/cases/cedar-resource-types.json` is not brought; the annotations replace it.

**F7 [minor] Sizes: applied (ruling).**
- The builder is ≈ 230 lines, not 560. PR 4 is ≈ 1,150 lines in all, including the fix, the `{b}` test and the façade.
- PR 5 is not split (owner: fewer, plainly numbered PRs). Its commits are ordered per F8.

**F8 [minor] Which PR 5 commit is e2e-green: applied, harness first.**
- Commit 1 moves the harness, the cases, `localdev` and the Makefile node image to v1.38.0-rc.0. Every e2e case is `pending-on-webhook`, because the binary still speaks the old wire that rc.0 does not read.
  - The e2e then exits 3 with all cases pending and 0 run. The expected count is computed from the JSON, so the run is "expected-pending", not red.
  - `cargo test` passes: the binary and its HTTP table are unchanged in this commit.
- Commit 2 switches the handlers, wire, config, annotations and table fixture, deletes the CEL branch, and flips the statuses to `run`. The PR text says this tip commit is the e2e-green one.
- I chose this order over handlers-first because handlers-first leaves commit 1 with a red e2e (the old harness on `conditional_authz_4` against the new wire). Both orders keep `cargo test` green.

**F9 [minor] Impersonate entity types in the fixture: applied.**
- The translated table fixture lists `authentication::ImpersonatedUser` (`@resource("users")`) and `authentication::ImpersonatedGroup` (`@resource("groups")`). The 3 impersonate cases need them; the names are the ones in `7-reads` `e2e/cases/cedar/schema.cedarschema:162-163`.
- The 2 constrained-impersonate cases and the other lost cases are named as lost support in the PR 5 and PR 8 texts (owner decision 5).

**F10 [nit] Section 8: applied (ruling).**
- Q1 (annotations), Q2 (pin, no fork tag), Q3 (CEL) and Q6 (cvc5 1.4.1) are settled by the owner.
- Q4 (`kca-symcc` only in PR 8) and Q5 (`legacy.json` not brought) are settled as accepted recommendations.
- Section 8 now reads "Open: none", followed by the settled list.

**F11 [nit] `.dockerignore`: checked in scratch.**
- Probe: a context with `crates/core/src/lib.rs`, root `target/debug/big`, `crates/core/target/stray` and `.git/HEAD`, and `.dockerignore` = `target`, `.git`. BuildKit `COPY . /ctx`, then `find`.
- Result: the context contained `.dockerignore`, `Dockerfile`, `crates/core/src/lib.rs` and **`crates/core/target/stray`**. The root `target/` and `.git/` were excluded.
- So `COPY crates crates` needs no `.dockerignore` change, because a workspace has one root `target`. A plain `target` pattern does not exclude nested ones, so PR 0 writes `**/target`.
- The reviewer's concern holds only for stray nested target directories.

## Owner decisions of 16:00, and how they were applied

1. **Pin stays `ea938ca`, no fork tag.** Plan 1, 6.4 and 8; repin is `FOLLOWUPS.md` 6 ("repin when #2581 merges"). The fork-tag option is removed.
2. **No letter suffixes.** PR 3/4/5 replace 3a/3b/3c, and PR 6/7/8 replace old 4/5/6.
   - Branch names: `upstream-3-core`, `upstream-4-kubernetes-builder`, `upstream-5-switch`, `upstream-6-remove-legacy-and-schema`, `upstream-7-webhook-hardening`, `upstream-8-reads`.
   - Every table, the inventory columns, the owner-of-file lists, the cross-references and the `FOLLOWUPS.md` entries use the new numbers.
   - `make demo` prints "reads return in PR 8".
3. **Mapping from schema annotations.** F6, plan 6.6; former Q1 settled.
4. **cvc5 1.4.1 everywhere.** Plan 5.1, 6.1, 7.1; former Q6 settled.
5. **Five unsupported cases.** `FOLLOWUPS.md` 10 names them:
   - non-resource reads: 2 allow cases
   - `*`: 1 allow case
   - constrained-impersonate: 1 allow and 1 conditional case

   The 4 related no_opinion cases stay vacuous. PR 5 and PR 8 name them as lost support in their texts.
6. **`AUTHORIZATION_RESPONSE_TYPE=cel` deleted with CEL support.** Both happen in PR 5 (F5). PR 6 removes only dead code.

## Rulings I think are wrong

None. One adjustment within F6: `@apiGroup` stays at the namespace level, where the generator and the old authorizer already put it, instead of moving to entity types (reason above).

## Open questions for the owner

None. Plan section 8: "Open: none".

## Not checked

- `make kind` and Actions.
- The PR 2 move list on `0543dde`.
- The annotation parsing code (only the format was measured, by the reviewer).
- `cedar_policy::Authorizer` on the `test_symcc` counterexample.
- Whether the 32 translated cases reproduce their answers on the new core.
- Whether contract test (4) holds on PR 5.
