# Review of UPSTREAM_PLAN.md

Reviewer: blind, report only. Nothing in the plan, the repos or the shared checkout was changed.
Plan read in full (346 lines). Old code is `origin/main` c1ce0f6, extracted with `git archive` into
`$KIROCREW_SCRATCH/rv/old`. New code is `7-reads`, copied into `$KIROCREW_SCRATCH/rv/new` (no `target/`, `.git`, `lean`, `spike`).
Each claim below is marked **fact** (I ran it or read the line) or **inference**.

Verdict: the stack order and most measurements hold. Two things will break the "every PR green" rule as written
(findings 1 and 2). Two more change the owner's sketch without saying so (findings 3 and 4). The scrub rules (finding 8) are
narrower than the leaks that exist.

## Findings

### 1. [blocker] PR 3 cannot switch `kca-schema` to the new Cedar rev "bare minimum"; PR 4 owns the edits it needs
Plan: section 4 PR 3 "crates/schema: not touched except its cedar-policy-core dependency line", PR 4 "`external: false` ... already in 7-reads, take as they are", section 0 item 5.
Evidence (fact): I copied `7-reads`, deleted the three `external: false,` lines
(`crates/schema/src/types.rs:127`, `types.rs:191`, `util.rs:70`) and ran `cargo check -p kca-schema --locked`
with Cedar at `99a88d53`. Result: 3 errors `E0063 missing field 'external'` in `ActionType` (types.rs:121) and `EntityType`
(types.rs:173, util.rs:53). So with only the dependency line changed, the workspace does not build, and PR 3's
"cargo test --workspace" cannot pass. `diff` old `src/schema/types.rs` against `crates/schema/src/types.rs` shows exactly these
two `external: false` additions, plus one in `util.rs`.
Change: move the three `external: false` lines into PR 3 (a 3-line edit, still "bare minimum"). Or keep `kca-schema` on the fork rev
through PR 3, which puts two Cedar versions in one lockfile and is worse. Update PR 4's list accordingly. Also say what happens to the 5 goldens
at the PR 3 rev. The plan leaves it "decide at execution", and a rev change that alters golden output would make PR 3 red.

### 2. [major] PR 2 is not "import paths only"; it needs visibility changes and a shared-helper decision
Plan: F-b option A ("Edits are import paths only", "about 25 edited lines", "similarity ≥ 95%"), PR 2 section; also the reason F-b rejects option B ("needs visibility changes ... not move-only").
Evidence (fact): I did the move in a scratch copy of c1ce0f6 (`schema` → `crates/schema`, `cedar_authorizer`/`k8s_authorizer`/`util.rs`/`lib.rs` → `crates/core`, `main.rs` → `crates/webhook`, `kca_schema::` imports, same dependency list in each manifest) and ran `cargo check --workspace --tests`.
It fails until all of these are changed:
- `pub(crate) mod core;` in `schema.rs` (now `lib.rs`) must be `pub`, because `cedar_authorizer/authorizer.rs:26` and `entitybuilder.rs:13` import `schema::core::{...}`.
- Private statics that core imports: `PRINCIPAL_NODE`, `PRINCIPAL_SERVICEACCOUNT`, `PRINCIPAL_UNAUTHENTICATEDUSER`, `PRINCIPAL_USER`, `RESOURCE_NONRESOURCEURL`, `RESOURCE_RESOURCE`, `MAP_STRINGSTRING`, `MAP_STRINGSTRINGSET` (E0603).
- The private field `EntityWrapper.name` (entitybuilder.rs:280, E0616).
- `crate::util::title_case` is used by both `schema/openapi.rs:86` and `cedar_authorizer/authorizer.rs:257,294`, and `util` is `pub(crate)`. It must be made public in one crate or duplicated. (`7-reads` duplicated it: `util.rs:110-121` in schema and `crates/core` has its own.)
- Inside the schema crate, `use crate::schema::...` and `use crate::schema;` appear in 7 test/non-test sites (the plan lists these).
Change: rewrite F-b A to name these edits (about 10 visibility lines plus the helper), drop "imports only", and state the expected edited-line count after doing it once in scratch. The rejection of option B (separate symcc crate) loses its main argument, since A needs visibility edits too. Whether a symcc crate belongs in PR 2 is the owner's call: the new framework has four crates, `kca-symcc` among them, and the sketch says "logical modules of the new framework".
Inference, for the owner's decision: of the 8k moved lines only `crates/schema` survives into PR 3. The old `core` and `webhook` content is deleted there (plan: "-5,300"). PR 2 therefore mostly reviews code that PR 3 removes. That fits the sketch literally. The plan should say so, and say that the reviewer-facing value of PR 2 is the workspace layout plus the schema move.

