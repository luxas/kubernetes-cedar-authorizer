# Blind review 3 of UPSTREAM_PLAN.md revision 4

Reviewer: blind, report only. 2026-12-15. Rev 4 numbers are used throughout (3a/3b/3c, 4 = remove legacy, 5, 6), as the owner asked. No repo was edited, committed, pushed or branched, and the shared checkout was not touched. Scratch work was under `$KIROCREW_SCRATCH` and is deleted at the end.

Everything marked **fact** I ran or read in scratch. Everything marked **inference** I did not run.

Scratch used:
- `up/`: `0543dde` fetched over HTTPS, plus `kca-core` from `7-reads` as a path dependency on Cedar `ea938ca`.
- `r7/`: `7-reads` `f357068` with all Cedar entries on `ea938ca`, `spike` removed, rustc 1.99, cvc5 1.4.1.
- `r7old/`: the same on `99a88d5`.

## Summary

Rev 4 is close to what the owner decided. The ordering of PR 2 → 4 is mostly sound, and the 32-case split is arithmetically right. I found no blocker.

Four majors:
- F1: the legacy-backed façade of PR 2 is 180 lines that no test runs.
- F2: two Cedar sources need about eight third-party lock bumps in 3a. The plan calls this "not measured".
- F3: the closed-record fix is scoped correctly, but the plan's open "other nested records" question has an answer, and the existing test covers only half of the failure.
- F4: "the server and contract stay as they are" is overclaimed for 3c.

## Findings

### F1 [major] The façade over legacy in PR 2 is dead code that nothing runs

**Plan text** (6.3): "PR 2 implements it over `kca-legacy` (≈ 180 lines) … The tests are `#[ignore]`." Also: "`kca-core` drops `kca-legacy` and is pure from here on" (6.5).

**Evidence:**
- **Fact:** All 18 interface tests are ignored in PR 2, because they use the new schema shape that legacy cannot read. The plan itself says so.
- **Fact:** The webhook binary calls legacy directly until 3c, so nothing else calls the façade either.
- **Fact:** The façade is therefore compiled but never executed in PR 2 and 3a. "Green on its own" holds only trivially for it.
- **Fact:** Legacy's `k8s_authorizer::Attributes` (`attributes.rs:8-18`) uses a `Verb` enum, `StarWildcardStringSelector`/`CombinedResource`, and a `HashSet` of groups. `CedarKubeAuthorizer::new` takes a `kube_invariants::PolicySet` built from a `kube_invariants::Schema`, plus a `SolverFactory` (`authorizer.rs:770-790`).
- **Inference:** Mapping the new `Attributes` onto those and running an async authorizer on a current-thread runtime is well beyond a trivial 180 lines. It also makes `kca-core` depend on axum, kube, tokio, k8s-openapi and the cvc5 process spawn for two PRs.
- **Fact:** `kca-core` is described as pure, with no I/O or async.
- **Inference:** The façade's `Conditional` → `ConditionsMap` mapping is untested and cannot be checked against anything.

**Proposed change:**
- Preferred: in PR 2 the façade is a fail-closed stub with the final signatures. `authorize` and `conditions_aware_authorize` return `NoOpinion` and `evaluate_conditions` returns `Deny`.
  - It has no dependency on `kca-legacy`.
  - It has one live test for the stub.
  - The 18 tests are ignored exactly as now, and PR 3b makes the façade real.
  - The facts that the tests compile against the façade and fail without the new core are the same.
- This saves about 140 lines and removes the `kca-core → kca-legacy` edge, and with it the "Cedar-pure crate depends on two Cedar sources" situation in 3a.
- If the owner wants the façade behaviourally live in PR 2, add at least one live test against an old-shape fixture (`simple.cedarschema`), so that the 180 lines are exercised.

### F2 [major] Two Cedar sources in one lock: it works, but not without third-party bumps

**Plan text** (6.4): "the lock carries two Cedar sources for 3a to 3c … the coexistence of two is not measured, and it is the first check of 3a." Also (6.3): "third-party `Cargo.lock` versions unchanged".

