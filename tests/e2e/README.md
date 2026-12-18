# The kind cluster tool and the end-to-end tests

The package `e2e` in this directory (a member of the cargo workspace at the root) creates and deletes the kind
cluster whose API server asks the Cedar webhook, and runs the end-to-end cases against such a cluster. It is the only
way to create that cluster: `make kind`, `make kind-delete` and `make e2e` run it.

```sh
make node-image          # once: the kind node image kindest/node:v1.38.0-conditional-authorization
make kind                # builds the webhook image, then: cargo run -p e2e -- start --webhook-image <image>
make kind-delete         # cargo run -p e2e -- stop
./kubectl.sh get pods -A  # kubectl with .e2e/<cluster>/kubeconfig.yaml (CLUSTER=<name>)
make e2e                 # builds the webhook image, then: cargo run -p e2e -- e2e --webhook-image <image>
make e2e E2E_ARGS="--repeat 5 --keep --cases 'tests/testfiles/group-membership.yaml' --list"
```

Run it from the root of the repository: the paths it takes, and their defaults, are relative to the current
directory.

`cargo run -p e2e -- <command> --help` lists the options. `start` takes the cluster name (`KIND_CLUSTER`, default
`kubernetes-cedar-authorizer`), the webhook image (`WEBHOOK_IMAGE`), the node image (`NODE_IMAGE`), the policy and
schema files (default `demo/e2e.cedar` and `demo/e2e.cedarschema`), the response type (default `cel`) and the work
directory (default `./.e2e`).

Needs docker, kind v0.33.0 and a Rust toolchain.

## What `start` does

- Creates the cluster with kind, with throwaway certificates and the configuration in `<workdir>/<name>`. The
  directory `<workdir>/<name>/mount` is mounted into the node at `/kubernetes-cedar-authorizer`.
- Loads the webhook image into the node (`kind load docker-image`) and runs the webhook as a static pod on
  `https://127.0.0.1:8443`, then waits until it is ready. The pod names the image by the id that the node reports
  for it (`crictl inspecti`), which pins the exact image. The id that docker reports on the host is not used: with
  the containerd image store it is the digest of the index, which the node does not resolve.
- Run again, it reuses the running cluster of the same name: it writes the configuration, the policies and the
  schema again, loads the image, and replaces the static pod only when the image id, the policies or the schema
  changed. A cluster that this work directory did not make, made with another configuration (another node image,
  for example), or whose node does not mount `<workdir>/<name>/mount`, is an error that says why;
  `make kind-delete` deletes it.
- It prints each step on stderr. When it fails after the cluster is up, it prints what the node knows about the
  webhook: its containers and the logs of the last one, whether the manifest is in place and the image is found,
  the mirror pod, and the kubelet journal lines that mention them.
- The API server asks the webhook between the Node and RBAC authorizers, for every user except the `system:` users,
  the admins of kind and the service accounts outside the namespace `e2e-ns` (`matchConditions`), so the control
  plane never depends on it. `failurePolicy` is `Deny`.
- kind writes the credentials of the cluster to `<workdir>/<name>/kubeconfig.yaml` (context `kind-<name>`), never to
  `~/.kube/config`.

## What `e2e` runs

- It starts a fresh cluster of its own (`kubernetes-cedar-authorizer-e2e`, credentials in
  `<workdir>/kubernetes-cedar-authorizer-e2e/kubeconfig.yaml`; a cluster of that name is deleted first unless
  `--reuse`) with `AUTHORIZATION_RESPONSE_TYPE` set by `--response-type` (default `cel`). With `cel` the API server
  evaluates the conditions itself. With `cedar` it sends them in an `AuthorizationConditionsReview` to
  `/conditionsreview`, where the webhook evaluates them on the object of the write. Each run checks the cases
  against their decisions of its response type.
- A conditions review that fails closed (a request that cannot be built, an object that does not fit the schema, a
  decision this webhook did not write, a Namespace it cannot read) is answered with an `evaluationError`; the API
  server then fails the write with HTTP 500, not 403.
