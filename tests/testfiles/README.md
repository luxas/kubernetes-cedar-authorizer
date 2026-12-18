# Test cases

The cases of the integration tests (`crates/webhook/tests/integration`, in process) and of the kind tests (`tests/e2e`) are the same
files. A file `<name>.yaml` holds small cases and runs against the policy set `<name>.cedar` beside it, with the schema
`<name>.cedarschema` if that exists beside it and else `localdev/mount/e2e.cedarschema`. A file with the top-level
`namespace_metadata: true` (`namespace`) runs against the generated schema with `namespaceMetadata` on every resource
type that has a namespace (`tests/cases/build.rs` writes it). The directory is the one
the repository already calls `testfiles` (`crates/schema/testfiles`), and the unit test `test_is_authorized` reads
`simple.cedar` and `simple.cedarschema` from it.

A case has an `id`, a `title`, one of two variants, and an `answer`:

- `request`: a real request of `user` (with `groups`), with its real `outcome` (`allowed` or `forbidden`) and optional
  `message_contains` and `expect_items`. Its SubjectAccessReview is derived from the request, so the two cannot drift
  apart. `setup` and `cleanup` are steps of the admin around it (kind only). Selectors are `key=value`.
- `sar`: only a SubjectAccessReview spec, with its own user and groups.
- `answer`: `allow`, `deny` or `no_opinion`, or for `conditional` the exact `conditionsMap` of
  `status.conditionalDecision` for both response types: `{kind: conditional, cel: {allowConditions: [...],
  noOpinionConditions: [...]}, cedar: {...}}`. `reason_contains` is optional.

The integration tests post the SubjectAccessReview of every case to the webhook, once with the response type `cedar`
and once with `cel`, as a client that handles conditional decisions (`spec.authorizationOptions`). The kind tests post it to the API server and, for a `request`, send the request too.
The conditions are compared with each list sorted by `id` and the uuid in a Cedar condition numbered
(`<uuid1>`), because the server does not fix either. `on_kind` (kind only) is the kind the API server gives where an
authorizer behind the webhook decides. `status: pending` with a `reason` keeps a case out of both suites.

A `cedar` condition is the residual policy in Cedar's JSON policy format, of the type
`kubernetes.cedarpolicy.com/residual-policy`. It reads what was unknown through the request's paths
(`resource.request.v1`, `resource.stored.v1`, `resource.namespaceMetadata`, `resource.namespace` on the generated
schema).

`rerecorded/` keeps condition texts as they were before they were re-recorded: `before-cedar-4.15.yaml` before the
move to cedar-policy/cedar@ea938ca, whose printer writes the same policy differently, and `before-request-paths.yaml`
before the conditions named the request's paths instead of generated entity ids. The integration test
`condition_texts_agree` checks that the texts of `before-cedar-4.15.yaml` and `before-request-paths.yaml` are the same
policies, and that each text of `before-request-paths.yaml` evaluates as the text its case records now on the
objects of `rerecorded/objects.yaml`.
