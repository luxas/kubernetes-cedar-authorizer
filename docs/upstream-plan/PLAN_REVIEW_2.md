# Review of UPSTREAM_PLAN.md (revision 2)

Reviewer: blind, report-only. Date 2026-12-15. Nothing in any repo was edited, committed, pushed or branched. The shared checkout was not touched. Scratch work was under `$KIROCREW_SCRATCH` (deleted at the end).

What I read: `UPSTREAM_PLAN.md` rev 2, `REVIEW_RESPONSE.md`, `FOLLOWUPS.md`, `PLAN_REVIEW.md`; upstream `main` `0543dde` (fetched over HTTPS into scratch); the `7-reads` worktree `/local/home/luxask/code/wt/kca-7-reads` at `f357068` (read only); the `conditional_authz_4` branch of `luxas/kubernetes` through the GitHub API (read only).

Evidence labels: **fact** = I ran it or read it in the named file; **inference** = my reading, not run.

## Verdict

The baseline facts in section 1 are true (fact, run). The stack order is mostly sound. Two things break the owner's fixed requirements as the plan is written:

- PR 3 is not small, and its "tests basically unchanged" claim is false for the biggest test (finding 2).
- PR 2 as written breaks the image build, and its pending-test list does not fit its own façade (findings 3 and 4).

Findings are ordered by severity. Answers to the five questions follow the findings.

---

## Findings

### 1. [blocker] PR 3 is far from small, and the plan has no decision that would shrink it

Plan text (section 5, PR 3): "Expected diff ≈ +6,500 / −5,500 (+ shapes 1,645 and vectors 4,006 data lines + e2e JSON); `Cargo.lock` ± 1,500". It replaces the core, replaces the server (axum to hyper + rustls), changes the wire, moves the harness to v1.38.0-rc.0, brings the Lean vectors and about 47 new module tests. Q5 only offers "one PR, four commits" against a 3a/3b split that exists to avoid a red e2e.

Evidence:
- **Fact.** The owner's requirement: "PR 3 moves the core to the new Cedar git pin and the new Kubernetes types, bare minimum. PR 4 is the schema crate. PR 5 hardens the server."
- **Fact.** The plan's own PR 3 contains a new server (`crates/webhook/src/{config,server,service,wire,main}.rs`) and the loopback-only rule. Hardening of that same server is PR 5. So PR 5 hardens something PR 3 had to write from scratch, and the line between them is arbitrary.
- **Fact.** `main` already has a hand-written wire type (`src/k8s_authorizer/extended_sar.rs`, `SubjectAccessReviewStatus.conditions_chain`). `k8s-openapi 0.29` has no `v1_38`, so the new wire types are hand-written either way.
- **Inference.** The wire change does not need a server swap. The new core and the new `conditionalDecision` fields could sit behind the existing axum handler in PR 3. The hyper/rustls server, loopback rule, limits and mTLS would then all be PR 5, which matches the owner's PR 5 wording.

Proposal:
- Add a decision to section 8: "does PR 3 keep the axum server and `main`'s env contract?" Recommend yes.
- Move the server rewrite into PR 5. Move the harness and the v1.38 cases to a separate PR 3b (the Q5 split, with the old server making 3a green).
- State PR 3's budget as a number of changed non-data lines. An estimate I would not exceed is about 3,000.
- I did not build this; it is a recommendation. The plan's Q5 cost of "~150 lines" for a throw-away adapter is not supported anywhere in the plan (inference).

### 2. [blocker] The 32-case `test_is_authorized` table cannot be "same file, same data, same assertions" in PR 3

Plan text (PR 3, "What still changes"): "*Unchanged*: the PR 2 façade tests and the 32-case table (same file, same data, same assertions)". F-h says the rewritten core answers every non-write verb NoOpinion until PR 6.

Evidence (fact, `src/cedar_authorizer/authorizer.rs:793-1125` on `0543dde`):
- Verbs of the 32 cases: Get 12, List 4, Watch 5 (21 reads), `Verb::Any` 2, `ConstrainedImpersonate` 3, Create 3, Impersonate 3. Expected responses: allow 12, conditional 2, no_opinion 18.
- On the PR 3 tree, `7-reads` `WRITE_VERBS` (`crates/core/src/kubernetes.rs:41`) contains `create update patch delete deletecollection unsafe-delete-ignore-read-errors impersonate`. In F-h the read verbs return NoOpinion. `constrained-impersonate` and `*` are not in the list.
- So at most the 3 create and 3 impersonate cases can keep their expected answer. The cases that expect Allow on get/list/watch fail. The 18 no_opinion cases pass vacuously, because everything is NoOpinion.
- The table also uses old types: `AttributesBuilder`, `Verb::Any`, `StarWildcardStringSelector::Any`, `CombinedResource::Any`, and `Response::conditional(PolicySet, HashMap)`. The façade's `Attributes` (plain strings) does not have those. "Rewritten once against the façade" (PR 2 item 3) is a data rewrite, not a move.
- The same applies to PR 1's HTTP tests: the plan says about 3 of about 14 change in PR 3 ("only where the old assertion is about `conditionsChain`"). The read cases among them (the plan says "a read with and without a selector", and the table cases are mostly reads) also change.

