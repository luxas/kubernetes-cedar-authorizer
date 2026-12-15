# Fixes for PR 1 (#18): review `REVIEW_PR1.md`

PR 1 tip: `fb9b4ec` on `upstream-1-tests-e2e` (was `a85f08b`; two new commits on top, a normal push). PR 2 and PR 3 were restacked onto it as pure rebases, without conflicts. `git range-diff` shows every commit as `=` (same patch):
- PR 2 `upstream-2-layout`: `017a4b4`, `b7fd424`, `4b9a083`, `916956f`, `3f7a476` (were `d341b16`, `2ffcdd0`, `33c9ea3`, `a82c896`, `ddc3347`).
- PR 3 `upstream-3-core`: `c5b2aa5`, `081c4fc` (were `823a749`, `e990bb4`; reviewed as `cdc5b41`, same content).

| Commit | What |
|---|---|
| `ad7d2ba` | Table: check the top level of a conditional answer, add a "*" Deny case (findings 3, 4, 5) |
| `fb9b4ec` | e2e: a control case that reaches RBAC, keep the Kubernetes checkout out of the image build (findings 1, 2, 6, 8) |

| Finding | Commit or place | Evidence |
|---|---|---|
| **1** (major) control case never reaches RBAC | `fb9b4ec` | `rbac-rbac-grant-alone-allows` uses the user `e2e-granted`, which no policy matches; the title says that the webhook abstains and the RBAC grant allows. Baseline e2e on `fb9b4ec`: `summary: live 31, run 31, passed 31, failed 0, pending 6`. The review's always-deny mutant (`Decision::NoOpinion => Some(true)` in `main.rs`), rbac set: `live 10, passed 9, failed 1`, and the failed case is `rbac-rbac-grant-alone-allows` ("User \"e2e-granted\" cannot get resource"). Before, the same mutant passed 31/31. Log: `impl/PR1_fix_e2e.log`. The PR1_REPORT claim that this case catches a dead webhook is corrected below. |
| **2** (major) Kubernetes checkout in the Docker context | `fb9b4ec` | `.dockerignore` adds `kubernetes-src` (the checkout path of `e2e.yml`) and `e2e/.work`. Not run on Actions. |
| **3** conditional answer with `denied: true` not seen | `ad7d2ba` | `run_rows` asserts top-level `allowed` false and `denied` unset for a conditional answer. The mutant `Decision::Conditional(_, _) => Some(true)` in `main.rs` now fails both `authorize_cases` tests. |
| **4** `Verb::Any` arms not killed | `ad7d2ba` | New case `admin-cannot-do-anything-in-the-supersecret-namespace` (admin, verb `*`, namespace `supersecret`, expected `no_opinion`). The mutant `continue;` in the Deny arm of the `*` loop now fails `cases_with_the_default_response_type` ("expected no_opinion, got allow"). The Conditional arm stays uncovered: the fixture policies have no request that is conditional for one action under `*`. The test header says so. |
| **5** unused `holds_from` / `vacuous_until` | `ad7d2ba` | Dropped: the two fields, `STACK_PR` and the counts are gone; the test prints `cases run: 33` and asserts 33. Why this and not "use them now": at this PR every one of the 33 cases holds, so the fields could only say `holds_from 1` everywhere; that shows nothing about what will hold, and costs a field per case plus the stack vocabulary the review flagged (finding 6). What will hold is shown where it exists today, by the 6 pending e2e cases, each with its reason. PR 5, where table cases first stop holding (reads and the other verbs answered NoOpinion), adds a status per case with the PR it holds from; that diff is smaller there than carrying unused fields through PR 1 to PR 4. |
| **6** internal wording | `fb9b4ec`, `ad7d2ba` | `e2e/README.md`: "a known limit of this version of the code". "stack PR" is gone with finding 5. |
| **7** tests bind on all interfaces | not done, with reason | The test cannot choose the address: the binary hard-codes `0.0.0.0:$PORT` (`src/main.rs`, `SocketAddr::from(([0, 0, 0, 0], port))`), and PR 1 changes no product code. The tests talk to `127.0.0.1` only, the key is a throwaway made per server, and the policies are fixtures; the header of `tests/support/server.rs` says the bind is on all interfaces. PR 7 adds `LISTEN_ADDR` (default `127.0.0.1:8443`); `tests/support/server.rs` then sets `LISTEN_ADDR=127.0.0.1:<port>`. Added to the plan's PR 7 list. |
| **8** demo command 1 pattern | `fb9b4ec` | Comment only: `localdev/demo.sh` says that `allowed:` is in every answer, so command 1 passes with a dead webhook, and that commands 3 and 5 catch that. (A PR 0 file, changed in the PR 1 fix to keep PR 0 as accepted.) |
| **9** moving ref in `e2e.yml` | workflow copies | `KUBERNETES_COMMIT: 38ee806023318d3e19bd8cb255116f663125eb52` (the branch head the e2e ran against) is checked out instead of the branch name; the branch name stays as a label. Updated in `impl/workflows/{upstream-1-tests-e2e,upstream-2-layout,upstream-3-core}/.github/workflows/e2e.yml`. |
| 10 (nit) `kind-cgroupv1.yaml` copy | not done (my call) | A kind config cannot include another, and generating it in the Makefile would hide the cgroup v1 settings from the README reader. The two files differ only in the header and the two cgroup patches; the image name's places are named in the Makefile comment. |