### 3. [major] PR 1: the e2e that "holds with the pre-existing implementation" becomes a self-test of a Go stand-in
Plan: F-a, PR 1b.
Evidence: (fact) the old server's conditional path writes an annotation (`src/cedar_authorizer/kube_invariants.rs:76-85`, `main.rs:267`) and v1.38.0-rc.0 does not read it, so the conditional cases cannot hold. (fact) The old server also answers a plain `authorization.k8s.io/v1` SubjectAccessReview with allow/deny/no-opinion (`authorize_handler` in `main.rs`: `allowed`, `denied`, `reason`). A stock API server accepts that on any version. The plan's "none of the 68 Cedar cases ... can run the old binary" is true for cases written in the new schema shape (`principal.username` etc.). It is not shown for the wire: the wire works for the unconditional subset (inference: the old schema attribute names differ, so each case needs old-shape policies; I did not write one).
Effect: the only thing CI proves in PR 1b is that the harness and Kubernetes build work against a hand-written Go stand-in (415 lines Go + Dockerfile). The owner asked for "a full test harness ... that holds with the pre-existing implementation" and "only Rust code plus what Rust needs". The plan does not offer the middle option: a small set (about 5 to 10) of unconditional old-shape cases run against the real old image on the v1.38.0-rc.0 node. That gives "what held" on the actual implementation. The Cedar cases then stay as pending/"will hold".
Change: add that option to F-a and to the owner decisions (section 8), with the Go stand-in as the alternative that costs a second language. At minimum list the Go stand-in under "needs owner approval" because it conflicts with "only Rust". The plan lists it as a cost, not as a conflict.

### 4. [major] PR 1: reading of "full harness across unit and e2e, with later cases commented out"
Plan: question in the task, F-a, PR 1a (old tests only), F-c, PR 3 (new unit tests arrive with the new code).
Evidence: (fact) the `7-reads` core tests (`crates/core/tests/*.rs`) use `kca_core` types that do not exist in PR 1's tree, so they cannot compile there. (fact) A file gated with `#![cfg(any())]` is parsed but not compiled, and test data files compile-independently.
My reading (inference): the plan's reading (e2e cases pending, new unit tests land with the code) is defensible but is not what the sentence says. "Shows what held and what will hold" is delivered for e2e only. The unit side shows only what held. Two cheap ways to cover the unit side without a second harness:
- ship the data-driven pieces early: `crates/core/tests/data/shapes.json` (33 KB, neutral) is useful in PR 1 as pending data;
- or ship the new core test files gated by `#![cfg(any())]` with a header "enabled in PR 3" (about 1.9k lines, they bit-rot unseen, so I would not default to this).
Change: put the question to the owner explicitly in section 8 instead of deciding it silently (F-1 style), with the recommendation (shapes data early, unit files with PR 3).

### 5. [major] Pending-status accounting is inconsistent between PR 1b, PR 3 and the CI check
Plan: section 2.2 ("flipped to run in 3") vs PR 3 ("status of the 60 write cases stays `pending-on-webhook` as a status name, and with `--webhook-image` the harness runs them"); PR 1b "the workflow treats exit 3 as expected-pending only when the count equals the number committed in the workflow (a fixed 68)".
Evidence (fact): `e2e/harness/run.py:377-386`: with `--webhook-image` the `pending-on-webhook` cases run. Without an image the runner prints `PENDING` and returns 3 (`:380-384`). All 68 Cedar cases and all 39 skipped entries carry `"status": "pending-on-webhook"`/`"skipped"` (`grep` count 68 / 39). So after PR 3 the repo still labels 60 passing cases "pending", and the 68-count check in `e2e.yml` from 1b either breaks in PR 3 or silently passes.
Change: say that PR 3 flips the 60 cases to `status: run` (60 one-line edits, or a default), changes the workflow count to 8 (`pending-on-reads`), and PR 6 flips the 8. Also decide in PR 1b whether exit 3 with a fixed count is a CI pass; "fixed count" as the guard is brittle when a case is added, so compute it from the JSON (`status == pending-*`) instead.

