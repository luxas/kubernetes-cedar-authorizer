# Brief: holistic audit of the Lean packages (part 2, report only)

You are an independent auditor with fresh eyes. Report only: do not modify, commit or push
anything. Do not trust claims in documents; check them against the code.

## What to audit

Worktree `/local/home/luxask/code/wt/kca-2-union-proofs` (branch `2-lean-union-proofs`, on top of
`2-lean-interface`). A file `lean/K8sAuthz/BridgeUnion.lean` may appear while you work; it is
work in progress by someone else, ignore it.

- `lean/K8sAuthz/Spec/` (data types, reference functions, statements), `Proofs/`, `Examples/`,
  `Bridge.lean`, `BridgePartialEvaluation.lean`.
- `lean/mirror/`: a hand-written Lean model of the Go code with its own property files
  (`*_properties.lean`, theorem names `P_<n>_...` after the KEP property catalogue).
- `lean/CedarK8s/`, `lean/scripts/Axioms.lean`, `scripts/check.sh`.
- Plans and records: `PLAN.md` (section 3.1 has the theorems A-1 to A-9, sections 3.2-3.3 the Cedar
  ones), `docs/properties.md`, `docs/interface.md`, `docs/reviews/lean-spec-update/UPDATE_PLAN.md`,
  `WORK_LOG.md`, `FOLLOWUPS.md`, `SPEC_CHANGES.md`.
- What is being specified: KEP "conditional authorization" for Kubernetes. KEP text:
  `/local/home/luxask/code/kubernetes/review/kep.md`; property catalogue:
  `/local/home/luxask/code/kubernetes/review/properties.md`; Go code:
  `/local/home/luxask/code/kubernetes` (branch `impl-conditional-authz-review`, read only),
  packages `staging/src/k8s.io/apiserver/pkg/authorization/{authorizer,union,cel}`,
  `staging/src/k8s.io/apiserver/plugin/pkg/authorizer/webhook`,
  `staging/src/k8s.io/apiserver/pkg/admission/plugin/authorizer/conditionsenforcer`,
  `staging/src/k8s.io/apiserver/pkg/endpoints/filters`.

Environment: `export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0, the worktree is built
(`cd lean && lake build`). Experiments only in scratch copies under `$KIROCREW_SCRATCH`.

## Questions

1. **Is all the core KEP machinery specified?** List the mechanisms of the KEP (decision types,
   conditions and maps, the authorizer interface with its three methods, union, partial
   evaluation, the built-in CEL evaluator, webhook with SubjectAccessReview and
   AuthorizationConditionsReview, the authorization filter, the conditions enforcer in admission,
   feature gates and version skew, audit, error and reason reporting). For each: specified in
   `Spec/` (where), only modelled in the mirror (where), or not in Lean at all.
2. **What is left to specify**, in order of importance for the claim "a request is served only if
   the full decision is Allow".
3. **Is the setup and structure logical?** The split `Spec` / `Proofs` / `Examples` / bridge /
   mirror; `World`, `Authorizer`, `Sound`, `Lawful` with `Domain`, `full` and `refinements` as
   parameters; `Guarded`; `PartialEvaluationSafe`; the union as a list of named members; where
   hypotheses live. What is awkward, redundant, misplaced or likely to hurt the next stage (a
   Cedar authorizer proved `Lawful`; a webhook proved `Lawful` from a lawful remote)? Concrete
   suggestions, each with what it would cost.
4. **Planned theorems: done and missing.** One table over `PLAN.md` A-1 to A-9, every statement
   and stage of `UPDATE_PLAN.md`, every row of `docs/properties.md`, every open item of
   `WORK_LOG.md` and `FOLLOWUPS.md`: the Lean name if it is proved (check that it exists and that
   it says what the plan says), "hypothesis", or "missing". Name every planned theorem that is
   missing or weaker than planned.
5. **Theorems about the Go port.** List the headline theorems of the mirror (`lean/mirror/**/_properties.lean`,
   and those named in `lean/mirror/STATUS.md`) and say for each whether the same fact is now
   stated in terms of the spec (`lean/K8sAuthz`), follows from spec theorems through the bridge,
   or exists only on the mirror. Which of them should be restated on the spec first, and how
   (through which bridge equality)?
6. **Which follow-ups should come next**, as an ordered list with a reason and a rough size each.
   Say which are needed before a Cedar authorizer can be proved `Lawful`.

## Output

`/local/home/luxask/code/wt/kca-review/followon/part2-audit.md`, at most 350 lines: a one-page
summary first, then the sections above with tables. Every claim about the code carries a file
and line or a declaration name. Reply with the path and a five-line summary.