**Evidence (fact):**
- **Setup:** `0543dde` root package, plus a workspace member `kca-core` from `7-reads` on `cedar-policy` `ea938ca` (features `tpe`) as a path dependency of the root package.
- **Plain `cargo build`:** it fails to resolve. The old lock holds `semver 1.0.26`, `pretty 0.12.4`, `chrono 0.4.41` and others, while `cedar-policy 4.15.0` at `ea938ca` needs `semver ^1.0.28`, `pretty ^0.12.5` and so on.
- **Fix found:** `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize` resolves it. The lock then holds `cedar-policy 4.5.1` (fork `792e6d2`) and `4.15.0` (`ea938ca`) side by side.
- **Result:** the workspace builds. The 17 original tests of `0543dde` pass on the bumped lock (`17 passed`). The `kca-core` tests that I could run in that layout pass: 39 in-file, `fail_closed` 16, `differential` 1, `kubernetes_builder` 6, `absent_attributes` 3, `details` 19, `name_and_schema` 2 and `principal_version_verbs` 7, the last 7 with the fix applied only in scratch `r7`.
- **Layout failures:** the `kubernetes_shapes` and `lean_*` targets failed in my layout. The cause is the relative data-file paths, which I did not fix, so they say nothing about the plan.

**Consequence:**
- 3a's lock diff is not "a 2nd Cedar source". It is at least eight third-party bumps, including `chrono`, `regex` and `serde_with`, which the old code and the shipped binary also use.
- The "`cargo metadata` diff empty" check of PR 2 does not carry over to 3a.
- A CI that runs `--locked` needs the lock committed in 3a.

**Proposed change:**
- Replace the "not measured" risk with the measured one and the exact `cargo update -p …` list. Add "17 old tests pass on the bumped lock" as a 3a check.
- Say in the 3a PR text that the bumps affect legacy and the binary.
- Optionally move the `kca-schema` and legacy pin switch earlier. This is not needed, since coexistence works.

### F3 [major] The closed-record fix: scope is right for `extra`; the "other nested records" question has an answer; the test is half-covering

**Plan text** (6.5): "declared-but-missing `extra` keys written as `partial` `absent` markers in `build_partial` only (≈ 20 lines …). The other nested records of the partial input are checked the same way." Also (section 2): "`request`/`stored` objects may need the same treatment … not proven."

**Evidence:**
- **Fact: failing test reproduced.** `7-reads` on `ea938ca` gives 181 passed, 1 failed, 1 ignored. The failure is `username_uid_and_extra_are_principal_attributes_in_both_phases` at `:105`.
- **Fact: the fix works.** I applied a minimal fix in scratch, in `build_partial` only. After `principal_of`, for the principal's `extra` attribute, it inserts `partial_marker("absent")` for every declared key (from `schema_types.attribute_type(principal_type, "extra")`) that the user lacks. It is 12 lines. The whole workspace then passes (183 passed, 0 failed, 1 ignored: the 181, the fixed test, and one probe I added). The concrete path is untouched, so the 3 concrete-path tests the naive version broke stay green.
- **Fact: request/stored need no fix.** The partial input writes `request` and `stored` as whole-attribute markers (`present`, `absent`, `unknown`; `kubernetes.rs:247-251`), not as records. They are opaque and unknown by design. The residual `resource.request has v1` stays conditional on `ea938ca`, as it must (my probe returned a conditions map).
- **Fact: the principal's `extra` is the only record literal in the partial entity JSON.** Its attributes are `username`, `groups` (a set), `uid`, `serviceAccount*`, `nodeName`. So the answer to the plan's open question is: no other nested record exists.
- **Fact: the other optional attributes were already open on both pins, so this is not a regression.** I probed `ea938ca` and `99a88d5`. A principal without `uid`, and a resource without `subresource` or without `namespace`, give a conditional decision for `!(principal has uid)`, `!(resource has subresource)`, `!(resource has namespace)`. They did so at `99a88d5` too. Only `extra` changed.
- **Fact: the half-covering test.** The existing test uses an empty `extra` only (`user_with_extra(&[])`).
  - I probed a user with `extra = {b}` and a policy testing `!(principal.extra has a)`. It was conditional on `ea938ca` without the fix and `Allow` with it.
  - So a fix that adds markers only when `extra` is empty would pass the existing test and still be wrong.
  - Also, the `delete` assertion at `:103` passes even without the fix, so the failing assertion at `:105` is the `update` (partial) path alone.