### 6. [major] PR 1a: `test_symcc` cannot be fixed by writing to a temp file
Plan: PR 1a "`test_symcc` writes to a temp file, not `create_new` on a committed file (3 lines)"; baseline fact 1.
Evidence (fact): `src/cedar_authorizer/symcc.rs:613` calls `LocalSolver::cvc5().unwrap()` (needs a cvc5 binary), the later `.unwrap().unwrap()` on the counterexample, and the test ends with `assert!(false);` at `:694` after the `create_new` write at `:689`. It is an exploratory test, not a pinned behaviour. Making the write succeed still fails it, and it needs cvc5 in CI.
Change: `#[ignore = "exploratory: needs cvc5 and ends in assert!(false)"]` or delete. Update the expected counts (11 pass + new HTTP tests; ignored 2 or 3). Also the golden-writer pattern exists a sixth time at `kube_invariants/schema.rs:436` (`after.cedarschema`, currently matching); give it the same `UPDATE_GOLDEN` guard so "tests never write" is true for all of them.

### 7. [minor] PR 1a HTTP test: "port 0 and read it back" cannot work with the old binary; 0.0.0.0 bind
Plan: PR 1a, ci.yml bullet.
Evidence (fact): `main.rs:142-147` takes `PORT`, binds `0.0.0.0` and logs the address it was given. With `PORT=0` the real port is not reported anywhere. Binding `0.0.0.0` also means a test on a dev machine listens on all interfaces with test certificates and no client auth.
Change: pick a free port by binding and releasing it with a retry loop; run `--test-threads=1` anyway. Mention the 0.0.0.0 bind in the test header (not fixable without a product change, which PR 1a must not make).

### 8. [major] Scrub rules miss real leaks; the grep gate would catch some by accident but the plan does not plan for them
Plan: section 5.2 (rules and the grep), section 6 (gate), F-1b-gen.
Evidence (fact, on `7-reads`):
- Case JSON `source`, `title`, `note`, `depends_on` fields carry plan references: counts per file with PLAN/D-n/R-n/stage/spike/task-brief matches are conditional 5, failures 6, fold 4, verbs 14, writes 3, reads 9, legacy 10, fixtures 1 (cedar), failure 2 and verbs 9 (selftest). Examples: `"PLAN.md D-9"`, `"PLAN.md stage 6 'webhook down'"`, `"spike R-9, D-14"`, `"depends-on-D-2"` in a title, `"task brief: ..."` (22 entries in 6 files), `"docs/reads/READS_PLAN.md R-3"` (8 in reads.json). The plan's list says "300+ edits" in `crates` only. These are ~100 JSON field edits across files the plan treats as data to copy.
- All 58 policy files start `// Policies of the e2e case X (e2e/cases/cedar). Generated by e2e/harness/gen_cedar_cases.py.` The generator is excluded, so every file points at something missing. The grep gate does not match `gen_`.
- `e2e/cases/cedar/schema.cedarschema:3-12,123` names `PLAN.md`, `D-9` to `D-14`, `spike/src/model.rs`.
- `legacy.json`: cases `cedar-legacy-localdev-*`, sources `legacy-pre-1.38 localdev/mount/e2e.cedar:1-10` and `demo/secret.yaml`. PR 3 deletes `localdev/` and `demo/`, so the cases point at deleted paths. Also the grep does not match `localdev`/`demo`.
- `e2e/harness/run.py:389` and `e2e/mutate.sh:14` use `KIROCREW_SCRATCH` (an agent runtime variable). `$TMPDIR` / `mktemp` is enough.
- `crates/core/tests/kubernetes_shapes.rs:1` ("shape corpus of stage 1"), `shapes.json` description "outside the spike schema", `crates/webhook/src/server.rs:4` "Exposure (builder-security)".
- `.dockerignore` on `7-reads` lists `lean`, `e2e`, `docs`, `demo`, `localdev`.
Change: add a JSON pass to 5.2 (a script that edits `source`/`title`/`note`/`depends_on` fields) and extend the gate: `spike|localdev|demo/|gen_|inventory|CASE_CHANGES|task brief|builder-security|KIROCREW|stage [0-9]|\bR-[0-9]|conformance/`. Decide on `legacy.json` (see finding 10). Say that the policy-file header is rewritten to a neutral line.

### 9. [major] PR 3 deletes the setup README.md tells the reader to run
Plan: F-g option A, section 7 "Docs".
Evidence (fact): the root `README.md` itself (not only `docs/GETTING_STARTED.md`) has the setup walkthrough: lines ~150-190 name `kind v0.29.0`, `make`, `kindest/node:luxas_conditional_authz_2_latest`, `localdev/mount/certs`. PR 3 deletes `Makefile`, `localdev/`, `demo/`. The plan only flags `docs/`.
Change: PR 3 (or PR 5) includes a README edit that replaces the walkthrough with the new build/run/e2e commands. An upstream reviewer will ask for it. A README is not a plan or agent file, so it fits the owner's rule.

