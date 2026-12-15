# Blind review of PR 1 (#18, a85f08b), PR 0 fixes (4339317..8c477e3) and the two workflow files

Reviewer scratch: clone of luxas/kubernetes-cedar-authorizer (HTTPS), cvc5 1.3.1 static (sha256 checked), kind cluster `kca-review-pr1` (own name; deleted). Nothing committed, pushed or commented. "Fact" = observed in this review; "Inference" = reasoned, not run.

Result: **0 blockers, 2 major, 5 minor, 3 nit = 10 actionable findings.**

## Findings

### 1. [major] The e2e control `rbac-rbac-grant-alone-allows` does not test RBAC fallthrough; a webhook that denies instead of abstaining passes all 31 live cases
- `e2e/cases/old/rbac.json`, case `rbac-rbac-grant-alone-allows` (user `ci-granted`, subject `e2e-ci-granted`) and `e2e/policies/old/rbac.cedar` (permit `principal.username like "e2e-ci-*"` on get configmaps).
- Fact: the user matches the Cedar permit, so the webhook answers Allow and RBAC is never consulted. The case's title ("control for the forbid case: the same RBAC grant ... allows") is false.
- Fact (mutant, e2e, fresh cluster each): `NoOpinion => Some(true)` (webhook answers `denied:true` for NoOpinion) passes 31/31, exit 0. No live case reaches "webhook NoOpinion, then RBAC allows".
- Fact (fix verified): changing the case user to `granted` / subject `e2e-granted` (no Cedar permit matches). Baseline rbac set: 10/10 pass. Always-deny mutant: `rbac-rbac-grant-alone-allows` fails ("no allow policy matched action get"). Always-allow: 5 failures.
- Fix: use a user not matched by any permit (`e2e-granted`), and say in the title that the webhook abstains and RBAC allows. Also fix the PR1_REPORT claim that this case catches a dead webhook (see "Compared with the report").

### 2. [major] In CI, `make e2e` sends the Kubernetes checkout as Docker build context
- `.github/workflows/e2e.yml` checks out Kubernetes to `kubernetes-src` inside the workspace, builds the node image there (this creates `_output` with built binaries, GBs), then `e2e/run.sh` runs `docker build -t ... .` at the repo root. `.dockerignore` contains only `**/target` and `.git`.
- Fact: `.dockerignore` content as above; the Dockerfile only COPYs `Cargo.toml`, `Cargo.lock`, `src/`.
- Inference (not run on Actions): the whole `kubernetes-src` tree is uploaded as context; slow, and risks the runner disk.
- Fix: add `kubernetes-src` to `.dockerignore` in PR 1 (one line; `e2e/.work` too), or pass `K8S_SRC` outside the context.