**Proposed change:**
- Replace the "other nested records are checked the same way" sentence with: "the principal's `extra` is the only record in the partial input; `request`/`stored` are opaque markers (measured)".
- Add to 3b one deterministic test: a user with a different declared key (`{b}`) and a policy `!(principal.extra has a)` → `Allow` unconditionally. Add the mutant "markers only for empty `extra`".
- Mention in the PR text that `uid`/`subresource`/`namespace` absent stay unknown on both pins. This is a precision limit, not a bug of the stack. Whether to write `absent` markers for them is the owner's call; I do not recommend it for this stack.

### F4 [major] "Server and contract unchanged through PR 4" is overclaimed for 3c

**Plan text** (rev 4 header, 6.6): "The server stays exactly as it is through PR 4." Also: "Changed: the body of the `/authorize` handler … Added: `POST /conditionsreview` … opt-in `GET /debug/counters`."

**Evidence (fact, from the plan itself):**
- The `/authorize` response body changes: `conditionsChain` is replaced by `conditionalDecision`. The plan says "the wire changes by design".
- `CEDAR_SCHEMA_FILE` must now be in the new schema shape. Old schema files stop loading.
- With Q1(a), the schema also needs annotations.
- Two routes are added.
- `AUTHORIZATION_RESPONSE_TYPE` becomes inert.
- All reads change from answered to `NoOpinion` (the plan names this regression).
- The table of "unchanged" tests does not include the `tests/http_contract.rs` test (4) case "echoes `apiVersion`/`kind`", which the plan marks as inference.

Axum, the TLS env, the bind address, the probes, OpenTelemetry, the binary and the image really are unchanged. The launch contract is. The behavioural contract is not.

**Proposed change:**
- Reword it to "the launch contract (binary, image, listener, TLS and probe settings, `PORT`, `CEDAR_*` file variables) is unchanged through PR 4. The request/response and file-format contracts change in 3c, listed in the PR text".
- Give the 3c PR description an explicit "contract delta" list (response body, schema shape, annotations, two routes, `AUTHORIZATION_RESPONSE_TYPE`, reads) so that the review does not read "unchanged" as a promise.

### F5 [minor] CEL variable: the plan contradicts the owner's new rule

**Plan text** (6.6): "Setting the variable has no effect from 3c on; a start-up warning says so (Q3 …). The variable itself goes with the contract work in PR 5." Also Q3 (still listed as open).

**Evidence:** The owner decided: "Support for `AUTHORIZATION_RESPONSE_TYPE=cel` is deleted in the same PR that removes CEL support." In the plan, CEL support stops working in 3c (the branch leaves `main.rs`), the translation code goes in PR 4, and the variable goes in PR 5, in three different PRs.

**Proposed change:** Pick the PR where CEL support stops. By the plan's own mechanics that is 3c, since the new handler cannot emit CEL. Delete the variable and its read there, with no warning. PR 4 deletes only the now-dead translation code, and PR 5 drops its remark. Q3 closes. If the owner reads "CEL removal" as PR 4, then the 3c handler needs a CEL branch, which is the opposite of the plan.

### F6 [minor] Q1(a): annotations are fine at `ea938ca`; the plan has two loose ends

**Plan text** (section 8 Q1): "read by the builder from the schema JSON … (inference, not checked)".

**Evidence (fact):**
- **Probe:** `@resource("configmaps") @group("") entity ConfigMap = {…}` in `SchemaFragment::from_cedarschema_str` gives `to_json_value()` with `{"core":{"entityTypes":{"ConfigMap":{"shape":…,"annotations":{"group":"","resource":"configmaps"}}}}}`.
  - The JSON re-parses to the same value.
  - Source: `EntityType.annotations` at `json_schema.rs:632`.
- **Existing converter:** `SchemaTypes::from_schema_json` (`object_converter.rs:45-59`) reads `entityTypes.<n>.shape` and ignores `annotations`, so annotations do not disturb it.
- **Limit:** annotations on the empty namespace are rejected (`json_schema.rs:124`), but that is about namespace-level annotations.