### 10. [minor] Size: where the diffs can shrink
- PR 1b (+15k): `selftest` is 5,397 lines (118 KB) of cases that test the stand-in, not the implementation. Keep a smoke subset (`basic.json`, 391 lines) in 1b if the stand-in stays. Drop `legacy.json` (1,398 lines, 31 KB): it tests the old localdev policy against the new wire, its sources are deleted paths, and it is the largest cedar file. Total cases JSON is 13.2k lines / 307 KB. These two cuts remove about 4.5k lines of selftest plus 1.4k of legacy.
- PR 3 (+5.9k/-5.3k) bundles three reviews: core (+tests), a rewritten webhook (hyper/rustls, about 1.3k with tests), and image + e2e activation + `localdev` deletion. Split 3a (core + minimal webhook; unit tests) and 3b (Dockerfile, build-image.sh, e2e job, deletions, README). The webhook cannot stay old (finding 2: old `main.rs` needs the old core API), so a core-only PR 3 is not possible. This split is the nearest.
- `shapes.json` is 1,645 lines but neutral; fine. `differential.rs`/`fail_closed.rs` are about 1.4k lines of tests; fine.
- The 600 KB vectors are already excluded (agree).

### 11. [minor] Toolchain and CI claims that are unchecked
- (fact) The only toolchains here are stable 1.99.0 and nightlies. 1a ci.yml says "pin the version that builds both (1.88/1.89)". Old `Dockerfile` uses `rust:1.88-slim`, `7-reads` sets `rust-version = "1.89"`, no `rust-toolchain` file exists in either. I could not build on 1.88/1.89. Add `rust-version` or a toolchain file in PR 2, and test it in a CI matrix, not by assertion.
- (fact) The old lockfile resolves a git dependency on `github.com/luxas/cedar@792e6d2`; CI needs network access. Fine, but PR 1a and 2 upstream still depend on a personal fork until PR 3. State it in the PR text.
- (inference) cgroup v2 kind on a GitHub runner: the harness takes the v2 branch (`cluster.py:102-125`, README E-2). The plan correctly calls it untested; the first workflow run is the test, so budget a fix loop for PR 1b.

### 12. [minor] The webhook carve for PR 3: reads must be proven fail-closed before PR 3, not found in its verification
Plan: F-h ("I have not checked what that answer is for the 8 read cases on the PR 3 tree"), PR 3 verification step 3.
Evidence: not checked by me either (unchecked, see end). Risk (inference): the PR 3 tree answers `list`/`watch` from the core without selector knowledge. If that is not fail-closed, PR 3 would introduce a fail-open path that the plan only discovers during its own verification.
Change: do the check before cutting PR 3 and write the answer in the PR 3 description, or make the core's PR 3 answer for `list`/`watch` with selectors explicitly NoOpinion.

