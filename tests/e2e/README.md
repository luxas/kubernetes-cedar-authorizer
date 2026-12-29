# The kind cluster tool

The package `e2e` in this directory (a member of the cargo workspace at the root) creates and deletes the kind
cluster whose API server asks the Cedar webhook. It is the only way to create that cluster: `make kind` and
`make kind-delete` run it.

```sh
make node-image          # once: the kind node image kindest/node:luxas_conditional_authz_4_latest
make kind                # builds the webhook image, then: cargo run -p e2e -- start --webhook-image <image>
make kind-delete         # cargo run -p e2e -- stop
./kubectl.sh get pods -A  # kubectl with .e2e/<cluster>/kubeconfig.yaml (CLUSTER=<name>)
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

## Host notes

- When the docker daemon reports cgroup v1 (`docker info -f '{{.CgroupVersion}}'`), the tool gives the kubelet
  `failCgroupV1: false` and uses cgroupfs for the kubelet and containerd (needed by this Kubernetes version); on
  cgroup v2 it keeps kind's defaults. The daemon decides, not the host: Docker Desktop runs it in a VM.
- The node image is rebuilt by `make node-image` and is not cached by the tool.
