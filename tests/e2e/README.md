# End-to-end tests on kind

`tests/e2e/run.sh` builds the webhook image, starts a kind cluster whose API server asks the webhook (the branch
`conditional_authz_4` of https://github.com/luxas/kubernetes, built by `make node-image`), loads each policy
set in turn, runs the cases against the API server as impersonated users, and deletes the cluster.

```sh
make node-image          # once: the kind node image kindest/node:luxas_conditional_authz_4_latest
make e2e                 # or: e2e/run.sh [--repeat 5] [--keep] [--cases GLOB] [--list]
```

Needs docker, kind v0.33.0, a Rust toolchain (the harness is the package in `tests/e2e/`, `kca-e2e`; it is not part of
the root package, so `cargo test` at the repository root does not build it), and openssl. `cargo test` in `tests/e2e/`
checks that the case files parse and that there are 38 cases.

## What runs

- The webhook runs as a static pod with `AUTHORIZATION_RESPONSE_TYPE=cel`: the API server of this branch
  sends an `AuthorizationConditionsReview` to `/authorize`, which the webhook does not handle, and CEL
  conditions are the form it can enforce. Conditions in Cedar form are covered by the HTTP table in
  `crates/webhook/tests/integration/authorize_cases.rs`.
- Only users named `e2e-*` reach the webhook (`matchConditions`); `failurePolicy` is `Deny`. The control
  plane never depends on it.
- The schema is `localdev/mount/e2e.cedarschema`. The cases and the policies sit side by side in `testfiles/`: the cases in `<name>.yaml` run against the policy set `<name>.cedar` beside them; the webhook
  reads its policies once at start, so it is restarted once per set (three sets).
- A case file lists cases. A case lists `setup` and `cleanup` steps (run by the
  admin) and `steps` (run as the user `e2e-<user>` with the case's `groups`). A step has `verb`, `resource`,
  optional `namespace`, `name`, `subresource`, `body`, `label_selector`, `field_selector`, and `expect`:
  `allowed` (2xx) or `forbidden` (403).
- `status: pending` with a `reason` keeps a case out of the run. It is listed in the summary and never
  counted as passed. Every pending case is a known limit of this version of the code.
- `--repeat N` runs every live case N times; all runs must pass.

Exit codes: 0 every live case passed, 1 a case failed, 2 setup error (including a live case that did not run).

## Host notes

- On a host with cgroup v1 the harness gives the kubelet `failCgroupV1: false` and uses cgroupfs for the
  kubelet and containerd (needed by this Kubernetes version); on cgroup v2 it keeps kind's defaults.
- The node image is rebuilt by `make node-image` and is not cached by the harness.
- The cluster's credentials stay in `e2e/.work` (not in `~/.kube/config`).
