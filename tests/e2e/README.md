# End-to-end tests on kind

`tests/e2e/run.sh` builds the webhook image, starts a kind cluster whose API server asks the webhook (the branch
Kubernetes v1.38.0-rc.0, built from the release tarball by `make node-image`), loads each policy
set in turn, runs the cases against the API server as impersonated users, and deletes the cluster.

```sh
make node-image          # once: the kind node image kindest/node:v1.38.0-rc.0-conditional-authorization
make e2e                 # or: e2e/run.sh [--repeat 5] [--keep] [--cases GLOB] [--list]
```

Needs docker, kind v0.33.0, a Rust toolchain (the harness is the package in `tests/e2e/`, `kca-e2e`; it is not part of
the workspace, so `cargo test` at the repository root does not build it), and openssl. `cargo test` in `tests/e2e/`
runs its own unit tests; the case files are checked by `cargo test` in `tests/cases/` and by the integration tests, and
`--list` validates them and prints the counts.

## What runs

- The webhook runs as a static pod with `AUTHORIZATION_RESPONSE_TYPE` set by `--response-type` (default `cel`). With
  `cel` the API server evaluates the conditions itself. With `cedar` it sends them in an
  `AuthorizationConditionsReview` to `/conditionsreview`, where the webhook evaluates them on the object of the write.
  The two runs check the same cases, each against the case's conditions of its response type. The CI workflow in
  this tree runs `cel` only; a workflow that runs both is pending until it is pushed.
- A conditions review that fails closed (a request that cannot be built, an object that does not fit the schema, a
  decision this webhook did not write, a Namespace it cannot read) is answered with an `evaluationError`; the API
  server then fails the write with HTTP 500, not 403.
- At a conditions review whose conditions read the Namespace of the write, the webhook reads it from the API server
  as `system:authorizer:kubernetes-cedar-authorizer`: the harness makes that user's kubeconfig with
  `kubeadm kubeconfig user`, applies `localdev/webhook-rbac.yaml` (`get` on `namespaces`) and sets `KUBECONFIG` in the
  static pod, as `make kind` does.
- Only users named `e2e-*` reach the webhook (`matchConditions`); `failurePolicy` is `Deny`. The control
  plane never depends on it.
- The schema is `localdev/mount/e2e.cedarschema`. The cases are shared with the integration tests and sit with the
  policies in `tests/testfiles/` (see its README for the format): the cases in `<name>.yaml` run against the policy set
  `<name>.cedar` beside them (`subresource` holds the cases of the subresource lookups against the generated schema).
  The webhook reads its policies once at start, so it is restarted once per set. A file with a
  `<name>.cedarschema` beside it (`simple`, 41 cases) needs a schema of its own and runs only in the integration tests;
  the harness lists it and does not run it. `namespace` (2 cases) runs against the generated schema with
  `namespaceMetadata`, with `--response-type cedar` only: its CEL condition reads `resource.namespaceMetadata`, which
  is no variable of a ValidatingAdmissionPolicy.
- Every case sends its SubjectAccessReview to the API server and must get the case's `answer` (a conditional answer shows
  as no opinion there, and is checked in the same review sent with `spec.authorizationOptions`, whose
  `status.conditionalDecision` has the `ConditionsMap` of the webhook). A case with a `request`
  also sends the request as the user and checks the real outcome, so the SubjectAccessReview and the request must agree.
  A case with only a `sar` stops after the SubjectAccessReview. Where an authorizer behind the webhook (RBAC) decides, the
  case says `on_kind: allow`.
- The client is `kube` (`src/api.rs`): `Api<DynamicObject>` for the requests, and a client with `impersonate` and
  `impersonate_groups` for each user.
- `status: pending` with a `reason` keeps a case out of the run. It is listed in the summary and never
  counted as passed. No case is pending now.
- `--repeat N` runs every live case N times; all runs must pass.

Exit codes: 0 every live case passed, 1 a case failed, 2 setup error (including a live case that did not run, and a run in which a
case did not send its SubjectAccessReview: the summary prints the number sent, which must be the number of runs).

## Host notes

- On a host with cgroup v1 the harness gives the kubelet `failCgroupV1: false` and uses cgroupfs for the
  kubelet and containerd (needed by this Kubernetes version); on cgroup v2 it keeps kind's defaults.
- The node image is rebuilt by `make node-image` and is not cached by the harness.
- The cluster's credentials stay in `e2e/.work` (not in `~/.kube/config`).

## Follow-ups

- A random policy generator (Cedar and, eventually, Kubernetes RBAC) that traces each allow, deny or conditional answer
  back to the reason it was given. For example, an allow means at least one permit policy matched and no forbid
  policy did. The generated policies and requests would run against the same checks as the cases.
- Generate documentation and example guides from `tests/testfiles`, so that every example policy shown has a case that
  runs.
- Run the `simple` file on kind: the core cannot validate its policies against the generated schema yet (it answers
  HTTP 500), which is why it has a schema of its own. The unit test `test_is_authorized` could read the same files.
- Run `cargo test` of `tests/cases` in the main CI (it is a package of its own, like `tests/e2e`).