**Loose ends:**
- (1) The façade signature takes `resource_types: Vec<ResourceType>` and the 18 tests must stay unchanged. So the annotation parsing belongs in the webhook `config.rs` (it builds the `Vec`), not in the core builder as Q1(a) says. This also avoids a second schema parse in the core.
- (2) A `ResourceType` has three fields (`api_group`, `resource`, `subresource`). A single `@resource("configmaps")` cannot carry them, so the plan should name the annotation set (for example `@apiGroup`, `@resource`, `@subresource`). The old code already uses an `apiGroup` annotation (`authorizer.rs:37`), so check for a clash with it.

Also: `kca-schema`'s generator will not emit annotations. That is issue #16 (FOLLOWUPS 1) and should be named as the consumer of the follow-up.

### F7 [minor] Sizes: the figures hold, with one wrong number and one distribution problem

**Plan text:** 3a ≈ 1,960, 3b ≈ 1,200, 3c ≈ 2,000; "builder (≈ 560 more lines)".

**Evidence (fact, `wc -l` on the `5-rust-webhook` state):**
- **3a:** `authorizer.rs` 266 + `cedar_adapter.rs` 671 = 937. Tests: `common/mod.rs` 173 + `fail_closed` 415 + `differential` 224 + `lean_vectors` 206 = 1,018. Total 1,955. ✓
- **3c:** `wire.rs` 377 + `service.rs` 165 + `mapping.rs` 357 + `service.rs` tests 371 + `common` 75 = 1,345, consistent with the plan's component list.
- **3b:** `kubernetes.rs` is 322 lines in total at `5-rust-webhook`. With the 90 data lines already in PR 2, the builder is about 230 lines, not 560. `object_converter.rs` 324, `details` 175, `shapes` 285, `to_concrete` about 40, façade 40: about 1,100 in all. So the total ≈ 1,200 is right and the 560 is a stale sub-figure.

**Distribution:** 3c bundles the wire format, the service, the handler glue, the harness move to v1.38.0-rc.0, the flow files, and 800 lines of webhook tests. It is the biggest unit by kind. The plan already has two commits in it. Splitting into "handlers and wire (≈ 1,000)" and "harness and flow on v1.38 (≈ 1,000)" would make each PR review-sized, if the first can stay green without the harness. It can: the e2e is per tip, and the first part would keep the `conditional_authz_4` e2e (but see F8).

**Proposed change:** fix the 560 → about 230, and consider the 3c split.

### F8 [minor] 3c's first commit breaks the PR 1 e2e: say so

**Plan text** (6.6): "Commit order (each passes `cargo test`; e2e at the tip): (1) handlers on `kca-core` … (2) harness + cases + flow."

