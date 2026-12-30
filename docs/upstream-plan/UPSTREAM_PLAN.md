# Plan: a Rust-only stack of draft PRs on upstream `main`

Status: PLAN ONLY. No branch, commit or push was made. Revision 5, 2026-12-15, with the cvc5 decision of 17:00 applied (below).

**cvc5 decision (owner, 2026-12-15 17:00, revised 18:50 during PR 3, applied to this file).** PR 0 to PR 5 use cvc5 **1.3.1**; PR 6, the PR that removes the Cedar fork of the old code, moves to **1.4.1**. The rule: use 1.3.1 where the old code is green, and bump cvc5 together with Cedar. The fork (792e6d2) cannot decode a model in which an optional attribute with an empty record type is present (`((as some (Option R1)) R1)` gives `DecodeModel(UnknownLiteral(..))`, HTTP 500); cvc5 1.4.1 picks such a model for 2 table cases, 1.3.1 does not, and a policy that forces the attribute makes 1.3.1 produce it too. `test_is_authorized` hid this because an error became NoOpinion (PR 0 fix: errors fail the test). PR 3 adds `crates/core/tests/model_decoding.rs`: the pin decodes that model, on cvc5 1.3.1. PR 6 re-runs the suite on 1.4.1. Workflow files are pushed by the owner; copies per branch are in `impl/workflows/`.

**Changed 2026-12-15 (rev 5).** This revision answers `PLAN_REVIEW_3.md` (details per finding in `REVIEW_RESPONSE_3.md`) and applies the owner's decisions of 16:00:
- **Renumbering.** No letter suffixes. Old 3a, 3b, 3c are now PR 3, 4 and 5. Old 4 (remove legacy) is PR 6, old 5 (hardening) is PR 7, and old 6 (reads and solver pool) is PR 8.
- **Settled.** The Cedar pin stays at `ea938ca`; the fetchability risk is accepted, with a follow-up to repin when #2581 merges. The resource mapping comes from schema annotations, parsed in the webhook's `config.rs`. cvc5 is 1.4.1 everywhere. The five cases that stay unsupported become follow-ups and are named as lost support in PR 5 and PR 8.
- **CEL.** CEL support stops in PR 5, and `AUTHORIZATION_RESPONSE_TYPE` and its read are deleted there, with no warning. PR 6 deletes only the dead translation code.
- **PR 2 façade.** It is a fail-closed stub, with no dependency on the old code, and the old code stays inside `crates/webhook`, so there is no `kca-legacy` crate.
- **PR 3 lock.** The measured lock bumps go in, with the 17 old tests passing on the bumped lock.
- **PR 4.** It gets the `{b}` extra-key test and the "markers only for empty `extra`" mutant.
- **"Unchanged".** The plan now says "launch contract unchanged through PR 6". PR 5 has an explicit contract-delta list.
- **PR 5 commits.** The harness commit comes first, with cases pending.
- **Corrections.** The builder size is about 230 lines, not 560. The impersonated entity types are in the fixture list. The `.dockerignore` was checked.
- **Section 8.** No open decisions remain.

Rev 4 applied the owner's answers to Q2 to Q8. Rev 3 answered `PLAN_REVIEW_2.md`. Rev 2 moved the base to upstream `0543dde`.

## 1. Sources