Proposal:
- State in PR 2 which cases hold on which tree. Split the table into write/impersonate cases (live in every PR) and read cases (live in PR 2, `#[ignore = "reads return in PR 6"]` in PR 3, un-ignored in PR 6). Do the same for the HTTP read cases.
- Say in the PR 3 text how many cases are live and how many ignored, and that the vacuous NoOpinion passes are not evidence. Add a PR 3 check that every ignored case has a reason and is un-ignored by PR 6 (a `grep` over `#[ignore` in the PR 6 diff).
- Define what `authorize()` of the façade returns for the old `Conditional` (the two conditional cases). Old code folds to NoOpinion; the plan does not say.

### 3. [major] The ~18 "façade-level" pending tests do not compile against the façade the plan describes

Plan text (PR 2 item 2 and 4): façade is `CedarConfiguration::new(schema_text, policy_texts, resource_types)`, `.authorize`, `.conditions_aware_authorize`, `.evaluate_conditions`. The 18 tests (`kubernetes_builder` 6, `absent_attributes` 3, `name_and_schema` 2, `principal_version_verbs` 7) "are brought in ... already compiled against the façade ... the only edit [in PR 3] is deleting the attribute".

Evidence (fact, `7-reads` `crates/core/tests/`):
- All four files `use kca_core::cedar_adapter::{Policies, Schema}` and `kca_core::kubernetes::KubernetesEntityBuilder` and build the configuration as a struct literal: `CedarConfiguration { schema: Schema::parse(..), policies: Policies::parse(..), builder: KubernetesEntityBuilder::new(SCHEMA, resource_types), condition_limit: 128 }` (`kubernetes_builder.rs:40-48`). `CedarConfiguration<Builder>` is a generic struct there (`authorizer.rs:113`), not a type with `new(...)`. `kubernetes_principal_version_verbs.rs:165` also uses `kca_core::authorizer::EntityBuilder`.
- So the tests need `Schema`, `Policies`, `KubernetesEntityBuilder`, a generic `CedarConfiguration` and `EntityBuilder` in the façade. That is the "wide façade" of Q3(b), not the narrow one the plan recommends.
- A façade `CedarConfiguration::new(..)` also has the same name as the real PR 3 type at an unstated module path. In PR 3 the façade must either be deleted (tests edited) or the real type must be reshaped to match it (a change to the rewrite for the sake of a throw-away).
- The old code has no `evaluate_conditions` (the API server evaluates CEL). The plan accepts "an error variant ... treated as pending". Those tests then fail on the old code for a reason other than the stated one; the check "run with `--include-ignored` and record which fail and why" will show it.

Proposal: either (a) bring these tests in PR 3, where their types exist, and keep PR 2 to the table, the HTTP tests and the move (smaller, no façade of 300 lines), or (b) accept Q3(b) and say so. Do not recommend (a)-narrow in Q3 while listing tests that need (b). The plan's "~1,500 throw-away lines" for (b) is not derived anywhere (inference).

### 4. [major] PR 2 breaks the image build, which PR 1's e2e needs; the Dockerfile is edited by five PRs

Plan text: PR 2 "no change in behaviour: tests of PR 1 (HTTP, e2e) pass unchanged". PR 2 file list names no `Dockerfile`, `Makefile`, `.github` or `localdev` edit.

Evidence (fact):
- `Dockerfile` on `0543dde` (as PR 0 leaves it, plan item 5) does `COPY Cargo.toml Cargo.lock ./`, `COPY src/ src/` and copies `/build/target/release/kubernetes-cedar-authorizer`. After PR 2 moves `src/` to `crates/*`, `COPY src/ src/` fails (no such path) and the root manifest is virtual. So `make image-build`, `make kind`, `make demo` and `e2e.yml` break at PR 2.
- `src/bin/schema_gen.rs` (a user tool, `kube` + `schema`) exists on `main` and not on `7-reads` (only `spike/src/bin/*` there). The plan says "`schema_gen` and `main.rs` imports" in PR 2 and "`schema_gen` rebuilt" in PR 4, but never says where it lives in PR 2 to 3 or whether PR 3 deletes it. The `7-reads` tree has no such file (fact, `git ls-files`).
- `7-reads` has two images: root `Dockerfile` and `crates/webhook/Dockerfile` plus `crates/webhook/build-image.sh`. The latter is x86_64-only, pins rust 1.89 and distroless Debian 13, names the binary `kca-webhook` and contains `COPY spike spike` and `KIROCREW_SCRATCH` (`build-image.sh:10`). The plan scrubs `COPY spike` and the `KIROCREW_SCRATCH` in `run.py`/`mutate.sh`, but not the one in `build-image.sh`, and does not say which Dockerfile survives.
- Ownership of `Dockerfile`: PR 0 (rewrite, arch-aware cvc5), PR 2 (must change paths), PR 3 (retarget, rust 1.89, new binary, drop cvc5 as reads are out), PR 5 ("pinned image"), PR 6 ("cvc5 in the image, arch-aware, as in PR 0"). PR 6 redoes what PR 0 built after PR 3 deleted it (inference from the plan lines).

