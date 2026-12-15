# READS_PLAN: read requests (get, list, watch, selectors) for the Cedar authorizer

Branch `7-reads` (worktree `/local/home/luxask/code/wt/kca-7-reads`), cut from `6-kind-e2e` at `c1de95a`.
Pinned release: Kubernetes `v1.38.0-rc.0` (`e2e/versions.env`). Review branch: `impl-conditional-authz-review` (`f6cd4fe`).
Citations `rc0:` are `https://raw.githubusercontent.com/kubernetes/kubernetes/v1.38.0-rc.0/<path>` (fetched);
`review:` are the same path on the review branch (line numbers there are shifted by up to 8 in `webhook.go` and `types.go`; every line number
below is the rc.0 one unless marked `review:`); `kep:` is `/local/home/luxask/code/kubernetes/review/kep.md`.

## 0. Decision record (user ruling, quoted)

> Read requests get NO conditions. The answer is always unconditional (Allow, Deny or NoOpinion).
>
> The answer comes from the request's field and label selectors (the SubjectAccessReview's `fieldSelector` / `labelSelector` requirements, as the API server sends them on get/list/watch). A read is allowed only when the selector is safe for any possible authorized object: every object the selector can match must be one the policies authorize. In other words, "the set the selector matches is a subset of the set the policies allow", decided with a SymCC check through the `SolverPool`.
>
> The forbid side follows the existing fail-closed semantics: if some object the selector can match could be denied by a forbid, or the check errors or times out, the read is not allowed (say in the plan whether that gives Deny or NoOpinion, citing the Lean spec and the KEP).
>
> No selector, or one that does not narrow to a provable subset, means the policies must allow every object in scope, else not allowed.
>
> Lean: state the read decision in terms of this subset property, prove it sound against the reference semantics (allowed read implies every matching object is authorized under `full`), and build on Cedar's SymCC soundness theorems. Trust in cvc5 is a named hypothesis.
>
> Rust: implement the same check with `cedar-policy-symcc` at rev 99a88d53 and the `SolverPool`, with tests for subset holds, subset fails by one object, forbid overlap, and solver error/timeout.

Also from the user: the solver pool is `cedar_policy_symcc::solver_pool` (`SolverPool::new(SolverPoolConfig::default()).await?`,
`pool.acquire().await?` gives a `PooledSolver`, `mark_failed()` on a bad one, passed to `CedarSymCompiler::new(solver)`), in the cedar repo at
`99a88d53fd587299d41e2d0c8b9da88632490711` (the rev the workspace pins), cvc5 at `/home/linuxbrew/.linuxbrew/bin/cvc5` (`CVC5` env var).
This ruling overrides every other sentence of this plan that disagrees; the sections below are written to agree.

## 1. What the KEP and rc.0 say a read can receive

### 1.1 Findings

| # | Finding | Evidence |
|---|---|---|
| K-1 | Enforcement is split between the conditions-aware authorization filter and the `AuthorizationConditionsEnforcer` admission plugin. The enforcer is "the only enforcement point that evaluates conditions". Admission does not run for reads (the classifier below only marks admission verbs). | `kep:205-216`, `kep:3485` (table row `conditionsenforcer`; the table starts at `kep:3470`) |
| K-2 | Coverage of reads is a stated non-goal of the alpha: "Coverage of read, `GET` connect and impersonate verbs can be added later." | `kep:214-216`, footnote `kep:240-247` |
| K-3 | The filter calls `ConditionsAwareAuthorize` only for requests the classifier marks conditional. The classifier is true only for resource requests whose verb is in `admissionVerbs = {create, update, patch, delete, deletecollection}` and whose GroupResource is not excluded from admission. Every other request, so every read and every non-resource request, goes through `Authorize` lifted with `ConditionsAwareDecisionFromParts`: unconditional. | `rc0:pkg/controlplane/apiserver/config.go:294,299-326`; `rc0:.../endpoints/filters/authorization.go:163-167`; `kep:3484` (table row "request not classified conditional"); `authorization.go` is identical on the review branch, `config.go` differs by a comment only |
| K-4 | A decision attached to the context for a read can only be an unconditional one; the request is served iff the decision is `Allow`. | `rc0:.../filters/authorization.go:163-167` (decision), `:190-197` (Allow serves the request), `kep:3484` |
| K-5 | The webhook authorizer's `Authorize` (the call made for a read) sends a SubjectAccessReview without `authorizationOptions`. Only `ConditionsAwareAuthorize` advertises `handledDecisionTypes`. If the webhook nevertheless returns a conditional decision to this non-opted-in caller, `Authorize` returns the decision's `FailureDecision()` plus an error (Deny if a Deny is possible, else NoOpinion), and an explicit `denied` wins over it. | `rc0:.../webhook/webhook.go:219-248` (request without options), `:257-270` (the switch; unrequested conditional at `:263-266`), `:274-290` (`ConditionsAwareAuthorize`, `HandledDecisionTypes` at `:289`) |
| K-6 | A client can still ask a SubjectAccessReview or SelfSubjectAccessReview with `authorizationOptions` for any verb, including `get`: "conditions can be returned for any verb in `SubjectAccessReview` responses". Nothing evaluates them for a read, and the KEP defers conditional reads to another KEP (Appendix B: "Conditional Reads are NOT part of this proposal right now"). That this authorizer returns no conditions for a read, also to an opted-in SubjectAccessReview, is **the user's ruling (section 0)**, not something the KEP requires: the KEP explicitly allows an authorizer to return conditions for any verb on an opted-in SubjectAccessReview. | `kep:217-221`, footnote `kep:241-247`, `kep:4898-4903`; `kep-delta.md:239` (F29: "The SAR registries return conditions for any verb or resource to an opted-in client") |
| K-7 | `fold down for GET` is tested in the integration suite with an **in-process test authorizer that returns conditions** for a GET: with a Deny condition it folds to Deny, without one to NoOpinion and RBAC allows. The test is about the fold, so it has no counterpart for an authorizer that returns no conditions for reads (see 2.3). | `rc0:test/integration/apiserver/conditionalauthorization/conditionalauthorization_test.go:1340,1363` (cases K34, K35 in `e2e/README.md`) |
| K-8 | Selectors: `list`, `watch` and `deletecollection` support `fieldSelector` and `labelSelector`; `get` does not (its name comes from the path). `deletecollection` is a write (classified conditional) and is unchanged by this item. For `list` and `watch`, an exact match (`=`) on `metadata.name` that is a valid path segment becomes the attributes' name. **Only `metadata.name` is folded**: `metadata.namespace` is not folded into the namespace, and for `list`/`watch` over all namespaces the namespace is `""`, which in a SubjectAccessReview means "all" for namespaced resources (and is also what a cluster-scoped resource sends). | `rc0:.../endpoints/request/requestinfo.go:88,236-250,261`; `rc0:.../api/authorization/v1/types.go:107-109` |
| K-9 | On the wire a selector is a list of requirements. Field selector operators `In` (from `=`, `==`, `in`) and `NotIn` (from `!=`, `notin`), one value each; label selector operators `In`, `NotIn`, `Exists`, `DoesNotExist`; label `Gt`/`Lt` are dropped. The webhook client drops requirements it cannot express ("since requirements are AND'd, it is safe to ignore unknown requirements"), keeps partial requirements when parsing failed, and the API doc says a webhook that does not understand the requirements may authorize as unlimited, because selectors "can only limit access, not broaden it". `rawSelector` is to be ignored. A field value the object does not have is the empty string for field selectors (Go `fields.Set`), and a label `NotIn`/`!=` matches an object without that label key. | `rc0:.../webhook/webhook.go:558-658` (`resourceAttributesFrom` 558, `fieldSelectorToAuthorizationAPI` 586, `labelSelectorToAuthorizationAPI` 620); `rc0:.../api/authorization/v1/types.go` (`ResourceAttributes` selector docs and `LabelSelectorAttributes`/`FieldSelectorAttributes` doc comments, about lines 130-185 at rc.0) |
| K-10 | The API server enforces the selector: only objects matching it are returned. This is what makes "authorize the selector" meaningful for a list. | `types.go` ("can only limit access, not broaden it"), `kep:4872-4895` (Appendix B reasoning) |
| K-11 | The review branch and rc.0 agree on the **read-relevant** code: the filter (`authorization.go`, diff empty), `requestinfo.go` (diff empty), the classifier (`config.go` differs by a comment about unsafe delete), `Authorize` and the selector conversion in `webhook.go`. The files are **not** identical: `webhook.go` differs by the `EvaluateConditions`/`tryEvaluateUsingBuiltins` refactor (rc.0 `:441-450`, `:942-972`), `types.go` by alpha/beta markers, and the integration test by the unsafe-delete test (`e2e/README.md:372`). None of it concerns reads. rc.0 wins and there is nothing to override. | `diff` of the five fetched files against `git show impl-conditional-authz-review:<path>` (0 lines for `authorization.go` and `requestinfo.go`, 8 for `config.go`, 41 for `webhook.go`, 16 for `types.go`) |