### 13. [minor] Items an upstream reviewer will ask for that the plan does not list
- Licence headers/SPDX: `LICENSE` exists; new files (`crates/*`, `e2e/`) have none. Check upstream's convention (inference; I could not read `cedar-policy/kubernetes-cedar-authorizer` here, GitHub API rate-limited).
- A short `crates/*/README` or crate docs and a top-level "how to test" paragraph (finding 9).
- `cargo fmt`/`clippy` cleanliness and `cargo deny`/`audit` for the new dependency set (hyper, rustls, ring, tokio-rustls): the plan states "not run".
- PR descriptions list the Go stand-in and its image/dependency pins; Go modules need their own `go.sum`/vendor and a licence check.
- `.gitignore` additions in PR 6 (`crates/webhook/cvc5/`, present in `7-reads`'s `.gitignore`) and for `e2e` outputs (`e2e/.gitignore` is included).
- A rollback story: PR 3 removes the old selector read path (`symcc.rs`) until PR 6. The plan states it. Also list it in PR 3's description as a user-visible regression, not only as inference.

### 14. [nit] Other
- PR 2 does not say where `tests/authorize_http.rs` and `tests/data` go. It must land in `crates/webhook/tests` (needs `CARGO_BIN_EXE_...`) and the `testfiles` it reads live in core.
- Section 3 header says "forks" (F-a ...) but section 8 lists "F-4"/"F-1b-gen" that appear only inline; use one list.
- PR 5 in F-e says PR 3 "refuses a non-loopback `LISTEN_ADDR` outright"; e2e README line 121 says the webhook refuses a non-loopback address unless a client CA or an opt-in is set. The PR 3 behaviour is a new third state; test it.
- The Co-authored-by trailer question: the plan leaves it open. It affects every commit, so ask once before PR 1a.

## Claims I checked and found correct
1. Baseline: `git archive origin/main`, `cargo test --locked --lib` on rustc 1.99.0 gives `6 passed; 8 failed` on the first run (fact, my run). A second run gives `11 passed; 3 failed` (fact): `symcc::test_symcc`, `symcc::test_apply_label_selectors_to_expr`, `openapi::test_core_schema`.
2. Golden tests overwrite the checked-in file: `File::create(...)` in `schema/{core,connect,customverbs,discovery,impersonate}.rs` (and `openapi.rs:631`, `kube_invariants/schema.rs:436`). The 5 goldens differ by 18 lines each between `origin/main` and the post-run tree; `after.cedarschema` differs by 0 (fact).
3. `test_symcc` fails on `create_new` of a committed file (`symcc.rs:689`); but see finding 6 for why that is not the whole story.
4. `openapi::test_core_schema` fails with `NameCollisions ... V1ObjectMeta, path meta` at the old fork rev (fact, in the test output). `7-reads` ignores it at `crates/schema/src/openapi.rs:585-586`.
5. The old wire writes the conditions into a SubjectAccessReview annotation: `kube_invariants.rs:76-85` (fact). No `.github/` in `origin/main` (fact; `ls` on the extraction).
6. crates.io: `cedar-policy` 4.15.0 has no `PartialContext`. I unpacked the crate and `grep -rn PartialContext cedar-policy-4.15.0/src` finds nothing, while `crates/core/src/cedar_adapter.rs:13,214` on `7-reads` imports and uses it (fact). 4.15.0 does have the `tpe` feature (`Cargo.toml:82,99`) and `PartialRequest` types.
7. `k8s-openapi 0.29.0` features end at `v1_37` (`latest = ["v1_37"]`, last feature `v1_37`; fact, from the unpacked `Cargo.toml`).
8. Loopback listen is compatible with the kind harness: the webhook is a static pod with host networking on `127.0.0.1:8443` (`cluster.py:63,147,199`, README lines 61-69, 195). PR 3's loopback-only bind will not stop the API server reaching it (fact).
9. The harness already passes `CEDAR_CLIENT_CA_FILE` and `CEDAR_RESOURCE_TYPES_FILE` in cedar mode (`cluster.py:200-203`); a PR 3 webhook that ignores the CA variable keeps the harness working (inference from the code; not run).
10. `crates/schema` is the old `src/schema` with small deltas: `err.rs`, `fork.rs`, `fork/openapigetter.rs` identical; `connect` 10, `core` 4, `customverbs` 8, `discovery` 8, `impersonate` 6, `openapi` 11, `types` 2, `util` 11 changed lines (my `diff | grep -c`). `schema_gen` has no counterpart on `7-reads` (fact: `ls crates/schema/src` shows no `bin`).
11. `7-reads` has no `.github/` (fact). `e2e/versions.env` pins rc.0 with a sha512, and `build-node-image.sh` checks it before `kind build node-image` (fact).
12. The harness statuses: 68 cedar cases `pending-on-webhook`, 39 `skipped` (grep; fact).
13. `crates/core` has only `cedar-policy`, `serde_json`, `sha2` as dependencies (fact, `Cargo.toml`).

## What I did not check
- GitHub Actions behaviour (no runner here); cgroup v2 kind runs; cvc5 install step.
- Builds on rustc 1.88/1.89 (only 1.99 installed).
- `cargo fmt`/`clippy` on either tree.
- The numbers in the plan for test counts after the PR 3 carve, the 211 steps/296 assertions, and the 7-mutant `mutate.sh` result. I did not run the e2e harness or kind.
- What the PR 3 tree answers for `list`/`watch` (finding 12).
- That old-shape unconditional cases run against the old image on a v1.38 node (finding 3 is inference).
- The full error list of my PR 2 simulation: I fixed the first batch of errors by hand and listed only what `cargo check` printed; more may follow after those are fixed.
- Whether upstream `cedar-policy/kubernetes-cedar-authorizer` has licence-header or CLA rules (API rate-limited).
- The old fork `luxas/cedar@792e6d2` is still fetchable (the old build used the lockfile and succeeded, so it was at the time of my run).
- Whether the five regenerated goldens are stable under the new Cedar rev.