Proposal:
- List the `Dockerfile` (and `.dockerignore`, workflow paths, `schema_gen` location) in PR 2, and add a PR 2 check that `docker build` and the PR 1 e2e still pass. Do not rely on a nightly e2e (finding 8).
- Pick one Dockerfile and one image script. State where `schema_gen` goes, or that PR 3 deletes it and why.
- Decide in PR 0 whether the cvc5-arch logic lives in the Dockerfile for good, and leave it alone in PR 3 to PR 6 (the image keeps cvc5 throughout; only the solver code is absent).

### 5. [major] PR 3 changes the launch contract of the webhook; the plan lists the wire change only

Evidence (fact, `7-reads` `crates/webhook/src/config.rs:41-60`, versus `main.rs` on `0543dde`):

| | `main` | `7-reads` |
|---|---|---|
| listen | `PORT` (default 8443), binds `0.0.0.0` | `LISTEN_ADDR`, default `127.0.0.1:8443`, refuses non-loopback without `CEDAR_CLIENT_CA_FILE` or `CEDAR_ALLOW_UNAUTHENTICATED=1` |
| policies | `CEDAR_POLICY_FILE` (one file) | `CEDAR_POLICY_DIR` (directory, `*.cedar`) |
| extra required | none | `CEDAR_RESOURCE_TYPES_FILE` (a new JSON file) |
| binary | `kubernetes-cedar-authorizer` | `kca-webhook` |

What follows (inference from these differences; the plan does not mention them):
- `localdev/webhook-static-pod.yaml`, `localdev/mount/` (a resource-types file; `e2e.cedar` and `e2e.cedarschema` rewritten to the new schema shape `username/uid/extra`, version-nested `request`/`stored`), the Makefile `local-docker` target, the README flow and `docs/GETTING_STARTED.md` all change in PR 3.
- `make local-docker` runs `docker run -p 8443:8443`. With a loopback-only listener inside the container, published ports do not reach it. The target breaks in PR 3 (fact for the `-p` use in the Makefile; inference for the effect).
- The HTTP tests launch the binary with `PORT`/`CEDAR_POLICY_FILE` and look it up as `CARGO_BIN_EXE_kubernetes-cedar-authorizer`. Env names and the binary name change in PR 3, so the "unchanged" tests need an edit to their launch helper. The plan should state the binary and image name PR 3 ships.
- Owner requirement: PR 0 makes the flow "close to the final getting-started guide". The plan leaves `docs/GETTING_STARTED.md` describing `main`'s wire (FOLLOWUPS item 6), and the README links it as the next step. After PR 3 the guide's policies and outputs no longer match the schema the flow uses. Decide whether the guide is in scope for PR 3 (it is a doc, not code, but the flow instructs the reader to follow it).

Proposal: add a "launch contract" bullet list to PR 3 (env names, files, binary, image tag, probes, `local-docker`), or keep the old contract in PR 3 (finding 1) and change it in PR 5 with the server.

### 6. [major] The Rust floor 1.88 is true for `main` and false from PR 3

Plan text: PR 0 matrix `[stable, 1.88]`, floor written to `rust-version`; the Dockerfile uses `rust:1.88-slim`.

Evidence:
- **Fact (run).** On `0543dde`, with `rustc 1.88.0` (fresh toolchain in scratch), `cargo test --locked`: 17 passed, 0 failed. The floor 1.88 is correct for PR 0.
- **Fact (run).** `cargo +1.88.0 check --workspace --locked --tests --ignore-rust-version` on `7-reads` fails: `rustc-literal-escaper 0.0.8` (a dependency of `cedar-policy-core` at the new rev, `Cargo.lock:261`) gives `E0277 ... ZeroablePrimitive is not implemented for char`. `7-reads` sets `rust-version = "1.89"` and its image uses `rust:1.89-slim`.
- The plan has no step that raises the matrix, `rust-version` and the Dockerfile in PR 3. As written, the PR 0 matrix entry goes red in PR 3.

Proposal: add to PR 3: matrix `[stable, 1.89]` (or what the new lock needs), `rust-version = "1.89"`, Dockerfile builder 1.89. Say so in the PR text, since a floor bump is something upstream reviewers will ask about.

### 7. [major] The Cedar pin (`99a88d5`) is a commit of an open, force-pushed Cedar PR

Plan text: F-d "Git rev of `cedar-policy/cedar` (`99a88d53fd58`) ... settled". F-d's evidence covers only "crates.io 4.15.0 lacks `PartialContext`".

