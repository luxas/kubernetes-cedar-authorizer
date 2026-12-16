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
- Seamless integration with the Kubernetes API server, and the existing CEL
  infrastructure, by converting from Cedar to CEL where needed.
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
- Don't reinvent the wheel. Use the unique strengths of Cedar and CEL, and the
  vast effort that have gone into SMT solver implementation and research.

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
`DOCKER=podman make ...`), `make`, `openssl`, [kind] v0.33.0 and [kubectl], for
example through [Homebrew] on macOS:

```console
$ brew install kind kubectl
...
$ kind version
kind v0.33.0 go1.26.7 darwin/arm64
```

Build the kind node image of Kubernetes v1.38.0-rc.0, which has conditional
authorization behind the `ConditionalAuthorization` feature gate. `make node-image`
downloads the release tarball, checks its sha512 (`localdev/versions.env`) and runs
`kind build node-image`:

```bash
make node-image
```

Finally, we are ready to build the webhook image, start kind with it, and run
the demo:

```bash
make kind
make demo
```

`make demo` runs the `kubectl` commands below, and fails if an outcome differs
from the one described.

`make kind` runs `make certs`, which writes throwaway certificates to `localdev/mount/certs`: a CA, the
webhook's server certificate and the API server's client certificate. The webhook runs as a static pod on
the control-plane node, listens on `127.0.0.1:8443`, and requires a client certificate of that CA. The
policies are the `*.cedar` files of `localdev/mount/policies`.

`make kind` detects a host with cgroup v1 (`stat -fc %T /sys/fs/cgroup` prints
`tmpfs`) and then enables the cgroup v1 settings in `localdev/kind.yaml`.
Override the detection with `CGROUP_V1=1` or `CGROUP_V1=`.

For a quick demo using the provided schema and policy, you can also run the
commands by hand:
```bash
# Create a SelfSubjectAccessReview checking if alice can create a secret (--validate=false: client-side
# validation lists CRDs, a read, which alice may not do)
kubectl create --as alice --validate=false -f - -o yaml << EOF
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

# Succeed in listing secrets with a field selector, as the policy allows every secret the selector can return
kubectl get secrets --as alice --field-selector type=kubernetes.io/basic-auth -o yaml
```

The [getting started guide] describes the SubjectAccessReview wire before v1.38. To build and test the code, see [DEVELOPING.md].

## Layout

- `crates/schema` (`kca-schema`): generates the Cedar schema from the API server's OpenAPI and discovery data (`schema_gen`).
- `crates/webhook` (`kca-webhook`): the webhook server, binary `kubernetes-cedar-authorizer`. It answers with `kca-core`.
- `crates/core` (`kca-core`): the decision types, the Cedar authorizer for writes with the Kubernetes entity builder, and the `KubernetesAuthorizer` interface.

## The webhook

The webhook speaks the conditional authorization API of Kubernetes v1.38:

- `POST /authorize`: a `authorization.k8s.io/v1` SubjectAccessReview. A client that handles all five decision types
  (`spec.authorizationOptions.handledDecisionTypes`) can get a conditional answer in `status.conditionalDecision`; any
  other client gets the fold of it (Deny if a Deny condition could apply, else NoOpinion). A forbid that matches
  outright is answered NoOpinion with the reason `no allow policy matched, or a forbid policy matched` (`status.denied`
  is unset), as the earlier webhook answered it, so a later authorizer such as RBAC still decides; a forbid that may
  apply is sent as a NoOpinion condition (`noOpinionConditions`), which makes the webhook abstain when it holds.
- `POST /conditionsreview`: an `authorization.k8s.io/v1alpha1` AuthorizationConditionsReview, answered with a decision the
  conditions allow.
- `GET /debug/counters`: conditions reviews per user, only with `CEDAR_DEBUG_COUNTERS=1` (404 otherwise).
- `GET /healthz`, `GET /readyz`.

It serves HTTP/1.1 over TLS and reads its settings from the environment at start:

