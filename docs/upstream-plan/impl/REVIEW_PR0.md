# Blind review: PR 0 (#17, `upstream-0-working-baseline`, head 4339317, base 0543dde)

Reviewer: blind, report only. Date 2026-12-15. Scratch clone of the PR (HTTPS), removed at the end. Host: Docker 25.0.18, cgroup v1, kind v0.33.0, rustc 1.99 stable and 1.89.0, cvc5 1.4.1 at `/home/linuxbrew/.linuxbrew/bin/cvc5`, GNU make 3.82, OpenSSL 1.0.2k.
"fact" = I ran or read it. "inference" = not run.

## Findings

### 1. major: `ci.yml` is not on the PR branch (plan 6.1 item 5, owner requirement "CI")
- Fact: `git ls-files` at 4339317 has no `.github/`. The workflow exists only as local commit 0b3820d on `upstream-0-with-ci`.
- The PR as pushed therefore has no CI, no `[stable, 1.89]` matrix and no cvc5 install step. The PR text and commit 4339317 do not say so.
- Fix: the owner pushes 0b3820d (or the App gets `workflows: write`), then 0b3820d joins the stack as the last PR 0 commit. Until then say so in the PR description. See finding 8 for what I found about the workflow itself (it looks correct).

### 2. major (unverified, not a code defect): the user flow `make kind && make demo` on `conditional_authz_4` was never observed
- Fact: I did not run it either. The host is cgroup v1 and `make kind` would run `kind delete cluster --name kubernetes-cedar-authorizer`, and a cluster of that name (the author's rc.0 one) was running (`docker ps`), so I did not touch it. I also left the `kind-registry` container alone: `make registry` runs `docker rm -f kind-registry` when it is not running.
- Not observed on `conditional_authz_4`: `kind.yaml` with the `_4_` image (`localdev/kind.yaml:11`), the demo's expected outcomes (`localdev/demo.sh:34-62`), and the 3 s webhook timeout against commands 4 and 5.
- The README (`## Quickstart`) states the flow as working, and `kind.yaml:1` says "Used with kind v0.33.0".
- Fix: before the draft is marked ready, run `make node-image kind demo` once on a cgroup v2 host (or CI VM) and paste the output into the PR. Otherwise soften the README line.

### 3. minor: new code is not rustfmt-clean, and `make reviewable` runs `cargo fmt`
- Fact: `cargo fmt --check` at the tip reports diffs in `tests/support/cvc5.rs:16`, `src/util.rs:53`, `src/schema/connect.rs:406`, `customverbs.rs:63`, `discovery.rs:298`, `impersonate.rs:118`, `openapi.rs:672`. At base 0543dde only `symcc.rs` (2 hunks) and `openapi.rs` had diffs. The PR fixed `symcc.rs` by deleting the old test and added the rest.
- Effect: a contributor's first `make reviewable` dirties the tree. The author's report says fmt was not checked.
- Fix: run `rustfmt` on the touched files only (the `assert_golden(...)` one-liners over 100 columns, the long `panic!` in `cvc5.rs`, the long `unwrap_or_else` in `util.rs`). Do not reformat the rest of the tree (keep the diff small).

### 4. minor: `symcc_smoke::test_symcc` exercises no code of this crate
- Fact: `tests/symcc_smoke.rs` imports only `cedar_policy` and `cedar_policy_symcc`. No production mutation can fail it. It checks the solver, the fixtures and `require_cvc5`.
- The repo's own solver path is covered by `test_is_authorized` instead. I flipped the `Some(counterexample) => false / None => true` arms in `src/cedar_authorizer/symcc.rs:166-173` and `test_is_authorized` failed, so that path is not uncovered.
- This matches the plan (a smoke test), but "tests something real" is true only for the dependency. Fix: say so in the module doc comment of `tests/symcc_smoke.rs` ("smoke test of cvc5 + cedar-policy-symcc with the repo fixtures"), or drive `LocalSolverFactory` from the test. Neither is needed to merge PR 0.

### 5. minor: extras beyond plan 6.1, against "smallest possible diff"
All are small, and the author listed 3, 5 and 7 as deviations. Candidates to drop or to confirm:
- `help` target (`Makefile:20-26`): not in the plan, not needed.
- `KIND_CONFIG` and `NODE_IMAGE` overrides (`Makefile:13,15,67`): the author used them for a scratch rc.0 run. `NODE_IMAGE` now duplicates the image named in `localdev/kind.yaml:11`, and `kind create cluster --image` overrides the config's image (inference from kind's flag semantics). Two sources of truth. Keep one: either drop `--image`, or drop the `image:` line from `kind.yaml`.
- `check-test-targets` is a Makefile target (plan said an inline CI step). It works (finding 8) but needs `jq`, which no doc mentions.
- Moving `simple.cedarschema`, `object_selected.cedar` and `is_authorized.cedar` to `tests/data/symcc/` and `#[path]` in `src/lib.rs:6-8`. `src/cedar_authorizer/testfiles/simple.cedar` stays behind, so the fixtures of `test_is_authorized` are now split over two directories (`src/cedar_authorizer/authorizer.rs:780-783` includes `../../tests/data/symcc/simple.cedarschema`). Alternative with fewer renames: leave the files and `include_str!("../src/cedar_authorizer/testfiles/...")` from the integration test. The `#[path]` sharing of `require_cvc5` is still needed.

