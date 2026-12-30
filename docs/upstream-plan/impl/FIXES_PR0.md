# Fixes for PR 0 (#17): review `REVIEW_PR0.md`, plus the owner's cvc5 decision

PR 0 tip: `8c477e3` on `upstream-0-working-baseline` (was `4339317`; the fix commits sit on top of it, nothing was rewritten, so a plain push was enough).

| Finding | Commit | What |
|---|---|---|
| Owner: cvc5 1.3.1 for PR 0 to PR 2 | `33b0a11` | `Dockerfile` (`CVC5_VERSION=1.3.1`, sha256 of both zips, downloaded and checked: x86_64 `1a1cda20…3ed1`, arm64 `fe2b6618…f6f2`), `tests/support/cvc5.rs` (required 1.3.1; reads both `--version` formats, "This is cvc5 version 1.3.1 [..]" and "cvc5 1.4.1 [..]"), README. `ci.yml`: see below. |
| Owner: error must not count as NoOpinion | `d02610a` | `test_is_authorized` asserts `resp.errors.is_empty()`. Non-vacuous: with cvc5 1.4.1 it fails with `DecodeModel(UnknownLiteral(Symbol("R1")))`; with 1.3.1 it passes. |
| F1 (ci.yml not on the branch) | PR description | PR #17 says CI waits on the owner's `workflows` permission. The workflow, now with cvc5 1.3.1, is at `impl/workflows/upstream-0-working-baseline/.github/workflows/ci.yml` (local side branch `upstream-0-with-ci`). |
| F2 (flow not observed) | `8c477e3` + log | I ran `make node-image kind demo K8S_SRC=… KIND_CONFIG=localdev/kind-cgroupv1.yaml` once on this cgroup v1 host: all 5 checks passed on the `conditional_authz_4` node image (log: `impl/PR0_make_node_image_kind_demo.log`). The repo's `localdev/kind.yaml` is for cgroup v2; `localdev/kind-cgroupv1.yaml` (new) adds `failCgroupV1: false`, `cgroupDriver: cgroupfs` and containerd `SystemdCgroup = false`. Before running I checked `docker ps`: the other containers were `kind-registry` and `kca-e2e-control-plane` (mine) and `wp-e2e-control-plane` (not touched). Not observed: a cgroup v2 host. |
| F3 (rustfmt) | `168d1b6` | `rustfmt` on the six files with new code that rustfmt wanted changed (`src/schema/{connect,customverbs,discovery,impersonate,openapi}.rs`, `src/util.rs`); `tests/support/cvc5.rs` was formatted in `33b0a11`, `tests/symcc_smoke.rs` in `4cda4ab`. `cargo fmt -- --check` reports 0 diffs for the whole tree. |
| F4 (module doc) | `4cda4ab` | `tests/symcc_smoke.rs` doc: smoke test of cvc5 + `cedar-policy-symcc` with the repo fixtures, runs no code of this crate. |
| F5 (extras) | `8c477e3` | `help` target dropped; `--image` dropped from `kind create` (`localdev/kind.yaml` names the image, the Makefile comment says to keep `NODE_IMAGE` in sync); `jq` documented (README and Makefile comment). Fixture move left as is. |
| F6 (demo assertions) | `8c477e3` | `localdev/demo.sh` takes an output pattern: command 1 needs `allowed:`, commands 2 and 4 need `forbidden`. Seen passing in the flow run. |
| Nit 7: `third_only` rename | `4cda4ab` | `second_only`, `second_wt`. |
| Nit 7: double blank line | `8c477e3` | `.gitignore`. |
| Nit 7: `.SHELLFLAGS` on make 3.81 | not done | macOS make 3.81 ignores `.SHELLFLAGS`; the plan does not name macOS for the tests. Left; the Makefile targets that need `-e` and `pipefail` are `check-test-targets` (CI runs on Linux). |
| Nit 7: demo.sh vs README drift | not done | One-line README note not added; the README text says `make demo` runs the commands below. |
| Nit 7: Dockerfile mutable tags, root, no dependency layer | not done | Plan 5.1 assigns digest pins and uid 65532 to PR 7. |
| Findings 8, 9 | no action | As the review says. |

## Checks on the new tip (cvc5 1.3.1 first on `PATH`)

- Per commit, `git rebase -x 'cargo test --locked --all-targets --no-fail-fast' 4339317`: each of the 5 fix commits passes: lib 16, bins 0 and 0, `symcc_smoke` 1 (17 in all).
- cvc5 off `PATH`: exactly 2 failures, `test_is_authorized` and `test_symcc`, "cvc5 not found: put it on PATH or set CVC5 (…); version 1.3.1 is required".
- cvc5 1.4.1 on `PATH`: the same 2 fail with "cvc5 1.3.1 is required, but `cvc5 --version` printed `cvc5 1.4.1 [git 2b2e844 on branch HEAD]`".
- Swap mutant in `test_symcc` on 1.3.1: killed (`tests/symcc_smoke.rs:58`).
- The 2 table cases that gave HTTP 500 on 1.4.1 answer on 1.3.1 (checked in PR 1's table, see `PR1_REPORT.md`).

## Workflow copies

`impl/workflows/upstream-0-working-baseline/.github/workflows/ci.yml` (cvc5 1.3.1, sha256 `1a1cda20…3ed1`). The owner pushes it as the last commit of PR 0. The local side branch `upstream-0-with-ci` is re-cut from the new tip when PR 1 is restacked.
