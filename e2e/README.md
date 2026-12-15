# Kind end-to-end harness for the Cedar authorizer

One command brings up a kind cluster on the latest Kubernetes v1.38.0 prerelease with conditional
authorization enabled, points the API server's structured authorization configuration at a
webhook (SubjectAccessReview and AuthorizationConditionsReview), loads the Cedar schema and
policies, runs a table of cases and deletes the cluster.

```sh
e2e/run.sh selftest                                  # harness self-test, stand-in webhook (runs now)
e2e/run.sh cedar --webhook-image IMG --webhook-counters   # the Cedar cases, real webhook
e2e/run.sh cedar                                     # validate the Cedar policies, list the pending cases
e2e/run.sh selftest --profile gate-off               # also: enforcer-off; see harness/run.py --help
```

Nothing under `e2e/` is a Cedar implementation. The Cedar webhook is `crates/webhook`
(`crates/webhook/build-image.sh` builds the image `kca-webhook:<git sha>`); the harness takes its image
as a parameter. `e2e/standin/` is a **stand-in webhook for
the harness self-test only**: it answers from a static per-user rule table and evaluates a toy
condition language, so that every Kubernetes path (both phases, fold-down, failures) can be shown
to work end to end without Cedar.

Requirements: docker, kind v0.33.0, kubectl, go (builds the stand-in, also used in cedar mode as
the CRD conversion fixture), python3 (standard library only), openssl, cargo (policy validator).

## Pinned versions and evidence

| What | Pin | How obtained |
|---|---|---|
| Kubernetes | `v1.38.0-rc.0`, commit `3e91cbdaaa528b0e35c86c33896b6b5f70b8b572` (tag object `00727e5d6e36`) | latest v1.38.0 tag in `git ls-remote --tags https://github.com/kubernetes/kubernetes` on 2026-12-08: alpha.0-3, beta.0, rc.0; no v1.38.0 |
| Server binaries | `https://dl.k8s.io/v1.38.0-rc.0/kubernetes-server-linux-amd64.tar.gz`, sha512 `a51798b9...e894` (full value in `versions.env`) | `build-node-image.sh` downloads it, checks the sha512, then `kind build node-image --type file` |
| kind | `v0.33.0` (latest release; `v0.34.0-alpha` is a prerelease) | must be installed; `build-node-image.sh` refuses another version |
| kind base image | `docker.io/kindest/base:v20260820-69b56db7@sha256:8098fa3cae05bc15d9c4b93a566d19e1f8e65a25e26ebeb993b6cb41142cf791` | kind v0.33.0's default, pinned by digest |
| Node image | `kindest/node:v1.38.0-rc.0-conditional-authorization` (local build) | Docker Hub has no `kindest/node` tag for v1.38 (newest: v1.37.0, v1.37.0-rc.1), so it is built locally; a build takes about a minute |
| cedar-policy (validator) | git rev `99a88d53fd587299d41e2d0c8b9da88632490711` | the repository workspace pin |

Conditional authorization is in the tag (file:line at `v1.38.0-rc.0`):

- Feature gate `ConditionalAuthorization`: `staging/src/k8s.io/apiserver/pkg/features/kube_features.go:100`
  (name), `:416-418` (1.38, Alpha, default false); `pkg/features/kube_features.go:2336`.
- AuthorizationConditionsReview API (`authorization.k8s.io/v1alpha1`):
  `staging/src/k8s.io/api/authorization/v1alpha1/types.go:33` (type), `register.go:47`.
  The SubjectAccessReview side: `staging/src/k8s.io/api/authorization/v1/types.go:239`
  (`authorizationOptions`), `:307` (`conditionalDecision`), `:412` (`AuthorizationOptions`,
  `handledDecisionTypes`), `:541` (`ConditionsAwareDecision`), `:536` (type `Union`).
- Structured authorization configuration `conditionsReview`:
  `staging/src/k8s.io/apiserver/pkg/apis/apiserver/v1/types.go:530,535`; the webhook client uses it only with the gate on,
  `staging/src/k8s.io/apiserver/plugin/pkg/authorizer/webhook/webhook.go:154`.
- Union authorizer: `staging/src/k8s.io/apiserver/pkg/authorization/union/union.go:104`
  (`ConditionsAwareAuthorize`), `:131` (`EvaluateConditions`).
- Conditions enforcer admission plugin `AuthorizationConditionsEnforcer`:
  `staging/src/k8s.io/apiserver/pkg/admission/plugin/authorizer/conditionsenforcer/conditionsenforcer.go:40`,
  registered and ordered after ValidatingAdmissionPolicy in `pkg/kubeapiserver/options/plugins.go:114,193`.
- The run itself confirms it: the self-test sees `conditionalDecision` unions from the API server,
  AuthorizationConditionsReviews arriving at the webhook, and the enforcer's denials.

## What the harness sets up

- kind cluster `kca-e2e` (override `CLUSTER_NAME`), one control-plane node. All kind calls use
  `KUBECONFIG=<workdir>/cluster/kind.kubeconfig`, so `~/.kube/config` is never written. A cluster
  of the same name is deleted before the run. The API server port is
  published on `127.0.0.1` only (random port); nothing else is published.
- API server flags: `--authorization-config=/kca/authorization-config.json`,
  `--feature-gates=ConditionalAuthorization=true` (`false` in profile `gate-off`),
  `--disable-admission-plugins=AuthorizationConditionsEnforcer` in profile `enforcer-off`.
- Authorization chain: `Node`, then the webhook named `cedar`, then `RBAC`. The webhook has
  `failurePolicy: Deny`, `subjectAccessReviewVersion: v1`, `conditionsReview: {version: v1alpha1,
  kubeConfigContextName: conditions}`, and a match condition so that only users `e2e-*` and the
  service accounts of namespace `e2e-ns` are sent to it (the control plane never depends on it).
- The webhook runs as a static pod with host networking on `https://127.0.0.1:8443` inside the
  node; the kubeconfig sends SubjectAccessReviews to `/authorize` and AuthorizationConditionsReviews
  to `/conditionsreview`.
- Test certificates (a CA and a server certificate for 127.0.0.1) are generated with openssl at
  every run under the work directory (`$KIROCREW_SCRATCH/kca-e2e` or `$TMPDIR/kca-e2e`); nothing
  secret is in the repository.
- A second static pod from the stand-in image serves the CRD conversion webhook for the
  `scalablewidgets.example.com` fixture on `127.0.0.1:8444` (a fixture, in both modes).

