# PR 7 report: `upstream-7-webhook-hardening`

- **PR:** #25 (draft), https://github.com/luxas/kubernetes-cedar-authorizer/pull/25
- **Base:** `upstream-6-remove-legacy-and-schema` at `63b693a`. That is #24 with two commits the owner added after my `955e1c4`; PR 7 was rebased onto it, and the rebase was clean.
- **Head:** `45df105`.
- **Worktree:** `/local/home/luxask/code/wt/kca-upstream-7`.
- **Security policy:** I loaded the `builder-security` skill before writing, as the plan requires.

## 1. Commits

| Commit | Title | `cargo test --workspace --locked --all-targets` (cvc5 1.4.1) |
|---|---|---|
| `e268ff6` | Harden the webhook server: loopback by default, client certificates, limits, a policy directory | 164 / 0 / 0, 0 warnings (stable and 1.89) |
| `45df105` | Harden the image and run the local flow over mutual TLS | 164 / 0 / 0, 0 warnings |

The three numbers are passed / failed / ignored. 164 is #24's 150 plus `tls` 8 and `config` 6. Both commits were tested again after the rebase. `make check-test-targets` lists `config: 6 tests` and `tls: 8 tests`. `cargo fmt --check` is clean.

Size: 16 files, +1,068 / −325. `Cargo.lock` is +4 / −143. It loses axum, axum-core, axum-macros, axum-server, h2, matchit, arc-swap, fs-err and serde_path_to_error, and adds no package.

## 2. Server decision

The plan says to rewrite the server only if the list needs it, and to decide at the start of PR 7. I rewrote it. axum-server has no bound on the number of connections; the other limits could have been added to it.