### 3. [minor] Response-type rows can't see a wrong `denied`/`allowed` on a conditional answer
- `tests/authorize_cases.rs:48-58` (`kind_of`) tests `conditionsChain` first.
- Fact (mutant): `Decision::Conditional(_, _) => Some(true)` in the `denied` match in `src/main.rs:300` (a conditional answer with `denied:true`) passes both `authorize_cases` tests and the 4 contract tests. The cel `allowed:false` flip is caught (cedar path's `allowed` is checked at `run_rows`; the cel path too).
- Fix: in `run_rows` for `conditional`, assert top-level `status.allowed` is false and `status.denied` is null/false.

### 4. [minor] The `Verb::Any` ("*") arm's Deny and Conditional branches are not killed
- `src/cedar_authorizer/authorizer.rs`, the `Verb::Any` loop (`DetailedDecision::Deny` / `Conditional` return arms).
- Fact (mutants, `continue;` before the return in each arm): both survive `test_is_authorized`, `authorize_cases`, `http_contract`. The "*" cases (`admin-can-t-do-anything...`) end in NoOpinion because the first action has no permit, not because of the forbid, so they do not reach those arms.
- Inference: needs a "*" case where all actions are allowed except one forbidden/conditional one.
- Fix: add such a case to the table (tests only) or name the gap in the test header.

### 5. [minor] `holds_from` / `vacuous_until` machinery is unused at this PR
- `tests/authorize_cases.rs:25-26,46-70`, `tests/data/authorize_cases.json` (all 32 cases: `holds_from: 1`, `vacuous_until: null`; summary prints `live 32, ignored 0, vacuous 0`).
- Fact: in the plan of record (6.2), so not extra. Still, the const `STACK_PR`, "stack PR" wording, and the long `_comment` put stack-internal vocabulary into an upstream branch.
- Fix (smallest diff): drop both fields and `STACK_PR` here and add them in the PR that first needs them, or reword so no "stack" is mentioned. Your decision; I judge dropping better.

### 6. [minor] Internal wording in added lines
- Fact: `e2e/README.md:` "Every pending case is a known limit of the code at this point of the stack."; `tests/authorize_cases.rs` header/const "stack PR" (see 5). Scrub grep over added lines (`plan|review|lean|claude|kiro|scratch|/local/home|luxask|PR [0-9]|F-n|D-n|FOLLOWUP`): no plan/review ids, no Lean, no Claude/Kiro, no scratch paths. The only hits are the word "review" in SubjectAccessReview and "cleanup".
- Fix: replace "at this point of the stack" with "in this version of the code".

### 7. [minor] `server.rs` binds on all interfaces during tests
- `tests/support/server.rs:1-6` documents that the binary binds `0.0.0.0:$PORT`.
- Fact: the header says so (honest); the port is reachable from other hosts during the 3-4 s of each test, with a throwaway key and fixture policies.
- Fix: nothing in the test (the binary binds); when the server code can take a bind address, use loopback. Keep the header.

### 8. [nit] `demo.sh` command 1's pattern `allowed:` matches any answer
- `localdev/demo.sh` command 1: `grep -qi "allowed:"` on a SelfSubjectAccessReview YAML. Inference: `status.allowed` is serialized always, so a dead webhook passes (the PR 0 review item). Commands 3 and 5 (allowed) do catch a dead webhook; 2 and 4 ("forbidden") still pass with it (authz config uses `failurePolicy: NoOpinion`, RBAC then refuses). Fine overall; the comment can say so.
- Fix: none required; optionally require `allowed: false` for alice on secrets.

### 9. [nit] `kubernetes-src` branch is a moving ref in `e2e.yml`
- `KUBERNETES_BRANCH: conditional_authz_4` is checked out by name (not a SHA) and the version is faked with `KUBE_GIT_VERSION=v1.35.0-alpha.3.0+conditionalauthz4`.
- Inference: reproducibility and a changed branch can break the job. Owner decision says that branch; consider a SHA pin once the branch settles.

### 10. [nit] `kind-cgroupv1.yaml` is a copy of `kind.yaml`
- Fact: `diff localdev/kind.yaml localdev/kind-cgroupv1.yaml` shows only the header comment and the kubelet and containerd patches. The image name is repeated in three places (kind.yaml, kind-cgroupv1.yaml, Makefile, e2e/run.sh; the Makefile comment says to keep them in sync). Acceptable; one more place to drift.

## Central questions

**Tests non-vacuous? (counts)** Fact, cvc5 1.3.1, `cargo test --locked --all-targets --no-fail-fast` at 8c477e3, 4f94dd8, e6e6145, a85f08b: all exit 0, `src/lib.rs` 16, `src/main.rs` 0, `schema_gen` 0, `authorize_cases` 2 (from 4f94dd8), `http_contract` 4, `symcc_smoke` 1. `make check-test-targets` lists `authorize_cases: 2`, `http_contract: 4`, `symcc_smoke: 1` at the three PR 1 commits. `cargo fmt --check` clean at a85f08b; tree clean after tests.

**Mutants of `src/main.rs` (cargo tests: `authorize_cases`, `http_contract`):**

| Mutant | Caught by |
|---|---|
| `allowed: true` always | `cases_with_the_default_response_type` |
| `allowed: false` always | both `authorize_cases` tests |
| NoOpinion answered as `denied` | default test |
| conditional dropped | both |
| conditional `allowed:true` (cel) | cel test |
| cel ignored / cedar ignored | cel test / default test |
| Deny mapped to `None` | not caught, equivalent: the core never produces Deny (Deny becomes NoOpinion in `authorizer.rs`) |
| conditional with `denied:true` | **not caught** (finding 3) |

Core mutants: a forbid turned into Allow is caught by `test_is_authorized` and the table; `Verb::Any` Deny/Conditional arms not caught (finding 4).

**The 31 live e2e cases against mutants** (fresh cluster each, fact):

| Webhook mutant | Result |
|---|---|
| always-Allow | 19 of 31 fail (all "forbidden" expectations that Cedar denies) |
| always-NoOpinion | 7 fail (the allowed cases); the rest pass because RBAC has no grants |
| always-Deny (NoOpinion -> denied) | **0 fail, 31/31** (finding 1) |
| dead webhook (every /authorize answers an error; failurePolicy Deny) | 31 of 31 fail |
| conditional dropped | 4 fail |
| conditional treated as allowed | 6 fail |

"Forbidden" expectations are meaningful only together with the allowed cases of the same policy set: 403 also results from a dead webhook, NoOpinion + no RBAC, or Deny. None of the cases checks the message (`message_contains` is used by 0 cases), so a forbidden by Cedar cannot be told from a forbidden by failure. The allowed cases (12 of 31) make the suite discriminate, so I judge this acceptable, with finding 1 as the real hole.

**Pending cases honest?** Fact: I removed `status`/`reason` from all 6 in a scratch copy and ran them. 4 fail for the stated reasons (`cond-create-data-key-allowed`, `demo-configmap-owner-label-create-allowed`, `rbac-subresource-token-create-allowed`: 403; `rbac-forbid-beats-rbac-grant`: allowed). 2 pass, which their reasons already say: `cond-forbid-request-body` (every create fails) and `rbac-subresource-other-user-forbidden` (vacuous). The `has(map['key'])` emission is in `src/cedar_authorizer/cel.rs:154` (`has({}[{}])`). Nothing is faked to pass: the pending flag is the only mechanism, and exit code 2 if a live case did not run. The "validated with ValidatingAdmissionPolicy" claim I did not re-run.

**What held / what will hold?** Partly. The table prints live/ignored/vacuous counts and the e2e lists pending cases with reasons, but all 32 table cases are `holds_from 1`, so the table shows nothing yet about what will hold later (finding 5). The pending list in e2e is the visible "will hold".

**e2e on this cgroup v1 host?** Fact: yes. `CLUSTER_NAME=kca-review-pr1 ./e2e/run.sh --repeat 5`: `live 31, run 31, passed 31, failed 0, pending 6, repetitions 5, webhook restarts 3`, cluster up in 33 s. Also a first single run and 6 mutant runs. `stat -fc %T /sys/fs/cgroup` = `tmpfs`. Kept `kind-registry` and `wp-e2e-control-plane` untouched. I did not run `make kind`/`make demo` (they push to the shared `kind-registry` and delete `kubernetes-cedar-authorizer`), so `kind-cgroupv1.yaml` is checked by diff only.

**Smallest diff.** Beyond the plan: e2e cases 37 vs about 25 in the plan (6 of them pending), a `make e2e` target and README paragraph (reasonable). `e2e/.gitignore` needed because the root `.gitignore` ignores `old`. Internal references: findings 5 and 6; none else.

## PR 0 fix diff 4339317..8c477e3 (answers REVIEW_PR0.md)
- cvc5 1.3.1: Dockerfile sha256 for amd64 `1a1cda20...3ed1` and arm64 `fe2b6618...6f2` both match the downloaded release files; `tests/support/cvc5.rs` parsing handles "This is cvc5 version 1.3.1 ..." (fact: tests pass and fail with wrong version by assertion).
- `test_is_authorized` now asserts no errors (`authorizer.rs`): good; non-vacuity argument in the commit message.
- `symcc_smoke.rs` doc and rename; rustfmt of touched files only (`cargo fmt --check` clean).
- `make help` removed, `--image` removed, `kind.yaml` names the image: fine.
- `demo.sh` patterns: see finding 8. `README` mentions cgroup v1 config and jq.

## Workflow files
- `ci.yml` (fact): `actions/checkout@3d3c42e5...` is v7.0.1 (also tag v7); `dtolnay/rust-toolchain@d915a31d...` exists (tag v1 points at it; comment says master, harmless). cvc5 1.3.1 x86_64-static sha256 `1a1cda20...` matches. Runs `make check-test-targets` then `cargo test --locked --all-targets -- --test-threads=1`, then a clean-tree check; matrix `[stable, "1.89"]`. Matches the commands the PR expects. `stable` is a moving toolchain (nit, plan says so).
- `e2e.yml`: kind v0.33.0 exists; commands `make node-image K8S_SRC=kubernetes-src` and `make e2e` match the Makefile. Findings 2 and 9. Inference: `go install` needs Go on the runner (ubuntu-24.04 ships Go); disk on a standard runner for a Kubernetes build is a risk; never run on Actions; cgroup v2 never run (README says so).

## Claims checked and found correct
- Test counts per target and per commit (above); each commit builds and passes with cvc5 1.3.1.
- PR1_REPORT: 31 live / 6 pending / 3 restarts; `--repeat 5` all pass (I reproduced it).
- The old core answers NoOpinion for forbid (`authorizer.rs` `DetailedDecision::Deny => Response::no_opinion`).
- No plan, decision, Lean, Claude/Kiro or scratch-path strings in added lines except those in findings 5-6 (Co-authored-by trailers are intended).
- cgroup v1 settings in `cluster.py` equal the ones in `kind-cgroupv1.yaml`.

## Compared with the author's reports (read after my findings)
- PR1_REPORT says a dead webhook is caught by "the allowed cases and the forbid/RBAC control (`rbac-rbac-grant-alone-allows`)". The control catches nothing the allowed cases do not, and it does not exercise RBAC (finding 1). The author did not mutate the e2e with always-Deny, nor the conditional `denied` field (finding 3), nor `Verb::Any` arms (finding 4).
- The author's mutant list, the `--response-type cedar` run (4 of 14 fail) I did not repeat.
- Counts, pending reasons, cgroup v1 settings and the Dockerfile checksums agree with mine. The report does not mention the docker build context (finding 2).

## Not checked
- `e2e.yml` and `ci.yml` on Actions; cgroup v2; arm64 build; `make kind` / `make demo` (shared registry and cluster name); `--response-type cedar` e2e; the ValidatingAdmissionPolicy `has()` claim; kind v0.29/v0.31; `KUBE_GIT_VERSION` passing through `kind build node-image` in a shallow checkout.

**Actionable findings: 10** (0 blocker, 2 major, 5 minor, 3 nit).
