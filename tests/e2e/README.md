# The kind cluster tool

The package `e2e` in this directory (a member of the cargo workspace at the root) creates and deletes the kind
cluster whose API server asks the Cedar webhook. It is the only way to create that cluster: `make kind` and
`make kind-delete` run it.

```sh
make node-image          # once: the kind node image kindest/node:luxas_conditional_authz_4_latest
make kind                # builds the webhook image, then: cargo run -p e2e -- start --webhook-image <image>
make kind-delete         # cargo run -p e2e -- stop
```

`cargo run -p e2e -- start --help` lists the options: the cluster name (`KIND_CLUSTER`, default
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

## Host notes

- On a host with cgroup v1 the tool gives the kubelet `failCgroupV1: false` and uses cgroupfs for the kubelet and
  containerd (needed by this Kubernetes version); on cgroup v2 it keeps kind's defaults.
- The node image is rebuilt by `make node-image` and is not cached by the tool.