The new server is `crates/webhook/src/server.rs`: hyper http1, tokio-rustls and a semaphore, taken from `7-reads` and adapted:
- the aws-lc-rs provider (the workspace's `rustls` feature) instead of ring;
- the PR 5 `Service` and the annotation-based configuration;
- start-up errors that name the variable.

hyper, hyper-util, http-body-util and tokio-rustls were already in the lock. OpenTelemetry and the tracing setup in `main.rs` are unchanged.

**Source.** The brief names `5-rust-webhook` at `ea3e84b`. I took the server from `7-reads`, which is `ea3e84b` plus the read changes only:
- `server.rs` is byte-identical in the two;
- `git diff ea3e84b 7-reads -- crates/webhook` touches only the read parts of `config`, `main`, `service` and `wire`, plus `tests/reads.rs`.

So the hardening taken is that of `ea3e84b`, minus reads. Conditions-map validation (`wire::conditions_map_is_valid`, the 128-condition limit) has been in the webhook since PR 5 and is unchanged. `ea3e84b`'s README has no hardening notes. PR 7's README settings table documents the settings and limits.

## 3. What changed

**Settings** (`config.rs`, `Config::from_lookup`; table in the README):
- **Address:** `LISTEN_ADDR`, default `127.0.0.1:8443`. `PORT=<n>` alone means `127.0.0.1:<n>`. Setting both is an error.
- **Loopback rule:** a non-loopback address needs `CEDAR_CLIENT_CA_FILE`, or `CEDAR_ALLOW_UNAUTHENTICATED=1` (only the value `1` counts). Otherwise the process does not start, and the error says what to set.
- **Client CA:** with `CEDAR_CLIENT_CA_FILE`, rustls `WebPkiClientVerifier` requires a client certificate of that CA during the handshake.
- **Policies:** `CEDAR_POLICY_DIR` reads the `*.cedar` files of a directory in file name order. Ids are `@id`, else `<file stem>.policy<n>`, and they must be unique across the files. A directory without a policy is refused. `CEDAR_POLICY_FILE` stays as an alias with the PR 5 ids (`@id`, else `policy<n>`); setting both is an error.
- **Defaults:** the defaults of `TLS_CERT_PATH`, `TLS_KEY_PATH`, `CEDAR_SCHEMA_FILE` and the policy file are kept from PR 5.

**Limits** (`server.rs`):
- bodies up to 8 MiB: 413, either from the announced length before any byte is read, or while reading (`Limited`);
- 256 connections: the 257th is closed at once;
- a 10 s TLS handshake timeout and a 10 s header read timeout;
- a 30 s body timeout (408);
- HTTP/1.1 only (ALPN).

Cedar evaluation runs in `spawn_blocking`. SIGTERM and SIGINT end the server.

**Image** (`Dockerfile`): the builder `rust:1.89-slim-bookworm@sha256:d7fc7de7…` and the runtime `gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79…` are both pinned by multi-arch index digest. The image runs as `USER 65532:65532`.

**Local flow:**
- `make certs` writes `ca.crt`, a `server.crt` the CA signed (SAN localhost, kubernetes-cedar-authorizer, 127.0.0.1) and a `client.crt` (CN kube-apiserver, clientAuth).
- The keys are made readable to all with `chmod 0644`. The image's uid has to read them through the kind hostPath mount. These are throwaway local certificates, and the Makefile comment says so.
- The authorization kubeconfig trusts `ca.crt` and presents `client.crt`.
- The static pod sets `LISTEN_ADDR=127.0.0.1:8443` (hostNetwork), `CEDAR_CLIENT_CA_FILE` and `CEDAR_POLICY_DIR`, and uses `tcpSocket` probes. The kubelet has no client certificate, and the webhook binds its port only after loading.
- `localdev/mount/e2e.cedar` moves to `localdev/mount/policies/e2e.cedar`.
- `make local-docker` publishes `127.0.0.1:8443:8443` (before, it published on all interfaces). Inside the container the webhook listens on `0.0.0.0:8443` and requires the client CA.

**Tests binding to loopback:** `crates/webhook/tests/support/server.rs` starts the binary with `LISTEN_ADDR=127.0.0.1:<port>`, and its doc comment no longer says the port is reachable from other machines.

## 4. Tests

`tests/tls.rs` (8) runs over real TLS on a loopback port, with certificates made by `openssl`:
1. A client certificate of the CA is required. With no certificate, or with one from another CA, there is no answer.
2. Methods and paths (405, 404); counters off by default (404); 413 from the announced length; an empty body is 400.
3. With the counters on and no CA, no client certificate is needed.
4. The limit constants.
5. A chunked body above 8 MiB is answered 413.
6. A body that does not arrive is answered 408 after 28 to 40 s.
7. With 256 connections open, the next one is closed at once and the open ones are kept. After they close, a client is served.
8. Idle connections (no handshake, or no request) are closed after 8 to 15 s.

`tls.rs` passed 5 runs out of 5, about 30 s each (the 408 test sets the time).

`tests/config.rs` (6):
- the default address and `PORT` stay on loopback; both set is an error; a bad `PORT` is an error;
- off loopback, a CA or the opt-in `1` is needed (`0.0.0.0`, `[::]`, `192.0.2.1`);
- `CEDAR_POLICY_DIR` versus `CEDAR_POLICY_FILE`;
- directory ids and file order; an `@id` used in two files is an error;
- a directory without policies (empty, only non-`.cedar` files, only comments, missing) is refused;
- `load` with a directory, an invalid policy, and a missing schema file named in the error.

## 5. Mutants

All 9 were killed, each by its own test. Log: `impl/PR7_mutants.log`, script `$KIROCREW_SCRATCH/pr7_mutants.py`. They ran on the tree before the rebase; the rebase did not touch `server.rs` or `config.rs`.

| Mutant | Failing test |
|---|---|
| the client CA is ignored | `a_client_certificate_of_the_ca_is_required_when_a_ca_is_configured` |
| no refusal from the announced length | `the_endpoints_check_method_path_size_and_the_debug_switch` |
| no limit on the body read | `a_body_above_the_limit_without_a_length_is_refused` |
| no body timeout | `a_body_that_does_not_arrive_is_answered_408` |
| no connection cap | `connections_beyond_the_limit_are_closed` |
| no header timeout | `idle_connections_are_closed_after_the_timeouts` |
| no loopback rule | `off_loopback_a_client_ca_or_the_explicit_opt_in_is_required` |
| `PORT` binds every interface | `the_default_address_is_loopback_and_port_alone_stays_on_loopback` |
| an empty policy directory is accepted | `a_directory_without_policies_is_refused` |

## 6. Kind and container checks

**Kind:** `make kind demo KIND_CONFIG=localdev/kind-cgroupv1.yaml` on v1.38.0-rc.0, before the rebase. The rebase changed only a Makefile comment and case pattern, a README sentence and test files. Log: `impl/PR7_make_kind_demo.log`.
- Demo commands 1 to 4 PASS and 5 is SKIPPED, as in PR 5. Command 3 needs the webhook's conditional Allow, so the API server reaches the webhook with its client certificate.
- On the node, `ss -ltnp` shows `127.0.0.1:8443` only. The process runs as Uid/Gid 65532. The log says `Serving on 127.0.0.1:8443 (client certificate required, counters off)`.
- On the node, `curl --cacert ca.crt https://127.0.0.1:8443/readyz` without a client certificate fails with `tlsv13 alert certificate required`. With `client.crt` it prints `ok`. This stands in for the plan's e2e check, because the e2e harness is held.
- I deleted my cluster afterwards. `wp-e2e` (another chat) was not touched.

**The `make local-docker` container shape**, run detached with the same flags:
- `docker port` shows `127.0.0.1:8443` only.
- With the client certificate the answer is `ok`; without it the handshake fails.
- With `LISTEN_ADDR=0.0.0.0:8443` and no CA, the image refuses to start with the loopback-rule error.

**Exposure sweep** (`git grep` for `0.0.0.0`, `[::]`, `-p`, `ports:`, `--host`, `listen(`). Every hit is loopback, inside a container that requires a client certificate, in documentation, or in tests.

**Scrub gate:** clean (`impl/tools/scrub_gate.sh 955e1c4 HEAD`, run before the rebase on the same two commits).

## 7. Contract changes (also in the PR text)

- `PORT` now means `127.0.0.1:$PORT` (it was `0.0.0.0:$PORT`). A deployment that relied on `PORT` to listen on all interfaces now listens on loopback only; that fails closed. It must set `LISTEN_ADDR` together with `CEDAR_CLIENT_CA_FILE`, or opt in with `CEDAR_ALLOW_UNAUTHENTICATED=1`.
- HTTP/2 is no longer offered.
- The image runs as uid 65532.

The binary name, image, endpoints, `TLS_*`, `CEDAR_SCHEMA_FILE`, the probe paths and OpenTelemetry are unchanged.

## 8. Where this differs from the plan (6.8)

1. **Tests:** `tls.rs` has 8, not 5. The plan asked for "one per limit": the 5 from `7-reads`, plus behavioural tests for the chunked body limit, the 408 body timeout and the connection cap. `config.rs` (6) is new.
2. **No harness changes.** "The harness" and "e2e: a request without a client certificate fails the handshake" wait for the Rust harness of #18. The handshake check was done by hand on the kind node (section 6).
3. **`CEDAR_ALLOW_UNAUTHENTICATED=1`** allows a non-loopback address without client authentication, as the plan specifies. That is an operator's explicit opt-in, and the server logs a warning when it is used. The default and every flow in the repository use loopback or mTLS.

## 9. Not done, not checked

- **Not done:**
  - the kind e2e harness (held for #18);
  - removing the leftover `KUBECONFIG` env, `webhook-kubeconfig.yaml` and `webhook-rbac.yaml` steps of the local flow: they served the old code's API client, and nothing reads them now;
  - `RUST_LOG`'s `h2=error` (h2 is gone; harmless).
- **Not checked:** GitHub Actions; arm64 images (only the digests are multi-arch); cgroup v2; behaviour with the API server's own `timeout: 3s` under load; interactive `make local-docker` (its container shape was run detached instead).
- **Workflow copies:** `impl/workflows/upstream-7-webhook-hardening/.github/workflows/`, unchanged from PR 6 (the TLS tests need `openssl`, which GitHub's Ubuntu runners have). Not pushed.

## 10. Addendum: checks from the PR 7 dispatch (run after #25 was opened)

**Third commit `f5b8044`** (README only): the API server must use `subjectAccessReviewVersion: v1` and `failurePolicy: Deny`. The webhook's non-decision answers (400, 413, 408) are then a Deny. A client certificate is checked against the CA only. A Namespace created with `generateName` has no namespace and no name in the AdmissionRequest, so a policy should test `resource.name`. The wording comes from the reviewed `e2e/README.md` (commits `c1de95a` and `3863cbe`), moved to the root README because `e2e/` waits for #18.

**Per commit** (`cargo test --locked --workspace --all-targets -- --test-threads=1`, cvc5 1.4.1; log `impl/PR7_per_commit.log`):

| Commit | stable | 1.89 | `make check-test-targets` | fmt |
|---|---|---|---|---|
| `e268ff6` | 164 / 0 / 0 | 164 / 0 / 0 | ok, 23 targets, each ≥ 1 test | ok |
| `45df105` | 164 / 0 / 0 | 164 / 0 / 0 | ok | ok |
| `f5b8044` | 164 / 0 / 0 | 164 / 0 / 0 | ok | ok |

All runs had 0 warnings.

**Scrub gate** (`63b693a..f5b8044`): 0 hits.

**The review rounds' hardening, minus reads, and where each part is:**
- Already in the webhook since PR 5, with tests and with mutants killed in PR 5:
  - oversize fold: `a_map_the_api_server_would_refuse_is_folded_not_sent` and `conditions_beyond_the_limits_of_the_api_server_are_not_sent`;
  - panic fails closed on both endpoints: `a_panic_in_the_evaluation_fails_closed_on_both_endpoints`;
  - conditions-map validation as in Kubernetes: `wire::conditions_map_is_valid`;
  - counters off by default: `counters_are_off_unless_asked_for`.
- Added in PR 7: TLS, mTLS, the loopback rule, the limits, and the policy directory (sections 3 to 5).
- Review 1's m-5 (pin the literal 8 MiB) is covered by `the_limits_are_the_documented_ones`.

**Parked items** stay parked and are now `FOLLOWUPS.md` 34: the unbounded counters map, no certificate reload, no per-request time limit, and undeclared `extra` keys dropped. `FOLLOWUPS.md` 35 is the leftover `webhook-kubeconfig`/RBAC step of the local flow.