| Source | Commit | How |
|---|---|---|
| Base | upstream `cedar-policy/kubernetes-cedar-authorizer` `main` `0543ddee4fd6` (merge of PR #49) | Fetched by sha over HTTPS into scratch, deleted afterwards. The shared checkout was not touched. |
| Owner's Kubernetes branch | `luxas/kubernetes` `conditional_authz_4` `38ee80602331` | 1 commit on `master`, with merge base `808d320` (2025-10-30), so it is a 1.35-dev tree |
| Rewrite | `7-reads` `f357068`. `5-rust-webhook` `2a3139a` is the state without reads, used for PR 3 to PR 5. | `git show 5-rust-webhook:<path>` |
| Cedar pin | `cedar-policy/cedar` `ea938ca4f27f`, the head of open PR #2581, branch `stack/tpe-api-json-cli` (owner: kept, risk accepted) | Commits after the old pin `99a88d5`: `163d30db`, `da79dfa9`, `0810fcdf` (closed flag on `PartialRecord`), `e0a81015`, `40db247b` (JSON format for partial entities), `7fa1c63b`, `ea938ca4` |
| kind | v0.29.0 2025-05-21, v0.31.0 2025-12-18, v0.33.0 2026-08-26 | GitHub API |
| cvc5 | 1.3.1 (PR 0 to PR 5) and 1.4.1 (PR 6 on), `Linux-x86_64-static` and `Linux-arm64-static` (HTTP 200); sha256 of 1.3.1: x86_64 `1a1cda20…3ed1`, arm64 `fe2b6618…f6f2` | `curl -I` |
| Issue #16 | "Align schema generation with the authorizer" | `FOLLOWUPS.md` 1 |

## 2. Measured facts

**Base `0543dde`:**
- 17 passed, 0 failed, 0 ignored, on two runs with a clean tree. This holds on rustc 1.89.0 (my run) and on 1.88.0 (the reviewer's).
- With cvc5 off `PATH`, exactly 2 tests fail: `symcc.rs:604` and `authorizer.rs:1128`.
- The `test_symcc` swap mutant still passes.
- Seven golden writers exist.
- The CEL code is `cel.rs` (422 lines; its test module at `:304` is commented out), the CEL parts of `kube_invariants.rs`, and the `AUTHORIZATION_RESPONSE_TYPE` branch in `main.rs:225-282`.
- Schema annotations already in use:
  - The generator writes `@apiGroup("<group>")` on each **namespace** (`schema/discovery.rs:37-49`) and `@kind("<Kind>")` on each **entity type** (`:149-160`).
  - The old authorizer finds a group's namespace by its `apiGroup` annotation (`cedar_authorizer/authorizer.rs:34,383`).
- The 32 cases of `test_is_authorized`, by verb and expected answer:

  | Verb | allow | conditional | no_opinion |
  |---|---|---|---|
  | get on a resource | 3 | 0 | 5 |
  | get on a non-resource path | 2 | 0 | 2 |
  | list | 1 | 0 | 3 |
  | watch | 3 | 0 | 2 |
  | `*` | 1 | 0 | 1 |
  | constrained-impersonate | 1 | 1 | 1 |
  | create | 0 | 1 | 2 |
  | impersonate | 1 | 0 | 2 |
  | **total** | 12 | 2 | 18 |

**Two Cedar sources in one lock** (reviewer measured, fact):
- With `0543dde` plus `kca-core` on `ea938ca`, the lock does not resolve as it is.
- It resolves after `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize`. The lock then holds `cedar-policy 4.5.1` (fork `792e6d2`) and `4.15.0` (`ea938ca`).
- The 17 old tests pass on the bumped lock, and the `kca-core` tests run in that layout pass.
- The list works, but the reviewer did not establish that it is the minimal one.

**`7-reads` on `ea938ca`:**
- 181 passed, 1 failed, 1 ignored.
- The failure is `username_uid_and_extra_are_principal_attributes_in_both_phases:105`. Commit `0810fcdf` makes records in a partial input open, so `principal.extra has "k"` is unknown when `extra` is empty.
- The reviewer's 12-line fix in `build_partial` only writes a `partial`/`absent` marker for each declared `extra` key the user lacks. With it, the whole workspace passes (183/0/1 including a probe). My naive version in the shared principal builder broke 3 concrete-path tests.
- **Scope (measured by the reviewer):**
  - The principal's `extra` is the only record in the partial input.
  - `request` and `stored` are whole-attribute markers (`kubernetes.rs:247-251`), opaque by design.
  - A principal without `uid`, or a resource without `subresource` or `namespace`, gives a conditional decision on both `99a88d5` and `ea938ca`. That is a precision limit and not a regression; no markers are added for them.
- **Coverage gap:** the existing test covers only an empty `extra`. A user with `extra = {b}` under `!(principal.extra has a)` is conditional without the fix and Allow with it.

**Docker context (my check, F11):**
- `.dockerignore` with `target` and `.git` excludes the root `target/` and `.git/`. It includes `crates/**`, and it also includes a nested `crates/*/target/` (busybox `COPY . /ctx; find`).
- A workspace has one root `target`, so `COPY crates crates` needs no change. PR 0 still writes `**/target` to be safe.

## 3. Stack at a glance

"Non-data" lines are lines added or changed in `.rs`, `.toml`, `.py`, `.sh`, `Makefile`, `Dockerfile`, `.yaml` and `.md` files. Deleted files are counted separately. Sizes are `wc -l` sums of the files each PR takes in, not real diffs.

| # | Branch | Base | One line | + non-data | Deleted | Data |
|---|---|---|---|---|---|---|
| 0 | `upstream-0-working-baseline` | `0543dde` | Tests that assert and never write; cvc5 1.3.1 required with a clear message; Rust 1.89; CI; working `make` flow | ≈ 450 | ≈ 100 | 0 |
| 1 | `upstream-1-tests-e2e` | 0 | HTTP-level case table and contract tests of the real binary; kind e2e on `conditional_authz_4` (CEL) | ≈ 1,900 | 0 | ≈ 1,500 |
| 2 | `upstream-2-layout` | 1 | Workspace `crates/{schema,core,webhook}` (old code inside `crates/webhook`); pure decision types; fail-closed façade stub; the 18 interface tests, ignored | ≈ 1,460 (+ ~110 renames) | 0 | 0 |
| 3 | `upstream-3-core` | 2 | `kca-core` Cedar adapter and generic authorizer on Cedar `ea938ca`; lock bumps; module tests | ≈ 2,600 (measured; plan said ≈ 1,960) | 0 | 3,941 |
| 4 | `upstream-4-kubernetes-builder` | 3 | `kca-core::kubernetes` builder and converter; closed-record fix; façade made real; interface tests live | ≈ 1,150 | ≈ 40 | ≈ 1,760 |
| 5 | `upstream-5-switch` | 4 | Webhook handlers on `kca-core`; v1.38 wire and `/conditionsreview`; annotations; CEL support and its env var gone; harness and `localdev` on v1.38.0-rc.0 | ≈ 2,050 | ≈ 80 | ≈ 7,000 |
| 6 | `upstream-6-remove-legacy-and-schema` | 5 | Delete the old core and the dead CEL translation; `kca-schema` onto the pin | ≈ 260 | ≈ 6,500 | goldens |
| 7 | `upstream-7-webhook-hardening` | 6 | Production server (rewrite if needed), loopback rule, limits, mTLS, policy directory, aliases, image hardening, mTLS flow | ≈ 1,300 | ≈ 300 | small |
| 8 | `upstream-8-reads` | 7 | `kca-symcc`, solver pool, reads in core and webhook, read cases live | ≈ 2,880 | ≈ 30 | ≈ 1,000 |

Rules that apply to every PR:
- Each PR is a draft whose base is the previous branch, pushed as luxas-bot. One literal `git push origin <branch>` per command. `--force-with-lease` after a restack. Ancestry check before pushing to a PR base.
- Every commit carries `Co-authored-by: Claude <noreply@anthropic.com>`, written with `git commit -F`.
- Per commit: `cargo test --workspace --locked --all-targets` passes with cvc5 1.3.1.
- Per PR tip: the e2e passes. PR 5 names which commit is e2e-green (6.6).
- No agent material goes into files (7.2).

## 4. Inventory: every file, by PR

Legend: **C** created, **E** edited, **M** moved, **D** deleted, `—` untouched, **X** never brought in from `7-reads` (reason given).

### 4.1 Files of `0543dde`

| File(s) | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|---|
| `Cargo.toml` | E `rust-version = "1.89"` | — | E workspace | E Cedar pin | — | — | E fork gone | E | E +`crates/symcc` |
| `Cargo.lock` | — | — | E | E (pin + 8 bumps) | — | E | E (fork gone) | E | E |
| `Dockerfile` | owner (5.1) | — | E | — | — | — | — | E | — |
| `Makefile` | owner (5.2) | E | E | — | — | E | — | E | E |
| `localdev/*` (9) | owner (5.3) | — | — | — | — | E | — | E | — |
| `README.md` | owner (5.4) | E | E | — | — | E | — | E | E |
| `docs/GETTING_STARTED.md`, `docs/impersonation.md` | — | — | — | — | — | — (README marks them pre-v1.38) | — | — | — |
| `docs/images/*`, `demo/secret.yaml`, `LICENSE` | — | — | — | — | — | — | — | — | — |
| `.gitignore` | E | E | — | — | — | — | — | — | — |
| `src/schema.rs`, `src/schema/**` | E (golden guards) | — | M → `crates/schema/src` | — | — | — | E (pin, 3 × `external: false,`, rest of the `7-reads` diff) | — | — |
| `src/schema/testfiles/*` | — | — | M → `crates/schema/testfiles` | — | — | — | E (goldens regenerated) | — | — |
| `src/bin/schema_gen.rs` | — | — | M → `crates/schema/src/bin/` | — | — | — | E (stays working) | — | — |
| `src/cedar_authorizer/**` (incl. `cel.rs`) | E (`kube_invariants/schema.rs` guard; `test_symcc` moved out) | — | M → `crates/webhook/src/cedar_authorizer` | — | — | — (unused from here on) | **D** (with the CEL translation) | — | — |
| `src/cedar_authorizer/testfiles/{object_selected,is_authorized}.cedar`, `simple.cedarschema` | M → `tests/data/symcc/` | — | M → `crates/webhook/tests/data/symcc/` | — | — | — | — | — | M → `crates/symcc/tests/data/` |
| `src/cedar_authorizer/testfiles/simple.cedar`, `kube_invariants/testfiles/*` | — | — | M | — | — | — | **D** | — | — |
| `src/k8s_authorizer/**`, `src/util.rs`, `src/lib.rs` | — | — | M → `crates/webhook/src/` | — | — | — | **D** | — | — |
| `src/main.rs` | — | — | M → `crates/webhook/src/main.rs` | — | — | E (handler bodies on `kca-core`; `/conditionsreview`; counters; CEL branch and `AUTHORIZATION_RESPONSE_TYPE` read deleted) | — | E (rewritten only if needed) | E |

### 4.2 Files of `7-reads`, outside `docs/`, `lean/`, `spike/`, `scripts/`, `PLAN.md`, `AGENTS.md`, `CLAUDE.md`

| File(s) | Lands in | Note |
|---|---|---|
| `crates/core/Cargo.toml` | 2 (no Cedar, no I/O), 3 (Cedar pin) | |
| `crates/core/src/{decision,conditions_map,conditions_aware_decision}.rs` | 2 | pure, Cedar-free |
| `crates/core/src/{cedar_adapter,authorizer}.rs` | 3 | |
| `crates/core/src/kubernetes.rs` | 2 (data structs only, ≈ 90 lines), 4 (builder, ≈ 230 lines) | |
| `crates/core/src/object_converter.rs` | 4 | |
| `crates/core/tests/{kubernetes_builder,kubernetes_builder_absent_attributes,kubernetes_builder_name_and_schema,kubernetes_principal_version_verbs}.rs` | 2 (rewritten to the façade, `#[ignore]`), 4 (`#[ignore]` deleted) | the 18 interface tests |
| `crates/core/tests/{common/mod,fail_closed,differential}.rs`; `lean_vectors.rs` → `reference_vectors.rs` + `conformance/cedar-authorizer/vectors.json` → `tests/data/reference_vectors.json` | 3 | |
| `crates/core/tests/{kubernetes_builder_details,kubernetes_shapes}.rs`, `tests/fixtures/*`, `conformance/shapes.json` → `tests/data/shapes.json` | 4 | |
| `crates/core/tests/lean_read_vectors.rs` → `reference_read_vectors.rs` | 8 | |
| `conformance/gen_shapes.py` | X | generator; the data is hand-maintained |
| `crates/schema/**` | from `0543dde` (PR 2); `7-reads` deltas in PR 6 | |
| `crates/symcc/**` | 8 | |
| `crates/webhook/src/{wire,service}.rs` | 5 | |
| `crates/webhook/src/config.rs` | 5 (schema file, one policy file, **annotation parsing**), 7 (rest) | |
| `crates/webhook/src/server.rs` | 7, if a rewrite is needed | |
| `crates/webhook/src/lib.rs` | 5 | |
| `crates/webhook/tests/{common/mod,mapping,service}.rs` | 5 | |
| `crates/webhook/tests/tls.rs` | 7 | |
| `crates/webhook/tests/reads.rs` | 8 | |
| `crates/webhook/{Dockerfile,build-image.sh}`, `.dockerignore`, root flow files of `7-reads` | X | upstream's files are the base |
| `e2e/harness/{run,api,casekit,cluster,test_run}.py`, `e2e/{run.sh,mutate.sh,.gitignore,README.md}` | 1 (for `conditional_authz_4`), 5 (for v1.38) | |
| `e2e/{versions.env,build-node-image.sh}` | 5 | |
| `e2e/harness/{gen_*,inventory}.py`, `e2e/CASE_CHANGES.md`, `e2e/cases/cedar/{skipped,legacy}.json`, `e2e/validate*`, `e2e/standin/**`, `e2e/cases/selftest/*` | X | generators, review artefacts, the Go stand-in, `legacy.json` (settled: not brought) |
| `e2e/cases/cedar/{conditional,failures,fixtures,fold,verbs,writes}.json`, 58 policy files, `schema.cedarschema` (with annotations added) | 5 | |
| `e2e/cases/cedar-resource-types.json` | X | replaced by annotations in `schema.cedarschema` |
| `e2e/cases/cedar/reads.json` + 8 policy files | 5 (`pending-on-reads`), 8 (live) | |

### 4.3 New files

| File | PR | Purpose |
|---|---|---|
| `.github/workflows/ci.yml` | 0 | unit CI, cvc5 1.3.1, matrix `[stable, 1.89]` |
| `.github/workflows/e2e.yml` | 1 (E 5, 7, 8) | kind e2e; node image rebuilt every run |
| `.dockerignore` | 0 | `**/target`, `.git` |
| `tests/symcc_smoke.rs` + `tests/data/symcc/*` | 0, M in 2, M in 8 | `test_symcc` with real assertions |
| `tests/support/cvc5.rs` (`require_cvc5()`) | 0 | |
| `tests/authorize_cases.rs` + `tests/data/authorize_cases.json` + fixture | 1, M in 2 | the 32-case table at the HTTP boundary |
| `tests/http_contract.rs` | 1, M in 2 | 4 contract tests |
| `crates/{core,webhook,schema}/Cargo.toml` | 2 | |
| `crates/core/src/facade.rs` (re-exported as `kca_core::kubernetes::KubernetesAuthorizer`) | 2 (stub), 4 (real) | |
| `crates/core/tests/facade_stub.rs` | 2 (live), D in 4 | the one test of the stub |
| `crates/core/tests/{kubernetes_to_concrete,extra_closed_record}.rs` | 4 | |
| `crates/core/tests/e2e_policies.rs` | 5 | |
| `e2e/cases/old/*.json`, `e2e/policies/old/*` | 1 | cases on `conditional_authz_4` |

## 5. Owners of the flow files, and each PR's edits

### 5.1 `Dockerfile` (owner: PR 0)
- **PR 0:**
  - Builder `rust:1.89-slim` with a BuildKit cache.
  - `TARGETARCH` selects the cvc5 1.3.1 zip, sha256 checked. cvc5 stays in the image in every PR.
  - Binary name and runtime image as on main.
- **PR 2:**
  - `COPY crates crates`.
  - `cargo build --release --locked -p kca-webhook --bin kubernetes-cedar-authorizer`.
  - The `.dockerignore` from PR 0 needs no change (2).
- **PR 7:** digest-pinned base images, uid 65532, aliases.

### 5.2 `Makefile` (owner: PR 0)
- **PR 0:**
  - `SHELL := /bin/bash`; `docker exec -i`.
  - `node-image` for `conditional_authz_4`.
  - Fixes to `kind`, `image-build`, `certs` and `local-docker`.
  - `demo` with asserted outcomes; `reviewable`.
- **PR 1:** `e2e`.
- **PR 2:** `--workspace`.
- **PR 5:**
  - `node-image` from the v1.38.0-rc.0 tarball (kind v0.33.0).
  - `demo` command 5 prints `SKIPPED: reads return in PR 8`.
  - `local-docker` drops `AUTHORIZATION_RESPONSE_TYPE`.
- **PR 7:** `certs` makes a CA, a server certificate and a client certificate.
- **PR 8:** `demo` command 5 runs live again.

### 5.3 `localdev/` (owner: PR 0)
- **PR 0:** `kind.yaml` uses the `_4_` image; the header names the kind version that worked.
- **PR 5:**
  - `kind.yaml`: rc.0 node image, `ConditionalAuthorization`, `AuthorizationConditionsEnforcer`.
  - Authorization config: `conditionsReview`, `failurePolicy: Deny`.
  - Kubeconfig: a second context for `/conditionsreview`.
  - `mount/e2e.cedarschema` and `e2e.cedar`: new shape, with the `@apiGroup`/`@resource`/`@subresource` annotations (6.6).
  - Static pod: `AUTHORIZATION_RESPONSE_TYPE` removed.
- **PR 7:** kubeconfig client certificate; `CEDAR_CLIENT_CA_FILE`; `tcpSocket` probes; policy directory; aliases.

### 5.4 `README.md` (owner: PR 0)
- **PR 0:** the flow, cvc5 1.3.1, Rust 1.89.
- **PR 1:** "Running the tests".
- **PR 2:** paths.
- **PR 5:**
  - The v1.38 flow.
  - Schema annotations.
  - The CEL response type is gone.
  - Reads return in PR 8.
  - Lost support (the five cases of 6.6).
  - `docs/` marked as describing the wire before v1.38.
- **PR 7:** mTLS, the new settings and their aliases.
- **PR 8:** demo restored.

## 6. Per-PR plan

### 6.1 PR 0 `upstream-0-working-baseline` (base `0543dde`)

1. **Golden writers:** write only with `UPDATE_GOLDEN=1`; otherwise `assert_eq!`.
2. **`test_symcc` becomes `tests/symcc_smoke.rs`**, with these assertions:
   - (a) The check returns a counterexample (`Some(cx)`).
   - (b) Evaluated with `cedar_policy::Authorizer`, `cx` gives `object_selected` → Allow and `is_authorized` → Deny.
   - (c) Positive control: the third permit implies its set.
   - (d) The swapped direction is `Some` too, with the effects swapped.
   - It writes no file.
   - Mutants: swapping inside (a) is killed by (b); the wrong set in (c) is killed by (c).
   - First check: `Authorizer` accepts `cx` (not run yet).
3. **`require_cvc5()`:** with cvc5 missing, exactly `symcc_smoke` and `test_is_authorized` fail, each with "cvc5 not found: put it on PATH or set CVC5".
4. **Rust 1.89:** `rust-version`, CI matrix `[stable, 1.89]`, Dockerfile.
5. **`ci.yml`:**
   - cvc5 1.3.1 with sha256.
   - `cargo test --locked --all-targets -- --test-threads=1`.
   - Per test target, `--list` must show at least 1 test. Exempt targets are named: the bin targets `kubernetes-cedar-authorizer` and `schema_gen`, and the doc tests.
6. **Flow (5.1–5.4):**
   - First task: run `make node-image kind demo`. If kind v0.29.0 fails on the 1.35-dev tree, try v0.31.0 (inference).
   - Time demo commands 4 and 5 against the 3-second webhook timeout (`FOLLOWUPS.md` 3).
   - `.dockerignore`: `**/target`, `.git`.

Size ≈ +450 / −100. Tests: 17 → 17, by name.

### 6.2 PR 1 `upstream-1-tests-e2e` (base 0)

No product code changes.

- **Case table** (`tests/authorize_cases.rs` + JSON, using `simple.cedar` and `simple.cedarschema`):
  - The 32 cases as SubjectAccessReview in, status out.
  - The 4 conditional-detail checks on `conditionsChain`.
  - 6 response-type cases: 3 with `cel`, 3 with the `cedar` default.
  - The runner launches the binary with `PORT`, `CEDAR_SCHEMA_FILE` and `CEDAR_POLICY_FILE`, with throwaway certificates and `curl` over TLS. It uses bind-and-drop with 5 retries to find a port; the header states the `0.0.0.0` bind.
  - Each case carries `holds_from` and `vacuous_until`, and the summary prints live, ignored and vacuous counts.
- **Contract tests** (`tests/http_contract.rs`):
  - `/healthz` returns 200.
  - `/readyz` returns 200.
  - A body that is not JSON gets a 4xx.
  - A valid SubjectAccessReview gets a 200 with `apiVersion`/`kind` echoed and a boolean `status.allowed`. That case (4) holding after PR 5 is inference; PR 5 checks it.
- **Harness** (from `7-reads`, scrubbed):
  - Built for `conditional_authz_4`. The node image is rebuilt every run (owner); caching is `FOLLOWUPS.md` 7.
  - One static pod restart per policy set, at most 4 sets (owner: fine for now; `FOLLOWUPS.md` 5).
- **Cases** (`e2e/cases/old/*.json`, about 25): the README demo, guide scenarios, and reads with and without selectors.
- **CEL only, at first (owner):**
  - The API server of `conditional_authz_4` posts an `AuthorizationConditionsReview` to `/authorize`, which main does not handle.
  - So the e2e runs with `AUTHORIZATION_RESPONSE_TYPE=cel`. Cedar conditions are covered by the HTTP table.
- **Flake check:** 5 runs, each case must pass 5/5.
- **`e2e.yml`:** a path filter covers every PR of the stack.

Size ≈ 1,900 non-data. Tests: 17 + 38 + 4, plus the e2e cases.

Mutants:
- `main.rs` mutants against the table.
- A flipped expected outcome in the e2e.
- The e2e run without `AUTHORIZATION_RESPONSE_TYPE=cel`.

### 6.3 PR 2 `upstream-2-layout` (base 1)

**Workspace:**
- `crates/schema` (`kca-schema`) receives `src/schema/**`, and `schema_gen` moves to `crates/schema/src/bin/`.
- `crates/webhook` (`kca-webhook`; `[[bin]] name = "kubernetes-cedar-authorizer"`) receives `src/main.rs` and the old code (`cedar_authorizer/`, `k8s_authorizer/`, `util.rs`) as modules, plus `tests/**`.
- `crates/core` (`kca-core`) is new.
- There is no `kca-legacy` crate: since the façade is a stub (F1), nothing outside the webhook calls the old code.

**Move edits** (the rev-2 scratch move needed about 95 lines; redo them on `0543dde` as the first step):
- `kca-schema`: `pub mod core`, 8 statics made `pub`, `EntityWrapper` and its `name` made `pub`, `crate::schema::` → `crate::`, `title_case` copied, test paths fixed.
- Old code: `crate::schema::core` → `kca_schema::core`.

**`kca-core` in PR 2** has no Cedar, no I/O and no dependency on the old code:
- The pure types `decision.rs`, `conditions_aware_decision.rs` and `conditions_map.rs` (558 lines, including 15 in-file tests, live).
- `kubernetes.rs` with the data structs only (≈ 90).
- The **façade stub** `KubernetesAuthorizer` (≈ 40). It has the final signatures and fails closed:

  | Method | Stub returns |
  |---|---|
  | `new(schema_text, policies, resource_types, condition_limit) -> Result<Self, String>` | `Ok` |
  | `authorize` | `NoOpinion` |
  | `conditions_aware_authorize` | `Unconditional(NoOpinion)` |
  | `evaluate_conditions` | `Deny` |

  Its doc comment says that PR 4 makes it real.
- **One live test**, `tests/facade_stub.rs` (≈ 20 lines). It pins the three fail-closed answers and is deleted in PR 4, when the stub is.
- **The 18 interface tests:**
  - Rewritten once against the façade: `new(…)` replaces the struct-literal `CedarConfiguration`, and `new(…).is_err()` replaces `KubernetesEntityBuilder::new(…).is_err()`.
  - Each carries `#[ignore = "holds from PR 4: needs the new core"]`.
  - Run once with `--include-ignored`, they fail against the stub; the PR text records that.
  - The two `to_concrete().is_none()` asserts go to the PR 4 module test.

**Also in PR 2:** the Dockerfile, Makefile, README and `ci.yml` edits. `docker build .` and the PR 1 e2e must pass.

Size ≈ 1,460 non-data (558 + 90 + 40 + 20 + ≈ 570 + manifests ≈ 80 + move edits ≈ 100).

Tests:
- Unchanged: 17 old + `symcc_smoke`, 38 table, 4 contract.
- New live: 15 + 1.
- Ignored, with a reason: 18.

Checks: `--list` diff; third-party `Cargo.lock` versions unchanged.

### 6.4 PR 3 `upstream-3-core` (base 2)

**Files:**
- `crates/core/src/{cedar_adapter,authorizer}.rs` (937).
- Tests: `common/mod`, `fail_closed`, `differential`, `reference_vectors` (1,018), plus the 4,006-line vectors data file.

**Cedar:**
- `cedar-policy` at rev `ea938ca4f27fbfed10dd9d9c75c8feda0c3b5598` (feature `tpe`), used by `kca-core` only.
- `kca-webhook` (old code) and `kca-schema` stay on the fork `792e6d2` until PR 6.
- **Lock (measured by the reviewer):**
  - The workspace resolves after `cargo update -p semver -p pretty -p chrono -p stacker -p either -p regex -p serde_with -p enum-ordinalize`.
  - The lock then carries `cedar-policy 4.5.1` (fork) and `4.15.0` (pin).
  - **Check:** the 17 old tests pass on the bumped lock.
  - **PR text:** these third-party bumps also reach the old code and the shipped binary.
- **Pin risk:** accepted by the owner. PR 3's text says that `ea938ca` is the head of an open PR that may be force-pushed; repinning is `FOLLOWUPS.md` 6.
- PR 3's own files need no API change on the pin (they passed in the `ea938ca` run).

Size ≈ 1,960 planned; measured on the branch about 2,600 non-data lines (rustfmt's default width wraps the 937 code lines to 1,147, plus `model_decoding` 77). New tests (live): in-file 15, `fail_closed` 16, `differential` 1, `reference_vectors` 3, **35** in all, plus `model_decoding` 3.

**cvc5 stays 1.3.1** (owner, 18:50): the old code still runs on the fork. A new test, `tests/model_decoding.rs`, asks for a request with a present empty-record attribute; cvc5 1.3.1 answers with that model, the fork fails on it, the pin decodes it. Its dev-dependency `cedar-policy-symcc` at the pin moves tokio 1.47.1 -> 1.54.2 (with tokio-macros, libc, mio, socket2) in the lock; that reaches the shipped binary.

Mutants: an erroring forbid that is not Deny; a fold that drops Deny conditions; flipped effects; one vector edited.

### 6.5 PR 4 `upstream-4-kubernetes-builder` (base 3)

**Files:**
- `kubernetes.rs` builder (≈ 230 more lines).
- `object_converter.rs` (324, including 9 in-file tests).
- **The closed-record fix** (≈ 12 lines):
  - In `build_partial` only, after the principal is built, write a `{"__extn": {"fn": "partial", "arg": "absent"}}` marker for each declared `extra` key that the user lacks.
  - The principal's `extra` is the only record in the partial input. `request` and `stored` are opaque markers (measured).
- **The façade made real** (≈ 40 lines over `CedarConfiguration<KubernetesEntityBuilder>`). The stub and its test are deleted.
- **Tests:**
  - `kubernetes_builder_details`, `kubernetes_shapes`, fixtures, `shapes.json`.
  - `kubernetes_to_concrete.rs` (2 asserts).
  - `extra_closed_record.rs` (new, ≈ 25 lines): a user with `extra = {b}` and the policy `!(principal.extra has a)` must get Allow unconditionally.

**The 18 interface tests:** `#[ignore]` is deleted; that is their only edit.

**PR text, precision limit:** a missing `uid`, `subresource` or `namespace` stays unknown at authorization time on both pins, so the decision goes to admission. This is not a regression, and no markers are added for them.

Size ≈ 1,150 non-data (230 + 324 + 12 + 40 + 175 + 285 + 40 + 25 + ≈ 20 wiring); ≈ 40 deleted (stub and its test).

Tests:
- Interface tests: 18 live.
- New: in-file 9, `details` 19, `shapes` 5, `to_concrete` 2, `extra_closed_record` 1, **36** in all.

**Check from the PR 2 review (m5):** `make check-test-targets` counts ignored tests, so the report must show **0 ignored** in the four interface targets (`kubernetes_builder`, `kubernetes_builder_absent_attributes`, `kubernetes_builder_name_and_schema`, `kubernetes_principal_version_verbs`) after `#[ignore]` is deleted.

Mutants, each of which a test must catch:
- No closed-record fix: `username_uid_and_extra…` fails (measured on `ea938ca`).
- **Markers only when `extra` is empty:** `extra_closed_record` fails (the reviewer's probe).
- Markers also in the concrete path: 3 concrete-path tests fail (measured).
- The deletecollection stored-name branch removed.
- An empty `requestKind` version that does not fail closed.
- `extra` dropped.

### 6.6 PR 5 `upstream-5-switch` (base 4)

**The launch contract is unchanged through PR 6:** binary `kubernetes-cedar-authorizer`, the root image, axum with `axum_server` on `0.0.0.0:$PORT`, `TLS_CERT_PATH` and `TLS_KEY_PATH`, the `/healthz` and `/readyz` probes, OpenTelemetry, `CEDAR_SCHEMA_FILE`, `CEDAR_POLICY_FILE`.

**Contract delta of PR 5** (listed in the PR text):
1. `POST /authorize` response: `status.conditionsChain` is replaced by the v1.38 `status.conditionalDecision`, with a fold for clients that cannot handle conditions, and map limits.
2. New `POST /conditionsreview` (v1.38 `AuthorizationConditionsReview`).
3. New opt-in `GET /debug/counters`, switched on by `CEDAR_DEBUG_COUNTERS=1`; it answers 404 otherwise.
4. `CEDAR_SCHEMA_FILE` must use the new schema shape (`username`, `uid`, `extra`; `request` and `stored` per version; kind-named entity types). Schema files of the old shape no longer load.
5. The schema must carry the resource mapping as annotations (see below).
6. `AUTHORIZATION_RESPONSE_TYPE` and its read are deleted, with no warning: CEL support stops here, because the new handler cannot emit CEL (owner decision 6, ruling F5).
7. get, list, watch, `*`, constrained-impersonate and non-resource requests are answered NoOpinion.
   - **Lost support:** resource reads come back in PR 8.
   - **Lost for good:** non-resource reads, `*` and constrained-impersonate are not restored by any PR of the stack (`FOLLOWUPS.md` 10).

**Annotations:**
- Parsed in `crates/webhook/src/config.rs`, which builds the `Vec<ResourceType>` for the façade. The core and the 18 tests are unchanged, and the core does not parse the schema a second time.
- The set:
  - **Namespace** `@apiGroup("<group>")`: the same key and level the generator already emits (`discovery.rs:37-49`) and the old authorizer reads (`authorizer.rs:383`), so there is no clash and no second meaning.
  - **Entity type** `@resource("<plural>")`, required on every entity type that maps a resource.
  - **Entity type** `@subresource("<name>")`, optional, default `""`.
  - The existing entity-level `@kind` stays as the generator writes it, and the webhook ignores it.
- An entity type with `@resource` in a namespace without `@apiGroup` is a start-up error.
- I measured nothing about duplicate `(group, resource, subresource)` triples; they are a start-up error by design.
- The reviewer measured that entity-type annotations survive `SchemaFragment` JSON at `ea938ca` (`json_schema.rs:632`). Annotations on the empty namespace are rejected (`:124`), which the scheme does not need.
- Size ≈ 40 lines plus tests.
- The generator that emits `@resource`/`@subresource` is the consumer named in issue #16 (`FOLLOWUPS.md` 1).

**CEL:** `main.rs` loses the CEL branch and the variable read. The translation code (`cel.rs`, the CEL parts of `kube_invariants`) stays compiled but unused, and PR 6 deletes it. The 3 CEL cases of the HTTP table are deleted here. The PR 1 e2e outcomes are not CEL-specific, so they stay.

**32-case table:**
- Inputs and expected answers are unchanged.
- The fixture is translated to the new schema shape with annotations, including `authentication::ImpersonatedUser` (`@resource("users")`) and `authentication::ImpersonatedGroup` (`@resource("groups")`), which the 3 impersonate cases need. This is data.
- The 4 conditional-detail checks move to `conditionalDecision`.

  | Group | Cases | On PR 5 | Later |
  |---|---|---|---|
  | create, impersonate (allow 1, conditional 1, no_opinion 4) | 6 | live, non-vacuous | — |
  | allow or conditional on verbs answered NoOpinion: resource reads 7, non-resource 2, `*` 1, constrained-impersonate 2 | 12 | ignored with a reason | resource reads in PR 8; the other 5 are lost support (`FOLLOWUPS.md` 10) |
  | no_opinion on those verbs: resource reads 10, non-resource 2, `*` 1, constrained-impersonate 1 | 14 | run, **vacuous**, counted separately | resource reads become non-vacuous in PR 8; 4 stay vacuous |

**Harness:**
- v1.38.0-rc.0: `versions.env`, `build-node-image.sh`, kind v0.33.0, `conditionsReview`.
- New statuses `pending-on-reads` and `pending-on-fixture`.
- One `CEDAR_POLICY_FILE` per group, with `@id` annotations.
- The v1.38 cases total 45: 43 live and 2 pending on a fixture. The 8 read cases are pending.
- The `old/*` cases: outcomes unchanged, policies translated.
- `tests/e2e_policies.rs`.

**Commit order** (F8; each commit passes `cargo test`):
1. **Harness and data.**
   - The harness moves to v1.38, with the v1.38 cases and the translated `old/*` cases. Every e2e case is `pending-on-webhook`: the binary still speaks the old wire, which the rc.0 API server does not read.
   - `localdev` and the Makefile node image move to rc.0.
   - The e2e at this commit: exit 3, every case pending, 0 run. The expected count is computed from the JSON. It passes as "expected-pending", so it is not red.
2. **Webhook.**
   - Handlers on `kca-core`, `wire.rs`, `service.rs`, `config.rs` with annotations, deletion of the CEL branch and the variable, the table fixture translation.
   - The case statuses flip from `pending-on-webhook` to `run`, except reads and fixtures.
   - **This tip commit is the e2e-green one.** The PR text says so.

Size ≈ 2,050 non-data (wire 377, service 165, glue ≈ 100, config ≈ 80 + annotations ≈ 40, webhook tests 803, read pins ≈ 60, harness ≈ 250, flow ≈ 150; the reviewer counted 1,345 for wire, service and tests); ≈ 80 deleted (the CEL branch and the variable read). Not split further (owner: fewer PRs).

Tests:
- New: mapping 7, service 18, `e2e_policies` 1, read pins 2, annotation parsing ≈ 4.
- Removed: 3 CEL table cases.
- Unchanged: everything else.
- Contract test (4) is checked here.

Mutants: fold removed; erroring forbid not Deny; ACR route answering Allow; a missing `@resource` accepted.

**What changes in tests across PR 3 to PR 5:**
- **Unchanged:** the 18 interface tests (their `#[ignore]` goes in PR 4); the table inputs and answers; `symcc_smoke`; the contract tests; the pure-type tests; the old in-file tests; the schema tests; e2e steps and outcomes.
- **Data translated:** the table fixture, the e2e policies, the schemas.
- **Assertions changed:** the 4 conditional-detail checks.
- **Removed:** the stub test (PR 4) and the 3 CEL cases (PR 5).
- **Added with their modules:** 35 (PR 3), 36 (PR 4), ≈ 32 (PR 5).

### 6.7 PR 6 `upstream-6-remove-legacy-and-schema` (base 5)

**Delete** the old code in `crates/webhook/src/{cedar_authorizer,k8s_authorizer,util.rs}` (≈ 6,500 lines). This includes the CEL translation (`cel.rs`, the CEL parts of `kube_invariants`), which has been dead since PR 5. Nothing CEL-related remains to delete: the variable went in PR 5.

Its 8 in-file tests go with it:
- `test_is_authorized` (its cases live on at the HTTP boundary)
- `symcc::{test_apply_label_selectors_to_expr, test_field_selector_to_expr}`
- `kube_invariants::{…_has_in_k8s_resource, test_rewrite_schema}`
- `extended_sar` 2
- `authorization_conditions_review` 1

The fork Cedar leaves the lock. `crates/webhook/tests/support/cvc5.rs` goes with the old tests; `kca-core` has its own copy since the PR 3 review (no cross-crate test path). **cvc5 moves to 1.4.1** in the same PR (Dockerfile and checksums, `ci.yml`, `require_cvc5` in `crates/core/tests/support/cvc5.rs`, README); the 2 table cases that failed on 1.4.1 go with the old code, and the remaining suite (including `model_decoding`) is re-run on 1.4.1.

**Schema:**
- `kca-schema` moves to `ea938ca`, with 3 × `external: false,`.
- It takes the rest of the `7-reads` diff.
- `NameCollisions` is fixed only if it occurs at the pin (run first).
- Goldens are regenerated in a data commit.
- `schema_gen` stays working. Emitting `@resource`/`@subresource` is issue #16 (`FOLLOWUPS.md` 1).

Size ≈ 260 + goldens; ≈ 6,500 deleted.

### 6.8 PR 7 `upstream-7-webhook-hardening` (base 6)

Load the `builder-security` skill before writing it.

**Server and contract:**
- Rewrite to hyper and rustls only if the list below needs it. The decision is made at the start of PR 7.
- Body 8 MiB (413); 256 connections; timeouts of 10 s and 30 s (408).
- `LISTEN_ADDR`, default `127.0.0.1:8443`. A non-loopback address needs `CEDAR_CLIENT_CA_FILE` or `CEDAR_ALLOW_UNAUTHENTICATED=1`.
- mTLS; `CEDAR_POLICY_DIR`, which refuses an empty directory; named start-up errors; SIGTERM shutdown.
- Binary and image names kept; `PORT` and `CEDAR_POLICY_FILE` kept as aliases.
- Tests: `tls.rs` (5) and one per limit.

**Flow:** `make certs` (CA, server and client certificates), the kubeconfig client certificate, CA env in the static pod, TCP probes, the harness and the README.

**e2e:** a request without a client certificate fails the handshake.

**Tests bind to loopback** (PR 1 review, finding 7): `crates/webhook/tests/support/server.rs` sets `LISTEN_ADDR=127.0.0.1:<port>` once the binary reads it.

**Mutants:** the CA check, the body limit and the loopback rule are each removed, and a test must fail.

Size ≈ 1,300 / −300.

### 6.9 PR 8 `upstream-8-reads` (base 7)

**Files:**
- `crates/symcc` (344 + 971).
- Reads in `authorizer.rs` (+124), `kubernetes.rs` (+191), `cedar_adapter.rs` (+30) and `object_converter.rs` (+17).
- Webhook: `service` +68, `config` +17, `wire` +38, `main` +19, `tests/reads.rs` 211.
- `reference_read_vectors.rs` 187.
- `symcc_smoke` moves to `crates/symcc/tests/`.

**Tests:**
- Table: 7 ignored cases become live and 10 vacuous ones become non-vacuous.
- `reads.json` goes live; `make demo` command 5 runs live.
- **PR text, lost support that remains:** the 5 table cases on non-resource reads, `*` and constrained-impersonate stay ignored or vacuous (`FOLLOWUPS.md` 10).

Size ≈ 2,880. If review asks, it splits as 8 (`kca-symcc`) and a following PR (wiring), renumbering after it.

Every symcc test requires cvc5 1.4.1.

**Non-vacuity:** the pool-drop test fails 20/20 on the unfixed code and passes 20/20 on the fix; the `mut*.sh` mutants; e2e reads 5/5.

## 7. Cross-cutting

### 7.1 CI
- `ci.yml` (PR 0): cvc5 1.3.1; matrix `[stable, 1.89]`; per-target `--list` counts.
- `e2e.yml` (PR 1): node image rebuilt on every run; path filter; three profiles from PR 5.
- Action versions pinned by SHA (not looked up yet).
- Untested: Actions and cgroup v2.

### 7.2 Scrub

**Applies to:** files from `7-reads` in PR 1, PR 2, PR 3 to 5, PR 7 and PR 8.

**What to remove:** plan, decision and review ids; review prose; mutant ids; `Lean: CedarK8s/…` lines; `security.md`, `spike/` and `docs/reads` references; "task brief"; `KIROCREW_SCRATCH`. `GO-1` is replaced by a link to the issue (`FOLLOWUPS.md` 11).

**Passes:** Rust/TOML/shell by hand; case JSON by a script kept outside the repo; neutral policy-file and schema headers; the vector files renamed to `reference_*`.

**Gate:**
```
\bLean\b|CedarK8s|lean_|PLAN\.md|READS_PLAN|\b[A-Z]{1,2}-[0-9]+\b|\b[MN][0-9]{1,3}\b|blind review|reviewer|Rust stage|\bstage [0-9]|task brief|builder-security|security\.md|Aeneas|KIROCREW|spike|gen_[a-z_]+\.py|inventory\.py|CASE_CHANGES|docs/(reads|reviews)
```
**Widened** (after the PR 2 review, which found `G5`, `D1` and "mutation check 3" that the gate above misses); run together with it:
```
\b[A-Z]{1,2}[0-9]{1,2}\b|[Mm]utation check|[Cc]heck [0-9]
```
The script is `impl/tools/scrub_gate.sh <base> <head>` (added lines only).
- Excluded: `Cargo.lock`, `openapi-core-v1.json`, main's `docs/`.
- Allowed after an eye check: `UTF-8`, `SHA-256`, `X-509`, and for the widened part API and solver names such as `V1` or the cvc5 datatype names `R0`, `R1`.

### 7.3 Stacking
One branch at a time, cut from the reviewed tip. The upstream PRs are the owner's step.

## 8. Decisions

**Open: none.**

**Settled (owner, 2026-12-15):**
- **Base and CI:** base `0543dde`; PR 0; the harness on `conditional_authz_4` with the node image rebuilt every run; Rust 1.89 from PR 0; cvc5 1.3.1 (PR 0 to PR 5; PR 6, which removes the fork, moves to 1.4.1) everywhere.
- **Repo contents:** the vectors kept; the commit trailer.
- **Façade and server:** a narrow façade, as a fail-closed stub in PR 2 and real in PR 4 (ruling F1). The server stays unchanged until PR 7, and env, binary and contract changes happen in PR 7, apart from PR 5's listed delta.
- **Cedar:** pin `ea938ca` without a fork tag, risk accepted (repin is a follow-up).
- **Resource mapping:** schema annotations, parsed in the webhook (former Q1).
- **CEL:** support and `AUTHORIZATION_RESPONSE_TYPE` are deleted together in PR 5, and the dead translation code in PR 6 (former Q3).
- **Recommendations accepted:**
  - `kca-symcc` only in PR 8 (former Q4).
  - `legacy.json` not brought (former Q5).
  - Binary and image names kept, with aliases (old Q4).
  - Counters kept (old Q5).
  - The guide marked as pre-v1.38 (old Q6).
  - PRs 5 to 8 held for one upstream merge (old Q7).
  - Generated data hand-maintained (old Q8).
- **Follow-ups:** the five unsupported cases; the schema-generator alignment (issue #16).
- **Numbering:** no letter suffixes.

## 9. How each PR stays green; risks

**Per commit:** `git rebase -x 'cargo test --workspace --locked --all-targets' base..HEAD` with cvc5 1.3.1.

**Per tip:**
- The e2e (in PR 5, at its second commit).
- The gate.
- The `--list` counts.
- The live, ignored and vacuous counts.
- A blind reviewer per PR, then the owner.

**cvc5 is live in every PR:** `symcc_smoke` from PR 0 to PR 7; `test_is_authorized` and the HTTP read cases from PR 0 to PR 4; the symcc tests in PR 8.

**Risks:**
- Not run: `make kind` on `conditional_authz_4`, kind on a 1.35-dev tree, Actions, cgroup v2.
- The pin can vanish; the risk is accepted.
- The third-party lock bumps in PR 3 reach the old code and the binary; the check is the 17 old tests.
- Reads hit the 3-second timeout (`FOLLOWUPS.md` 3).
- Reads and verbs are lost between PR 5 and PR 7, and five cases are lost for good.
- The PR 2 move list must be redone on `0543dde`.
- Sizes are `wc -l` sums.

**Not checked:** licence and SPDX, CLA, `cargo deny`, fmt and clippy, the `Authorizer` on the counterexample, annotation parsing code, whether contract test (4) holds on PR 5.
