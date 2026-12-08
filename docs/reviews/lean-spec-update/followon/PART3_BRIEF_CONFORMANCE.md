# Brief: conformance of the Lean spec to the Go code and to the KEP (part 3, report only)

You are an independent reviewer. Report only: do not modify, commit or push anything; never write
into the Kubernetes checkout (Go experiments only with `go test -overlay`, as
`docs/reviews/lean-spec-update/reproducer-partial-evaluation/run.sh` in the spec worktree shows).
Do not trust doc comments; check.

## The three sides

- Lean spec: worktree `/local/home/luxask/code/wt/kca-2-union-proofs`, `lean/K8sAuthz/Spec/*.lean`
  (definitions and statements; proofs are under `Proofs/`). Ignore `lean/K8sAuthz/BridgeUnion.lean`
  if it appears (work in progress).
- Go: `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review`. In scope:
  `staging/src/k8s.io/apiserver/pkg/authorization/authorizer/*.go` (not tests) and
  `staging/src/k8s.io/apiserver/pkg/authorization/union/union.go`. Context only (the spec has
  `served` for them): `.../endpoints/filters/authorization.go`,
  `.../admission/plugin/authorizer/conditionsenforcer/conditionsenforcer.go`.
- KEP text: `/local/home/luxask/code/kubernetes/review/kep.md` (4900 lines). In scope: every
  normative claim about decisions, conditions, conditions maps, `ConditionsAwareDecision`,
  possible decisions and failure decision, the `Authorizer` interface and what an authorizer
  must do, evaluation and partial evaluation, the union authorizer, and enforcement (a request is
  served only if ...). Out of scope: API object schemas and serialization, the webhook wire
  protocol, CEL syntax, feature gate rollout, metrics, audit, tests; list the section headings you
  skipped.

The owner's decisions, with reasons, are in `/local/home/luxask/code/wt/kca-review/REVIEW_FEEDBACK.md`
(F-1 to F-16) and in `docs/reviews/lean-spec-update/UPDATE_PLAN.md` section 2.11 and
`FOLLOWUPS.md` of the worktree; use them to classify, not as evidence.

Environment: `export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0; a scratch copy of
`lean/K8sAuthz/{Spec,Proofs,Examples}` builds with the `lakefile.toml` and `lean-toolchain` from
`docs/reviews/lean-spec-update/mutations/`. Scratch under `$KIROCREW_SCRATCH`.

## What to produce

Exhaustive, item by item. Nothing in scope may be left out silently: every item is either matched
to the spec or listed as a gap.

**Table A, Go to spec.** One row per Go function or method in scope, and within it one row per
branch, early return and failure path (number them). Columns: Go `file:line`; what it does to
the decision; Lean declaration with `file:line` that specifies it, or "none"; match yes / no /
not modelled; class.

**Table B, KEP to spec.** One row per normative claim in scope (quote at most 25 words, with
`kep.md:line`). Columns: the Lean definition or statement with `file:line` that states it, or
"none"; match yes / no / partly; whether the Go code does what the KEP says (yes / no, with
`file:line`); class.

**Table C, spec to Go and KEP.** One row per definition and statement under `Spec/`: the Go code
and the KEP text it corresponds to, or "spec only" with the reason it exists.

Class of every mismatch or gap, exactly one of:
- **spec defect**: the spec says something the Go code and the KEP do not, or misses something it
  claims to model. Give a concrete input on which they differ (compile or run it where you can).
- **Go defect**: the Go code differs from the KEP or from what is evidently intended.
- **KEP text defect**: the KEP text is wrong, ambiguous or silent where Go and spec agree.
- **deliberate**: a recorded decision; name it (F-n, plan section, or follow-up id).
- **gap**: in scope, not specified, no recorded decision.

For every "spec defect" say exactly which declaration under `Spec/` should change and how.

## Output

`/local/home/luxask/code/wt/kca-review/followon/part3-conformance.md`: a summary of counts per
class first, then the list of spec defects, Go defects and KEP text defects (each with its
witness), then tables A, B, C, then what was skipped. No length limit for the tables; keep prose
short. Reply with the path and the counts per class.
