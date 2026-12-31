# kubernetes-cedar-authorizer

Proof of concept integrating [Cedar] with [Kubernetes], leveraging in particular
the [Typed Partial Evaluation feature] of Cedar, in order to unify Kubernetes
authorization and admission request stages. The design for this work is found in
my [MSc thesis], please read that work to understand the context. Slides from
the MSc thesis presentation are available [here][thesis-presentation].

This project is intended to be merged into
[Cedar Access Control for Kubernetes] when/if this experiment proves viable. In
addition, this project serves as a temporary playground for experimenting with
how/if Kubernetes could add support for Conditional Authorization, discussed for
example in this [SIG Auth meeting]. Hopefully, a Kubernetes Enhancement Proposal
could be written for the Conditional Authorization, given promising enough
results here and/or later in Cedar Access Control for Kubernetes.

Let Lucas know if you have feedback or ideas.

**NOTE:** This project is an experiment, and is not yet ready for production
use. Do not under any circumstances use it in production. This is not an Upbound
product.

## Context

By design, Kubernetes authorization operates only on _metadata_, on attributes
that can be inferred from the URL without deserializing the request payload.
This means that Kubernetes authorizers can offer users pretty limited
expressitivity. However, later in the admission stage, more data is available,
for example, the request body and currently stored object in etcd. In order to
write an authorization policy which targets both metadata and data, a user must
use two different paradigms: Kubernetes RBAC and ValidatingAdmissionPolicy (VAP).

Even though the policy author would manage to coordinate the two policy types to
yield a unified result, there are limitations, due to e.g. admission only being
invoked for write requests. In addition, it is hard to understand what the
effective set of access is, if one takes both RBAC and admission into account.

The idea with this project is to experiment with and demonstrate how Kubernetes
authorization and admission could get new capabilities and an improved UX by
integrating with Cedar.

## Motivation

- Allow one uniform user interface across both authorization and admission.
  Allow a policy author to write an authorization policy that only applies if
  some property of the request payload, stored object in etcd, or namespace
  metadata holds. For example,
  - only allow a principal to create `CertificateSigningRequests` with a given
    signer, or
  - only allow a principal to update a resource as long as a sensitive field is
    not changed, or
  - only allow a principal to issue a `ServiceAccount` token with a given
    audience, or
  - only allow a controller to use a specific finalizer.
- Allow limiting the lists and watches to only return resources with certain
  field and label values, using the exact same syntax as for write requests.
  - For example, only allow Gateway/Ingress controllers to list `Secrets` of
    `.type=kubernetes.io/tls` and/or with label `ingress-bindable=true`
  - This is basically a uniform interface for expressing policies using the
    [Authorize with Selectors KEP]