### 1.2 Consequence (the decisions this plan rests on)

**R-1. A read is answered unconditionally** (the ruling; K-1..K-6 say no enforcement point evaluates conditions for a read, so nothing would consume them).
The Cedar authorizer returns `Allow`, `Deny` or `NoOpinion` for every read, never a `ConditionsMap` or `Union`, also when a
SubjectAccessReview opts in. It does not invent an enforcement point.

**R-2. The reference `full` for a read, and the interface it fits.** The object a read returns is unknown at authorization
time: for `get` the stored object, for `list` and `watch` every stored object matching the selectors. `World.ConditionsData` is
"the data the decision is judged against", so for a read it is **one object the read may return** (a witness), together with the
request the API server would authorize for that object. `Consistent a d` says the witness is such an object, **selectors and scope
included**: the concrete request and entities of `d` are schema-valid and refine the partial ones of `a`
(`Adapter.isValidAndConsistent`, as for writes); the object is stored under the version of the request; the selection policy of
R-5 evaluates to `true` on them; and the resource's `name` and `namespace` are those of the object (R-5, scope ties). `full a d` is
the write-style decision for that witness (`fullDecision`: a `forbid` that is satisfied or errors: Deny; else a satisfied `permit`:
Allow; else NoOpinion; `PLAN.md` D-2). With no change to `Sound`: `allowSoundUnconditional` says an unconditional Allow is an Allow of
`full` for **every** consistent witness, i.e. for every object the selectors can match (the subset property); `denyFaithful` says
that if **some** consistent witness is denied, the issued decision is the unconditional `Deny`.

Two limits of this interface, both consequences of `Lawful`/`Sound` as they are defined (`K8sAuthz/Spec/Authorizer.lean`):
(1) `Lawful.exactUnconditional` demands `decision = full a d` for **every** consistent `d` in `Domain`; for a read `full` varies
with the witness (some matching objects allowed, some not), so a read authorizer is `Sound` but **not `Lawful` except where `full` is
constant over the consistent witnesses**; the plan proves `Sound` and states exactness only through the decision table (3.2).
(2) The SymCC verdict quantifies over every strongly well-formed environment of the schema, which is a superset of the consistent
witnesses (any entity store, not only the known one); `holds` is therefore sufficient for the subset property, and `fails` does
not prove that a consistent counterexample exists. A spurious `fails` can only over-deny or under-allow (never the converse), which
`Sound` permits.

**Sound needs one more link, a named hypothesis.** `Sound` quantifies over consistent `d`; the claim "every object the API server
can return is authorized" needs that every object it can return is represented by a consistent witness: the extension of
`K8sAuthz.ConsistencyEstablished` (`Spec/Hypotheses.lean`) to reads, `ReadConsistencyEstablished`: for every request the API
server authorizes as a read and every stored object it would return for it, the builder produces `d` with `Consistent a d`. This
contains (a) the object converts (it is projected onto the schema, undeclared fields dropped, `object_converter.rs`; a declared
field of the wrong type does not convert, and for a read there is no per-object failure path, so this is a trust assumption on
stored objects and the generated schema), and (b) the selection policy covers Go's selector semantics: every object that the
SubjectAccessReview's requirements match makes the selection policy true (`SelectionCoversSelectors`; dropping a requirement or
an unsupported field path only enlarges the selection, K-9).

**R-3. The read decision is the subset check** (the ruling). Let `Sel(a)` be the set of objects the selection policy of R-5 can
match (selectors, version, and the known scope: resource type, namespace, name), and `Pol(a)` the objects the policies authorize
for the request: `Pol(a) = { o | no forbid is true or errors on o, and some permit is true on o }` (K8s semantics, so that it is
`full = Allow`; `fullDecision` in `lean/CedarK8s/Spec/Authorizer.lean`). The read is Allow iff `Sel(a) ⊆ Pol(a)`, which splits exactly
into two queries, over the policies that remain after Cedar's partial evaluation of everything known (principal, action,
resource type, and namespace and name when known: the residuals mention only what is unknown, the object and the unknown scope):

* **Q-forbid**: for every object of `Sel(a)`, every forbid residual evaluates to exactly `false` (no forbid is true **or errors**;
  Kubernetes semantics, `fullDecision`). Cedar query (Lean `verifyAlwaysMatches`, theorem `Cedar.Thm.verifyAlwaysMatches_is_sound`,
  `Cedar/Thm/Verification.lean:84`; Rust `CedarSymCompiler::check_always_matches_opt`): the checker policy
  `permit(principal, action, resource) when { !(sel && (F1 || ... || Fn)) }` always matches, where `sel` is the `when` body of the
  selection policy and `Fi` the forbid residuals. It is true on an object iff `sel && F` evaluates to exactly `false`, so a `forbid`
  that errors on a selected object makes the query fail (an error of `sel` itself makes it fail too: `sel` is written with `has`
  guards and is meant never to error). `verify_evaluate_pair` is **not** used: it is `pub` inside the private module `symcc` of
  `cedar-policy-symcc` and only `Asserts` is re-exported (`lib.rs:21,49`), so the Rust crate cannot call it; the single-policy
  `check_always_matches_opt` is the same query.