## PR1_REPORT correction

PR1_REPORT said a dead webhook is caught by "the allowed cases and the forbid/RBAC control". The control did not reach RBAC (finding 1). Now: the allowed cases catch a dead webhook, and `rbac-rbac-grant-alone-allows` catches a webhook that denies where it should abstain.

## Workflow files that changed

Only `e2e.yml`, in the copies for `upstream-1-tests-e2e`, `upstream-2-layout` and `upstream-3-core` (finding 9: `KUBERNETES_COMMIT` pin). `ci.yml` is unchanged in all branches. Finding 2 needs no workflow change: `e2e/run.sh` and `make image-build` build with the repository root as context, which `.dockerignore` now covers.

## Checks

- PR 1 `ad7d2ba` and `fb9b4ec`: `cargo test --locked --all-targets` 23 passed, 0 failed at both (cvc5 1.3.1); `make check-test-targets` exit 0; `cargo fmt -- --check` clean.
- Restacked PR 2 and PR 3, each commit: see "Per-commit run" below.
- Scrub gate (`impl/tools/scrub_gate.sh`, widened): PR 1 0 hits, PR 2 0 hits, PR 3 the 2 allowed `R1` hits.

## Per-commit run of the restacked PR 2 and PR 3

`cargo test --workspace --locked --all-targets --no-fail-fast` and `make check-test-targets` at each commit (cvc5 1.3.1):

| Commit | Passed | Failed | Ignored | check-test-targets |
|---|---|---|---|---|
| `017a4b4` (PR 2) | 23 | 0 | 0 | exit 0 |
| `b7fd424` | 39 | 0 | 0 | exit 0 |
| `4b9a083` | 39 | 0 | 18 | exit 0 |
| `916956f` | 39 | 0 | 18 | exit 0 |
| `3f7a476` | 39 | 0 | 18 | exit 0 |
| `c5b2aa5` (PR 3) | 74 | 0 | 18 | exit 0 |
| `081c4fc` | 77 | 0 | 18 | exit 0 |

Before pushing the restacked branches I checked that neither PR's head became an ancestor of its new base. Both were force-pushed with lease. Live heads: #18 `fb9b4ec`, #19 `3f7a476`, #20 `081c4fc`. PR #18's text says 33 cases, the `*` case, the RBAC-fallthrough case, `.dockerignore` and the commit-pinned workflow.

## On the restacked PR 2 tip `3f7a476`

- e2e: `summary: live 31, run 31, passed 31, failed 0, pending 6, repetitions 1, webhook restarts 3` (log `impl/PR2_restacked_e2e_run.log`).
- Widened scrub gate (`impl/tools/scrub_gate.sh`, added lines per branch): PR 0 0 hits, PR 1 0 hits, PR 2 0 hits, PR 3 2 hits (the cvc5 datatype name `R1` in the doc of `model_decoding.rs`, allowed by the eye check).
- PR 3 content did not change: both commits are `=` in `git range-diff`.