- Allow more expressiveness than RBAC's
  `bound_rule1 || bound_rule2 || ... || bound_ruleN`, where a rule is logically
  `api_group_matches && combinedresource_matches && namespace_matches && name_matches`.
  - Allow binding some data from the user in the condition for what
    kind of resource matches.
  - For example, only allow a node agent to handle resources where
    `.spec.nodeName=<bound-node>`.
  - Allow string matching (principal name, resource name(space)) by prefix or suffix.
  - Absence of prefix matching is discussed in [kubernetes#122154] and
    [kubernetes#56582] (for better and worse, subdiving namespaces is still not
    a good idea).
- Expose the UserInfo `uid` and `extra` fields to the policy author.
- Allow for more fine-grained impersonation. Today, one can only express whether
  a principal can impersonate a given UserInfo attribute independently of all
  other impersonated values. In addition, it is not possible to constrain the
  impersonation to only apply for a given verb or resource.
  - [Constrained Impersonation] is useful e.g. for letting a node agent
    impersonate the node it is running on to get access to a limited set of the
    node's linked resources (e.g. Pods, Secrets, etc.)
  - Combining fine-grained impersonation with string prefix matching allows for
    limiting the permissions of an authenticating front proxy (e.g.
    [kube-oidc-proxy]). Without prefix matching, most likely the RBAC rule
    giving the front proxy ability to impersonate allows impersonating all
    groups, including `system:masters` which gives effectively root cluster
    access, which is most likely not desired.
- Make authoring a policy across authorization and admission stage atomic. In
  other words, make it impossible for e.g. the RBAC (allow) rule to apply when
  the VAP (deny) rule does not (yet).
- Allow restricting the names that can be used when creating an API object
  (including when using `generateName`) [kubernetes#54080]
- Potentially, in the future, allow for writing a limited set of deny rules.

## Goals

- 100% compability with Kubernetes RBAC
- Support any built-in Kubernetes and CRD resource and subresource.
- Fast, bounded policy evaluation time.
- Seamless integration with the Kubernetes API server: the conditions of a
  conditional answer are residual Cedar policies, which the webhook evaluates on
  the object of the write when the API server asks (`/conditionsreview`).
- Improve the user experience for policy authors, e.g. by instant feedback
  (validation, syntax highlighting, autocompletion, and linting) in the IDE
  (e.g. VS Code)
- Support writing policies simultaneously against multiple API versions of the
  API object, and seamless up- and downgrades.
- Privilege escalation prevention support.
- Allow [mathematical analysis] of the Kubernetes authorization state using SMT
  solvers, based on the [Cedar Symbolic Compiler].
  - This allows e.g. for finding logical inconsistencies in the policies,
    checking if a refactor was done correctly (are the policies before
    mathematically equivalent to the policies after), and more.
- Allow for principal and resource querying, that is, asking for example:
  - "What resources can principal P perform what actions on?"
  - "What principals can perform what actions on resource R?"
  - This is useful for auditing that the end result of all policies combined
    indeed are the desired result.
- Allow increasing expressivity without forcing the cluster administrator to
  build their custom webhook authorizer, which is (understandably) not supported
  in most hosted Kubernetes distributions.
- Don't reinvent the wheel. Use the unique strengths of Cedar, and the vast
  effort that have gone into SMT solver implementation and research.

## Why Cedar?

Cedar is an authorization engine and policy language that is designed to be
expressive, fast, safe, analyzable. The language has a [formal specification],
and the implementation is [formally verified to conform] to the specification.
[Cedar is open source], Apache 2.0 licensed, and is in the
[process of being donated to the CNCF]. Effectively, Cedar is a stateless
authorization library, written in Rust, and can thus be integrated into almost
any environment. This project utilizes Cedar to solve challenges encountered in
Kubernetes authorization.

See the [Cedar website] for more information. In Lucas' opinion, the best
resource on how Cedar works and is designed in detail, is the
[Cedar OOPSLA paper].

A couple of critical features of Cedar are:

- The [Typed Partial Evaluation feature], which (while only supplying metadata)
  empowers denying such requests, where there is either at least one deny policy
  that is guaranteed to evaluate to true, or all allow policies are guaranteed
  to evaluate to false.
- The [Cedar Symbolic Compiler], which translates Cedar policies into
  mathematical logic, more precisely, [SMT-LIB] format.
- The typed schema, which allows for type-safe policies, and for the policy
  author to reason about the policy in the IDE using the [Cedar IDE plugin].

## Quickstart

You need `docker` (or a CLI-compatible alternative, activate with e.g.
`DOCKER=podman make ...`), `make`, a Rust toolchain (the cluster is created by
the tool in `tests/e2e`), [kind] v0.33.0 and [kubectl], for
example through [Homebrew] on macOS:

```console
$ brew install kind kubectl
...
$ kind version
kind v0.33.0 go1.26.7 darwin/arm64
```

Build the kind node image of Kubernetes v1.38.0,
`kindest/node:v1.38.0-conditional-authorization`, from the release tarball. No
Kubernetes checkout is needed: `make node-image` downloads the server tarball
pinned in `demo/versions.env`, checks its sha512, and builds the image with
kind. The first release with conditional authorization is v1.38, and kind
publishes no node image for it.

```bash
make node-image
```

Finally, we are ready to build the webhook image, start kind with it, and run
the demo:

```bash
make kind
make demo
```

`make demo` runs `demo/demo.sh`, which sends the `kubectl` commands below, and
fails if an outcome differs from the one described.

`make kind` runs `start` of the cluster tool in `tests/e2e` (see
[tests/e2e/README.md](./tests/e2e/README.md)) with the policies
`demo/e2e.cedar` and the schema `demo/e2e.cedarschema`; `make kind-delete`
deletes the cluster. Run `make kind` again after a change: it reuses the
cluster and restarts the webhook only when its image, policies or schema
changed. kind writes the credentials of the cluster to
`.e2e/kubernetes-cedar-authorizer/kubeconfig.yaml`, not to `~/.kube/config`;
`./kubectl.sh get pods -A` runs kubectl with it (`CLUSTER=<name>` for another
cluster that the tool made). When the docker daemon uses cgroup v1,
the tool sets the kubelet and containerd up for it. The webhook runs as a
static pod on the control-plane node, listens on `127.0.0.1:8443`, and
requires a client certificate of the cluster's throwaway CA, which the API
server presents.

For a quick demo using the provided schema and policy, you can also run the
commands by hand:
```bash
export KUBECONFIG=$PWD/.e2e/kubernetes-cedar-authorizer/kubeconfig.yaml

# Create a SelfSubjectAccessReview checking if alice can create a secret
kubectl create --as alice -f - -o yaml << EOF
apiVersion: authorization.k8s.io/v1
kind: SelfSubjectAccessReview
spec:
  resourceAttributes:
    version: "v1"
    group: ""
    resource: secrets
    verb: create
    namespace: default
EOF

# Fail to create a generic secret, as no policy allows this
kubectl create secret --as alice generic basic-secret --type=Opaque --from-literal=username=alice --from-literal=password=supersecret

# Succeed in creating a basic-auth secret, as there is a conditional policy allowing this
kubectl create secret --as alice generic basic-secret --type=kubernetes.io/basic-auth --from-literal=username=alice --from-literal=password=supersecret -o yaml

# Fail to get secrets unconstrained, as no policy allows this
kubectl get secrets --as alice

# Succeed in listing secrets with a field selector, as there is a conditional policy allowing this
kubectl get secrets --as alice --field-selector type=kubernetes.io/basic-auth -o yaml
```

Then, follow the [getting started guide]. To build and test the code, see [DEVELOPING.md].

### Running the webhook

The webhook serves `POST /authorize` (SubjectAccessReview), `POST /conditionsreview`
(AuthorizationConditionsReview), `GET /healthz` and `GET /readyz`, over HTTP/1.1 and TLS. It reads its settings
from the environment at start:

| Variable | Meaning |
|---|---|
| `LISTEN_ADDR` | Address to listen on. Default `127.0.0.1:8443` (loopback). |
| `PORT` | Alias kept from earlier versions: `PORT=<n>` alone means `LISTEN_ADDR=127.0.0.1:<n>`. Setting both is an error. Earlier versions listened on `0.0.0.0:$PORT`; to listen on other interfaces, set `LISTEN_ADDR`. |
| `TLS_CERT_PATH`, `TLS_KEY_PATH` | The server certificate and key (PEM). |
| `CEDAR_CLIENT_CA_FILE` | CA certificates (PEM). If set, a client must present a certificate one of them signed, or the TLS handshake fails. |
| `CEDAR_ALLOW_UNAUTHENTICATED` | `1` allows a non-loopback `LISTEN_ADDR` without `CEDAR_CLIENT_CA_FILE`; any client that reaches the address is then served. Without it, a non-loopback address without a client CA is a start-up error. |
| `CEDAR_SCHEMA_FILE` | The Cedar schema. |
| `CEDAR_POLICY_DIR` | A directory of `*.cedar` files. A directory without any policy, or a template in one, is a start-up error. |
| `CEDAR_POLICY_FILE` | Alias kept from earlier versions: one policy file. Setting both is an error. |
| `KUBECONFIG` | The credential for the Namespace lookup (below). |

`/conditionsreview` trusts the residual policy in the request, so only the API server may reach it: set
`CEDAR_CLIENT_CA_FILE`, always. Loopback without a CA trusts every process in the network namespace, which for a
`hostNetwork` pod is every process of the node, and those can then read Namespace metadata with the webhook's
credential; the webhook warns at start when no CA is set. A client certificate is checked against the CA only: any
certificate that CA signs may call, so use a CA that only the API server's certificate comes from. When
`LISTEN_ADDR` is not loopback, firewall the port to the API server: a connection holds one of the 256 slots while
it shakes hands, for up to 2 s.

The id of a policy is `policy<n>` in a policy file and `<file stem>.policy<n>` in a policy directory, with `n`
counting from 0.

Limits: request bodies up to 8 MiB (413 above); at most one large body (over 256 KiB, or of no announced length)
read, parsed and evaluated at a time (another is answered 503 at once); 1 MiB of the other bodies in flight over all
connections (a request that finds less left than its announced length is answered 503 at once), so a lone request
within the limits is always read; 256 connections (more are closed at once); 2 s for the TLS handshake, 10 s for the request headers,
and 30 s for the body (408). Each review runs in a task of its own: one that panics is HTTP 500. SIGTERM and SIGINT
stop the server. A review that cannot be evaluated is HTTP 500, with the error as the body.

Memory: a review is parsed and evaluated in about 100 times its size, because each JSON value becomes a value in
memory and the object is converted to Cedar entities. Measured on the release build with conditions reviews of a
ConfigMap with many small keys, peak resident memory: 18 MiB idle; 46 MiB for one 256 KiB review; about 730 MiB for
one 8 MiB review; about 115 MiB for the 1 MiB of small reviews in flight (16 × 256 KiB or 64 × 64 KiB at once, the
excess answered 503); 123 MiB for 8 × 1 MiB at once (one is read, seven are answered 503); about 845 MiB for an 8 MiB
review together with the small ones. The cvc5 processes of the reads add about 60 MiB, so the worst case is about
905 MiB. Give the webhook's pod a memory limit of at least 1280 Mi, so that it stays below 80 % of it (the
static pod of the kind cluster sets none). A request answered 503 is a
failure of the webhook to the API server (see `failurePolicy` below).

Any setting that cannot be used (an unreadable file, a policy the engine refuses, a bad address) ends the process
with an error that names it, before the socket is bound.

The API server's authorization configuration for this webhook should use `failurePolicy: Deny`: the answers that
are not a decision (400 for a body that is no review, 413, 408, 503, 500) are then a Deny; with
`failurePolicy: NoOpinion` they would be NoOpinion where a forbid could apply. The conditions endpoint fails closed
in the API server either way.

### Reads

A `get`, `list`, `watch` or `deletecollection` whose policies partial evaluation leaves open is decided from the
objects it can return: the selection, which holds for the objects of the request's name and namespace and of every
selector requirement the schema can express. The webhook asks cvc5 two questions about it: no forbid applies to (or
errors on) a selected object, and some permit holds for each. Both must hold for an Allow; otherwise the answer is no
opinion. When the second fails, a third question picks the reason, within the same time: no permit holds for any
selected object ("no allow policy matched"), or some selected objects are not allowed ("the selectors also select
objects that the policies do not allow"; also when the third question has no answer). A requirement the schema cannot express is left out, which can only make an allow harder. At most 8 label
requirements and 16 field requirements are read (the first ones), a requirement with more than 16 values is left
out, and so is one that would pass 32 values over all requirements (the label ones counted first; `Exists` counts
one; a `DoesNotExist` requirement is refused with HTTP 500 today, so it never reaches the count). A requirement is left out whole, never one value of it. A read in any version (`*`) is
judged on every version its objects may be returned in: a forbid on a typed field of any declared version applies to
it.

The solver runs as a pool of at most 4 cvc5 processes (`CVC5`, default `cvc5` on `PATH`), with 2 s per question and
the schema compiled once at start. A read the solver does not answer (a timeout, an error, no cvc5) is HTTP 500, so
the API server's `failurePolicy` decides. A solver that timed out is killed and its slot is free at once, so a slow
read costs only itself; a solver that answers with an error is killed and the question asked once more on another.
No cvc5 process is used past 40 s of age, before its 60 s time limit ends it. Measured on the generated schema with 23
forbids open on a list (release build): the hardest selection within the limits is answered in about 0.6 s (median),
and any read there has a tail of 1 to 1.4 s, once 2 s (an HTTP 500), that the forbids cause, not the selection. The 4 solvers answer about 40 light reads a second; a
burst of more than about 80 reads at once waits past the 2 s for a solver, and those reads are HTTP 500. The webhook's
`timeout` in the authorization configuration must leave room for the questions, 4.5 s at most (the local flow and
the kind harness use 10s).

### The Namespace of a write

A policy can read the Namespace of a write: `resource.namespaceMetadata` on a
schema whose resource type declares it, or `resource.namespace.name` and
`resource.namespace.metadata` on the generated schema, where the namespace is the
entity `k8s::Namespace`. Such a write gets a conditional answer, and at
`/conditionsreview` the webhook reads the Namespace from the API server: one
`GET`, uncached, with a 2s timeout. For that the webhook needs:

- a credential: the kubeconfig at `KUBECONFIG` (`make kind` creates
  `webhook-credential.yaml` for the user
  `system:authorizer:kubernetes-cedar-authorizer`, and the static pod sets
  `KUBECONFIG` to it);
- `get` on `namespaces`, cluster-wide, for that user (`demo/webhook-rbac.yaml`).

Without them, or when the Namespace cannot be read (an error, a timeout, a 403,
a 404), the review answers the failure decision of its conditions: such writes
are not allowed by this webhook. A `KUBECONFIG` that is set but cannot be read
(a missing file, a kubeconfig that does not parse) stops the webhook at start,
`/authorize` included; without `KUBECONFIG` it starts and takes no other
credential of its environment. A write whose conditions read neither the
Namespace nor the namespace entity is evaluated without a lookup, also on a type
that declares `namespaceMetadata`, so it needs no credential.

A read (get, list, watch, deletecollection) on a type that declares
`namespaceMetadata` is not given the Namespace: a forbid that reads
`resource.namespaceMetadata` makes the read NoOpinion, in every namespace, never
Allow past it. A forbid whose body is a bare Bool of it (such as
`resource.namespaceMetadata.deleted`) makes such a read HTTP 500 instead, which
fails closed. A request that falls back to the untyped `k8s::Resource` does not
see `namespaceMetadata` at all, so such a forbid does not apply to it: a get on
a connect subresource (pods/log, pods/proxy, services/proxy, pods/exec,
pods/attach, pods/portforward), group or resource `*`, a custom verb (such as
escalate or bind), and a resource the schema does not know.

## Layout

- `crates/k8s-apiserver-authz` (`k8s-apiserver-authz`): what mirrors the authorization interface of the Kubernetes API server: the SubjectAccessReview types.
- `crates/core` (`kca-core`): the authorization engine: a request in, a decision out. It reads a SubjectAccessReview into the attributes of a request. It decides with Cedar policies, which only its module `cedar_adapter` names; it has no HTTP, no files and no solver process.
- `crates/schema` (`kca-schema`): generates the Cedar schema from the API server's OpenAPI and discovery data (`schema_gen`).
- `crates/symcc` (`kca-symcc`): the check of the reads that are decided from the objects they select, with Cedar's symbolic compiler and a pool of cvc5 processes.
- `crates/webhook` (`kca-webhook`): the webhook server, binary `kubernetes-cedar-authorizer`: HTTP, TLS, and the files it loads.

## Frequently Asked Questions

### How does this project differ from the [Cedar Access Control for Kubernetes] project?

This project:

- Provides the policy author with a uniform interface for expressing policies.
  In the current Cedar Access Control for Kubernetes, the policy author must
  author policies for authorization and admission separately.
- Allows read and write policies to be authorized in a uniform way.
- Showcases how atomically applicable policies can be written and enforced by
  the Kubernetes core API server (as per the
  [conditional authorization of Kubernetes v1.38]), instead of by twice by the webhook
  (both at authorization and admission time).
- Is written in Rust; Cedar Access Control for Kubernetes is written in Go.
- Is aimed to be donated and merged into the
  [Cedar Access Control for Kubernetes] project, if this experiment proves
  valuable, and when Cedar is donated to the CNCF.

[Cedar]: https://github.com/cedar-policy/cedar
[Kubernetes]: https://github.com/kubernetes/kubernetes
[MSc thesis]: https://github.com/luxas/research/blob/main/msc_thesis.pdf
[Cedar Access Control for Kubernetes]: github.com/cedar-policy/cedar-access-control-for-k8s
[Typed Partial Evaluation feature]: https://github.com/cedar-policy/rfcs/blob/main/text/0095-type-aware-partial-evaluation.md
[thesis-presentation]: https://speakerdeck.com/luxas/usable-access-control-in-cloud-management-systems
[SIG Auth meeting]: https://youtu.be/Clg-rz9qlUA
[Constrained Impersonation]: https://github.com/kubernetes/enhancements/pull/5285
[kube-oidc-proxy]: github.com/TremoloSecurity/kube-oidc-proxy
[kubernetes#122154]: https://github.com/kubernetes/kubernetes/issues/122154
[kubernetes#56582]: https://github.com/kubernetes/kubernetes/issues/56582
[kubernetes#54080]: https://github.com/kubernetes/kubernetes/issues/54080
[Authorize with Selectors KEP]: https://github.com/kubernetes/enhancements/tree/master/keps/sig-auth/4601-authorize-with-selectors
[mathematical analysis]: https://aws.amazon.com/blogs/opensource/introducing-cedar-analysis-open-source-tools-for-verifying-authorization-policies/
[Cedar Symbolic Compiler]: https://github.com/cedar-policy/cedar/tree/main/cedar-policy-symcc
[Cedar website]: https://www.cedarpolicy.com/en
[formal specification]: https://github.com/cedar-policy/cedar-spec/
[formally verified to conform]: https://aws.amazon.com/blogs/opensource/lean-into-verified-software-development/
[Cedar is open source]: https://github.com/cedar-policy/cedar
[process of being donated to the CNCF]: https://github.com/cncf/sandbox/issues/371
[Cedar OOPSLA paper]: https://www.amazon.science/publications/cedar-a-new-language-for-expressive-fast-safe-and-analyzable-authorization
[SMT-LIB]: https://smt-lib.org/
[Cedar IDE plugin]: https://github.com/cedar-policy/vscode-cedar/
[conditional authorization of Kubernetes v1.38]: https://github.com/kubernetes/kubernetes/tree/v1.38.0
[Homebrew]: https://brew.sh/
[kind]: https://kind.sigs.k8s.io/
[kubectl]: https://kubernetes.io/docs/tasks/tools/#kubectl
[getting started guide]: ./docs/GETTING_STARTED.md
[DEVELOPING.md]: ./DEVELOPING.md