Evidence (fact, GitHub API and `git fetch` on 2026-12-15):
- `99a88d5` is fetchable now (`git fetch --depth=1 <sha>` works), dated 2026-11-24.
- It is not the head of any branch or tag. Cedar PR #2581 ("Add public API and JSON format to allow specifying partial attribute information") is **open** (`merged:false`), and its head is now `ea938ca`. The compare `99a88d5...ea938ca` is `diverged` (ahead 7, behind 2). So `99a88d5` is a commit from an earlier push of the PR branch.
- A commit that no branch or tag reaches can stop being fetchable, and cargo fetches git deps by sha. Even while fetchable, the API of an open PR may change under it. The plan's own `7-reads` comment says "cedar PR #2581 head".
- The upstream reviewers will see a dependency on an unmerged PR of another project. FOLLOWUPS item 3 notes the switch to released crates; the plan does not note the risk of the pin vanishing, or that PR 0 to PR 2 depend on the personal fork `luxas/cedar@792e6d2` (fetchable now, fact).

Proposal: write the risk in PR 3's text. Check if `99a88d5` or the current PR head can be pinned on a Cedar branch that stays (for example a tag or a branch the owner controls on the fork). Decide before executing PR 3, since the Cedar API at the PR head may differ from the one `7-reads` was written against (not checked).

### 8. [major] PR 1: what the old-branch e2e needs in CI, and how "green on its own" is checked

The plan covers the image-source question (Q2) and untested Actions. These points are not in it.

Evidence:
- **Fact.** `main` loads one policy file and the schema once at start (`main.rs`: `CEDAR_POLICY_FILE` read in `run()`; the comment in the plan's own source says "TODO: Source policies from many different stores that update over time"). The `7-reads` harness gets a different policy set per case by replacing the webhook's static pod (`harness/cluster.py:200-244`, the manifest is removed and re-copied). On `main` each distinct policy set therefore means a webhook restart, and the webhook needs the `cvc5` binary in the image for reads. The plan says "~25 cases, extended policy files next to the cases" but not how many policy sets or the restart cost. Group cases by policy set.
- **Fact.** On the old API server (`conditional_authz_4`, `webhook.go:331-395, 575-588, 651-662`), conditions the API server cannot evaluate itself go back to the webhook as an `AuthorizationConditionsReview` POST "to the exact path specified in the kubeconfig", which is `/authorize` (`localdev/mount/authorization-webhook-kubeconfig.yaml`). `main` routes only `POST /authorize` for `SubjectAccessReview` (`main.rs:149-157`), and has the review types but no route (the plan says this too). **Inference:** Cedar-type conditions (the default `AUTHORIZATION_RESPONSE_TYPE=cedar`) cannot complete an e2e round trip on this branch, so PR 1's e2e is CEL-only. The plan mentions "CEL and Cedar response types" for the HTTP tests only. State that e2e is CEL-only and why.
- **Fact.** `localdev/mount/e2e.cedar` says "temporary hack to get around slow authorization on reads ... times out on internal CRD list requests". `apiserver-authz-config-with-webhook.yaml` has `timeout: 3s`. Each read spawns a cvc5 process. **Inference:** read cases on a shared CI runner are timing-sensitive. Budget a flake check in PR 1 (repeat the run 5 times and compare).
- **Fact.** The branch is 1 commit on a master of 2025-10-30 (GitHub compare: `ahead_by 1`, `behind_by 10579`; I reproduced this), so it is a Kubernetes 1.35-dev tree. `localdev/kind.yaml:1` says "Written for kind v0.29.0 and Kubernetes v1.33.x" and the README pins kind v0.29.0. **Inference (not tested):** `kind build node-image` of a 1.35-dev tree with kind v0.29.0 may need a different kind or base image. The plan's PR 0 "first task" is to run `make kind` once. Say what happens if kind v0.29.0 cannot build the node image: bump kind in PR 0 (and note PR 3's harness uses v0.33.0, which `build-node-image.sh` enforces).
- Q2(b) (build on `workflow_dispatch`/nightly and on PRs touching `e2e/`) makes the e2e not run on PR 2, PR 3's first commits or any PR that touches only `crates/` or `Dockerfile`. The plan's claims "PR 2: tests of PR 1 (HTTP, e2e) pass unchanged" and "each PR green on its own" then rest on a manual run. Say that, or run e2e on every PR with a cached image.

Proposal: add a path filter that includes `Dockerfile`, `Makefile`, `localdev/**`, `Cargo.*` and `crates/**` to the e2e workflow trigger; document the manual-run evidence for PRs the filter does not cover.

### 9. [major] PR 5 mTLS needs changes to `localdev/`, the Makefile and the harness that the plan does not list

Plan text: PR 5 "client-CA mTLS (`CEDAR_CLIENT_CA_FILE`) ... e2e with `CEDAR_CLIENT_CA_FILE` set ... one step proves a request without the API server's certificate fails the handshake".