**Evidence (inference, from the plan's own text):** After commit (1) the binary no longer speaks the old `/authorize` conditional wire and has no CEL. The PR 1 e2e on `conditional_authz_4` (CEL-only, `AUTHORIZATION_RESPONSE_TYPE=cel`) can only pass again after commit (2) moves the harness to rc.0. That is acceptable under "e2e at the tip", but then the commit-1-only state is not independently e2e-green. This matters if 3c is split (F7).

**Proposed change:** write it in the PR text, or put the harness commit first with the cases flagged pending.

### F9 [minor] 32-case table: the arithmetic is right; one dependency is not stated

**Plan text** (6.6 table).

**Evidence (fact):** I recomputed from the cross-tab in section 2.
- Live on 3c: create (1 conditional + 2 no_opinion) and impersonate (1 allow + 2 no_opinion) = 6, with allow 1, conditional 1, no_opinion 4. ✓
- Ignored: allow 11 + conditional 1 = 12, split 7 resource reads (get 3, list 1, watch 3), 2 non-resource, 1 `*`, 2 constrained-impersonate. ✓
- Vacuous: no_opinion 18 − 4 = 14, split 10 + 2 + 1 + 1. ✓
- `WRITE_VERBS` includes `impersonate` (`kubernetes.rs:41-42`), so impersonate is a live case on the new core.

**Not stated:**
- (1) Impersonate cases need `authentication::ImpersonatedUser` in the translated fixture's schema and annotations. This is data, but the plan says "inputs unchanged" and does not list that type.
- (2) The 2 constrained-impersonate "ignored" cases and the 5 follow-ups the owner now defers should be named in the 3c PR text as lost support. FOLLOWUPS 10 does.

**Proposed change:** one sentence on the impersonate entity type in the fixture list.

### F10 [nit] Section 8 Q-list is stale after the owner's answers

Q1 (annotations), Q2 (pin accepted, no fork tag), Q3 (see F5) and Q6 (cvc5 1.4.1) are decided. Move them to "settled". What remains is Q4 (`kca-symcc` before PR 6) and Q5 (`legacy.json`). Also state the 5 unsupported cases as follow-ups, as the owner decided.

### F11 [nit] PR 2's e2e step

"`docker build .` and the PR 1 e2e must pass" in PR 2 is right. Add that the PR 2 `Dockerfile` also needs the `crates/` dirs in `.dockerignore` handling (PR 0 creates it with `target`, `.git` only). I did not check this; it is an inference.

## Answers to the five questions

**1. Green on its own, in order?**
- **PR 2:** yes if the façade is a stub (F1). With the legacy-backed façade it compiles in all likelihood (the legacy `Attributes` fields are `pub`), but nothing runs it (inference, not built).
- **3a:** two Cedar sources coexist. It needs the bumps of F2 (fact).
- **3b:** I could not run the unchanged tests with `#[ignore]` removed on a no-reads core. The `7-reads` tests that correspond pass on `ea938ca` with the F3 fix.
- **3c, 4:** not built. The table split is right (F9).

**2. Closed-record fix:** scoped correctly for `extra`. No other record needs it, and the request/stored objects are opaque markers. The test must be widened (F3).

**3. Server and launch contract through PR 4, including `/conditionsreview` and counters:** the launch contract is unchanged. The behavioural contract changes in 3c (F4).

**4. Sizes:** plausible (F7). 3a 1,955 matches. 3b is about 1,100 to 1,200. 3c is the largest unit and could split.

**5. Q1 to Q6:** now decided by the owner. Q1(a) is feasible at `ea938ca` (F6). Q3 contradicts the owner's CEL rule (F5).

## Claims I checked and found correct

- `7-reads` on `ea938ca`: 181 passed, 1 failed, 1 ignored. The single failure is `username_uid_and_extra_are_principal_attributes_in_both_phases` (**fact**, reproduced).
- Cause: the open `extra` record; `0810fcdf` semantics are in `tpe/value.rs` (`closed`, `attr`, `close`).
- The fix belongs in the partial path only. My 12-line version fixed the test and broke nothing (183/0/1 with my probe).
- The 32-case cross-tab and the 6 live / 12 ignored / 14 vacuous split on 3c.
- 3a's file sizes (937 + 1,018).
- The pure types import only `crate::` modules (`decision`, `conditions_aware_decision`, `conditions_map`).
- 3a's `authorizer.rs`, `cedar_adapter.rs` and its tests do not reference `kubernetes` or `object_converter`, so 3a is separable.
- `ea938ca` has entity-type annotations in the schema JSON (F6).
- `0543dde` builds and passes 17/17 on the bumped lock together with a second Cedar (F2).

## What I did not check

- `make kind`, kind against the 1.35-dev tree, `conditional_authz_4`, GitHub Actions, cgroup v2, and any Docker build.
- Whether the old-code façade compiles in PR 2. I read the legacy API but did not write it.
- The PR 2 move edits on `0543dde` (the plan's own first step), and `docker build .` after them.
- 3b with `#[ignore]` removed on the no-reads core, and 3c and PR 4 at all. I built `7-reads` only (reads included), not `5-rust-webhook` on `ea938ca`.
- Whether the translated table fixture reproduces each of the 32 expected answers on the new core.
- `tests/http_contract.rs` case (4), which the plan itself marks as inference.
- The v1.38 wire format, the harness sizes (the figure ≈ 250 for 3c), and the flow-file edits.
- The "7 ahead, 2 behind" divergence of `ea938ca` from `99a88d5`, and the state of Cedar PR #2581.
- Licence, CLA, fmt and clippy.
- The scrub gate regex against real files.
- Why cargo's resolver needed the specific list of eight bumps; I only found a list that works, not the minimal one.

## Owner decisions received during the review

No finding contradicts the decisions on the pin, the annotation mapping, cvc5 1.4.1, the renumbering or the five follow-up cases. F5 concerns the CEL rule. F10 asks to move the decided questions out of section 8.
