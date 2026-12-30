# PR 6 report: `upstream-6-remove-legacy-and-schema`

- **PR:** #24 (draft), https://github.com/luxas/kubernetes-cedar-authorizer/pull/24
- **Base:** `upstream-5-switch` at `9c3febe` (#23). **Head:** `955e1c4`.
- **Worktree:** `/local/home/luxask/code/wt/kca-upstream-6`.

## 1. Commits

| Commit | Title | `cargo test --workspace --locked --all-targets` | cvc5 |
|---|---|---|---|
| `d5fc5f9` | Delete the old authorization code and the dead CEL translation | 150 / 0 / 0, 0 warnings | 1.3.1 |
| `3aa2a9a` | Move kca-schema and the remaining Cedar users onto the pinned Cedar | 150 / 0 / 0, 0 warnings | 1.3.1 |
| `955e1c4` | Move cvc5 to 1.4.1 | 150 / 0 / 0, 0 warnings (stable and 1.89) | 1.4.1 |

The three numbers are passed / failed / ignored. 150 is #23's 158 minus the 8 in-file tests of the deleted code. `3aa2a9a` was tested before a comment-only fixup (the rewrap of the `model_decoding.rs` doc comment), which was folded into it.

Per target at the head (cvc5 1.4.1):

| Target | Passed |
|---|---|
| kca-core unit | 39 |
| `differential` | 1 |
| `extra_closed_record` | 1 |
| `fail_closed` | 16 |
| `kubernetes_builder` | 6 |
| `kubernetes_builder_absent_attributes` | 3 |
| `kubernetes_builder_details` | 19 |
| `kubernetes_builder_name_and_schema` | 2 |
| `kubernetes_principal_version_verbs` | 7 |
| `kubernetes_shapes` | 5 |
| `kubernetes_to_concrete` | 2 |
| `model_decoding` | 3 |
| `reference_vectors` | 3 |
| kca-schema unit | 8 |
| `annotations` | 4 |
| `authorize_cases` | 1 (table: live 6, ignored 12, vacuous 15; detail rows 2, the same as #23) |
| `http_contract` | 4 |
| `mapping` | 7 |
| `read_pins` | 2 |
| `service` | 16 |
| `symcc_smoke` | 1 |
| **Total** | **150**, 0 failed, 0 ignored |

`schema_gen` and the webhook lib and bin have 0 unit tests.

Size: 45 files, +2,344 / −8,956. Of that:
- deleted files: 24 files, 6,421 lines;
- goldens: 6 files, +2,278 / −2,278;
- `Cargo.lock`: +14 / −185;
- the rest: +52 / −72.

## 2. What changed

**Deleted** (`d5fc5f9`): `crates/webhook/src/{cedar_authorizer,k8s_authorizer,util.rs}`. This includes `cel.rs`, the CEL parts of `kube_invariants`, `simple.cedar`, the `kube_invariants` test files, and the 8 in-file tests the plan lists. `lib.rs` keeps `config`, `service` and `wire`, and loses the `#[path]` unit-test module of `support/cvc5.rs`.
- kca-webhook drops these dependencies, which only the old code used: `kca-schema`, `anyhow`, `cedar-policy-core`, `futures`, `futures-util`, `itertools`, `k8s-openapi`, `kube`, `nonempty`, `rand`, `regex`, `smol_str`, `tokio-util`, `uuid` and `http`. `cedar-policy` and `cedar-policy-symcc` become dev-dependencies, for `symcc_smoke`.
- The workspace drops the entries nothing uses any more. `uuid` leaves the lock.
- README: the Layout line about the unused code and the `kube_invariants` golden path are removed. `table.cedar`'s header no longer names the deleted file.

**Cedar** (`3aa2a9a`): the workspace's three Cedar entries point at `ea938ca`, and kca-core takes them from the workspace. The fork leaves the lock with `cedar-policy`/`-core`/`-formatter` 4.5.1, `cedar-policy-symcc` 0.1.0, `beef`, `logos`(+`-codegen`, `-derive`), `num-bigint`, `rustc_lexer` and `rustc_version`. `grep -c luxas/cedar Cargo.lock` gives 0.
- kca-schema: `external: false,` at **four** sites (`openapi.rs` 1, `types.rs` 2, `util.rs` 1).
- Goldens: regenerated with `UPDATE_GOLDEN=1`. In all six files, the only difference is unquoted identifier attribute names. I checked this by unquoting the old files with a regex and diffing: they are identical. The `-formatted` files are not goldens and are unchanged.
- `symcc_smoke.rs`: uses `CompiledSchema`, `CompiledPolicySet::compile`, `check_implies_opt` and `check_implies_with_counterexample_opt`, with the same assertions (a) to (d). The deprecated API gave 6 warnings at the pin.

**cvc5 1.4.1** (`955e1c4`):
- Dockerfile: version, `CVC5_SHA256_AMD64=2f8efe58fe27ba7bccbb504533f690b9312d69da14192712460e4a19231f02a1` and `CVC5_SHA256_ARM64=0939d2c47612391af49b6113edeef92352f46839f6b16cb2521eaf7c673cbc82`. I computed both from the release assets, and they match the prefixes in the plan. The fork comment is removed.
- Both `require_cvc5` helpers: version and the example version line. The 1.4.1 binary prints `cvc5 1.4.1 [git 2b2e844 on branch HEAD]`, and the parser picks `1.4.1`.
- README.
- The `ci.yml` copy: `impl/workflows/upstream-6-remove-legacy-and-schema/.github/workflows/ci.yml` (version and x86_64 sha256). `e2e.yml` is copied unchanged from PR 5. Neither is pushed.

## 3. Checks

- **Negative cvc5 check:** with 1.3.1 on `PATH` at the head, `model_decoding` fails with "cvc5 1.4.1 is required, but `cvc5 --version` printed `This is cvc5 version 1.3.1 …`".
- **The 2 table cases that failed on 1.4.1:** they were read cases of the old code. On #23 reads are NoOpinion, so they are in the ignored or vacuous groups. The table counts on 1.4.1 are the same as #23's.
- **NameCollisions:** it does not occur at `ea938ca`. The `openapi` golden test generates the schema and reaches the comparison, so no fix was needed.
- **Golden parse check** (throwaway test, not committed):
  - `core`, `withcustomverbs` and `withimpersonation` parse at the pin.
  - `withconnect`, `withdiscovery` and `withopenapi` fail with `TypeNotDefined`, for types of groups outside the core-v1 test input.
  - The old goldens fail the same way on the fork (checked in the PR 5 tree). This is a property of the test fragments, not a regression.
- **`schema_gen` stays working:** I ran it against my own kind v1.38.0-rc.0 cluster with a separate kubeconfig: exit 0, 6,024 lines, 25 namespaces with `@apiGroup`. The output parses at the pin: 703 entity types, 0 warnings (throwaway test). It does not emit `@resource`/`@subresource` (cedar-policy/kubernetes-cedar-authorizer#16).
- **Image and local flow:** I ran `make kind demo KIND_CONFIG=localdev/kind-cgroupv1.yaml`. The image builds with the 1.4.1 asset and checksum. Demo commands 1 to 4 PASS, command 5 is SKIPPED (reads), `demo: all checks passed`. Log: `impl/PR6_make_kind_demo.log`. I then deleted my cluster. `wp-e2e` (another chat) was not touched.
- **Mutants:** `external: true` at each of the four sites, one at a time. `openapi.rs` failed 1 golden test; each `types.rs` site and the `util.rs` site failed 6. All 4 were killed.
- **Scrub gate** (`impl/tools/scrub_gate.sh 9c3febe 955e1c4`): one hit, `R1` in the `model_decoding.rs` doc comment (a cvc5 datatype name, allowed).
- `cargo fmt --all -- --check`: clean. No `.github/workflows` in the branch.

## 4. Where this differs from the plan (6.7)

1. **Four `external: false,` sites, not three.** The fourth (`openapi.rs`) builds entity types for versioned types. Main added that code after the base of `7-reads`.
2. **"The rest of the `7-reads` diff": nothing more to take.** A plain `git diff` from #23 to `7-reads` on `crates/schema` would revert main's newer schema work:
   - the `@apiGroup` and `@kind` annotations, which #23's config reads;
   - entity types for versioned types and namespace-relative names;
   - the golden guards;
   - and it would delete `schema_gen`.

   The real `7-reads` delta is `3a67055`: crate paths (done in PR 2), `external`, `title_case` in `util` (done), goldens. Only `external` and the goldens were left.
3. **Goldens are in the code commit, not a separate data commit.** A code-only commit fails 6 golden tests, and every commit must pass `cargo test`. The commit message says the golden diff is unquoting only.
4. **`crates/webhook/tests/support/cvc5.rs` stays.** The plan says it goes with the old tests, but `symcc_smoke`, `authorize_cases` and `http_contract` still use it. It is bumped to 1.4.1 together with the kca-core copy. (`authorize_cases` and `http_contract` call `require_cvc5` although the binary no longer runs the solver; I left that as it is.)
5. **`symcc_smoke` is ported to the pin's API.** The fork leaving the lock requires it; the plan did not list it.
6. **The Cedar pin moved to `[workspace.dependencies]`**, and kca-core uses `workspace = true`, so the pin is written once.
7. **Unused dependencies dropped** from kca-webhook and the workspace (list in section 2).

## 5. Not done, not checked

- **Not done:** the e2e harness or case files (held for the Rust harness of #18), #17, PR 7 work.
- **Not run:** the kind e2e profiles (same reason as PR 5), GitHub Actions, arm64 (only its checksum was computed), cgroup v2.
- **Not checked:** whether `schema_gen`'s output differs from the fork's output for the same cluster (only that it parses at the pin), and a full `git rebase -x` replay (each commit's tree was tested as described in section 1).

## 6. Addendum: checks from the PR 6 dispatch (run after #24 was opened)

The branch is now at `63b693a`. The owner added `b3dea11` (`fixup!` of `d5fc5f9`: `make check-test-targets` skips the webhook lib target, which has no tests once the old code is gone) and `63b693a` (comment tidying, and the unused cvc5 check removed from the HTTP tests).

**Per commit** (`cargo test --locked --workspace --all-targets -- --test-threads=1`; log `impl/PR6_per_commit.log`):

| Commit | cvc5 | stable | 1.89 | `make check-test-targets` | fmt |
|---|---|---|---|---|---|
| `d5fc5f9` | 1.3.1 | 150 / 0 / 0 | 150 / 0 / 0 | **fails**: the webhook lib target lists 0 tests | ok |
| `3aa2a9a` | 1.3.1 | 150 / 0 / 0 | 150 / 0 / 0 | **fails** (same) | ok |
| `955e1c4` | 1.4.1 | 150 / 0 / 0 | 150 / 0 / 0 | **fails** (same) | ok |
| `b3dea11` | 1.4.1 | 150 / 0 / 0 | 150 / 0 / 0 | ok, 21 targets, each ≥ 1 test | ok |
| `63b693a` | 1.4.1 | 150 / 0 / 0 | 150 / 0 / 0 | ok, 21 targets, each ≥ 1 test | ok |

All runs had 0 warnings. My first round did not run `make check-test-targets`; the owner's fixup fixes it. At the restack, `git rebase -i --autosquash` folds `b3dea11` into `d5fc5f9`, after which every commit passes.

**Every third-party lock change** (`9c3febe` to `63b693a`): packages are only removed; none is added, and no remaining package changes version.
- Fork copies of Cedar: `cedar-policy`, `cedar-policy-core` and `cedar-policy-formatter` 4.5.1, and `cedar-policy-symcc` 0.1.0 (luxas/cedar `792e6d2`). The pin's 4.15.0 and 0.9.0 stay.
- Second copies that only the fork needed: `logos`, `logos-codegen` and `logos-derive` 0.15.1 (0.16.2 stays), and `num-bigint` 0.4.6 (0.5.1 stays).
- Only the fork needed: `beef` 0.5.2, `rustc_lexer` 0.1.0, `rustc_version` 0.4.1.
- Only the old webhook code needed: `uuid` 1.18.0.

**Model decoding on 1.4.1:** the 3 tests of `crates/core/tests/model_decoding.rs` pass on 1.4.1. Each one asserts on the decoded model itself: the counterexample's resource has `status`, has `status` and not `spec`, or has `spec`. A model that failed to decode would fail at `expect("the model decodes")`.

**Scrub gate** (`9c3febe..63b693a`): one hit, `Symbol("R1")` in the `model_decoding.rs` doc comment. `R1` is a cvc5 datatype name, which section 7.2 of the plan allows after an eye check; the same text has been there since PR 3, and PR 6 only rewrapped the line. Getting to a literal 0 hits would mean rewording that comment.

**DEVELOPING.md:** it does not exist on this stack's base; it comes from #17's `3abe21d`. The cvc5 1.4.1 edit reaches it at the restack.