Evidence (fact): `localdev/mount/authorization-webhook-kubeconfig.yaml` has `user: {}` with the comment "The webhook server doesn't authenticate the API server". With a client CA, the API server must present a client certificate, so the kubeconfig, certificate generation (`make certs` makes only a server certificate), the static pod env, and the harness change. PR 5's list names `tests/tls.rs` and limits tests only. **Inference:** this is the third PR to edit `localdev/`, `Makefile` and the README (PR 0, PR 3, PR 5; plus PR 6 for cvc5). Also, `/readyz` and `/healthz` probes in the static pod use `scheme: HTTPS` without a client certificate; with mTLS on, the kubelet probes fail unless the plan says how (inference).

Proposal: add the `localdev`/Makefile/harness/README items to PR 5, with the probe handling.

### 10. [major] Files on `7-reads` that no PR names, or that two PRs would own

The plan's PR lists are by module. These are files in `git ls-files` of `7-reads` that I could not place (outside `docs/`, `lean/`, `spike/`, `scripts/`, `PLAN.md`, `CLAUDE.md`, `AGENTS.md`):

- Tests: `crates/webhook/tests/common/mod.rs`, `mapping.rs`, `service.rs` (the plan counts "webhook 33" but lists only `tls.rs` in PR 5 and `reads.rs` in PR 6); `crates/core/tests/common/mod.rs` (used by `fail_closed.rs` and `differential.rs`); `crates/symcc/tests/common/mod.rs`.
- Build and image: `crates/webhook/Dockerfile`, `crates/webhook/build-image.sh` (finding 4); `.dockerignore` (only in the scrub list), `.gitignore`, `e2e/.gitignore`.
- e2e: `e2e/cases/cedar-resource-types.json` (the new required config file), `e2e/cases/cedar/schema.cedarschema`, `e2e/cases/cedar/policies/*.cedar` (58 files), `e2e/run.sh`, `e2e/validate.sh`, `e2e/validate/` (the plan moves validate into a core test), `e2e/mutate.sh`, `e2e/CASE_CHANGES.md` (not to be brought; say so).
- `src/bin/schema_gen.rs` of `main` (finding 4).
- The workspace `Cargo.toml` has `members = [..., "spike"]`; PR 3 must drop that member.
- `e2e/harness/gen_cedar_cases.py` (generator; the plan keeps the generated JSON and drops the generator, which makes the 58 policy files and the case JSON hand-maintained from then on; say so).

Double ownership: schema goldens (PR 3 "regenerated on the new rev in their own commit"; PR 4 "regenerated goldens"); `Dockerfile`/`Makefile`/`localdev`/README (above); `tests/authorize_http.rs` (PR 1 creates, PR 2 moves, PR 3 edits launch and read cases, PR 5 and PR 6 extend); `reads.json` and the HTTP read cases (written in PR 1 as live, pending in PR 3, flipped in PR 6). None of this is wrong, but each PR's file list should name the files it edits, so the reviewer can check the claim "a PR is green on its own".

### 11. [major] The scrub rules still miss leaks, and the gate regex has false positives

Evidence (fact, `grep` over the `7-reads` files outside `docs/ lean/ spike/ scripts/`, excluding the openapi test data):

- Ids the gate does not match: `T-4` (`fail_closed.rs:85`), `S-10` (`kubernetes.cedarschema:42`, `e2e/cases/cedar/schema.cedarschema:80`), `T-8` (`schema.cedarschema:8`), `M-1` (`webhook/tests/mapping.rs:3`), `GO-1` (`conditions_map.rs:92`: "finding GO-1"). The gate's `\b[EFPR]-[0-9]+` covers only four prefixes.
- Mutant ids with no hyphen: `M2 M8 M12 M13/N1 ... N5 N14` (`kubernetes_builder_details.rs:3`), `M70 M84 M85` (`..._absent_attributes.rs:1`), `N64 N60` (`..._name_and_schema.rs:2`). Four files hit `\b[MN][0-9]{1,3}\b`.
- Review prose: "blind review 5 of the Rust stage", "Written by the reviewer", "mutants that survived blind review 4" (13 lines over the same files). The gate matches `blind review` but the plan's pass (1) is by hand over "300+ lines in 25 files"; the 13 lines are in files the plan does not name.
- A reference to `security.md S-10` (a repo document that is not brought).
- `Lean` appears 20+ times as `Lean: CedarK8s/...` and `Lean \`name\`` in `authorizer.rs` and others. The plan covers these ("Lean: lines naming `CedarK8s/...`"). It does **not** cover the file and test names `lean_vectors.rs` and `lean_read_vectors.rs` (12 and 10 hits inside), which the owner's "No Lean" requirement and the plan's "headers avoid the word" would also catch. F-c says the vectors are exempt because their headers avoid the word, but the names do not.
- `GO-1` (the Kubernetes bug): the code says "finding GO-1". Replace it with a link to the issue the owner files (the blog review also suggests filing one); `PLAN_REVIEW.md` item 13 and the blog review are consistent with this.
- `crates/webhook/build-image.sh:10` uses `KIROCREW_SCRATCH` (the plan lists only `run.py:367,389` and `mutate.sh:14`).
- Gate false positives: `[Ll]ean` also matches "clean", "cleanup" (the data file `crates/schema/testfiles/openapi-core-v1.json` gives 404 hits, all "cleanup" in the samples I printed). `spike` matches `Cargo.lock`. `running 0 tests` is printed by the bin and doc-test targets of `main` today (fact: 3 such lines in my run), so the PR 3 rule "no `running 0 tests` anywhere" fires on a healthy tree.

