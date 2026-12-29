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
      request: {user: e2e-alice, groups: [g], verb: get, resource: pods, namespace: e2e-ns, name: p}
      cel: {allow: {reason: 'action get allowed by policies [PolicyID("policy0")]'}}
      cedar: {allow: {reason: 'action get allowed by policies [PolicyID("policy0")]'}}
```

A file with `kind_e2e: false` (default true) does not run on kind; `simple.yaml` has it.

A case has an `id`, a `title` and a `status`: `run`, or `pending` with a `reason` (what the core does instead) and the
`run` the case will do once it is live. A pending case runs in no suite.

A `run` has:

- `request`: the request of `user` (with `groups`), from which the SubjectAccessReview is built. A resource request
  has `verb` (as the SubjectAccessReview states it), `group` (absent: `""`), `version` (absent: `v1`), `resource`,
  `namespace` (absent or `""`: all namespaces, as in the SubjectAccessReview), `name`, `subresource`,
  `label_selector` and `field_selector` (lists of requirements, as in the SubjectAccessReview), and for a create,
  update or patch a `body`. A non-resource request has `verb` and `path`.
- `cel` and `cedar`: the decision of the webhook with each `AUTHORIZATION_RESPONSE_TYPE`, one of `allow`, `deny`,
  `no_opinion` and `conditional`, compared for equality. An unconditional decision is the same for both and states
  the exact `reason` and `evaluation_error` of the answer, leaving out an empty one
  (`{no_opinion: {reason: ...}}`). A conditional decision is the exact `conditionsChain`
  (`{conditional: [{conditions: [...]}]}`), compared with the conditions sorted by `id` and the uuids in a Cedar
  condition numbered (`<uuid1>`), because the server fixes neither.
- `perform` (kind only): send the request itself as the user, with its real `outcome` (`allowed` or `forbidden`) and
  optional exact `message` and `expect_items`. `setup` and `cleanup` are steps of the admin around it, with the same
  fields as a resource request (`namespace` absent or `""`: all namespaces, or a resource that has none). A
  performed request needs a verb the harness can send, and its selectors are sent as selector text.
- `on_kind` (kind only): the decision the API server gives where an authorizer behind the webhook decides.

The integration tests post the SubjectAccessReview of every case to the webhook, once with the response type `cedar`
and once with `cel`.
