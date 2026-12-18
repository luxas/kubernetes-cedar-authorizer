# Test cases

The cases of the integration tests (`crates/webhook/tests/integration`) and of the kind tests (`tests/e2e`) are the
same files, read by the package `testcases` in `tests/cases`. The HTTP contract tests of
`crates/webhook/tests/integration` start the server with one of these policy sets too.

A file `<name>.yaml` runs against the policy set `<name>.cedar` beside it. Each pair shows one feature of the
authorizer with a few policies, and the cases about them. A file names its schema, a path relative to the file, so
several files can share one; the schema is required, and the integration tests check that the policies validate
against it (strict mode). Every file here names `e2e.cedarschema`, a symbolic link to the schema of the kind
cluster, `demo/e2e.cedarschema`, so that an editor that validates a policy file against the schema beside it (the
Cedar extension of VS Code) checks these policies too.

```yaml
schema: e2e.cedarschema
cases:
- id: a-unique-id
  title: what the case shows
  status:
    run:
      request:
        groups: [g]
        verb: get
        resource: {version: v1, resource: configmaps, namespace: e2e-ns, name: c}
      cedar: {allow: {reason: 'action get allowed by policies [PolicyID("policy0")]'}}
      allowed:
      - setup:
        - {verb: create, version: v1, resource: configmaps, namespace: e2e-ns, body: {metadata: {name: c}}}
```

A file with `kind_e2e_skipped: <reason>` does not run on kind, and the kind suite prints the reason, which says why
it cannot run there; an empty reason fails to load. Five of the files of the cases that came from the old
unit test `test_is_authorized` have it.

A case has an `id`, a `title` and a `status`: `run`, or `pending` with a `reason` (what the core does instead) and the
`run` the case will do once it is live. A pending case runs in no suite.

A `run` has, in this order:

- `request`: the request of `user` (with `groups`, and optional `uid` and `extra`, a map from a key to a list of
  values) and `verb` (as the SubjectAccessReview states it), from which the SubjectAccessReview is built, and one of
  `resource` and `non_resource`. Without `user`, the case gets a user name of its own, `e2e-` and 16 random hex
  digits, drawn for each case in each run and named in its failure messages; a case states its user only where a
  policy or the answer names it. `resource` has `group` (absent: `""`), `version`, `resource`, `namespace` (absent
  or `""`: all namespaces, as in the SubjectAccessReview), `name`, `subresource`, and `label_selector` and
  `field_selector` (lists of requirements `{key, operator, values}`, as in the SubjectAccessReview; the operator is
  one of `In`, `NotIn`, `Exists` and `DoesNotExist`, and another key fails). `non_resource` has `path`. The fields
  under `resource` and `non_resource` are read without type hints, so quote a string that YAML reads as a boolean or
  a number (`'n'`, `'1'`).
- `cedar` and `cel`: the decision of the webhook with each `AUTHORIZATION_RESPONSE_TYPE`, one of `allow`, `deny`,
  `no_opinion`, `conditional` and `http_error`, compared for equality. `cel` absent or null is the decision of
  `cedar`; it is stated only where the two differ, which is only when both are conditional. `http_error` is the
  exact body of an answer HTTP 500 (`{http_error: 'invalid field selector requirement: ...'}`); any other answer fails the case.
  An unconditional decision states the exact `reason` and `evaluation_error` of the answer, leaving out an empty one
  (`{no_opinion: {reason: ...}}`). A conditional decision is the exact `ConditionsMap` of
  `status.conditionalDecision` (`{conditional: {deny: [...], no_opinion: [...], allow: [...]}}` for
  `denyConditions`, `noOpinionConditions` and `allowConditions`, each condition with `id`, `type`, `condition` and
  an optional `description`), compared with the conditions sorted by `id` and the uuids in a Cedar condition (and in
  a reason) numbered (`<uuid1>`), because the server fixes neither. The id of a condition is
  `kubernetes.cedarpolicy.com/<policy id>`, and a policy id (`policy0`) is the position of the policy in its file.
- `on_kind` (kind only): the decision the API server gives where an authorizer behind the webhook decides.
- `allowed` and `denied` (kind only): the bodies with which the request itself, sent as the user, is allowed (2xx)
  or denied (403). Each body has its `body` (for a create, update or patch; the SubjectAccessReview has none),
  optional exact `message` and `expect_items`, an optional short `name` for the report, and `setup`, steps of the
  admin before the request, with `verb` and the fields of `resource` and a `body` (`namespace` absent or `""`: all
  namespaces, or a resource that has none). A performed request needs a verb the harness can send, and its
  selectors are sent as selector text. The bodies agree with the decision on the API server (`on_kind`, else
  `cedar`): allow has only allowed bodies, deny, no opinion and an HTTP error only denied ones, and a conditional
  decision at least one of each; the files fail to load otherwise. After each body, the kind suite deletes the
  objects that its setup steps and its request created, also when the case fails. It finds them by name, so a
  create (a setup step or the request, without a subresource) names its object in `body.metadata.name`. A field
  selector of a performed request is sent as `key=value` (`In`) or `key!=value` (`NotIn`), with one value: the only
  forms a field selector has.
- `sar_only` (kind only): why a case has no body, so that on kind only its SubjectAccessReview runs. It is one of
  `a wildcard request`, `a verb the kind suite cannot perform` (the harness performs get of a named object, list,
  watch, create, update, patch and delete, and of a subresource only create), `a request the API server rejects`
  and `a namespace the harness cannot create and delete`. In a file that runs on kind every case, pending ones too,
  has bodies or `sar_only`, never both; a file with `kind_e2e_skipped` gives its reason once and has no `sar_only`.
  The files fail to load otherwise. Both suites count the live cases with it (`SAR_ONLY_CASES`).

The integration tests post the SubjectAccessReview of every case to the webhook, once with the response type `cedar`
and once with `cel`, as a client that handles conditional decisions (`spec.authorizationOptions`).

A `cedar` condition is the residual policy in Cedar's JSON policy format, of the type
`kubernetes.cedarpolicy.com/residual-policy`. It reads what was unknown through the request's paths
(`resource.request.v1`, `resource.stored.v1`, `resource.namespaceMetadata`, `resource.namespace` on the generated
schema).

`rerecorded/` keeps condition texts as they were before they were re-recorded: `before-cedar-4.16.yaml` before the
move to cedar-policy/cedar@4c2733f, whose printer writes the same policy differently, and `before-request-paths.yaml`
before the conditions named the request's paths instead of generated entity ids. The integration test
`condition_texts_agree` checks that the texts of `before-cedar-4.16.yaml` and `before-request-paths.yaml` are the same
policies, and that each text of `before-request-paths.yaml` evaluates as the text its case records now on the
objects of `rerecorded/objects.yaml`.