Proposal: extend the gate with `\b[A-Z]{1,2}-[0-9]+\b` (then whitelist `UTF-8`, `SHA-`, etc. by eye), `\b[MN][0-9]{1,3}\b` in comments, `reviewer`, `Rust stage`, `security\.md`, and use `\bLean\b|CedarK8s|lean_` instead of `[Ll]ean`. Exempt the openapi data file. Replace "no `running 0 tests`" with a check per test binary that lists at least one test (`cargo test -- --list`, count by target).

### 12. [minor] `make demo` (PR 0) asserts reads that stop working in PR 3

Plan text: PR 0 "`make demo` runs the README's five commands with assertions on their outcome". PR 3 README and Makefile are "retargeted".

Evidence: README commands 4 and 5 (`kubectl get secrets --as alice`, `... --field-selector type=kubernetes.io/basic-auth`) are reads. Command 5 expects success. F-h says reads are NoOpinion until PR 6, so on PR 3 to PR 5 command 5 fails by design.

Proposal: PR 3 changes `make demo` to expect the failure (or skips command 5 with a printed reason) and PR 6 restores it. The plan should name `make demo` in F-h's consequences.

### 13. [minor] Two statements about PR 0's checks are wrong

- Plan: "with cvc5 off `PATH`, `test_symcc` fails (and nothing else)". **Fact (run):** `cargo test --lib` with `cvc5` off `PATH` on `0543dde`: 15 passed, **2 failed**: `test_symcc` (`symcc.rs:604` unwrap) and `test_is_authorized` (`authorizer.rs:1128`: "got Decision::NoOpinion ... SolverError(Io(NotFound))"). The second one fails with a message that does not name cvc5. Fix the check ("exactly these two fail") and consider one early test or a shared helper that fails with "cvc5 not found; set CVC5 or put it on PATH".
- Plan: mutation check "swap the two policy sets (the counterexample is `None`, test fails)". **Inference, from the policy files:** `object_selected.cedar` allows env in {test,dev} and owner in {team-2,team-3}; `is_authorized.cedar` allows env != prod and owner in {team-1,team-2} (plus a third permit). Neither implies the other, so swapped, `check_implies_with_counterexample` returns `Some(counterexample)` too. The swap is still caught, but by the new semantic assertion (first set Allow, second Deny), not by `None`. Reword, and add the positive control as the plan says. Also note the semantic check needs the counterexample's request and entities to be accepted by `cedar_policy::Authorizer` with the schema's context (not run).

### 14. [minor] cvc5 version and the "required everywhere" rule after PR 3

