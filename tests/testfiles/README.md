# Test cases

The cases of the integration tests (`tests/integration`) and of the kind tests (`tests/e2e`) are the same files,
read by the package `testcases` in `tests/cases`. The unit test `test_is_authorized` reads `simple.cedar` and
`e2e.cedarschema` from here too.

A file `<name>.yaml` runs against the policy set `<name>.cedar` beside it. It names its schema, a path relative to the
file, so several files can share one; the schema is required, and the integration tests check that the policies
validate against it (strict mode). Every file here names `e2e.cedarschema`, a symbolic link to the schema of the kind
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
        user: e2e-alice
        groups: [g]
        verb: get
        resource: {version: v1, resource: pods, namespace: e2e-ns, name: p}
      cel: {allow: {reason: 'action get allowed by policies [PolicyID("policy0")]'}}
      cedar: {allow: {reason: 'action get allowed by policies [PolicyID("policy0")]'}}
```

A file with `kind_e2e: false` (default true) does not run on kind; `simple.yaml` has it.

A case has an `id`, a `title` and a `status`: `run`, or `pending` with a `reason` (what the core does instead) and the
`run` the case will do once it is live. A pending case runs in no suite.

A `run` has:

- `request`: the request of `user` (with `groups`, and optional `uid` and `extra`, a map from a key to a list of
  values) and `verb` (as the SubjectAccessReview states it), from which the
  SubjectAccessReview is built, and one of `resource` and `non_resource`. `resource` has `group` (absent: `""`),
  `version`, `resource`, `namespace` (absent or `""`: all namespaces, as in the SubjectAccessReview), `name`,
  `subresource`, and `label_selector` and `field_selector` (lists of requirements `{key, operator, values}`, as in
  the SubjectAccessReview; the operator is one of `In`, `NotIn`, `Exists` and `DoesNotExist`, and another key fails). `non_resource` has
  `path`. The fields under `resource` and `non_resource` are read without type hints, so quote a string that YAML
  reads as a boolean or a number (`'n'`, `'1'`).
- `cel` and `cedar`: the decision of the webhook with each `AUTHORIZATION_RESPONSE_TYPE`, one of `allow`, `deny`,
  `no_opinion`, `conditional` and `http_error`, compared for equality. `http_error` is the exact body of an answer
  HTTP 500 (`{http_error: 'verb gett is not supported'}`); any other answer fails the case. An unconditional decision is the same for both and states
  the exact `reason` and `evaluation_error` of the answer, leaving out an empty one
  (`{no_opinion: {reason: ...}}`). A conditional decision is the exact `conditionsChain`
  (`{conditional: [{conditions: [...]}]}`), compared with the conditions sorted by `id` and the uuids in a Cedar
  condition (and in a reason) numbered (`<uuid1>`), because the server fixes neither.
- `perform` (kind only): a list of sub-cases, each sending the request itself as the user with its own `body` (for
  a create, update or patch; the SubjectAccessReview has none), with its real `outcome` (`allowed` or `forbidden`)
  and optional exact `message` and `expect_items`, and an optional short `name` for the report. `setup` and
  `cleanup` are steps of the admin around the sub-case, with `verb` and the fields of `resource` and a `body`
  (`namespace` absent or `""`: all namespaces, or a resource that has none). A performed request needs a verb the
  harness can send, and its selectors are sent as selector text. Cases that differ only in the body they send are
  one case with several sub-cases.
- `on_kind` (kind only): the decision the API server gives where an authorizer behind the webhook decides.

The integration tests post the SubjectAccessReview of every case to the webhook, once with the response type `cedar`
and once with `cel`.
