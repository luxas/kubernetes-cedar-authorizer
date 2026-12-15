# PR 0 report: `upstream-0-working-baseline`

Date 2026-12-15. Base: fork `main` = `0543dde` (the owner synced it; no `upstream-main` branch was made, per the steering message).

## Branches and PRs

| Branch | Head | PR |
|---|---|---|
| `upstream-plan-files` | `f4a2112` | [#16](https://github.com/luxas/kubernetes-cedar-authorizer/pull/16), draft, base `main`, "not for merge" |
| `upstream-0-working-baseline` | `4339317` | [#17](https://github.com/luxas/kubernetes-cedar-authorizer/pull/17), draft, base `main` |
| `upstream-0-with-ci` (local only, in `/local/home/luxask/code/wt/kca-upstream`) | `0b3820d` | not pushed: GitHub rejects it, see below |

Worktrees: `/local/home/luxask/code/wt/kca-upstream` (PR 0), `/local/home/luxask/code/wt/kca-upstream-plan` (plan files, under `docs/upstream-plan/`). The shared checkout's `git remote -v` is unchanged (fetch ssh, push https). Fork `main` was not pushed to.

## Commits on PR 0 (all with the Co-authored-by trailer)

1. `330195f` Golden-file tests write only with `UPDATE_GOLDEN=1` (all 7 writers; `assert_golden` in `src/util.rs`)
2. `6fcde7b` `test_symcc` asserts on the solver answers; `require_cvc5()` (`tests/support/cvc5.rs`, shared with the unit test through `#[path]`)
3. `e859d9a` `rust-version = "1.89"`
4. `9a2f1d6` Dockerfile (cvc5 1.4.1 per `TARGETARCH` with sha256, glibc fix) and `.dockerignore`
5. `4339317` Makefile, `localdev/demo.sh`, `localdev/kind.yaml`, README
6. `0b3820d` (local only) `.github/workflows/ci.yml`

## Tests (cvc5 1.4.1 at `/home/linuxbrew/.linuxbrew/bin/cvc5`, tip `4339317`)

`cargo test --locked --all-targets`, tests run per target:
- `src/lib.rs` unit tests: 16 passed
- `src/main.rs`: 0 tests (bin, exempt)
- `src/bin/schema_gen.rs`: 0 tests (bin, exempt)
- `tests/symcc_smoke.rs`: 1 passed (`test_symcc`)

Total 17, same names as on `0543dde` (`test_symcc` moved from the lib to `symcc_smoke`). Same counts on rustc 1.89.0 (`cargo +1.89.0 test --locked --all-targets`, separate target dir, removed afterwards). `make check-test-targets` prints `kubernetes_cedar_authorizer: 16 tests`, `symcc_smoke: 1 tests`. Tree clean after the run (`git status` shows nothing). Each Rust-code commit builds and passes; I ran the full suite at `6fcde7b` and `4339317`, not with `git rebase -x` on every commit.

## Checks

- **cvc5 off PATH** (`--no-fail-fast`): exactly 2 failures, `test_is_authorized` and `symcc_smoke::test_symcc`, message "cvc5 not found: put it on PATH or set CVC5 (tried `cvc5`: No such file or directory (os error 2)); version 1.4.1 is required".
- **Wrong version** (`CVC5=<script printing "cvc5 1.3.1">`): `test_symcc` fails with "cvc5 1.4.1 is required, but ... printed `cvc5 1.3.1 [git x]`".
- **Mutants of `test_symcc`**
  - On `0543dde`, swapping the two policy sets in the old test: **passes** (`test_symcc ... ok`). This confirms the plan's measurement.
  - New test, `check_implies(object_selected, is_authorized)` swapped to the other direction in (a): **fails** at the Authorizer assertion (left Deny, right Allow).
  - New test, wrong set in (c) (full set implies its second permit): **fails** ("the second permit must imply the whole is_authorized set").
- **Golden guard**: appending a line to `core.cedarschema` makes `test_core_schema` fail with "golden file ... is out of date; run the test with UPDATE_GOLDEN=1" and the file is not rewritten. With `UPDATE_GOLDEN=1` it is regenerated. A clean run leaves the tree clean. The openapi golden test used to pass after silently rewriting its file; it now asserts.
- **`check-test-targets`**: run, passes. I did not run a mutant with an empty target.

## make / localdev flow: what ran

- `make check-test-targets`: ran, OK.
- `make image-build`: ran (registry container, `docker build`, push to `localhost:5002`). The first version crash-looped in the cluster (glibc, below); the fixed image runs, `cvc5 --version` inside it prints 1.4.1, and the webhook pod became Ready in kind. Build time about 2 minutes.
- `make certs`: first failed on this host (OpenSSL 1.0.2k has no `-addext`); fixed with an inline config, certificate has the 3 SANs.
- `make node-image K8S_SRC=...`: ran against a fresh shallow clone of `luxas/kubernetes` `conditional_authz_4` (38ee806), with `KUBE_GIT_VERSION` set because the clone has no tags. Built `kindest/node:luxas_conditional_authz_4_latest` with kind v0.33.0. I removed the image and the clone afterwards.
- `make kind` with that image: **failed**. The host is cgroup v1; the kubelet refuses cgroup v1, and with `failCgroupV1: false` it fails at ContainerManager (`kubelet-kubepods.slice` missing). kind v0.29.0 vs v0.31.0 was therefore not compared.
- `make kind` mechanics, with the **v1.38.0-rc.0** node image `kindest/node:v1.38.0-rc.0-conditional-authorization`, a scratch kind config without the two removed feature gates and with `failCgroupV1: false` (kept out of the repo): registry, cluster creation, kubeadm kubeconfig, RBAC, registry config on the node, and the static pod all worked, and the webhook pod was Ready and received SubjectAccessReviews. `make kind` itself stopped at its wait step the first time (old image); I then copied the with-webhook config by hand.
- `make demo` on rc.0: ran, 3 of 5 checks passed and 2 failed (`alice can create a basic-auth secret`, and the list with the selector), as expected: that API server speaks the v1.38 wire and the old binary does not. Calls took 4 to 32 s. **The demo outcomes on `conditional_authz_4` were not observed.** `make local-docker`: not run.
- Not run: GitHub Actions (CI could not be pushed), cgroup v2 host, arm64 image build (the arm64 sha256 was computed from a download, HTTP 200).

## Deviations from the plan

1. **Runtime image.** Plan 5.1: "runtime image as on main". Main's AL2023 runtime has glibc 2.34 and a binary from `rust:1.89-slim` (trixie, 2.41) needs 2.38/2.39, so the static pod crash-looped. Builder is now `rust:1.89-slim-bookworm`, runtime `gcr.io/distroless/cc-debian12`, both glibc 2.36. A stale `target/` cache mount also kept the old link (cargo does not track the glibc), so there is no cache mount for `target/`.
2. **`ci.yml` is not on the pushed branch.** luxas-bot has no `workflows` permission ("refusing to allow a GitHub App to create or update workflow ... without `workflows` permission"). This is an owner decision: grant `workflows: write` to the App, or push `0b3820d` yourself. I did not push around it. The workflow is complete: matrix `[stable, 1.89]`, cvc5 1.4.1 with sha256, `make check-test-targets`, `cargo test --locked --all-targets -- --test-threads=1`, a dirty-tree check, actions pinned by sha (`actions/checkout` v7.0.1, `dtolnay/rust-toolchain` at `d915a31`). Not run on Actions.
3. **Check for per-target test counts** is a Makefile target (`check-test-targets`) that CI calls, instead of inline CI shell. Doc tests are not run (`--all-targets` excludes them).
4. **`demo`** is `localdev/demo.sh`, called by `make demo`. Expected outcomes are the ones the README comment lines state (commands 2 and 4 fail, 3 and 5 succeed; 1 only needs an answer; 5 also needs `basic-secret` in the output). They were not confirmed on `conditional_authz_4`.
5. `KIND_CONFIG` and `NODE_IMAGE` can be overridden in the Makefile (used for the rc.0 run).
6. Plan 6.1 item 2 says "the third permit": `is_authorized.cedar` has two policies, so the positive control uses `policy1` (the second, `env == "test"`).
7. `docker exec -it` became `-i`; `registry` no longer passes `--pull always`.
8. The Docker `.dockerignore` is `**/target` and `.git`, as planned. `make reviewable` still runs `cargo fmt` as before; I did not check whether the tree is fmt-clean.

## Follow-ups added to `FOLLOWUPS.md`

Items 18 to 23 (workflows permission; cgroup v1 host; node-image needs tags; demo timing; runtime image change; fmt not checked). Copied to `docs/upstream-plan/FOLLOWUPS.md` on `upstream-plan-files`.

## Scrub gate (plan 7.2)

Ran the plan 7.2 regex over the added lines of `0543dde..4339317` (and the CI commit), excluding `Cargo.lock`: 0 matches.

## Not run or not checked

`make kind demo` on `conditional_authz_4`; GitHub Actions; cgroup v2; arm64 image; `make local-docker`; kind v0.29.0 or v0.31.0; mutant for `check-test-targets`; licence and CLA.