* **Q-permit**: for every object of `Sel(a)`, some permit residual is true. Cedar query (Lean `verifyImplies`,
  `Cedar.Thm.verifyImplies_is_sound`, `Cedar/Thm/Verification.lean:542`; Rust `check_implies_opt`): `[selection] ⇒ [permit residuals]`
  as `isAuthorized` of the permit-only set; an erroring permit does not allow, which is Cedar's own semantics for a permit and
  `fullDecision`'s. A residual permit that is already `true` is part of the set (it is the literal `true`).

Results (`holds` = the property holds in every strongly well-formed environment of the schema (`check_*` returns `Ok(true)`);
`fails` = `Ok(false)`, a counterexample exists in that environment, which may not be realizable as a consistent witness (R-2 (2));
no answer = `unknown`, error, timeout, pool failure, a residual that does not compile):

| Q-forbid | Q-permit | decision | why |
|---|---|---|---|
| holds | holds | **Allow** | `Sel ⊆ Pol`: every matching object is authorized (`Sound.allowSoundUnconditional`) |
| holds | fails or no answer | **NoOpinion** | not provably allowed, and no object can be denied by a forbid (`Sound.denyFaithful` is satisfied: no consistent `d` has `full = deny`); other authorizers (RBAC) may still allow |
| fails | any | **Deny** | some matching object could be denied: `Sound.denyFaithful` requires the unconditional `Deny` if such a witness exists. It may deny when the counterexample is not realizable: over-denial is allowed by `Sound`, not exact |
| no answer | any | **Deny** | fail closed: a forbid may fire on some matching object, so a Deny must not be lost (`Sound.denyFaithful`); never Allow |

Q-forbid is asked only if a forbid residual is open after partial evaluation (otherwise Q-forbid holds by construction, there is
nothing to ask). Q-permit is not asked if Q-forbid did not hold. The decision table is the function `readDecision (forbidOpen,
forbid, permit)` of 3.1; with `forbidOpen = false` the forbid answer is `holds`, so there is no case "forbid not holds and
no open forbid".

