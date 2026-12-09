# Changes to the Cedar cases, policies and schema since the harness was written

The rule (README E-6): the policies follow the schema, the expected outcomes do not. A change to an
expected outcome, `status`, `steps`, `acr_reviews`, `message_contains` or `expect_inactive` of a case
gets a row here that cites the Lean specification or the Kubernetes Go code. A change to a policy or to
the schema is a mechanical rename produced by `harness/gen_cedar_cases.py`, with the map written down.

Base: `399944d` (the harness before the webhook existed).

| What | Change | Why |
|---|---|---|
| expected outcomes, `status`, `steps`, `acr_reviews`, `message_contains`, `expect_inactive` | none | the 60 cases pass unchanged against the real webhook |
| policies under `cases/cedar/policies` | none | the core builder adapted to the schema (principal attributes `username`, `uid`, `extra`, ...; the version wrapper of `request` and `stored`), not the other way round |
| `cases/cedar/schema.cedarschema` | none | as above |
| harness code (`harness/run.py`, `casekit.py`, `api.py`) assertions | none | `run.py` only sets `CEDAR_DEBUG_COUNTERS=1` when `--webhook-counters` is given and passes the resource types file |

Wiring added (not a case change): `cases/cedar-resource-types.json` (which resource is which entity
type), a client certificate for the API server in `harness/cluster.py` (`gen_certs`,
`webhook_kubeconfig`, `node_curl`), a TCP readiness probe (the kubelet cannot present a client
certificate), and the environment variables `CEDAR_RESOURCE_TYPES_FILE` and `CEDAR_CLIENT_CA_FILE`.
They are set in cedar mode only (the stand-in is unchanged).

Harness wiring after blind review 1 (m-1), not a case change: an `update` step (GET, then PUT with
the resourceVersion read) reads and writes again once when the PUT answers 409 Conflict. The
Deployment controller can write the object between the two requests
(`cedar-legacy-scale-subresource-replicas` failed this way in 1 of 4 runs of the reviewer). Only a
409 is retried, once; the second answer is the one checked, and no expectation, `acr_reviews` or
other case field changed. A 409 Conflict comes from storage before validating admission, so the
first attempt sends no conditions review and the `acr_reviews` count is unchanged. No case expects a
409 from an `update` step.

## Reads (branch `7-reads`)

| What | Change | Why |
|---|---|---|
| write cases (`writes`, `conditional`, `verbs`, `fold`, `fixtures`, `failures`, `legacy`) | none: the diff of their JSON and policies is empty | reads do not touch the write path (`WriteIssuedUnchanged`) |
| `cases/cedar/reads.json` and 8 policy files | new: 8 cases | reads are in scope; `docs/reads/READS_PLAN.md` section 5 |
| `cases/cedar/skipped.json` | the reasons of the read cases change; no case is removed | the reason "writes only for now" is no longer true: the remaining read cases need types the schema lacks, or are non-resource requests |
| `harness/run.py`, `harness/casekit.py` | `list` and `watch` steps with `label_selector` and `field_selector`; selector requirements in `sar` steps | a read is a request too |
| `crates/webhook/Dockerfile`, `build-image.sh` | cvc5 in the image; runtime image Debian 13 | the solver of the reads; a binary that spawns a process refers to glibc 2.39 symbols (`pidfd_spawnp`) |
