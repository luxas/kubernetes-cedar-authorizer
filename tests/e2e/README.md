# The kind cluster tool and the end-to-end tests

The package `e2e` in this directory (a member of the cargo workspace at the root) creates and deletes the kind
cluster whose API server asks the Cedar webhook, and runs the end-to-end cases against such a cluster. It is the only
way to create that cluster: `make kind`, `make kind-delete` and `make e2e` run it.

```sh
make node-image          # once: the kind node image kindest/node:luxas_conditional_authz_4_latest
make kind                # builds the webhook image, then: cargo run -p e2e -- start --webhook-image <image>
make kind-delete         # cargo run -p e2e -- stop
make e2e                 # builds the webhook image, then: cargo run -p e2e -- e2e --webhook-image <image>
make e2e E2E_ARGS="--repeat 5 --keep --cases 'tests/testfiles/demo.yaml' --list"
```

`cargo run -p e2e -- <command> --help` lists the options. `start` takes the cluster name (`KIND_CLUSTER`, default
`kubernetes-cedar-authorizer`), the node image (`NODE_IMAGE`), the policy and schema files (default
`localdev/mount/e2e.cedar` and `localdev/mount/e2e.cedarschema`), the response type (default `cel`), the work
directory and the kubeconfig that kind writes to.

Needs docker, kind v0.33.0, a Rust toolchain and openssl.

## What `start` does

- Deletes a cluster of the same name, makes throwaway certificates and the configuration in the work directory
  (default `tests/e2e/.work/<name>`), and creates the cluster with kind. The work directory is mounted into the node
  at `/kca`.
- Loads the webhook image into the node (`kind load docker-image`) and runs the webhook as a static pod on
  `https://127.0.0.1:8443`, then waits until it is ready.
- The API server asks the webhook between the Node and RBAC authorizers, for every user except the `system:` users,
  the admins of kind and the service accounts outside the namespace `e2e-ns` (`matchConditions`), so the control
  plane never depends on it. `failurePolicy` is `Deny`.
- The credentials of the cluster go where kind puts them (`$KUBECONFIG` or `~/.kube/config`, context
  `kind-<name>`), or to the file given with `--kubeconfig`.

## What `e2e` runs

- It starts a cluster of its own (`kca-e2e`, credentials in its work directory, not in `~/.kube/config`) with
  `AUTHORIZATION_RESPONSE_TYPE=cel`: the API server of this branch sends an `AuthorizationConditionsReview` to
  `/authorize`, which the webhook does not handle, and CEL conditions are the form it can enforce. Conditions in
  Cedar form are covered by the integration tests (`tests/integration/authorize_cases.rs`), which run the same cases.
- The cases are shared with the integration tests and sit with the policies in `tests/testfiles/` (see its README
  for the format). The cluster's schema is `localdev/mount/e2e.cedarschema`; the files that name it run, each against
  the policy set `<name>.cedar` beside it. The webhook reads its policies once at start, so it is restarted once per
  set (four sets). A file that names another schema (`simple`, 36 cases) runs only in the integration tests; the
  harness lists it and does not run it.
- Every case sends its SubjectAccessReview to the API server and must get the case's decision (`cel`), or `on_kind`
  where an authorizer behind the webhook (RBAC) decides. A conditional decision is checked in a
  SelfSubjectAccessReview as the user, because only that shows `conditionsChain`. A case with `perform` also sends
  the request as the user and checks the real outcome, so the SubjectAccessReview and the request must agree.
- The client is `kube` (`src/api.rs`): `Api<DynamicObject>` for the requests, and a client with `impersonate` and
  `impersonate_groups` for each user.
- A pending case is kept out of the run. It is listed in the summary and never counted as passed. No case is
  pending now.
- `--repeat N` runs every live case N times; all runs must pass.

Exit codes: 0 every live case passed, 1 a case failed, 2 setup error (including a live case that did not run, and a
run in which a case did not send its SubjectAccessReview: the summary prints the number sent, which must be the number
of runs).

## Host notes

- On a host with cgroup v1 the tool gives the kubelet `failCgroupV1: false` and uses cgroupfs for the kubelet and
  containerd (needed by this Kubernetes version); on cgroup v2 it keeps kind's defaults.
- The node image is rebuilt by `make node-image` and is not cached by the tool.

## Follow-ups

- A random policy generator (Cedar and, eventually, Kubernetes RBAC) that traces each allow, deny or conditional
  decision back to the reason it was given. For example, an allow means at least one permit policy matched and no
  forbid policy did. The generated policies and requests would run against the same checks as the cases.
- Generate documentation and example guides from `tests/testfiles`, so that every example policy shown has a case
  that runs.
- Run the `simple` file on kind: the core cannot validate its policies against the generated schema yet (it answers
  HTTP 500), which is why it names a schema of its own.
- Handle the `AuthorizationConditionsReview` of the API server in the webhook, so that the kind tests can run with
  `AUTHORIZATION_RESPONSE_TYPE=cedar`.