| Variable | Meaning |
|---|---|
| `LISTEN_ADDR` | Address to listen on. Default `127.0.0.1:8443` (loopback). |
| `PORT` | Alias kept from earlier versions: `PORT=<n>` alone means `LISTEN_ADDR=127.0.0.1:<n>`. Setting both is an error. Earlier versions listened on `0.0.0.0:$PORT`; to listen on other interfaces, set `LISTEN_ADDR`. |
| `TLS_CERT_PATH`, `TLS_KEY_PATH` | The server certificate and key (PEM). |
| `CEDAR_CLIENT_CA_FILE` | CA certificates (PEM). If set, a client must present a certificate one of them signed, or the TLS handshake fails. |
| `CEDAR_ALLOW_UNAUTHENTICATED` | `1` allows a non-loopback `LISTEN_ADDR` without `CEDAR_CLIENT_CA_FILE`; any client that reaches the address is then served. Without it, a non-loopback address without a client CA is a start-up error. |
| `CEDAR_SCHEMA_FILE` | The Cedar schema. |
| `CEDAR_POLICY_DIR` | A directory of `*.cedar` files, read in file name order. A directory without any policy is a start-up error. |
| `CEDAR_POLICY_FILE` | Alias kept from earlier versions: one policy file. Setting both is an error. |
| `CEDAR_DEBUG_COUNTERS` | `1` turns on `GET /debug/counters`. |
| `CEDAR_READ_SOLVER_TIMEOUT_MS` | The bound on one solver query of a read, 1 to 3000, default 2000. A read asks up to two queries; its answer takes at most twice this plus half a second, which must stay below the webhook `timeout` of the API server's authorization configuration. `CVC5` names the cvc5 binary (default `cvc5` on `PATH`). |

`/conditionsreview` trusts the residual policy in the request, so only the API server may reach it: keep the
loopback address or set `CEDAR_CLIENT_CA_FILE`.

A policy's `@id` annotation is its id. Without one, the id is `policy<n>` in a policy file and `<file stem>.policy<n>` in
a policy directory, with `n` counting from 0. Ids must be unique, not empty and without a backslash.

Limits: request bodies up to 8 MiB (413 above), 32 MiB of request bodies in flight over all connections (a request
that finds less left than its announced length, or than 8 MiB if it announces none, is answered 503 at once), 256
connections (more are closed at once), 10 s for the TLS handshake and for the request headers, and 30 s for the body
(408). Bodies take at most twice the 32 MiB in memory (a body that arrives in several chunks is copied once), so
64 MiB plus the process and the evaluations, inside the 256 Mi limit of the static pod in `localdev`. SIGTERM and
SIGINT stop the server.

Any setting that cannot be used (an unreadable file, a policy that does not validate, a bad address) ends the process
with an error that names it, before the socket is bound.

The API server's authorization configuration for this webhook must use `subjectAccessReviewVersion: v1` (a
SubjectAccessReview of another version is a 400) and `failurePolicy: Deny`. The answers that are not a decision
(400 for a body that is no review, 413 for one above 8 MiB, 408 for a body slower than 30 s) are then a Deny; with
`failurePolicy: NoOpinion` they would be NoOpinion where a forbid could apply. The conditions endpoint fails closed in
the API server either way. A client certificate is checked against the CA only: any certificate that CA signs may
call, so use a CA that only the API server's certificate comes from.

What the SubjectAccessReview carries is decided at authorization; an optional attribute it does not carry (a `uid`
the user does not have, the namespace of a cluster-scoped request) stays open and is decided at admission from the
AdmissionRequest. The two agree, except when a Namespace is created: the SubjectAccessReview then has no namespace and
no name. With `metadata.name`, the AdmissionRequest carries the object's name as both (`handlers/create.go:152-157` in
v1.38.0-rc.0); with `generateName`, both stay empty in the AdmissionRequest, because the name is generated later
(`registry/generic/registry/store.go:619-625`), and only the object has it. A policy on a Namespace create should
therefore test `resource.name`, which comes from the object, not `resource.namespace`.