### 6. minor: demo assertions 1, 2 and 4 cannot tell a working webhook from a dead one
- Fact (read): `localdev/apiserver-authz-config-with-webhook.yaml` has `failurePolicy: NoOpinion`, then RBAC. With no webhook alice is also denied, so commands 2 and 4 ("fail") pass with the webhook down, and command 1 asserts only an exit code. A dead webhook is caught only by 3 and 5. Over-permissive behaviour is caught by 2 and 4. This is acceptable but weaker than "asserted outcomes".
- Fix (optional): in 1 assert `allowed:` appears in the output; in 2 and 4 require `forbidden` in the output.

### 7. nit: small items
- `Makefile:2` `.SHELLFLAGS` is ignored by GNU make 3.81 (macOS default). The README targets macOS/Homebrew. There `set -e` and `pipefail` do not apply, so `check-test-targets` would pass when `cargo test --no-run` fails to compile (inference; on 3.82 a compile error fails the target, which I ran).
- `tests/symcc_smoke.rs:32-47`: variable `third_only`/`third_wt` holds the second policy (`policy1`) and the comment says "second". Rename to `second_only`. The control passes with `policy0` as well (mutant survives, expected: any member implies the union), so which policy is picked is not pinned.
- `.gitignore:4-5`: removing the `symcc_result.json` line left two consecutive blank lines.
- `localdev/demo.sh` repeats the README's commands, so the two can drift. The plan said the README mirrors the flow. A one-line README note is enough.
- Dockerfile (`Dockerfile:4,38`): base images are mutable tags, and `gcr.io/distroless/cc-debian12` means `:latest`. The runtime runs as root (`Config.User` empty). The plan assigns digest pins and uid 65532 to PR 7, so this is on schedule. No dependency layer: every `src/` change recompiles all crates (the registry cache mount saves only the download). The comment in the file explains why `target/` is not cached; acceptable.
- `README.md` kubectl version line removed; no problem.

### 8. nit: CI workflow 0b3820d (read-only review, not run on Actions)
- Fact: `actions/checkout@3d3c42e5…` is tag v7.0.1 (GitHub API: `refs/tags/v7.0.1` -> 3d3c42e5…, latest release v7.0.1). `dtolnay/rust-toolchain@d915a31d…` is `HEAD` of its default branch (`git ls-remote`). Both pinned by SHA. The cvc5 sha256 matches the real zip (I downloaded it).
- I ran the workflow's own commands on this host: `make check-test-targets`, `cargo test --locked --all-targets -- --test-threads=1` (stable: 16 + 1 tests) and the clean-tree test (clean). On 1.89.0: 16 + 1. So I expect it green on `ubuntu-24.04` (needs `jq`, `unzip`, `curl`, all preinstalled there). Inference: Actions not run, so the `$GITHUB_PATH` step and the toolchain action are untested.
- The matrix label `"1.89"` is fine. No `concurrency`, no `cargo fmt --check` step (see finding 3: it would fail today).

### 9. nit: `cargo test --all-targets` does not run doc tests
There are none, and the plan names them as exempt. No action.

Actionable findings: 6 (findings 1 to 6). Findings 7 to 9 are nits for the author's discretion.

## Claims I checked and found correct

