# Test cases

The cases of the integration tests (`tests/integration`) and of the kind tests (`tests/e2e`) are the same files,
read by the package `testcases` in `tests/cases`. The unit test `test_is_authorized` reads `simple.cedar` and
`simple.cedarschema` from here too.

A file `<name>.yaml` runs against the policy set `<name>.cedar` beside it. It names its schema, a path relative to the
file, so several files can share one; the schema is required, and the integration tests check that the policies
validate against it (strict mode).

```yaml
schema: ../../localdev/mount/e2e.cedarschema
cases:
- id: a-unique-id
  title: what the case shows
  status:
    run:
      request: {user: e2e-alice, groups: [g], verb: get, resource: pods, name: p}
      cel: {allow: {}}
      cedar: {allow: {}}
```

A case has an `id`, a `title` and a `status`: `run`, or `pending` with a `reason` (what the core does instead) and the
`run` the case will do once it is live. A pending case runs in no suite.

A `run` has:

- `request`: the request of `user` (with `groups`), from which the SubjectAccessReview is built. A resource request
  has `verb`, `group` (absent: `""`), `version` (absent: `v1`), `resource`, `namespace` (absent: `e2e-ns`; `""` is all
  namespaces), `name`, `subresource`, `label_selector` and `field_selector` (lists of requirements, as in the
  SubjectAccessReview), and for a create, update or patch a `body`. A non-resource request has `verb` and `path`.
- `cel` and `cedar`: the decision of the webhook with each `AUTHORIZATION_RESPONSE_TYPE`, one of `allow`, `deny`,
  `no_opinion` and `conditional`. An unconditional decision is the same for both and may state the exact `reason` or
  `evaluation_error` (`{no_opinion: {reason: ...}}`); otherwise they are not compared yet. A conditional decision is
  the exact `conditionsChain` (`{conditional: [{conditions: [...]}]}`), compared with the conditions sorted by `id` and
  the uuids in a Cedar condition numbered (`<uuid1>`), because the server fixes neither.
- `perform` (kind only): send the request itself as the user, with its real `outcome` (`allowed` or `forbidden`) and
  optional `message_contains` and `expect_items`. `setup` and `cleanup` are steps of the admin around it. A
  performed request needs a verb the harness can send, and its selectors are sent as selector text.
- `on_kind` (kind only): the decision the API server gives where an authorizer behind the webhook decides.

The integration tests post the SubjectAccessReview of every case to the webhook, once with the response type `cedar`
and once with `cel`.
