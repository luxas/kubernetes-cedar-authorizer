# Developing

## Running the tests

You need Rust 1.89 or newer and [cvc5] 1.4.1 on your `PATH` (or set `CVC5=/path/to/cvc5`).
The tests that use the solver fail with a clear message if cvc5 is missing or has another version.
`make check-test-targets` (used by CI) also needs `jq`.

```bash
cargo test --workspace --locked --all-targets
```

Three of the integration tests under `crates/webhook/tests/` start the real binary over TLS (they need `openssl` and `curl`):
`authorize_cases.rs` sends 34 SubjectAccessReviews from `data/authorize_cases.yaml`
and checks the answers, `http_contract.rs` checks the probes and the request and response shape, and
`selector_limits.rs` checks that reads with very large selectors are answered and not allowed.
The integration tests `mapping.rs`, `service.rs`, `annotations.rs`, `no_opinion_pins.rs` and `reads.rs` run the webhook's service in process.
The end-to-end tests on kind are described in [e2e/README.md](./e2e/README.md) (`make e2e`).

The golden files under `crates/schema/testfiles` are only checked. To regenerate them after an intended change, run the tests with `UPDATE_GOLDEN=1`.

[cvc5]: https://github.com/cvc5/cvc5/releases/tag/cvc5-1.4.1
