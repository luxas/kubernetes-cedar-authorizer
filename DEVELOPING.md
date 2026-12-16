# Developing

## Running the tests

You need Rust 1.89 or newer and [cvc5] 1.3.1 on your `PATH` (or set `CVC5=/path/to/cvc5`).
The tests that use the solver fail with a clear message if cvc5 is missing or has another version.
`make check-test-targets` (used by CI) also needs `jq`.

```bash
cargo test --workspace --locked --all-targets
```

The cargo workspace at the root also holds the kind cluster tool in `tests/e2e` (see
[tests/e2e/README.md](./tests/e2e/README.md)) and the case files' package `testcases` in `tests/cases`, so these
commands cover them too.

The integration tests under `crates/webhook/tests/integration` start the real binary over TLS:
`authorize_cases.rs` sends the SubjectAccessReview of every case in `tests/testfiles` (see
[tests/testfiles/README.md](./tests/testfiles/README.md)) once for each response type and checks the decisions, and
checks that the policies of each case file validate against its schema; `http_contract.rs` checks the probes and the
request and response shape.

To check that a change does not change any answer, or to see which answers it changes, compare the build of this tree
with the build of another commit: `make parity BASE=<commit>` ([tests/parity/README.md](./tests/parity/README.md)).

The golden files under `crates/schema/testfiles` and `crates/webhook/src/cedar_authorizer/kube_invariants/testfiles`
are only checked. To regenerate them after an intended change, run the tests with `UPDATE_GOLDEN=1`.

[cvc5]: https://github.com/cvc5/cvc5/releases/tag/cvc5-1.3.1
