# Developing

## Running the tests

You need Rust 1.89 or newer and [cvc5] 1.3.1 on your `PATH` (or set `CVC5=/path/to/cvc5`).
The tests that use the solver fail with a clear message if cvc5 is missing or has another version.
`make check-test-targets` (used by CI) also needs `jq`.

```bash
cargo test --locked --all-targets
```

The integration tests under `tests/` start the real binary over TLS (they need `openssl` and `curl`):
`tests/integration/authorize_cases.rs` sends 33 SubjectAccessReviews from `tests/integration/data/authorize_cases.yaml`
and checks the answers, and `tests/integration/http_contract.rs` checks the probes and the request and response shape.
The end-to-end tests on kind are described in [e2e/README.md](./e2e/README.md) (`make e2e`).

The golden files under `src/schema/testfiles` and `src/cedar_authorizer/kube_invariants/testfiles`
are only checked. To regenerate them after an intended change, run the tests with `UPDATE_GOLDEN=1`.

[cvc5]: https://github.com/cvc5/cvc5/releases/tag/cvc5-1.3.1