- **Fact (run).** On `0543dde` the 17 tests pass with cvc5 1.3.1 (`cvc5-Linux-x86_64-static.zip`, sha256 `1a1cda20d2df4938fa4944a69f33ddc9172e319ece0eed0aa09c4d7abede3ed1`, `CVC5=` set) and with 1.4.1 (host). The arm64 1.3.1 asset returns HTTP 200. So the PR 0 pin on 1.3.1 is valid.
- `7-reads` validated its solver tests on 1.4.1 (`build-image.sh:9-12` pins 1.4.1 and its sha256). PR 6 must either re-run them on 1.3.1 or bump the pin. FOLLOWUPS item 1 says "decide one version"; decide it in PR 0 and say what PR 6 does.
- Owner requirement: "cvc5 is required by all tests and they fail without it". PR 3 to PR 5 have no read path, so no test touches cvc5 there ("the cvc5 rule does not apply to them", PR 2 item 4). The requirement is vacuous for three PRs. Either say so, or keep a single test that requires cvc5 in those PRs, or keep the PR 0 `test_symcc` (it is in the old code that PR 3 deletes, so it goes with it; make the `symcc` crate's smoke test arrive earlier).

### 15. [minor] Open decisions: Q2 to Q8 are mostly fair, with these gaps

- Q3: the recommendation (a) contradicts the pending-test list (finding 3). The cost of (b) "~1,500 lines" has no source.
- Q5: only the e2e-red argument is given for one PR. The owner's "small" requirement (finding 1) is not weighed. The cost "~150 lines" has no source. Missing option: keep the old server in 3a (finding 1).
- Q2: option (b) removes the per-PR e2e (finding 8). Add an option (d): the e2e job runs on every PR that touches the image-affecting paths, with the node image cached as a workflow artefact keyed on the Kubernetes commit.
- Q7, Q8: fair as stated. Q7's "79 checks" and Q8's "1,398 lines" come from earlier reports and were not rechecked (not checked).
- Missing decisions (each is a choice the owner may care about):
  1. Server framework and launch contract in PR 3 (findings 1 and 5).
  2. Binary and image name after PR 3 (`kubernetes-cedar-authorizer` or `kca-webhook`).
  3. Whether upstream may carry PR 3 to PR 5 alone, with the read regression (F-h says "deliberate", but that is the owner's call; an alternative is to land PR 3 to PR 6 together). The plan states the consequence but does not put the choice to the owner.
  4. Pin policy for Cedar (finding 7).
  5. Rust floor bump in PR 3 (finding 6).
  6. Whether `docs/GETTING_STARTED.md` is updated in PR 3 (finding 5).
  7. The cvc5 pin (finding 14).
  8. What happens to `schema_gen` (finding 4).
  9. Whether the 58 generated policy files and case JSON, with the generator dropped, are hand-maintained afterwards (finding 10).

### 16. [nit]

- `localdev/kind.yaml:1` says "Written for kind v0.29.0 and Kubernetes v1.33.x", and the plan changes the image name but not this comment. The branch is a 1.35-dev tree (finding 8).
- The plan's header says PR 3 uses "four commits (core / webhook / schema minimum / harness+workflow)". "Every intermediate commit builds and passes the tests that PR claims" cannot hold for a "core" commit that deletes `k8s_authorizer/` while `main.rs` still imports it. State which commits are green, or say the rule applies per PR.
- PR 2's edit list is from `c1ce0f6` and the plan says to redo it on `0543dde` (it does say so). I did not redo it (see "not checked").
- Section numbering: "6. Cross-cutting" has subsections 5.1 to 5.3, and the text refers to "5.2" for the scrub rules. Fix before the plan is used as a checklist.

---

## Answers to the questions

### 1. Are the baseline facts in section 1 true?

Yes, with one exception. Run on `0543dde` with rustc 1.99.0, the committed lock, cvc5 1.4.1:
- `cargo test --locked --no-fail-fast`: 17 passed, 0 failed, 0 ignored; the other three targets print `running 0 tests`. The test names and groups in the plan match (6 schema + `test_type_from_componentname` + `test_parse_url_into_gvr` + 6 in `cedar_authorizer` + 3 `k8s_authorizer`). `test_is_authorized` has 32 cases (12 allow + 2 conditional + 18 no_opinion).
- `git status --short` is empty after the run; `symcc_result.json` is written and shows up under `--ignored` (the file is in `.gitignore`).
- Seven `File::create` golden writers exist at the stated lines. `test_symcc` has the one weak assertion and writes the file.
- Without cvc5 on `PATH`, `test_symcc` panics at `symcc.rs:604` (confirmed) but so does `test_is_authorized` (finding 13).
- `Dockerfile` downloads only `cvc5-Linux-arm64-static.zip` 1.3.1 (lines 8-9, 34); `localdev/kind.yaml:11` uses `..._conditional_authz_2_latest`; the README builds `_4_` (lines 164-177). `Makefile` has `[[ ... ]]` without `SHELL`, and `docker exec -it`. No `.github/`, no `rust-version`; the Cedar dependency is the fork `luxas/cedar@792e6d2` (fetchable).
- Wire: routes `/authorize`, `/healthz`, `/readyz` only.
- `rustc 1.88.0` also passes 17/17 (new fact; finding 6). cvc5 1.3.1 also passes 17/17 (finding 14).
- Branch `conditional_authz_4` is `38ee806`, 1 ahead / 10,579 behind `master`, merge base `808d320` of 2025-10-30 (reproduced with the GitHub API). `ConditionalAuthorization` alpha 1.34 in `pkg/features/kube_features.go`; `ConditionsChain` at `authorization/v1/types.go:259`.

### 2. Can each PR be green, given the order of the edits?

- **PR 0 → PR 1.** Unit side: yes (fact for the 17 tests; rustc 1.88 and cvc5 1.3.1 verified). The old-branch e2e is unproven (`make kind` was never run, and I could not run it). Findings 8 and 9 list what the plan leaves open: policy restarts, CEL-only, kind version vs a 1.35-dev tree, timing on reads, Q2(b) removing per-PR e2e.
- **PR 2.** Unit tests: plausible. Image build and e2e: broken as written (finding 4).
- **PR 2 → PR 3, which tests stay unchanged.** Only the write and impersonate cases of the table (about 6 of 32) and the schema goldens' tests (if the rev change does not alter them, not run) stay. Reads, `Verb::Any`, constrained impersonation: no (finding 2). The 18 pending tests need edits to compile (finding 3). The HTTP tests need launch-contract edits (finding 5).
- **Reads regression window.** F-h's reading is correct (`7-reads` `WRITE_VERBS` and `to_partial`). It also affects `make demo` (12), the HTTP read cases (2), PR 1's e2e read cases (the plan has `pending-on-reads`), and the README demo. PR 3 to PR 5 also need the Rust floor bump (6).

### 3. Are items handing work to each other, or is a file owned by two PRs?

Yes: findings 4, 9, 10. The main ones are the Dockerfile (five PRs), `localdev/`+`Makefile`+README (four), the HTTP test file (five), the schema goldens (two), and `reads.json` and the HTTP read cases (three). PR 6 also re-adds the cvc5 handling PR 0 wrote and PR 3 removes. PR 2's façade is also written for PR 3 to replace (the plan says so; finding 3 says its tests do not fit).

### 4. Is anything left out, and what do the scrub rules miss?

Left out: `schema_gen`, the second Dockerfile and `build-image.sh`, the resource-types file and the schema-shape change of `localdev/mount`, the webhook `common/mod.rs`, `mapping.rs`, `service.rs` tests, `crates/core/tests/common`, the workspace `spike` member (finding 10). Scrub misses: ids `T-n S-n M-n GO-n`, mutant ids `Mn Nn`, review prose in 4 test files, `security.md`, `lean_*` file names, `KIROCREW_SCRATCH` in `build-image.sh` (finding 11).

### 5. Are Q2 to Q8 fair, and is a decision missing?

See finding 15. Q4, Q6, Q7 and Q8 are fair. Q2, Q3 and Q5 are weighted by the plan's recommendation without the facts in findings 1, 3 and 8. Nine decisions are missing from the list.

---

## Claims I checked and found correct

- `0543dde` is the merge of PR #49 ("Kubecon demo"); the plan's test list and count (17) and the zero-failure first and second run (first run run here; the second was not repeated after the first, but `git status` was clean).
- The seven golden writers (`core:369`, `customverbs:73`, `discovery:308`, `connect:416`, `openapi:682`, `impersonate:128`, `kube_invariants/schema.rs:436`) overwrite checked-in files and then fail.
- `symcc_result.json` is git-ignored and untracked.
- The `main.rs` bind (`0.0.0.0:$PORT`, log only the requested address), so `PORT=0` cannot be read back.
- `Dockerfile` pulls an arm64-only cvc5 1.3.1; both x86_64 and arm64 1.3.1 assets exist (arm64 HTTP 200; x86_64 downloaded).
- `kind.yaml` names `..._conditional_authz_2_latest`; README builds `..._4_` from branch `conditional_authz_4` (lines 164-177) and has five demo commands (lines 186-208).
- Old API server: `ConditionsChain` `json:"conditionsChain"` (`v1/types.go:259`), the `ConditionalAuthorization` gate (alpha, 1.34), `ResolveConditions` posts an `AuthorizationConditionsReview` through the same kubeconfig client.
- The PR 3 `external: false` edits: `kca-schema` on the new rev (not rerun; the plan and the first review agree, and `crates/schema/Cargo.toml` of `7-reads` has no dependency on `kca-core`).
- `7-reads` `kca-core` has no dependency on `kca-schema` (so PR 3 cuts the `core → schema` edge that exists on `main`: `cedar_authorizer/authorizer.rs:26`, `entitybuilder.rs:13`, `kube_invariants/schema.rs:411`). The only reverse edge is `schema/openapi.rs:87` → `util::title_case` (so the plan's "copy `title_case`" is right).
- F-h's reading of `to_partial` / `WRITE_VERBS` for the reads window (`crates/core/src/kubernetes.rs:41`).
- The crates.io claim about `cedar-policy 4.15.0` was in the first review and not re-run here.
- PR 0 pins on cvc5 1.3.1 work (finding 14); the `[stable, 1.88]` matrix works for PR 0 (finding 6).
- `7-reads` reads path is real: `READ_VERBS` and `conditionalRequestClassifier` handling in `kubernetes.rs`.
- Cedar fork rev `792e6d2` is fetchable now (dated 2025-08-22).

## What I did not check

- `make kind`, `kind build node-image` of `conditional_authz_4`, GitHub Actions, cgroup v2 on a runner, whether the old API server accepts the README flow end to end, or timing of read cases in CI.
- That Docker builds the PR 0 Dockerfile (`TARGETARCH`, BuildKit, podman).
- PR 2's edit list on `0543dde` (I did not redo the workspace move), and whether the façade compiles.
- Whether regenerated goldens differ on the new Cedar rev; whether `Cargo.lock` `--locked` is stable after PR 3's dependency removals.
- `cargo fmt --check` and `clippy` on `0543dde`.
- The Cedar API at the current head of PR #2581 versus `99a88d5` (finding 7), and whether `PartialContext` exists on Cedar `main`.
- The e2e numbers quoted from the reports (60/60, 68/68, 79 checks, 63 core integration tests, 29 solver tests, 1,398 lines of `legacy.json`).
- Test counts after PR 3 (the plan's counts are from `grep -c '#\[test\]'`).
- Upstream licence, SPDX, CLA and `cargo deny` rules.
- That `e2e.cedar`'s read policies give the demo outcomes the README claims.
- The mutation checks (HTTP tests against mutants of `main.rs`, harness mutants): not run.
- The `docs/GETTING_STARTED.md` content against the PR 3 schema shape (read headings only).

Skipped or unchecked, and the main risk: I did not run the old-branch e2e or build the node image, so finding 8's kind-version point is an inference. The two blockers rest on code I read (`authorizer.rs`, `kubernetes.rs`, `config.rs`) and a runnable baseline.