Plan 6.1 conformance (fact, read the diff, `git diff --stat`: 24 files, +354/-245):
- All 7 golden writers go through `assert_golden` (`grep` finds 7 call sites plus the definition); `UPDATE_GOLDEN=1` is the only writer. `grep` finds no other `File::create`/`fs::write` in `src/` or `tests/`.
- `test_symcc` -> `tests/symcc_smoke.rs` with assertions (a) `Some(cx)`, (b) `Authorizer`: object_selected Allow, is_authorized Deny, (c) positive control plus `check_implies`, (d) swapped direction with swapped effects. It writes no file; `.gitignore` entry for `symcc_result.json` removed.
- `require_cvc5()` in `tests/support/cvc5.rs`, called from `test_is_authorized` and `test_symcc`.
- `rust-version = "1.89"`, Dockerfile on 1.89, `.dockerignore` (`**/target`, `.git`), `SHELL := /bin/bash`, `docker exec -i`, `node-image`, fixes to `kind`/`image-build`/`certs`/`local-docker`, `demo`, `reviewable`, `kind.yaml` on the `_4_` image.
- Plan 7.2 scrub regex over the added lines of `0543dde..4339317` (excluding `Cargo.lock`): 0 matches. No file with claude/agent/plan/kiro in its name was added. The commit trailer `Co-authored-by: Claude <noreply@anthropic.com>` is on all 5 commits (that is the owner's rule, not material in files).

Tests (fact):
- `cargo test --locked --all-targets` at 4339317, cvc5 1.4.1: `src/lib.rs` 16 passed; `src/main.rs` 0; `src/bin/schema_gen.rs` 0; `tests/symcc_smoke.rs` 1 passed. Total 17 = base's 17. Tree clean afterwards. Same counts on rustc 1.89.0 and with `--test-threads=1`.
- cvc5 off PATH, `--no-fail-fast`: exactly 2 failures, `test_is_authorized` and `symcc_smoke::test_symcc`, both with "cvc5 not found: put it on PATH or set CVC5 (tried `cvc5`: No such file or directory (os error 2)); version 1.4.1 is required". Without `--no-fail-fast` cargo stops after the lib target, so `symcc_smoke` is not reached; use `--no-fail-fast` to see both.
- Wrong version (`CVC5=<script printing "cvc5 1.3.1">`): fails with "cvc5 1.4.1 is required, but … printed `cvc5 1.3.1 [git x]`".
- Golden: appending a line to `src/schema/testfiles/core.cedarschema` made `test_core_schema` fail ("golden file … is out of date; run the test with UPDATE_GOLDEN=1"), the tree showed only my own edit; `UPDATE_GOLDEN=1` restored the committed content (tree clean).
- Mutations (deterministic, each in my scratch clone, reverted after): 
  - swap the two sets in (a): killed (`tests/symcc_smoke.rs:56`);
  - swap the sets in (d): killed (`:79`);
  - positive control with `object_selected` instead of the second policy, in `check_implies_with_counterexample` and in `check_implies`: killed (`:60`, `:68`);
  - expected Allow -> Deny in (b), first Deny -> Allow, `is_authorized` replaced by `object_selected` in the Deny check: killed (`:56`, `:57`);
  - control uses `policy0` instead of `policy1`: survives (expected, finding 7);
  - production: `symcc.rs` counterexample arms flipped: killed by `test_is_authorized`; `authorizer.rs` Allow -> no_opinion: killed by `test_is_authorized` (`authorizer.rs:1129`); `schema/core.rs` `RESOURCE_ACTION_ANY` branch forced: killed by `test_core_schema` golden;
  - `check-test-targets`: removing `#[tokio::test]` gives "symcc_smoke: 0 tests … lists no tests", exit 1; a compile error also exits non-zero.
- Per commit: `git rebase -x 'cargo test --locked --all-targets --no-fail-fast'` over all 5 commits: each passes (17 tests at 330195f; 16 + 1 for the others, and `make`/Docker commits do not change Rust). In that run `src/cedar_authorizer/testfiles/symcc_result.json` appeared as untracked from 6fcde7b on. This is the file my own run at 330195f (old test) wrote into the reused work tree, not a defect: a fresh tip run left the tree clean.

Image, Make, README (fact):
- `docker build` (cached) and `docker build --no-cache` both succeed from a clean clone. The image runs the binary under distroless (it starts and fails only for the missing TLS file), `cvc5 --version` inside the image prints 1.4.1, image size 78.6 MB.
- cvc5 checksums: I downloaded both zips; `sha256sum` of `cvc5-Linux-x86_64-static.zip` = `2f8efe58…02a1` and `cvc5-Linux-arm64-static.zip` = `0939d2c4…bc82`, equal to `CVC5_SHA256_AMD64` and `CVC5_SHA256_ARM64` in the Dockerfile and to the CI value. An unsupported `TARGETARCH` aborts with a message. The glibc argument is right: both stages are bookworm (2.36).
- `make certs` works with OpenSSL 1.0.2k: CN and the three SANs (`localhost`, `kubernetes-cedar-authorizer`, `127.0.0.1`), 365 days. `make node-image K8S_SRC=/nonexistent` fails with the intended message. `make -n kind` expands as intended; the pod name `kubernetes-cedar-authorizer-kubernetes-cedar-authorizer-control-plane` (`WEBHOOK_POD`) is the real static-pod name (seen in the author's cluster with `kubectl get pods`, read only).
- README `## Quickstart` and `## Running the tests` match the Makefile targets; no stale references to the removed files, `conditional_authz_2` or cvc5 1.3.1 remain in text files.
- No compiler warnings at base or tip.
- Author report claims (read at the end): test counts, cvc5-off result, golden guard, mutants, `check-test-targets`, scrub (0 matches), the "ci.yml not pushed" reason, and the per-commit statement (the author ran 2 commits, I ran all 5, all pass) are consistent with what I measured. The report's own gaps (fmt, `conditional_authz_4` demo) are findings 3 and 2.

## Not checked

- `make kind` / `make demo` / `make local-docker` end to end on `conditional_authz_4` (cgroup v1, and an author cluster and registry with the same fixed names were live). `make node-image` against a real checkout; kind v0.29.0/v0.31.0 comparison.
- GitHub Actions execution; cgroup v2; arm64 image build (only its checksum); `docker buildx` multi-platform.
- Rust below 1.89 (whether 1.89 is the real floor); `cargo deny`, clippy on the old code, licence/CLA.
- Whether the 3 s webhook timeout holds for commands 4 and 5 (plan FOLLOWUPS 3).
- The PR description and review comments on GitHub (not read).

Actionable findings: 6