Why Deny and not NoOpinion on a forbid failure or error, and NoOpinion when only Q-permit fails. The user's ruling asks the plan to
say which, citing the Lean spec and the KEP. **Lean**: `Sound.denyFaithful` (`K8sAuthz/Spec/Authorizer.lean`, "A Deny of `full` is
visible in every refinement": an unconditional refinement must be `.unconditional .deny`), `Sound.authorizeNotMorePermissive`
(authorize is never more permissive than the folded-down decision, and a folded Deny stays a Deny), and
`K8sAuthz.FailClosedIsDeny` (`Spec/Hypotheses.lean:48`, proved for every `Sound` authorizer by `failClosedIsDeny_of_sound`):
an authorizer that cannot rule out a `full = deny` witness must answer Deny, and may answer NoOpinion only when no consistent
witness is denied. The existing write path does the same: `PartialEvaluationFailureIsDeny` and `ErroringForbidIsDenyAtAuthorization`
(`CedarK8s/Spec/Authorizer.lean`) make a failed partial evaluation and an erroring forbid an unconditional Deny. **KEP**:
`FailureDecision` is "`Deny` if `Deny` is in `PossibleDecisions`, otherwise `NoOpinion`" (`kep:538-541`), and an authorizer folds a decision it
cannot hand over to its `FailureDecision` (`kep:548-552`). The KEP states that rule for conditional decisions, not for reads; the read
rule is the same rule applied to the possible outcomes of the subset check ("a Deny is possible" = a forbid is open on some matching
object), which is this plan's reading, not KEP text. The webhook's own `failurePolicy` (`kep:1455-1468`) concerns a malformed
response from a *remote* authorizer and does not apply here. "Deny only if a forbid is still open": if partial evaluation leaves no open forbid residual,
a failed or timed-out Q-permit gives NoOpinion, because no object can be denied. Not Allow in any error path (test, section 4).

No selector, or one that does not narrow: `Sel(a)` is the whole scope (all objects of the resource type, version, namespace,
name), the same queries answer "the policies allow every object in scope, else not allowed". A selector the builder cannot encode
is dropped (K-9: it only narrows), so `Sel` only grows: the answer is for the broader read, never more permissive.

**R-4. Fast paths that need no solver (exact, from partial evaluation).** The read path starts from the same partial evaluation as a
write and the **Kubernetes** reading of it, `issueFromResiduals` (`CedarK8s/Spec/Authorizer.lean`): a `forbid` residual that is `true` or
`error` is an unconditional Deny (`ErroringForbidIsDenyAtAuthorization`), not Cedar's `TpeResponse::decision()`, which skips an
erroring forbid (`cedar-policy-core/src/tpe/response.rs:89-132` (`decide`, `decision_from_residuals`: only `is_true` forbids count)). If the partially evaluated decision is unconditional (Allow, Deny or
NoOpinion), that is the answer, with no query: this is the whole answer for policies about principal, action, resource type, and
about namespace and name when they are known. Otherwise a `ConditionsMap` is left; its Deny conditions are the open forbids
(`forbidOpen`) and its Allow conditions the open permits, and the two queries of R-3 are asked on them. A read whose queries
are not needed never touches the pool. A residual that still contains an error node inside a larger expression (Cedar converts
`Residual::Error` to an internal extension call, `cedar-policy-core/src/tpe/residual.rs:41,570-573`) does not compile in SymCC and is "no answer".

**R-5. Scope, version, selection policy.** `selected_a` is a Cedar `permit(principal, action, resource)` whose `when` is the
conjunction of the following clauses (each written with `has` guards, so that it never errors and type-checks against the schema).

1. `resource has stored`, and the object is read under the version `v` of the request (SAR `version`): `resource.stored has v`, and
   every clause below reads `resource.stored.v`. If `version` is empty or `*` or not declared by the schema, the version-specific
   requirements are dropped (broader scope).
2. **Scope ties.** For every scope attribute of the resource entity the object's own metadata is that attribute. If the
   namespace is known and non-empty: `resource.stored.v.metadata.namespace == "<ns>"` (the policies see `resource.namespace`
   as that constant, TPE substitutes it). If the namespace is `""`: for a read this means **all namespaces** (K-8,
   `types.go:107-109`), also for a cluster-scoped resource where it is the only value. The builder must then mark `namespace` as
   **unknown** in the partial resource entity (`partial_marker("unknown")`, as it already does for an unknown `name`), **not
   absent**, and add the tie `resource.namespace == resource.stored.v.metadata.namespace` (with `has` guards on both sides, both
   absent when the object has none). Absent would make TPE prune every `forbid when resource.namespace == "supersecret"` as `false`
   and the read would be wrongly allowed. Today's write builder omits an empty namespace (`kubernetes.rs:215-217`); that
   stays for writes (a write names its namespace) and changes for reads only. The same for the name: known name: `stored.v.metadata.name ==
   "<name>"`; unknown: `resource.name == resource.stored.v.metadata.name`. This is what the legacy implementation did by
   constraining `resource.namespace` and `resource.name` with the selectors (`legacy-pre-1.38 src/cedar_authorizer/symcc.rs:99`, `apply_field_selectors_to_expr` at `:178`,
   `default_from_selectors` in `src/k8s_authorizer/attributes.rs:349`).
3. One clause per requirement of the field and label selectors. Label (on `resource.stored.v.metadata.labels`): `In` is
   `has key && [values].contains(labels[key])`, `NotIn` is `!(has key) || ![values].contains(labels[key])` (an object without the key
   matches), `Exists` is `has key`, `DoesNotExist` is `!(has key)`. Field: the field path maps to a schema path from a per-resource
   table the schema generator emits (`metadata.name`, `metadata.namespace` are the tied attributes above, `spec.nodeName`, ...);
   a field the object does not have is the empty string in Go, so `In [v]` with `v != ""` is `has f && f == v`, `In [""]` is
   `!(has f) || f == ""`, `NotIn [v]` is `!(has f) || f != v` for `v != ""`. A field path with no mapping, a label key that the
   schema does not declare (labels are a declared-keys record, D-14; the converter drops other keys), or a requirement that is not
   a Go operator is dropped (broader scope, K-9). Field values are strings on the wire; a mapped non-string field (a number, a
   boolean) is dropped.

`Sel(a)` grows by every dropped clause and never shrinks, so a dropped clause can only make the answer more conservative.
`get` has no selectors (K-8); the name is the scope.

**R-6. What a policy can say.** `resource.request` is absent; `resource.stored` is the returned object (unknown); `name` is known for
`get` and for `list`/`watch` with an exact `metadata.name` match (K-8), else unknown (tied to the object, R-5); `namespace` is known
when non-empty, else **unknown** for a read (R-5), never absent. Policies written on selector values themselves
(`resource.labelSelector` as data) are **not added**: no source in the KEP or the legacy policies has them, the solver reasons about
the selection directly (YAGNI). Policies written on the object, the namespace or the name apply to every returned object.

**R-7. Fail closed, always.** Solver error, `unknown`, timeout, a pool that cannot give a solver, a policy the compiler rejects
(unsupported feature) are "no answer" (table above). The webhook never returns Allow on that path. The timeout is a configured
bound per read (default 2s: a design choice, not from the KEP; it must stay below the `timeout` of the webhook entry in the API server's `AuthorizationConfiguration`, which the e2e harness sets and the plan does not assume). It is a
`tokio::time::timeout` around the solver call, **with the `CedarSymCompiler` owned outside the timed future**, so that on expiry the
caller still holds it and calls `compiler.solver_mut().mark_failed()` (the `PooledSolver` is then discarded instead of being reset and
put back into the pool, where cvc5 could still be computing and would answer the next query with the previous verdict). The wait for
a free solver is `SolverPoolConfig::acquire_timeout` (solver_pool.rs:116), not a second timeout of the plan. `SolverPool` always
spawns `LocalSolver::cvc5()`, i.e. `cvc5 --tlimit=60000` (`solver.rs:233`), not configurable through the pool: a discarded cvc5 can
run for up to 60s after the read has been answered, and a discarded solver releases its pool permit at once, so a burst of
timeouts can run more cvc5 processes than `max_solvers`. The plan states this limit and tests it (4); a bound on in-flight timeouts
(a semaphore in `crates/symcc`) is part of the item.

### 1.3 Non-resource requests

Non-resource requests (`/healthz`, `/openapi/v2`: SAR `nonResourceAttributes{path, verb}`) are unconditional by K-3
and are in scope as reads (the skipped legacy cases `skip-legacy-nonresource-1..4`). They need no solver: no object, so the
decision is the partial evaluation (R-4). The legacy schema has the entity type `k8s::nonresource::NonResourceURL` (`K8S_NONRESOURCE_NS`,
`legacy-pre-1.38 src/schema`, `crates/schema/src/core.rs:226`, `kube_invariants/policyset.rs:322`) with attribute `path` and one action per
lower-case HTTP verb (`get`, `head`, `post`, ...); this item takes the same shape unless the current schema crate already differs
(check `crates/schema` first; the type name in this plan is a design choice). They are the last item and may be cut (then they stay
`NoOpinion`, listed in the report).

## 2. How the earlier proposal maps onto this

### 2.1 `PLAN.md`
`PLAN.md` section 2 "Out of scope" and F-6 name "reads/selectors" and `GET` connect. This item implements reads and
selectors; `GET` connect (`kep:210-215`, K-3) stays out of scope: it is a read-verb request the classifier does not
mark, so it would be answered by the read path only if the schema had a connect resource; it does not (stays NoOpinion).
`PLAN.md` D-2 (Kubernetes semantics for forbid) applies unchanged to `full` of a witness.

### 2.2 `legacy-pre-1.38` (`src/k8s_authorizer/selectors.rs`, `src/cedar_authorizer/authorizer.rs:486-600`, `docs/legacy/`)
| Legacy | Here |
|---|---|
| `Selector{key, op: In/NotIn/Exists/NotExists}`, `exact_match` | wire requirement record (K-9; `DoesNotExist`, not `NotExists`, is the wire name), values as a Cedar set; exact match is the Go `RequiresExactMatch` already applied by the API server to `name` (K-8) |
| `default_from_selectors`: fill `resource.name`/namespace from selectors | not needed for `metadata.name` of a real request (K-8 folds it); `metadata.namespace` is **not** folded by Kubernetes, so the scope ties of R-5 (2) do what the legacy `resource.namespace` constraint did; policies do not read the selector (R-6) |
| SymCC `selector_conditions_are_authorized` (`src/cedar_authorizer/symcc.rs:65`): Allow iff `objectSelected(o) => isAuthorized(o)` for all `o`; else Deny (the legacy comment at `authorizer.rs:~527-560` sketches the same split into a forbid query and a permit query) | **Ported, as the read decision** (R-3), on the residual policies after partial evaluation, through `SolverPool`. Differences: K8s semantics (an erroring `forbid` denies), the forbid side is its own query so that a failure is Deny only when a forbid is open, and not-provably-allowed without a possible forbid is NoOpinion (not the legacy blanket Deny) so RBAC can still allow. |
| non-resource requests via `K8S_NONRESOURCE_NS` | section 1.3 |

### 2.3 Skipped e2e cases that become in scope
`skip-legacy-admin-get`, `skip-legacy-nonresource-1..4`, `skip-legacy-read-1..13`, `skip-legacy-getting-started-readers`,
`skip-legacy-getting-started-node-agent`, `skip-legacy-getting-started-selectors` (ids in `e2e/cases/cedar/skipped.json`).
Each is turned into a case (decided by the subset check R-3, or by partial evaluation R-4) or stays skipped with an updated reason
(needs a solver the harness cannot provide, or an unsupported policy feature). The mapping is written in `e2e/CASE_CHANGES.md`
and the report.

**Not in this list:** `skip-k8s-fold-down-get-deny` and `skip-k8s-fold-down-get-noopinion` (K34, K35). They test that an authorizer
which *returns conditions* for a GET is folded down (K-7). This authorizer never returns conditions for a read (ruling), so there is
nothing to fold; `skipped.json` already says they are covered by the self-tests `st-fold-down-get-with-deny-condition-is-forbidden`
and `st-fold-down-get-without-deny-falls-through-to-rbac`. They stay skipped with that reason, are not new coverage, and are
not counted. The Cedar-side read cases that replace them are "an opted-in SelfSubjectAccessReview for a read returns no conditions"
and the Allow/Deny/NoOpinion cases of section 5.

## 3. Lean

Layout rules (`scripts/check.sh`, `scripts/check-cedar-layout.py`, `scripts/check-names.sh`): statements are
`abbrev … : Prop` in `Spec/`, proofs in `Proofs/` (one `example` per statement in `Proofs/Audit.lean`), examples in
`Examples/`; exact KEP and Go names; 0 `sorry`; standard axioms only; kernel replay.

### 3.1 Generic spec, new file `K8sAuthz/Spec/Reads.lean` (import `Enforcement`)
Go names: `ConditionalAuthorizationRequestClassifier`, `Authorize`, `ConditionsAwareDecisionFromParts`, `FailureDecision`.

* `def servedRead (A) (a) : Bool := A.authorize a == .allow` (the filter for a request the classifier does not mark:
  `filters/authorization.go:163-167`, `:190-197`). A write is `served`; a read is `servedRead`. Unlike `served`, it reads
  `authorize`, not the conditions-aware decision.
* **`ReadServedIsSubset`** (the ruling's soundness statement): `Sound full refinements A` → `servedRead A a = true` →
  `∀ d, Consistent a d → full a d = .allow`. In words: an allowed read means every object the selectors can match is authorized
  under `full`. Proof: `authorizeNotMorePermissive` gives `foldDown = allow`, which only an unconditional Allow has
  (`failureDecision` is never Allow), `Sound.issued` puts it among the refinements, `allowSoundUnconditional` gives `full = allow`
  for each consistent `d`. It is `EnforcementForward` (`Spec/Enforcement.lean:59`) read at `authorize` and generalized over `d`; the
  content that is new is in the Cedar instance (3.2), not here.
* **`ReadDenyIsVisible`**: `Sound full refinements A` → `Consistent a d` → `full a d = .deny` → `A.authorize a = .deny`. From
  `denyFaithful` (`possibleDecisions.deny`, and an unconditional refinement is Deny) and `authorizeNotMorePermissive` (a folded Deny
  stays a Deny). It restates `FailClosedIsDenyOfSound` (`Spec/Hypotheses.lean:55`) at `authorize`.
* **No `ReadServedExact` / no `Lawful` for reads.** `Lawful.exactUnconditional` would demand that an unconditional decision equal
  `full a d` for every consistent `d` in the domain, and `full` varies with the witness (R-2). Exactness is stated on the
  decision table instead (`readDecision_allow_iff`, below) and, under `OracleComplete` and realizability, in 3.2.
* **`readDecision`** (the decision table of R-3 as a function, generic in the two solver answers): `QueryAnswer := holds | fails |
  noAnswer` and `readDecision (forbid permit : QueryAnswer) : Decision := if forbid ≠ holds then deny else if permit = holds then allow
  else noOpinion`, used when a forbid is open; when no forbid is open the caller passes `forbid := holds`. Statements:
  `readDecision_allow_iff` (Allow iff both hold), `readDecision_not_allow_of_noAnswer` (**fail closed**: a `noAnswer` is never Allow),
  `readDecision_deny_of_forbid_not_holds`, `readDecision_noOpinion_iff` (forbid holds, permit does not).
* New file `K8sAuthz/Spec/Selectors.lean`: Go `metav1.FieldSelectorRequirement` / `LabelSelectorRequirement` with the wire operators
  (K-9: field `In`, `NotIn`; label `In`, `NotIn`, `Exists`, `DoesNotExist`) and Go's matching (absent field = `""`; label `NotIn`
  matches an absent key); `Requirement.Matches`, `Requirements.Matches`. Statements **`SelectorsOnlyNarrow`**
  (`Matches (r :: rs) o → Matches rs o`, so dropping a requirement only enlarges `Sel`) and **`ExactMatchIsNamed`** (Go
  `RequiresExactMatch`, K-8). `DroppingRequirementsIsSafe` is `SelectorsOnlyNarrow` plus monotonicity of "for every consistent `d`" in
  the set of consistent `d`; it is stated only if the proof is a few lines, otherwise it is dropped (not asked for by the ruling).

### 3.2 Cedar instance, `CedarK8s/Spec/Authorizer.lean` and proofs
* `EntityBuilder` gains `isRead : Attributes → Bool` and `selection : Attributes → Option Cedar.Spec.Policy` (the policy
  `selected_a` of R-5; `none` for a write). Today `toPartial` is `none` for a read, which makes `Consistent` false there and the
  authorizer answer NoOpinion (`OutOfScopeIsNoOpinion`); that is what changes. `Consistent a d` gains, for a read: "the selection
  policy evaluates to `true` on the concrete request and entities of `d`" and "the resource's name and namespace are the
  object's (R-5 scope ties)". The read witness is a new `ConditionsData` variant (the type is the builder's: today
  `AuthorizationConditionsReview` data). For a write nothing changes. `ReadConsistencyEstablished` (R-2) is a new named hypothesis next to
  `ConsistencyEstablished`.
* New `CedarK8s/Spec/Reads.lean`:
  * `structure ReadOracle`: the solver as the spec sees it. `forbidAnswer`, `permitAnswer : Attributes → QueryAnswer`. The
    configuration holds one (`CedarConfiguration.readOracle`).
  * **Trust, named hypotheses (Hypotheses style, not axioms).** Cedar proves the SymCC *compiler and verifier* sound against the
    Lean semantics (`Cedar/Thm/SymCC/Verifier/*`, `Cedar/Thm/Verification.lean`) and proves nothing about the SMT-LIB **encoder**
    (`Cedar/SymCC/Encoder.lean`: no `Thm/SymCC` file for it), the solver, or the **Rust port** `cedar-policy-symcc` that the webhook runs.
    So trust is stated in one place at the strength the proofs need, which is the unsat direction only:
    **`SolverTrust`**: if the oracle answers `holds` for a query, the asserts Cedar's Lean `verifyAlwaysMatches` /
    `verifyImplies` produce for it are unsatisfiable (`εnv ⊭ asserts`). It covers cvc5, Cedar's encoder, and that the Rust crate
    computes the Lean `verify*` asserts (it is differentially tested against the Lean in the cedar repo; this item does not
    re-prove it). Nothing is assumed about `fails`.
  * **`OracleSound`**, the statement the instance needs: `forbidAnswer a = holds` → for every consistent `d`, every forbid of the
    policies is exactly false on `d` (neither true nor an error); `permitAnswer a = holds` → for every consistent `d`, some permit is
    true on `d`. **Proof route, with the obligations the plan has to discharge** (premises of `verifyAlwaysMatches_is_sound`,
    `Cedar/Thm/Verification.lean:84`, and `verifyImplies_is_sound`, `:542`: `εnv.StronglyWellFormedForPolicy(ies)`, `env ∈ᵢ εnv`,
    `env.StronglyWellFormedForPolicy(ies)`):
    (i) **a Lean `Residual` → `Policy` conversion with its evaluation lemma.** Cedar's Lean has `TypedExpr.toResidual` and
    `Residual.evaluate` (`Cedar/TPE/Residual.lean:176,369`) but **no** `Residual.toExpr`; SymCC takes `Policy` (`p.toExpr`). The plan adds
    `ResidualPolicy.toPolicy` (an error node becomes an always-erroring expression, as Rust's `ERROR_NAME` call) and proves
    `evaluate (toPolicy r).toExpr req es = r.evaluate req es` by induction over `Residual`; the Rust side is
    `From<ResidualPolicy> for Policy` (`cedar-policy-core/src/tpe/response.rs:77`).
    (ii) **well-typedness**: `ofEnv_swf_for_policy` (`Thm/SymCC/Env/ofEnv.lean:1929`) needs `wellTypedPolicy p Γ = .ok p'` for the policy
    given to SymCC and `Γ.WellFormed`; for the converted residual and for the selection policy this is a new proof obligation
    (the converted residual is not an output of the validator; Cedar's TPE preserves types, `Thm/TPE/PreservesTypeOf.lean`, but that is not
    `wellTypedPolicy = .ok`), and the proof that `p'` evaluates like `p`.
    (iii) `env ∈ᵢ SymEnv.ofEnv Γ` and `Entities.StronglyWellFormed` (acyclic, transitive hierarchy) and `ValidRefsFor` (every entity literal
    of the residual, such as the principal's uid, exists in the entities of `d`) for the concrete request and entities of `d`: `Consistent`
    gives schema validity (`isValidAndConsistent`), which is **not** these; they are separate lemmas or extra conjuncts of `Consistent`
    (the builder can establish them: it builds the entities, and ValidRefsFor holds if the literals it mentions are entities it emits).
    **Decision rule**: `OracleSound` is first a named hypothesis (state it exactly as above, it is what Rust relies on); the proof from
    Cedar's theorems is the next step of the item and replaces the hypothesis only if (i)-(iii) go through; if not, the hypothesis
    stays and is listed in the report together with which of (i)-(iii) is open. The ruling says "build on Cedar's SymCC soundness
    theorems"; with the hypothesis, that is the statement the proof discharges, not a silent gap.
  * `OracleComplete` is **not** claimed for `Lawful`. It would say that `fails` means a *consistent* counterexample exists; Cedar's
    `verifyAlwaysMatches_is_complete` / `verifyImplies_is_complete` (`Cedar/Thm/Verification.lean`) give a counterexample in `εnv`, not a consistent one
    (R-2 (2)). Only the one-sided `OracleSound` is used; `fails` is allowed to be spurious.
  * `readAuthorize` = for a read: Cedar partial evaluation and `issueFromResiduals` (R-4), then if that is unconditional that decision, else
    `readDecision` of the oracle answers on the open forbids and permits (R-3); `conditionsAwareAuthorize a := .unconditional
    (readAuthorize a)` for `isRead a`; unchanged for a write. `authorize` stays the fold of `conditionsAwareAuthorize`.
* **Statements (all `abbrev … : Prop` in the spec; proofs in `Proofs/Reads.lean`):**
  `ReadIsUnconditional`, `WriteIssuedUnchanged` (`¬ isRead a →` the previous definition), `ReadWithoutOpenResidualIsPartialEvaluation`,
  **`CedarReadAllowIsSubset`** (under `OracleSound`: issued Allow → every consistent object has `full = allow`),
  `CedarReadFailsClosed` (any oracle `noAnswer` gives a decision that is never Allow), `CedarReadOpenForbidIsDeny`
  (oracle `fails` or `noAnswer` on the forbid query with an open forbid is Deny), `CedarReadNoOpenForbidNeverDeniesByOracle` (without an
  open forbid the oracle never produces Deny), `CedarReadAuthorizerSound` (`Sound` for the extended authorizer: the existing statement
  `CedarAuthorizerSound` now covers reads, under `OracleSound`), `CedarReadServedIsSubset`, `CedarReadDenyIsVisible` (instances of 3.1),
  `CedarUnionReadServedIsSubset` (a union with a Cedar member is `Sound`, so the subset property is the union's). Not stated:
  `CedarReadAuthorizerLawful`, `CedarReadServedExact` (see 3.1).
* **Changed existing statements:** `Consistent` (the read conjuncts), `conditionsAwareAuthorize`, `CedarConfiguration`/`EntityBuilder` (the
  oracle, `isRead`, `selection`), `cedarAuthorizer.interpretation` (unchanged: reads add no `ConditionsMap`), `Domain` (**a read is in
  no `Domain`** unless the unfolded decision is unconditional and constant over the witnesses, i.e. `Lawful` for the extended
  authorizer is only claimed for writes and for reads decided by partial evaluation alone). `CedarAuthorizerSound`,
  `CedarAuthorizerGuarded`, `CedarEnforcement*`, `CedarUnion*` keep their text; their proofs gain the read case and
  `CedarAuthorizerSound` takes `OracleSound` as a hypothesis of the configuration (`CedarConfiguration.oracleSound`), so a write-only
  configuration is unaffected. `CedarAuthorizerLawful` is restated on the write `Domain` and on the reads partial evaluation decides.

### 3.3 Examples (non-vacuity for every new statement; `Examples/NonVacuity.lean`, `Examples/EndToEnd.lean`)
A concrete schema and builder with reads, and a stub oracle that answers from a finite model, so that the statements are
evaluated: (a) subset holds (policy `permit when stored label tier == "a"`, selector `tier In [a]`): Allow; (b) subset fails by one object
(selector `tier In [a,b]`): NoOpinion; (c) forbid overlap (`forbid when stored label restricted == "yes"`, selector without it): Deny;
(d) selector that excludes the forbid (`restricted DoesNotExist`): no overlap, Allow; (e) no selector: policies must allow the
whole scope; (f) `noAnswer`: never Allow (Deny with an open forbid, NoOpinion without); (g) `get` with a known name; (h) namespace `""` on a list (all namespaces): a `forbid when resource.namespace == "x"` is open, the selector `metadata.namespace NotIn [x]` excludes it through the scope tie (Allow), without the selector it does not (Deny); the same with namespace marked absent shows why absent is wrong; (i) label `NotIn` on an object without the key; field `In [""]` on an object without the field; (j) a forbid that **errors** on a selected object (selector does not guard it): Deny. Each new statement has a
case where hypotheses hold and the conclusion is `#guard`-checked, plus a counter-example where the premise is dropped (an
oracle that wrongly answers `holds` makes `CedarReadAllowIsSubset` false: shows `OracleSound` is needed).

### 3.4 Conformance vectors
`lean/scripts/CedarVectors.lean` gains read requests (selectors, witnesses and the expected decision; the oracle answers are
part of the vector so Rust checks its decision table against Lean's `readDecision`; the solver itself is exercised by the Rust SymCC tests).
The Lean vectors cannot check the Rust selection-policy builder or the Rust `Residual → Policy` conversion against Lean (Lean has no
Rust-equivalent text printer for the selection policy); both are covered by the Rust tests and the e2e cases, and are listed as
the trusted gap of the builder (7).

## 4. Rust

* Workspace `Cargo.toml`: `cedar-policy-symcc = { git = "https://github.com/cedar-policy/cedar.git", rev = "99a88d53fd587299d41e2d0c8b9da88632490711" }`
  (the same URL and rev as `cedar-policy`; no other commit). `CVC5` env var (`/home/linuxbrew/.linuxbrew/bin/cvc5` here).
* **`crates/core` stays pure** (no I/O, no async). It gains: `Attributes` fields `api_version` (SAR `version`), `field_selector`,
  `label_selector`, `non_resource_path`; `READ_VERBS`; the read branch of `build_partial` (`request` absent, `stored` unknown, `name`
  and `namespace` as in R-5/R-6: namespace **unknown** when empty, which is a different rule than `kubernetes.rs:215-217` for
  writes); the selection policy builder (R-5, pure: attributes to a Cedar policy); `read_decision(forbid, permit)` (mirror of
  `readDecision`); and a two-step API: `plan_read(attrs) -> ReadPlan` (decided already by `issueFromResiduals`, or the
  residual policies and the selection to hand to the oracle) and `finish_read(plan, answers) -> Decision`. The residual policies
  come from `TpeResponse::residual_policies` / `policies()` (`cedar-policy/src/api/tpe.rs:~770`) and `Policy::from(ResidualPolicy)`.
* **new crate `crates/symcc`** (async, tokio, `cedar-policy-symcc`): `SymccOracle` owns a `SolverPool` (`SolverPool::new(config)` with
  `SolverPoolConfig { min_solvers: 1, max_solvers: 4, acquire_timeout: Some(..) }`, `acquire()`, `CedarSymCompiler::new(solver)?`).
  Per `(principal type, action, resource type)` it keeps a `RequestEnv` and a `CompiledSchema` (`CompiledSchema::new(&Schema, &RequestEnv)`,
  `lib.rs:55`). Q-forbid: `CompiledPolicy::compile(checker, &env, &compiled_schema)` then `check_always_matches_opt`; Q-permit:
  `CompiledPolicySet::compile` of the selection set and of the permit set, then `check_implies_opt`. `Ok(true)` is `holds`, `Ok(false)`
  `fails`, every `Err`, timeout, pool failure and compile error (unsupported feature, a residual with an error node) is `noAnswer`.
  The compiler is owned outside the timeout and `solver_mut().mark_failed()` is called on a timeout or an error (R-7). The Rust
  API has no `verify_evaluate_pair` and no `verify_evaluate` (private module); do not reach for `check_unsat_raw`, which takes
  hand-built `Asserts` and is "experimental". `compile_with_custom_symenv` is not used (no Lean analogue; would make the query about a
  concretized environment that Lean's theorems do not cover). Generic over the `Solver` trait (`solver.rs`: `smtlib_input`,
  `enable_models`, `check_sat`, `check_sat_with_model`) so tests inject a failing, a never-answering and a panicking solver.
* `crates/webhook`: the request handler is synchronous inside `spawn_blocking` (`server.rs:101`); the oracle is async, so the read path
  runs it with `tokio::runtime::Handle::block_on` from that blocking thread (or the handler becomes async); decide before writing
  code, since a 2s solver wait occupies a blocking thread. Parse `resourceAttributes.fieldSelector.requirements`,
  `labelSelector.requirements`, `version`, `nonResourceAttributes` (`rawSelector` ignored; both selector forms present is invalid
  by the API doc, treat as no requirements); a read goes `plan_read`, the oracle if needed, `finish_read`; the response is **never**
  a `conditionalDecision` for a read even when the SAR opts in. A webhook without a solver (no cvc5, or the pool cannot be built) answers reads by
  the fast path only, and `noAnswer` for the rest (Deny with an open forbid, else NoOpinion). Reads with `resource: "*"` or
  `apiGroup: "*"` have no entity type, so `toPartial` is `none` and the answer is NoOpinion (as for writes).
* `crates/schema`: the read actions `get`, `list`, `watch` already exist in the e2e schema (`e2e/cases/cedar/schema.cedarschema:37`) and in
  the generator; to check: that they apply to the resource types with `stored` present, that `namespace` and `name` are optional strings
  (they are), and the new per-resource **field-path table** (R-5), plus the non-resource entity type (1.3).
* **Tests (each fails when its fix is reverted; run `cargo test --workspace -- --test-threads=1`, with `CVC5` set):**
  subset holds (Allow); subset fails by one object (NoOpinion, the counterexample object is the one outside the selector); forbid
  overlap (Deny); forbid excluded by the selector (Allow); no selector with partial coverage (not Allow); fast path without calling
  the solver (a solver double that panics if called); **solver error, solver timeout (a double that never answers, with a short timeout),
  pool exhausted, compile error: never Allow, Deny with an open forbid, NoOpinion without** (one test per path); **scope**: namespace `""`
  with `forbid when resource.namespace == "x"` and the selector `metadata.namespace NotIn [x]` (Allow) and without it (Deny), and the same
  request built with namespace absent, which must be a different (wrong) answer, so the test pins the unknown marker; a name known by
  `metadata.name In [n]`; **selector semantics**: label `NotIn` and `DoesNotExist` on an absent key, field `In [""]`, an unknown operator
  and a label key outside the schema dropped (broader, never Allow where the broader read is not allowed); a forbid that errors on a
  selected object is Deny (the checker policy `!(sel && F)` fails on an error); a timeout leaves no stale verdict for the next read
  (two reads on a pool of one solver, the first times out, the second gets its own answer); webhook: a read that opts in gets no
  `conditionalDecision`; conformance vectors against Lean; mutation tests (swap holds/fails; treat noAnswer as holds; drop the forbid
  query; leave the namespace absent) must fail.

**Empty selection (decision, blind review 5 n1).** A selection that matches no object (contradictory selectors, for example
`tier In [a]` and `tier In [b]`) with at least one permit is a **vacuous Allow**: the subset check "every object the selectors can
match is authorized" holds for the empty set. It fits the rule, because the read returns no object, so nothing unauthorized is
disclosed. Without any permit the answer is NoOpinion, never Allow: the oracle does not ask the permit query then (`Fails`), since the
vacuous truth would otherwise allow a read with no grant at all. Pinned by `contradictory_selectors_are_not_allowed_without_a_permit`.

## 5. e2e (`e2e/`)

* `e2e/cases/cedar/schema.cedarschema` (and `e2e/cases/cedar/policies/`): labels and fields the read cases need, the non-resource type.
  The harness environment must provide cvc5 for the webhook (the webhook runs as a static pod in the kind node: the image needs the cvc5
  binary and `CVC5` set, `build-node-image.sh` / `e2e/standin` Dockerfile; checked at the first run, otherwise reads run without a solver
  and the solver cases are reported as skipped, never as passed).
* **Deny and NoOpinion are told apart by the SubjectAccessReview status** (`allowed`, `denied`), not by the HTTP status of a real
  request, which is 403 for both. Each solver case therefore has a SAR step asserting `denied: true` (forbid overlap, a forbid
  that errors, solver unavailable with an open forbid) or `denied: false, allowed: false` (subset fails by one object), and one
  real request with RBAC granting the user the read: 200 for NoOpinion (RBAC allows), 403 for Deny (the forbid wins).
* Cases, with what each needs (to be confirmed when the policies are ported to the current schema, `resource.stored.<version>...`):
  * **partial evaluation only, no solver**: `skip-legacy-read-1`, `-2` (node gets its own node: name known), `-7`, `-8` (single item;
    for `-8` a `get` ignores selectors, K-8, so the read is a `get` of all names and not allowed), `skip-legacy-admin-get` (wildcard
    group and resource: no entity type, NoOpinion), `skip-legacy-nonresource-1..4`, `skip-legacy-getting-started-readers` and
    `-node-agent` if their policies do not read `stored`.
  * **needs the subset check**: `skip-legacy-read-3` (node-1 watches its own pods, `spec.nodeName In [node-1]`, `metadata.namespace
    NotIn [supersecret]`: Allow only through the namespace tie, R-5 (2): the supersecret forbid is open on the unknown namespace),
    `-4` (no selector: `Sel` is all pods, not allowed), `-5` (`nodeName In [node-1,node-2]`: fails by one object), `-6` (`get` over all
    namespaces), `-9`, `-10`, `-11`, `-12` (contour: label `In`/`NotIn`, `clearancelevel` omitted means a confidential object could
    match), `-13` (label `Exists` plus the namespace selector), `skip-legacy-getting-started-selectors`. Each of these reads
    `stored` or `resource.namespace` on an unknown namespace, so each depends on R-5 (2) being right; a build with the
    namespace absent must make `-3`, `-9` and `-13` fail (mutation test, section 4).
  * the rest of 2.3 stays skipped with a new reason if a policy needs a feature SymCC cannot compile.
* New cases: a list whose selector excludes a forbidden label (Allow) and without it (Deny); a selector with an operator Go drops
  (`Gt` on a label): read answered as the broader read; an opt-in SelfSubjectAccessReview for a read returns an unconditional decision
  and no `conditionalDecision` (the replacement for what K34/K35 test on the other side); the webhook with no solver never allows
  a read whose answer needs one; a timeout (a policy and selector the solver cannot finish within the bound, or a bound set to 1ms):
  Deny with an open forbid, never Allow.
* K34/K35 (`skip-k8s-fold-down-get-*`) are **not** turned into cases: covered by `st-fold-down-get-*` (2.3).
* Existing write case expectations unchanged (diff of write ids in `cases/cedar/*.json` empty). Three profiles from clean work dirs; SUMMARY lines quoted.

## 6. Not doing (and why)

* Conditional reads (KEP Appendix B; the ruling: reads get no conditions), `GET` connect, constrained impersonation,
  update-to-create, changing any write behaviour, `deletecollection` (a write, classified conditional, K-8).
* Caching of solver verdicts across reads (the pool is the only reuse): a follow-up, noted in the report with measured query times.
* Proving cvc5, Cedar's SMT encoder or the Rust port correct: the named hypothesis `SolverTrust` (3.2).
* Exactness (`Lawful`) for reads, and a proof that `fails` has a consistent counterexample (3.1, 3.2).
* Policies that read the selectors as data (R-6).

## 7. Risks

* Lean: discharging the SymCC soundness premises for residual policies (3.2 (i)-(iii): the missing `Residual → Policy` conversion and its
  evaluation lemma, `wellTypedPolicy`, strong well-formedness of the entities) is a real proof obligation, not a consequence of
  `Consistent`; fallback is the precisely stated `OracleSound` hypothesis, listed in the report. Largest risk of the item.
* SymCC quantifies over all entity stores of the schema, not the store the webhook has: a residual that mentions a literal entity
  (not a request variable) is judged against any store, so `holds` is rarer than the real subset property. Cost: more NoOpinion/Deny, never
  a wrong Allow.
* Residual policies must compile in SymCC (no unsupported extension functions, no error node inside a residual). A residual that does not compile is `noAnswer`.
* The selection policy (field paths to schema attributes, scope ties, version) and the object converter are the trusted gap of the
  builder; `ReadConsistencyEstablished` (R-2) names it; tests and e2e cover it. A stored object that does not convert has no
  per-object failure path on a read.
* `namespace == ""` for a read means all namespaces (K-8), not "absent": modelled as unknown (R-5 (2)); getting this wrong
  turns a forbid on the namespace into `false` and allows a read it should not. The ambiguity with a cluster-scoped resource is
  resolved on the broad side (unknown).
* Solver latency per read: bounded by the timeout (R-7); a pool of `max_solvers = 4`; reads that need no query never wait. A timeout
  discards a cvc5 that may run on for up to 60s (`--tlimit=60000`, not configurable through `SolverPool`): process count can exceed
  `max_solvers` under a burst; bounded by a semaphore in `crates/symcc`, measured in the report.
* Order: Lean first, Rust and e2e do not start before `check.sh` is green.