- At a conditions review whose conditions read the Namespace of the write, or of a type that declares
  `namespaceMetadata`, the webhook reads the Namespace from the API server as
  `system:authorizer:kubernetes-cedar-authorizer`: `start` makes that user's kubeconfig with
  `kubeadm kubeconfig user`, applies `demo/webhook-rbac.yaml` (`get` on `namespaces`) and sets `KUBECONFIG` in the
  static pod.
- The cases are shared with the integration tests and sit with the policies in `tests/testfiles/` (see its README
  for the format). The cluster's schema is `demo/e2e.cedarschema`; the files that name it (through the link
  `tests/testfiles/e2e.cedarschema`) run, each against the policy set `<name>.cedar` beside it. The webhook reads its
  policies once at start, so it is restarted once per set (21 sets). A file with `kind_e2e_skipped: <reason>` (5 of the 12
  sets of the cases that came from the old unit test `test_is_authorized`, written for no particular cluster, and
  `principal-types`, whose users are nodes and service accounts) or another schema runs only in the integration tests;
  the harness lists it with the reason and does not run it.
- Every case sends its SubjectAccessReview to the API server and must get the case's decision (`cel`), or `on_kind`
  where an authorizer behind the webhook (RBAC) decides. A conditional decision shows there as no opinion, and is
  checked in the same review sent with `spec.authorizationOptions`, whose `status.conditionalDecision` has the
  `ConditionsMap` of the webhook. A case with bodies runs once
  with each, the `allowed` ones and then the `denied` ones, after the body's setup steps: it sends the
  SubjectAccessReview, then the request as the user with the body, and checks the real outcome (2xx or 403), so the
  SubjectAccessReview and the request must agree. After each body the harness deletes, newest first, the objects
  that the setup steps and the request created, also when the case fails, so a case file states no cleanup. A
  failure names its case, its user (random for a case that states none) and its body, `<case-id> allowed[i]` or
  `<case-id> denied[i]` (and its `name`), and so does an error of a step. A case that expects `http_error` (the webhook answers HTTP 500) expects the API server to deny the
  SubjectAccessReview with the webhook's body in the evaluation error (`failurePolicy: Deny`).
- The client is `kube` (`src/api.rs`): `Api<DynamicObject>` for the requests, and a client with `impersonate` and
  `impersonate_groups` for each user, plus the headers `Impersonate-Uid` and `Impersonate-Extra-<key>` for a uid and
  extra values (kube has no setting for them).
- A pending case is kept out of the run. It is listed in the summary and never counted as passed.
- The summary line gives the cases that run, the pending cases and the files not run on kind. A run of all the
  files fails with exit code 2 unless the cases that run, the pending cases, the bodies and the cases with
  `sar_only` are the counts in `src/e2e.rs` (`RUNNING_CASES`, `PENDING_CASES`, `BODIES`, `SAR_ONLY_CASES`), so a
  dropped case or one that turns pending fails it.
- `--repeat N` runs every live case N times; all runs must pass.

Exit codes: 0 every live case passed, 1 a case failed, 2 setup error (including a live case that did not run, a
run in which a case did not send its SubjectAccessReview: the summary prints the number sent, which must be the number
of runs, and an object that a step or a request created and that is still there after the cases, which a skipped
deletion leaves).

## Host notes

- When the docker daemon reports cgroup v1 (`docker info -f '{{.CgroupVersion}}'`), the tool gives the kubelet
  `failCgroupV1: false` and uses cgroupfs for the kubelet and containerd (needed by this Kubernetes version); on
  cgroup v2 it keeps kind's defaults. The daemon decides, not the host: Docker Desktop runs it in a VM.
- The node image is rebuilt by `make node-image` and is not cached by the tool.

## Follow-ups

- A random policy generator (Cedar and, eventually, Kubernetes RBAC) that traces each allow, deny or conditional
  decision back to the reason it was given. For example, an allow means at least one permit policy matched and no
  forbid policy did. The generated policies and requests would run against the same checks as the cases.
- Generate documentation and example guides from `tests/testfiles`, so that every example policy shown has a case
  that runs.
- Run the other 5 sets of the cases of the old unit test `test_is_authorized` on kind: they are written for no particular cluster, and
  on kind the Node authorizer, RBAC and the `matchConditions` of the webhook decide their users, so they have
  `kind_e2e_skipped`.
- Run the kind tests in CI once per response type (the workflow runs them with `cel` only).