### What the real webhook must provide (contract for the pending cases)

- A docker image in the local docker (`kind load` copies it), runnable with these environment
  variables (extra ones with `--webhook-env K=V`, arguments with `--webhook-arg`):
  `TLS_CERT_PATH`, `TLS_KEY_PATH` (PEM, under `/kca/certs`; the webhook refuses to start without them),
  `LISTEN_ADDR=127.0.0.1:8443` (default: loopback),
  `CEDAR_SCHEMA_FILE=/kca/schema.cedarschema`, `CEDAR_POLICY_DIR=/kca/policies` (one `.cedar` file
  per case; all are one policy set; policies carry no `@id`, so the webhook gives them the ids
  `<file stem>.policy<n>`, n from 0 in file order, files in the order of their names, before deriving
  condition ids, D-3),
  `CEDAR_RESOURCE_TYPES_FILE=/kca/resource-types.json` (a copy of `cases/cedar-resource-types.json`: a
  JSON list of `{apiGroup, resource, subresource, entityType}`, which resource is which entity type
  of the schema; the schema itself carries no group or resource),
  `CEDAR_CLIENT_CA_FILE=/kca/certs/ca.crt` (the API server must present a client certificate this CA
  signed; the harness's webhook kubeconfig carries `client.crt`/`client.key`),
  `CEDAR_DEBUG_COUNTERS=1` (set by the harness when `--webhook-counters` is given; without it
  `/debug/counters` answers 404).
  Every policy is validated against the schema at start; one that does not stops the webhook with
  an error naming the policy ids.
- `GET /readyz` returning 200 when ready.
- `POST /authorize`: SubjectAccessReview `authorization.k8s.io/v1`; a conditional answer in
  `status.conditionalDecision` (`allowed` false, `denied` false, no `reason`) only when
  `spec.authorizationOptions.handledDecisionTypes` is a superset of all five types (`Allow`, `Deny`,
  `NoOpinion`, `ConditionsMap`, `Union`; Go `SupportsConditionalAuthorization`), otherwise the
  fail-closed fold (Deny if there is a Deny condition, else NoOpinion). `apiVersion` and `kind` are
  echoed. A map beyond the limits of the API server (ids and types domain-prefixed keys, condition
  at most 10240 bytes, description at most 1024, at most 128 conditions in total over the three
  lists, at least one Deny or Allow condition; Go `conditionsmap.go`) is folded too. A body that is no SubjectAccessReview of that version is a 400.
- `POST /conditionsreview`: AuthorizationConditionsReview `authorization.k8s.io/v1alpha1` with
  `response.uid` copied from `request.admissionRequest.uid` and an unconditional `response.decision`
  that the decision it answers allows (`PossibleDecisions`); `apiVersion` and `kind` are echoed. Errors
  answer 200 with such a decision, not 5xx (the client retries a 5xx, E-11).
- `GET /debug/counters` (only with `CEDAR_DEBUG_COUNTERS=1`) returning `{"conditionsReviewsByUser": {"<user>": n}}`; with
  `--webhook-counters` the harness then also checks how many AuthorizationConditionsReviews each
  step caused (`acr_reviews`), as the Kubernetes test does with `webhookEvaluations`, and the run
  total; an endpoint that does not answer is a failure. Without the flag those checks are not
  made: the summary counts them (`acr_checks_skipped`) and the run exits 4 (`PARTIAL`) unless
  `--allow-no-counters` is given.
- The webhook requires `subjectAccessReviewVersion: v1` (a SubjectAccessReview of another version
  is a 400) and `failurePolicy: Deny` in the authorization configuration: the answers that are not
  a decision (400 for a body that is no review, 413 for one above 8 MiB, 408 for a body slower than
  30 s) are then a Deny. With `failurePolicy: NoOpinion` they would be NoOpinion where a forbid could
  apply. The conditions endpoint fails closed in the API server either way. The harness uses both.
- The webhook refuses to start with no policy, and with a `LISTEN_ADDR` that is not loopback unless
  `CEDAR_CLIENT_CA_FILE` is set or `CEDAR_ALLOW_UNAUTHENTICATED=1` is given. A client certificate is
  checked against the CA only: any certificate that CA signs may call, so the CA should be one only
  the API server's certificate comes from.
- The webhook kubeconfig carries the API server's client certificate (`users: apiserver:
  client-certificate/client-key`, made by `gen_certs` from the harness CA). The stand-in ignores it.
  The kubelet cannot present that certificate, so the static pod's readiness probe is a TCP probe;
  the harness itself waits for `GET /readyz` (with the client certificate) before the cases run, and
  the webhook opens its port only after everything is loaded.
- The decision semantics fixed by the Cedar cases: a satisfied forbid is Deny; no permit is
  NoOpinion; a permit and forbid residuals become Allow and Deny conditions (PLAN.md 3.2); an
  erroring permit never allows; an erroring forbid is Deny in both phases (see E-7); name unknown on
  create and deletecollection (D-9); `patch` in `update`, `deletecollection` in `delete` (D-13);
  more than 128 conditions or an object that does not fit the schema fail closed
  (Deny if a forbid could apply, else NoOpinion).
- The shape the schema asks of the entities (`cases/cedar/schema.cedarschema`): the principal has
  `username`, `groups`, `uid` (if the request has one) and `extra` (a record of the declared keys; others are dropped), a
  service account `serviceAccountNamespace` and `serviceAccountName`, a node `nodeName`;
  `request` and `stored` are a record with one attribute per API version, and the object is under the
  version of the admission request's `requestKind` (an error, so Deny or NoOpinion by the usual fold, if the schema has no
  such version); `unsafe-delete-ignore-read-errors` and `impersonate` are actions like the others; the
  name of an object a deletecollection deletes is its stored object's.
- What the SubjectAccessReview carries is folded into the residual policies at authorization; an
  optional attribute it does not carry stays open and is decided at admission from the
  AdmissionRequest. That is the case for a `uid` the user does not have and for an empty namespace
  (a cluster-scoped request): then `userInfo.uid` and `namespace` of the AdmissionRequest are read.
  The API server takes both reviews from the same request, so they agree, except when a Namespace
  is created: the SubjectAccessReview then has no namespace and no name. With `metadata.name` the
  AdmissionRequest carries the object's name as both (`handlers/create.go:152-157` in
  v1.38.0-rc.0); with `generateName` both stay empty in the AdmissionRequest, because the name is
  generated later (`registry/generic/registry/store.go:619-625`), and only the object has it. A
  policy on a Namespace create should therefore test `resource.name` (which comes from the object),
  not `resource.namespace`. Either way it is decided at admission, and a client that does not
  handle conditions gets the fold.

Harness unit tests that need no cluster: `python3 e2e/harness/test_run.py` (the one retry of an
`update` step on 409 Conflict).

## Cases are data

`cases/selftest/*.json` (stand-in rules) and `cases/cedar/*.json` (Cedar policies) hold the
cases; the JSON is generated by `harness/gen_selftest_cases.py` and `harness/gen_cedar_cases.py`
(they only remove repetition) and committed. A case has `id`, `title`, `source` (the inventory
references), `status` (`run`, `pending-on-webhook` or `skipped` with `reason`), the user and
groups it impersonates, `policies` (Cedar files) or `standin` (rules), and `setup`, `steps`,
`cleanup`. A step is one of:

- a request (`verb`: create, update, patch, delete, deletecollection, get; group, version,
  resource, subresource, name, body or merge or patch, options) with `expect.outcome`
  (`allowed`, `forbidden`, `status-<code>`), optional `message_contains`, `acr_reviews`, `after`
  (objects that must or must not exist afterwards);
- `sar`: a SubjectAccessReview, SelfSubjectAccessReview or LocalSubjectAccessReview for the user,
  with or without `handledDecisionTypes`, and the expected decision (`Allow`, `Deny`, `NoOpinion`,
  `Conditional`, and the union members);
- `wait`, `webhook-down`, `webhook-up`, `etcd-put` and `etcd-delete` (etcdctl inside the etcd
  static pod, for the corrupt-object cases; `after_etcd` then checks storage directly).

Any step may set `user` and `groups` to act as another principal than the case's.
`expect_inactive` gives the outcome when conditional authorization is not active (profiles
`gate-off` and `enforcer-off`; for `sar` steps only `gate-off`, since the review endpoints depend
on the gate, not on the plugin). A run fails if any case fails, if a cleanup step fails, if it
ran zero cases, or if a listed case is neither run, skipped nor pending (an unknown `status` is
refused at load). The summary line counts cases run, steps, assertions and review-count checks.

## Decisions taken here (E-n)

- **E-1 Kubernetes v1.38.0-rc.0 from the release tarball.** It is the newest v1.38.0 tag and contains
  every part of the feature (evidence above). No published `kindest/node` exists for 1.38.
- **E-2 kind v0.33.0** with its default base image pinned by digest. On cgroup v1 hosts (this machine)
  the kubelet gets `failCgroupV1: false` and both kubelet and containerd use the cgroupfs driver;
  with the systemd driver the kubelet failed to create `kubelet-kubepods.slice`. cgroup v2 hosts keep
  kind's defaults.
- **E-3 Webhook scope by matchConditions**, `failurePolicy: Deny`, `authorizedTTL`/`unauthorizedTTL`
  1ms (no cache between steps), RBAC after the webhook, as in the Kubernetes integration test.
- **E-4 Static pod, host network, 127.0.0.1.** The API server reaches the webhook on loopback; no
  Service, no published port.
- **E-5 One policy set for all Cedar cases**, isolated by `principal.username` in each condition.
- **E-6 A provisional e2e schema** (`cases/cedar/schema.cedarschema`), in the shape of PLAN.md 1.3
  and the stage 1 spike, until the stage 3 generator exists (D-14 open). Policies are validated in
  strict mode against it (`validate.sh`, all 58 files pass). A generated schema may rename types;
  then the policies follow, the expected outcomes do not.
- **E-7 Erroring forbid is Deny in both phases** (task brief), although PLAN.md D-2 starts with
  Cedar's reference semantics (an erroring policy does not apply). The two cases are tagged
  `depends_on: PLAN.md D-2, 3.2/D-10`; under D-2 and D-10 as written (an erroring forbid does not apply, an exactly-`error` residual is dropped) the permit in each case would make them Allow. The brief wins here; the plan owner has to confirm.
- **E-8a Impersonation** is covered by SubjectAccessReview steps (`impersonate` on users and groups); constrained impersonation stays skipped (Later, needs the impersonated principal as context).
- **E-8 Reads are cases** (`cases/cedar/reads.json`, `docs/reads/READS_PLAN.md`): get, list and watch get an unconditional decision, never a
  conditional one, in every profile; what partial evaluation leaves open is answered by a SymCC check through the `SolverPool` (cvc5 is in the
  webhook image). Legacy read cases over types the schema lacks and non-resource requests stay skipped, with a reason; CEL-specific cases are skipped (D-4);
  namespace-object cases are skipped (D-5). Each has a reason in `cases/cedar/skipped.json`.
- **E-9 Adaptations where Cedar differs from the CEL test webhook:** Cedar sees the verb at
  authorization, so the "operation-aware" case is a Deny at authorization; Cedar has no NoOpinion
  effect, so "noopinion overrides allow" is skipped for Cedar and kept in the self-test; a forbid
  that applied before the rebuild returned NoOpinion and now returns Deny.
- **E-10 The union does not evaluate what cannot change the answer.** With RBAC allowing after the
  webhook, an Allow-only map is never sent for evaluation (observed: 0 reviews); the cases pin this.
- **E-11 Authorization errors surface as 500.** With `failurePolicy: Deny`, a failing
  SubjectAccessReview or AuthorizationConditionsReview gives HTTP 500 (the error is reported), not
  403; the request is refused either way and the cases pin the observed code. The webhook client
  retries a 500 from the conditions endpoint (5 calls observed), so those steps check no count.
- **E-13 Parallel runs** need distinct `CLUSTER_NAME` and `--workdir`. With this host's
  `fs.inotify.max_user_instances = 128`, six clusters at once made one kubeadm init fail; four at
  once work (`mutate.sh` runs four). Such a failure is reported as `ERROR bring-up failed` (exit 5).
- **E-12 Cluster lifetime is owned by the harness**: created at start, deleted at the end
  (`--keep-cluster` to inspect). The webhook is stopped and started by moving its static pod
  manifest, not by killing processes.

## Hooks that belong elsewhere (not done here)

- `scripts/check.sh` could run `python3 e2e/harness/inventory.py check` and `e2e/validate.sh`
  (no cluster, seconds; `validate.sh` needs a cargo build of cedar-policy the first time).
- A CI job running `e2e/run.sh cedar --webhook-image ... --webhook-counters` in the three profiles
  (the image: `crates/webhook/build-image.sh`).
- The provisional schema should be replaced by the generator's output (stage 3), and the policies
  under `cases/cedar/policies` re-validated.

## Inventory

(a) Every test of this repository before the rebuild (`legacy-pre-1.38` is the same commit as
`main`, `c1ce0f6`): the manual kind e2e in `localdev/` with `demo/secret.yaml`, the 32
request-level cases of `test_is_authorized`, and the scenarios of `docs/legacy/GETTING_STARTED.md`.
(b) Every case of `test/integration/apiserver/conditionalauthorization` at the tag. Each row gives
the Cedar adaptation and the case ids; `skip-*` ids are skipped with the reason in
`cases/cedar/skipped.json`. `harness/inventory.py check` verifies every reference.

<!-- INVENTORY:BEGIN (generated by harness/inventory.py update) -->
#### (b) Kubernetes v1.38.0-rc.0, test/integration/apiserver/conditionalauthorization

| # | Source (file:line) | Test | Cedar adaptation | Cedar case (status) | Self-test case |
|---|---|---|---|---|---|
| K1 | conditionalauthorization_test.go:70 | TestConditionalAuthorizationEnabled (gate on, enforcer on) | profile `active` (default) for every case | n/a (profile) | `profile:active` |
| K2 | conditionalauthorization_test.go:77 | TestConditionalAuthorizationDisabled (gate off) | profile `gate-off`: `expect_inactive` outcomes, no AuthorizationConditionsReview | n/a (profile) | `profile:gate-off` |
| K3 | conditionalauthorization_test.go:86 | TestConditionalAuthorizationEnforcerDisabled (plugin off) | profile `enforcer-off` | n/a (profile) | `profile:enforcer-off` |
| K4 | conditionalauthorization_test.go:229 | unconditional allow from webhook | permit on authorization-time attributes: Allow | `cedar-permit-is-allow` (pending-on-webhook) | `st-unconditional-allow-create` |
| K5 | conditionalauthorization_test.go:245 | unconditional deny from webhook | matching forbid: Deny, even with a permit and RBAC | `cedar-forbid-is-deny` (pending-on-webhook) | `st-unconditional-deny-create` |
| K6 | conditionalauthorization_test.go:261 | webhook no-opinion falls through to RBAC allow | no policy: NoOpinion, RBAC decides (with and without a rule) | `cedar-no-policy-falls-through-to-rbac` (pending-on-webhook)<br>`cedar-no-policy-without-rbac-is-forbidden` (pending-on-webhook) | `st-noopinion-falls-through-to-rbac-allow`<br>`st-noopinion-without-rbac-is-forbidden` |
| K7 | conditionalauthorization_test.go:288 | conditional allow - condition evaluates to allow | permit residual on request data, true at admission | `cedar-request-data-condition` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-allow-always-true` |
| K8 | conditionalauthorization_test.go:316 | conditional deny - condition evaluates to deny | forbid residual true at admission beats a permit | `cedar-forbid-label-overrides-permit` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-deny-overrides-allow` |
| K9 | conditionalauthorization_test.go:349 | conditional no-opinion falls through to RBAC allow | Cedar has no NoOpinion effect: the related Allow-only map before an RBAC Allow (answered Allow, never evaluated); the original NoOpinion-only map is in the self-test | `cedar-false-permit-with-rbac-is-allowed` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-noopinion-only-folds-to-noopinion`<br>`st-conditional-noopinion-falls-through-to-rbac` |
| K10 | conditionalauthorization_test.go:388 | cel allow by name pattern | `resource.name like "safe-*"` on create: name unknown, decided at admission | `cedar-name-on-create-decided-at-admission` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-allow-by-name-prefix` |
| K11 | conditionalauthorization_test.go:414 | cel deny by name pattern mismatch | same policy, unsafe- name forbidden | `cedar-name-on-create-decided-at-admission` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-allow-by-name-prefix`<br>`st-conditional-allow-no-match-falls-through-to-rbac` |
| K12 | conditionalauthorization_test.go:439 | cel deny by label overrides allow | forbid on a request label beats permit | `cedar-forbid-label-overrides-permit` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-deny-overrides-allow` |
| K13 | conditionalauthorization_test.go:477 | cel allow by data content | permit on data.approved == yes | `cedar-request-data-condition` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-allow-by-data` |
| K14 | conditionalauthorization_test.go:506 | cel deny by data content missing | same policy, approved=no and missing are forbidden | `cedar-request-data-condition` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-allow-by-data` |
| K15 | conditionalauthorization_test.go:534 | cel operation-aware deny update | Cedar sees the verb at authorization: an update forbid is an unconditional Deny; create stays conditional | `cedar-update-is-deny-at-authorization` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-update-operation-aware` |
| K16 | conditionalauthorization_test.go:576 | cel deny overrides allow and noopinion | Cedar has no NoOpinion effect: forbid residual with permit, and a forbid-only map | `cedar-forbid-label-overrides-permit` (pending-on-webhook)<br>`cedar-forbid-only-conditional-deny-survives` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-deny-overrides-allow-and-noopinion` |
| K17 | conditionalauthorization_test.go:616 | cel noopinion overrides allow | not expressible in Cedar (no NoOpinion-effect policies) | `skip-k8s-cel-noopinion-overrides-allow` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-conditional-noopinion-overrides-allow` |
| K18 | conditionalauthorization_test.go:662,717,768 | update-to-create (3 cases, commented out at the tag) | the v1.38 behaviour: a conditional create behind an update is denied | `cedar-update-to-create-conditional-create-is-denied` (pending-on-webhook)<br>`skip-k8s-update-to-create-allow` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-update-to-create-conditional-create-is-denied`<br>`st-update-to-create-unconditional-create-is-allowed` |
| K19 | conditionalauthorization_test.go:839 | cel authorizer compound authorization - allow | CEL authorizer() library, in-process only | `skip-k8s-cel-compound-authorization-allow` (skipped) | none |
| K20 | conditionalauthorization_test.go:857 | cel authorizer compound authorization - deny | as above | `skip-k8s-cel-compound-authorization-deny` (skipped) | none |
| K21 | conditionalauthorization_test.go:877 | cel namespaceObject - positive match | in-process CEL only; no namespace object (D-5) | `skip-k8s-cel-namespaceobject-positive` (skipped) | none |
| K22 | conditionalauthorization_test.go:901 | cel namespaceObject - negative match | as above | `skip-k8s-cel-namespaceobject-negative` (skipped) | none |
| K23 | conditionalauthorization_test.go:957-1003 | webhookEvaluations per case and the run-total AuthorizationConditionsReview count | `acr_reviews` per step (needs GET /debug/counters) and `run-total-conditions-reviews` | n/a (profile) | `acr_reviews`<br>`run-total-conditions-reviews` |
| K24 | conditionalauthorization_test.go:1010, vap_ordering_test.go:123 | ValidatingAdmissionPolicy runs before the AuthorizationConditionsEnforcer: policy rejects before conditions are evaluated | VAP rejects (422) with no conditions review | `cedar-vap-runs-before-conditions-enforcer` (pending-on-webhook) | `st-vap-runs-before-conditions-enforcer` |
| K25 | vap_ordering_test.go:137 | conditions are evaluated after the policy admits | same case, second step | `cedar-vap-runs-before-conditions-enforcer` (pending-on-webhook) | `st-vap-runs-before-conditions-enforcer` |
| K26 | conditionalauthorization_test.go:1015,1600 x conditional user | unsafe delete requires an unconditional decision: readable object, conditional user | guard refuses (dryRun and real) | `cedar-unsafe-delete-conditional-is-refused` (pending-on-webhook) | `st-unsafe-delete-conditional-is-refused` |
| K27 | conditionalauthorization_test.go:1600 x unconditional user | unsafe delete: readable object, unconditional user | reaches the corrupt-object deleter: 409 | `cedar-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter` (pending-on-webhook) | `st-unsafe-delete-unconditional-reaches-the-corrupt-object-deleter` |
| K28 | conditionalauthorization_test.go:1608 x conditional user | unsafe delete: unreadable (corrupt) object, conditional user | corrupt value written with etcdctl; guard refuses, the key stays | `cedar-unsafe-delete-unreadable-conditional-is-refused` (pending-on-webhook) | `st-unsafe-delete-unreadable-conditional-is-refused` |
| K29 | conditionalauthorization_test.go:1608 x unconditional user | unsafe delete: unreadable (corrupt) object, unconditional user | succeeds; the key is gone after the real delete, kept by the dry run | `cedar-unsafe-delete-unreadable-unconditional-succeeds` (pending-on-webhook) | `st-unsafe-delete-unreadable-unconditional-succeeds` |
| K30 | conditionalauthorization_test.go:1210 | review endpoints: conditional allow (SAR, SSAR, LSAR x conditional/unconditional client) | permit residual | `cedar-review-endpoints-conditional-allow` (pending-on-webhook) | `st-review-endpoints-conditional-allow`<br>`st-fold-down-allow-condition-for-unaware-client` |
| K31 | conditionalauthorization_test.go:1221 | review endpoints: unconditional allow | permit | `cedar-review-endpoints-unconditional-allow` (pending-on-webhook) | `st-review-endpoints-unconditional-allow`<br>`st-fold-down-unconditional-decisions-unchanged` |
| K32 | conditionalauthorization_test.go:1236 | review endpoints: unconditional deny | forbid | `cedar-review-endpoints-unconditional-deny` (pending-on-webhook) | `st-review-endpoints-unconditional-deny`<br>`st-fold-down-unconditional-decisions-unchanged` |
| K33 | conditionalauthorization_test.go:1251 | review endpoints: conditional deny | forbid residual | `cedar-review-endpoints-conditional-deny` (pending-on-webhook) | `st-review-endpoints-conditional-deny`<br>`st-fold-down-deny-condition-for-unaware-client` |
| K34 | conditionalauthorization_test.go:1340 | fold down for GET: conditional with deny condition folds to deny | read request | `skip-k8s-fold-down-get-deny` (skipped) | `st-fold-down-get-with-deny-condition-is-forbidden` |
| K35 | conditionalauthorization_test.go:1363 | fold down for GET: without deny folds to no-opinion, RBAC allows | read request | `skip-k8s-fold-down-get-noopinion` (skipped) | `st-fold-down-get-without-deny-falls-through-to-rbac` |
| K36 | conditionalauthorization_test.go:1450 | fold down for SubjectAccessReview create: fold to deny, no RBAC | forbid residual on the SAR body | `cedar-fold-down-subjectaccessreview-create-deny-no-rbac` (pending-on-webhook) | `st-fold-down-subjectaccessreview-create-deny-no-rbac` |
| K37 | conditionalauthorization_test.go:1462 | fold to deny, RBAC allows SAR creates | as above with RBAC | `cedar-fold-down-subjectaccessreview-create-deny-with-rbac` (pending-on-webhook) | `st-fold-down-subjectaccessreview-create-deny-with-rbac` |
| K38 | conditionalauthorization_test.go:1484 | fold to no-opinion, no RBAC | permit residual | `cedar-fold-down-subjectaccessreview-create-noopinion-no-rbac` (pending-on-webhook) | `st-fold-down-subjectaccessreview-create-noopinion-no-rbac` |
| K39 | conditionalauthorization_test.go:1496 | fold to no-opinion, RBAC allows SAR creates | permit residual with RBAC | `cedar-fold-down-subjectaccessreview-create-noopinion-with-rbac` (pending-on-webhook) | `st-fold-down-subjectaccessreview-create-noopinion-with-rbac` |
| K40 | crd_conversion_test.go:190 | crd v1 replicas - create allowed | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K41 | crd_conversion_test.go:221 | crd v1 replicas - create denied | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K42 | crd_conversion_test.go:251 | crd v2 replicas.max - create allowed | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K43 | crd_conversion_test.go:284 | crd v2 replicas.max - create denied | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K44 | crd_conversion_test.go:316 | crd v1 replicas - update allowed | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K45 | crd_conversion_test.go:354 | crd v1 replicas - update denied | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K46 | crd_conversion_test.go:391 | crd v2 replicas.max - update allowed | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K47 | crd_conversion_test.go:435 | crd v2 replicas.max - update denied | policy per request version (v1 replicas, v2 replicas.max <= 10), create and update (old and new) | `cedar-crd-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-crd-version-specific-conditions` |
| K48 | hpa_conversion_test.go:39 | hpa v1 cpu utilization - allow | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-version-specific-conditions` |
| K49 | hpa_conversion_test.go:62 | hpa v1 cpu utilization - deny | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-version-specific-conditions` |
| K50 | hpa_conversion_test.go:84 | hpa v2 cpu utilization - allow | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-version-specific-conditions` |
| K51 | hpa_conversion_test.go:118 | hpa v2 cpu utilization - deny | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-version-specific-conditions` |
| K52 | hpa_conversion_test.go:151 | hpa v1 cpu utilization - update allowed | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-update-checks-old-and-new-object` |
| K53 | hpa_conversion_test.go:181 | hpa v1 cpu utilization - update denied | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-update-checks-old-and-new-object` |
| K54 | hpa_conversion_test.go:210 | hpa v2 cpu utilization - update allowed | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-update-checks-old-and-new-object` |
| K55 | hpa_conversion_test.go:251 | hpa v2 cpu utilization - update denied | policy per request version (v1 targetCPUUtilizationPercentage <= 80; v2 maxReplicas <= 10, the metrics list is not expressible) | `cedar-hpa-version-specific-policies` (pending-on-webhook)<br>`skip-k8s-hpa-v2-metrics-list` (skipped)<br>`skip-k8s-cel-variants-in-process` (skipped)<br>`skip-k8s-cel-variants-fallback` (skipped) | `st-hpa-update-checks-old-and-new-object` |

#### (a) This repository before the rebuild (tag legacy-pre-1.38, identical to main)

| # | Source (file:line) | Test | Cedar adaptation | Cedar case (status) | Self-test case |
|---|---|---|---|---|---|
| L1 | localdev/mount/e2e.cedar:1-10, demo/secret.yaml | manual kind e2e (Makefile `kind`): default ServiceAccount creates a Secret of type crossplane.io/connection-secret; demo/secret.yaml (type ...secret1) must be denied | conditional permit on request.v1.type | `cedar-legacy-localdev-serviceaccount-secret-type` (pending-on-webhook) | none |
| L2 | localdev/mount/e2e.cedar:15-22 | manual kind e2e: any principal may create selfsubjectaccessreviews | permit; decided by the cedar authorizer | `cedar-legacy-localdev-selfsubjectaccessreview` (pending-on-webhook) | none |
| L3 | src/cedar_authorizer/authorizer.rs:792 | superadmin can do anything on any verb | Verb::Any becomes create, update, delete; also in the forbidden namespace | `cedar-legacy-superadmin-writes` (pending-on-webhook) | none |
| L4 | src/cedar_authorizer/authorizer.rs:800 | admin can't do anything on any verb (forbid in supersecret) | writes; the forbid is now Deny (was NoOpinion) | `cedar-legacy-admin-writes` (pending-on-webhook) | none |
| L5 | src/cedar_authorizer/authorizer.rs:808 | admin can't do anything on the get verb | read | `skip-legacy-admin-get` (skipped) | none |
| L6 | src/cedar_authorizer/authorizer.rs:816 | serviceaccount can create pods in its own namespace, if the namespace has the label | own-namespace part adapted; label part needs the namespace object (D-5) | `cedar-legacy-serviceaccount-own-namespace` (pending-on-webhook)<br>`skip-legacy-namespace-label-create` (skipped) | none |
| L7 | src/cedar_authorizer/authorizer.rs:837 | serviceaccount cannot create pods in another namespace | NoOpinion | `cedar-legacy-serviceaccount-own-namespace` (pending-on-webhook) | none |
| L8 | src/cedar_authorizer/authorizer.rs:845 | serviceaccount cannot create pods in the supersecret namespace | forbid: Deny (was NoOpinion) | `cedar-legacy-serviceaccount-own-namespace` (pending-on-webhook) | none |
| L9 | src/cedar_authorizer/authorizer.rs:853 | anonymous user can get openapi v2 | non-resource read | `skip-legacy-nonresource-1` (skipped) | none |
| L10 | src/cedar_authorizer/authorizer.rs:857 | anonymous user can get openapi v3 | non-resource read | `skip-legacy-nonresource-2` (skipped) | none |
| L11 | src/cedar_authorizer/authorizer.rs:861 | anonymous user cannot get other paths | non-resource read | `skip-legacy-nonresource-3` (skipped) | none |
| L12 | src/cedar_authorizer/authorizer.rs:865 | anonymous user cannot get any path | non-resource read | `skip-legacy-nonresource-4` (skipped) | none |
| L13 | src/cedar_authorizer/authorizer.rs:869 | a node can only get its own node object | read | `skip-legacy-read-1` (skipped) | none |
| L14 | src/cedar_authorizer/authorizer.rs:877 | a node cannot get other nodes | read | `skip-legacy-read-2` (skipped) | none |
| L15 | src/cedar_authorizer/authorizer.rs:885 | node-1 can watch its own pods cluster-wide, except in the supersecret namespace | read with selectors | `skip-legacy-read-3` (skipped) | none |
| L16 | src/cedar_authorizer/authorizer.rs:898 | node-1 cannot watch all pods cluster-wide | read | `skip-legacy-read-4` (skipped) | none |
| L17 | src/cedar_authorizer/authorizer.rs:908 | node-1 cannot watch pods when spec.nodeName is either node-1 or node-2 | read | `skip-legacy-read-5` (skipped) | none |
| L18 | src/cedar_authorizer/authorizer.rs:921 | lucas can get pods in the notinstorage namespace | adapted to writes in the group's namespace | `cedar-legacy-group-namespace-scope` (pending-on-webhook) | none |
| L19 | src/cedar_authorizer/authorizer.rs:930 | lucas should not be able to get pods in all namespaces | read | `skip-legacy-read-6` (skipped) | none |
| L20 | src/cedar_authorizer/authorizer.rs:939 | apiGroup='*' literal never matches | adapted to create | `cedar-legacy-explicit-wildcard-never-matches` (pending-on-webhook) | none |
| L21 | src/cedar_authorizer/authorizer.rs:948 | apiGroup omitted matches every group | adapted to create | `cedar-legacy-explicit-wildcard-never-matches` (pending-on-webhook) | none |
| L22 | src/cedar_authorizer/authorizer.rs:957 | singleitemwatch can watch pod bar in the foo namespace | read | `skip-legacy-read-7` (skipped) | none |
| L23 | src/cedar_authorizer/authorizer.rs:971 | singleitemwatch cannot get pod bar | read | `skip-legacy-read-8` (skipped) | none |
| L24 | src/cedar_authorizer/authorizer.rs:985 | contour can list secrets cluster-wide if the secret has the correct labels | read with selectors | `skip-legacy-read-9` (skipped) | none |
| L25 | src/cedar_authorizer/authorizer.rs:1000 | contour cannot list istio's secrets cluster-wide | read | `skip-legacy-read-10` (skipped) | none |
| L26 | src/cedar_authorizer/authorizer.rs:1015 | contour cannot list secrets if confidential secrets could match | read | `skip-legacy-read-11` (skipped) | none |
| L27 | src/cedar_authorizer/authorizer.rs:1030 | contour cannot list secrets if confidential or supersecret could match | read | `skip-legacy-read-12` (skipped) | none |
| L28 | src/cedar_authorizer/authorizer.rs:1044 | oidc:foo can watch public secrets cluster-wide | read | `skip-legacy-read-13` (skipped) | none |
| L29 | src/cedar_authorizer/authorizer.rs:1061 | oidc-front-proxy can impersonate users with the oidc: prefix | impersonate SubjectAccessReview: Allow | `cedar-legacy-impersonate-oidc-prefix` (pending-on-webhook) | none |
| L30 | src/cedar_authorizer/authorizer.rs:1070 | oidc-front-proxy cannot impersonate users without the prefix | NoOpinion | `cedar-legacy-impersonate-oidc-prefix` (pending-on-webhook) | none |
| L31 | src/cedar_authorizer/authorizer.rs:1079 | oidc-front-proxy cannot impersonate groups with the prefix | NoOpinion (no group policy) | `cedar-legacy-impersonate-oidc-prefix` (pending-on-webhook) | none |
| L32 | src/cedar_authorizer/authorizer.rs:1088 | oidc-front-proxy can constrained impersonate users with the prefix | constrained impersonate | `skip-legacy-impersonate-4` (skipped) | none |
| L33 | src/cedar_authorizer/authorizer.rs:1097 | oidc-front-proxy cannot constrained impersonate users without the prefix | constrained impersonate | `skip-legacy-impersonate-5` (skipped) | none |
| L34 | src/cedar_authorizer/authorizer.rs:1106 | oidc-front-proxy can constrained impersonate groups when the user has the prefix | constrained impersonate | `skip-legacy-impersonate-6` (skipped) | none |
| L35 | docs/legacy/GETTING_STARTED.md:258 | two subjects get, list, watch pods and deployments | read | `skip-legacy-getting-started-readers` (skipped) | none |
| L36 | docs/legacy/GETTING_STARTED.md:332 | wildcards and the cluster-admin Role | group with every write | `cedar-legacy-cluster-admin-group` (pending-on-webhook)<br>`cedar-legacy-explicit-wildcard-never-matches` (pending-on-webhook) | none |
| L37 | docs/legacy/GETTING_STARTED.md:389 | scoping authorizations to a namespace | writes in listed namespaces only | `cedar-legacy-group-namespace-scope` (pending-on-webhook) | none |
| L38 | docs/legacy/GETTING_STARTED.md:438 | subresources: autoscaler updates */scale; pods/exec via get | deployments/scale with the Scale object; connect skipped | `cedar-legacy-scale-subresource-replicas` (pending-on-webhook)<br>`skip-legacy-getting-started-readonly-connect` (skipped) | none |
| L39 | docs/legacy/GETTING_STARTED.md:553 | principal UID or extra (MFA delete) | Impersonate-Extra header | `cedar-legacy-extra-mfa-delete` (pending-on-webhook)<br>`cedar-legacy-extra-mfa-missing` (pending-on-webhook) | none |
| L40 | docs/legacy/GETTING_STARTED.md:596 | principal data restricts resources (node agent gets its node) | read | `skip-legacy-getting-started-node-agent` (skipped) | none |
| L41 | docs/legacy/GETTING_STARTED.md:629 | ANDed principal constraints (oncall deletes) | delete with two groups | `cedar-legacy-anded-groups-delete` (pending-on-webhook) | none |
| L42 | docs/legacy/GETTING_STARTED.md:665 | prefix matching for impersonation | impersonate SubjectAccessReview | `cedar-legacy-impersonate-oidc-prefix` (pending-on-webhook) | none |
| L43 | docs/legacy/GETTING_STARTED.md:837 | only allowing a certain storage class (PVC create, update, delete) | request and stored conditions | `cedar-legacy-pvc-storage-class` (pending-on-webhook) | none |
| L44 | docs/legacy/GETTING_STARTED.md:940 | restricting a subresource write (scale <= 50) | Scale request object | `cedar-legacy-scale-subresource-replicas` (pending-on-webhook) | none |
| L45 | docs/legacy/GETTING_STARTED.md:970 | restricting a connect request (nodes/proxy) | connect | `skip-legacy-getting-started-readonly-connect` (skipped) | none |
| L46 | docs/legacy/GETTING_STARTED.md:1005 | restricting a name on a create (foo-controller Secret) | name decided at admission on create, known on update/delete | `cedar-legacy-secret-name-on-create` (pending-on-webhook) | none |
| L47 | docs/legacy/GETTING_STARTED.md:1085 | namespace metadata for write requests (DRA adminAccess) | namespace object | `skip-legacy-getting-started-namespace-metadata` (skipped) | none |
| L48 | docs/legacy/GETTING_STARTED.md:1143 | constraining impersonation (and docs/legacy/impersonation.md) | constrained impersonation | `skip-legacy-getting-started-constrained-impersonation` (skipped) | none |
| L49 | docs/legacy/GETTING_STARTED.md:1148 | label and field selectors for reads | read | `skip-legacy-getting-started-selectors` (skipped) | none |

#### Cedar cases that pin semantics with no single source test

| Cedar case | Why |
|---|---|
| `cedar-forbid-error-at-authorization-is-deny` (pending-on-webhook) | brief: an erroring forbid fails closed to Deny (phase 1); depends on D-2 |
| `cedar-forbid-error-at-admission-is-deny` (pending-on-webhook) | brief: an erroring forbid fails closed to Deny (phase 2); depends on D-2 |
| `cedar-permit-error-never-allows` (pending-on-webhook) | brief: an erroring permit never allows (phase 1) |
| `cedar-permit-error-at-admission-never-allows` (pending-on-webhook) | brief: an erroring permit never allows (phase 2) |
| `cedar-update-stored-object-condition` (pending-on-webhook) | brief: a stored-object condition is decided at admission |
| `cedar-update-request-object-condition` (pending-on-webhook) | brief: a request-object condition is decided at admission |
| `cedar-patch-is-in-the-update-group` (pending-on-webhook) | brief: patch; PLAN.md D-13 |
| `cedar-delete-stored-object-condition` (pending-on-webhook) | brief: delete |
| `cedar-delete-request-is-absent` (pending-on-webhook) | PLAN.md 1.3: request absent on delete |
| `cedar-create-stored-is-absent` (pending-on-webhook) | PLAN.md 1.3: stored absent on create |
| `cedar-deletecollection-is-in-the-delete-group` (pending-on-webhook) | brief: deletecollection; kep.md:3451-3460; D-9, D-13 |
| `cedar-name-known-for-update-and-delete` (pending-on-webhook) | PLAN.md 1.3: name known for update and delete |
| `cedar-create-on-subresource-name-known` (pending-on-webhook) | PLAN.md 1.3: name known for create on a subresource (the contrast to create without one) |
| `cedar-deletecollection-name-unknown` (pending-on-webhook) | PLAN.md 1.3, D-9: name unknown for deletecollection |
| `cedar-webhook-down-fails-closed` (pending-on-webhook) | PLAN.md stage 6: webhook down |
| `cedar-limits-too-many-permit-conditions-fails-closed-to-noopinion` (pending-on-webhook) | PLAN.md stage 6: limits (MaxConditionsPerMap) |
| `cedar-limits-too-many-conditions-with-a-forbid-fails-closed-to-deny` (pending-on-webhook) | PLAN.md stage 6: limits, with a Deny condition |
| `cedar-invalid-object-permit-fails-closed` (pending-on-webhook) | PLAN.md stage 6: invalid object |
| `cedar-invalid-object-forbid-fails-closed-to-deny` (pending-on-webhook) | PLAN.md stage 6: invalid object, with a forbid |
| `cedar-read-subset-holds` (pending-on-webhook) | docs/reads/READS_PLAN.md R-3: a read is allowed iff every object the selectors can match is allowed |
| `cedar-read-forbid-overlap` (pending-on-webhook) | docs/reads/READS_PLAN.md R-3: a forbid that may apply to a selected object is a Deny |
| `cedar-read-no-opinion-falls-through-to-rbac` (pending-on-webhook) | docs/reads/READS_PLAN.md R-3: not provably allowed, no forbid: NoOpinion |
| `cedar-read-deny-beats-rbac` (pending-on-webhook) | docs/reads/READS_PLAN.md R-3: a Deny of a read cannot be overruled by RBAC |
| `cedar-read-all-namespaces-is-unknown-not-absent` (pending-on-webhook) | docs/reads/READS_PLAN.md R-5: namespace "" on a read is all namespaces (unknown, not absent) |
| `cedar-read-name-from-the-field-selector` (pending-on-webhook) | docs/reads/READS_PLAN.md R-5: requestinfo.go:246 puts an exact metadata.name selector into the name |
| `cedar-read-get-is-decided-without-selectors` (pending-on-webhook) | docs/reads/READS_PLAN.md R-3: get has no selectors; the name is the scope |
| `cedar-read-opt-in-gets-no-conditions` (pending-on-webhook) | KEP-5681 kep.md:217-221, 4898-4903: a read gets no conditions, also for a client that handles them |

#### Looked at, not test cases of this kind

| Source | Why it has no row |
|---|---|
| k8s test/e2e, test/e2e_node at the tag | no conditional authorization test exists there (`grep -rl 'ConditionalAuthorization\|AuthorizationConditions' test/e2e test/e2e_node` is empty) |
| k8s review branch impl-conditional-authz-review (f6cd4fe), same directory | same five files; conditionalauthorization_test.go differs from the tag only by the unsafe-delete test, which the tag has and the branch lacks; no case on the branch is missing at the tag |
| k8s test/declarative_validation/authorization/{authorizationconditionsreview,subjectaccessreview,selfsubjectaccessreview,localsubjectaccessreview}, test/compatibility_lifecycle/reference/* | match the search terms, but are in-process API validation tests and the feature list; no cluster behaviour |
| k8s test/integration/auth/accessreview_test.go:50-56, auth/auth_test.go:817-823,1852-1858, apiserver/flowcontrol/concurrency_util_test.go:135-141 | match the search terms only through ConditionsAwareAuthorize adapters of non-conditional test authorizers; they test no conditional behaviour |
| k8s unit tests (webhook_conditional_test.go: 9 Test funcs, conditionsenforcer: 3, union, authorizer/evaluate, cel) | unit tests, not integration or e2e tests; they run in-process against fakes and have no cluster counterpart |
| legacy unit tests other than test_is_authorized (cel.rs 6, symcc.rs 3, kube_invariants 3, schema/*.rs 8) | no request-level behaviour: CEL translation (removed, D-3/D-4), SymCC selector rewriting (reads), schema generation (crates/schema owns it) |

Counts: 55 Kubernetes rows, 49 repository rows; Cedar cases: 68 pending-on-webhook, 39 skipped with a reason, 0 covered (no Cedar webhook exists yet); self-test cases: 57, all run against the stand-in.
<!-- INVENTORY:END -->

## Non-vacuity

- Every run prints `SUMMARY` with `cases_run`, `steps_run`, `assertions`, `acr_checks_made`,
  `acr_checks_skipped` and `cleanup_failures`; zero cases run is a failure.
- Known gap of the self-test: the stand-in's decisions are a static table, so an error while
  deciding at authorization time (phase 1) cannot be expressed there. The self-test pins erroring
  Deny, NoOpinion and Allow conditions at admission (phase 2) only; phase 1 is pinned by the
  pending Cedar cases `cedar-forbid-error-at-authorization-is-deny` and `cedar-permit-error-never-allows`. The only phase-1 failure the self-test exercises is a failing SubjectAccessReview (`st-webhook-error-fails-closed`).
- Mutation checks, `e2e/mutate.sh` (each on a copy of `e2e/`, prints KILLED or SURVIVED per
  mutation; all 7 KILLED on the final tables): flipping one expected outcome fails exactly that
  case; the stand-in ignoring true Deny conditions fails 2 cases; never returning a conditional
  decision fails 33 cases and the run-total review check; treating an unevaluable condition as
  true fails `st-allow-condition-error-never-allows`; reporting a name for every request fails the
  4 name cases; a misspelt attribute in a policy fails `validate.sh`; running the Cedar table
  against the stand-in (which then answers NoOpinion to everything) fails 52 of the 60 Cedar cases.
  The 8 that pass expect NoOpinion from the Cedar webhook (no policy, an erroring permit, a permit
  that needs a request object on delete, a missing extra, 129 conditions), get Allow from RBAC
  whatever the webhook says (SubjectAccessReview create with an Allow-only map), or test the API
  server alone (webhook down).