The schema is the one the schema generator (`crates/schema`) writes: the principals, and one entity type per resource
and subresource, with `apiGroup`, `resourceCombined`, `name`, `namespace` (a `k8s::Namespace` entity whose id is the
namespace name), and `request` and `stored` holding the new and the old object, with its `apiVersion`, `kind` and
`metadata`, under its API version (`resource.request.v1.type`). A namespace of the schema carries
`@apiGroup("<group>")` (`""` for the core group), and in it the entity type `<resource>` describes a resource and
`<resource>_<subresource>` its subresource: `core::pods`, `core::pods_exec`, `apps::deployments`. The builder fills
every attribute an entity type declares, so a hand-written schema with `resource`, `subresource` and `namespace` as
strings works too. See `localdev/mount/e2e.cedarschema` for the generated schema.

Writes (`create`, `update`, `patch`, `delete`, `deletecollection`, `impersonate`,
`unsafe-delete-ignore-read-errors`) can get conditions, which are Cedar residual policies. Reads (`get`, `list`,
`watch`) never get conditions: no enforcement point evaluates them for a read. What partial evaluation leaves open
for a read is answered with [SymCC] and cvc5 (the solver pool of `cedar-policy-symcc`), over the objects the label
and field selectors and the name and namespace of the request can match:

- Deny if a `forbid` may apply to one of those objects, or if the solver gives no answer while a `forbid` is open;
- Allow if every one of those objects is permitted;
- NoOpinion otherwise, and whenever the solver gives no answer and no `forbid` is open.

A selector requirement the schema cannot express (an undeclared field or label key) is left out, so the read is
judged as a broader one; with the version `*`, the selectors cannot narrow the objects at all. For the same reason
only the first 16 label requirements and the first 16 field requirements are read, and a requirement with more than
16 values is left out: a larger selector costs the solver no more than one at these limits, and it is never
allowed on the strength of a requirement that was not read. A type the schema
gives no `namespace` is cluster-scoped. Each solver query is bounded by `CEDAR_READ_SOLVER_TIMEOUT_MS`; without
cvc5 the webhook starts, logs a warning, and allows no read that needs the solver.

A read whose selectors match no object at all (such as `spec.nodeName In [a]` together with `spec.nodeName In [b]`)
reads nothing. It is Allow when some `permit` is open for the request, because every object of an empty selection
is then permitted, and NoOpinion when none is open. Both answers grant access to no object.

The `namespaces` resource must map to an entity type that declares `namespace`: the API server sets the namespace of
a request for a Namespace to its own name, and a request that names a namespace for a type without one is Deny.

The verb `*`, constrained impersonation and non-resource requests are answered NoOpinion. `docs/GETTING_STARTED.md` and `docs/impersonation.md` describe the
SubjectAccessReview wire before v1.38.

## Frequently Asked Questions

### How does this project differ from the [Cedar Access Control for Kubernetes] project?

This project:

- Provides the policy author with a uniform interface for expressing policies.
  In the current Cedar Access Control for Kubernetes, the policy author must
  author policies for authorization and admission separately.
- Allows read and write policies to be authorized in a uniform way.
- Showcases how atomically applicable policies can be written and enforced by
  the Kubernetes core API server (as per Lucas'
  [conditional_authz_4 Kubernetes branch]), instead of by twice by the webhook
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
[conditional_authz_4 Kubernetes branch]: https://github.com/luxas/kubernetes/tree/conditional_authz_4
[Homebrew]: https://brew.sh/
[kind]: https://kind.sigs.k8s.io/
[SymCC]: https://github.com/cedar-policy/cedar/tree/main/cedar-policy-symcc
[kubectl]: https://kubernetes.io/docs/tasks/tools/#kubectl
[getting started guide]: ./docs/GETTING_STARTED.md
[DEVELOPING.md]: ./DEVELOPING.md