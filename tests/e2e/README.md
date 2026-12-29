# The kind cluster tool

The package `e2e` in this directory (a member of the cargo workspace at the root) creates and deletes the kind
cluster whose API server asks the Cedar webhook. It is the only way to create that cluster: `make kind` and
`make kind-delete` run it.

```sh
make node-image          # once: the kind node image kindest/node:luxas_conditional_authz_4_latest
make kind                # builds the webhook image, then: cargo run -p e2e -- start --webhook-image <image>
make kind-delete         # cargo run -p e2e -- stop
```

Run it from the root of the repository: the paths it takes, and their defaults, are relative to the current
directory.

`cargo run -p e2e -- start --help` lists the options: the cluster name (`KIND_CLUSTER`, default
`kubernetes-cedar-authorizer`), the webhook image (`WEBHOOK_IMAGE`), the node image (`NODE_IMAGE`), the policy and
schema files (default `demo/e2e.cedar` and `demo/e2e.cedarschema`), the response type (default `cel`) and the work
directory (default `./.e2e`).

Needs docker, kind v0.33.0 and a Rust toolchain.

## What `start` does

- Creates the cluster with kind, with throwaway certificates and the configuration in `<workdir>/<name>`. The
  directory `<workdir>/<name>/mount` is mounted into the node at `/kubernetes-cedar-authorizer`.
- Loads the webhook image into the node (`kind load docker-image`) and runs the webhook as a static pod on
  `https://127.0.0.1:8443`, then waits until it is ready. The pod names the image by its id, which pins the exact
  image (an image loaded with `kind load` has no registry digest in the node).
- Run again, it reuses the running cluster of the same name: it writes the configuration, the policies and the
  schema again, loads the image, and replaces the static pod only when the image id, the policies or the schema
  changed. A cluster that this work directory did not make, or made with another configuration (another node image,
  for example), is an error; `make kind-delete` deletes it.
- The API server asks the webhook between the Node and RBAC authorizers, for every user except the `system:` users,
  the admins of kind and the service accounts outside the namespace `e2e-ns` (`matchConditions`), so the control
  plane never depends on it. `failurePolicy` is `Deny`.
- kind writes the credentials of the cluster to `<workdir>/<name>/kubeconfig.yaml` (context `kind-<name>`), never to
  `~/.kube/config`.

## Host notes

- On a host with cgroup v1 the tool gives the kubelet `failCgroupV1: false` and uses cgroupfs for the kubelet and
  containerd (needed by this Kubernetes version); on cgroup v2 it keeps kind's defaults.
- The node image is rebuilt by `make node-image` and is not cached by the tool.
