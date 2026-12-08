# Brief: recipe with a domain, the unaware leaf, the request-level theorem (part 4a, first half)

You write Lean 4 definitions, statements and proofs in an existing spec. No `sorry`, no axiom, no
`native_decide`.

## Where to work

Your own git worktree: `/local/home/luxask/code/wt/kca-2-union-recipe`, branch `wip-recipe` (cut
from `2-lean-union-proofs`). Work only there, commit there (message via `git commit -F <file>`,
last line after a blank line: `Co-authored-by: Claude <noreply@anthropic.com>`), one commit per
item below, never push, never touch another worktree. Do not edit `lean/mirror`, `lean/CedarK8s`,
`crates/`, `lean/K8sAuthz/Bridge*.lean`.

Environment: `export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0, `cd lean && lake build K8sAuthz`
(warm, about a minute), builds in the foreground, never `pgrep -f`. `scripts/check.sh` (75 s,
needs cargo) must pass at every commit; commit the `docs/status.md` it regenerates.

## Rules of this repository (read `CLAUDE.md`, `scripts/check.sh`)

- A statement is `abbrev Name : Prop := ...` (no parameters; quantify inside) under
  `lean/K8sAuthz/Spec/`, directly under the definitions it is about, with a doc comment ending
  `Proof: \`proof_name\`.`. Its proof is a `theorem proof_name : Name := by ...` under
  `lean/K8sAuthz/Proofs/` (same file name as the spec file). `Proofs/Audit.lean` gets one line
  `example : Name := @proof_name`, `lean/scripts/Axioms.lean` one line
  `#print axioms K8sAuthz.proof_name` (also for every theorem you add under `Examples/`).
  No theorem, example or proof under `Spec/`; `Spec/` imports only `K8sAuthz.Spec.*`.
- Names: exact Go/KEP names or full English words; no abbreviations in declaration names.
- Existing statements and definitions under `Spec/` must not change (other work builds on them).
  You only add. If you think an existing one is wrong, stop and report.
- Look at how `LawfulOfPlain` / `lawful_of_plain` (`Spec/Authorizer.lean`, `Proofs/Authorizer.lean`),
  `plainRefinements`, `Sound`, `Lawful`, `served`, `EnforcementForward` and the examples in
  `Examples/NonVacuity.lean` are written, and follow that style.

## Items

### 1. Recipe with a domain: `SoundOfPlain` and `LawfulOfPlainOn`

Today's recipe `LawfulOfPlain` asks for exactness on every consistent request (it ignores its
`Domain` argument) and for `evaluateConditions` to fold every map for every datum. It cannot
describe an authorizer that is exact only on a domain and fails closed elsewhere (the Cedar
authorizer). Add, in `Spec/Authorizer.lean` after `LawfulOfPlain`:

`SoundOfPlain`: for an authorizer `A` that defines its own conditions, `Sound full
(plainRefinements A) A` from these premises (`rank` is `Decision.rank`, Deny < NoOpinion < Allow):
- decisions good: `∀ a, (A.conditionsAwareAuthorize a).good = true`;
- never a union: `∀ a inner, A.conditionsAwareAuthorize a ≠ .union inner`;
- `(∀ a m, A.conditionsAwareAuthorize a ≠ .conditionsMap m) → ∀ d, A.interpretation d = none`;
- `SelfEvaluationAgrees A`;
- `authorize` no more permissive than the folded-down decision, Deny kept (the `Sound` clause
  `authorizeNotMorePermissive` verbatim);
- an unconditional decision is no more permissive than `full`:
  `∀ a d decision, W.Consistent a d → A.conditionsAwareAuthorize a = .unconditional decision →
  decision.rank ≤ (full a d).rank`;
- a map has an interpretation and its fold is no more permissive than `full`:
  `∀ a d m, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
  ∃ evaluateConditionFn, A.interpretation d = some evaluateConditionFn ∧
  (m.evaluate evaluateConditionFn).rank ≤ (full a d).rank`;
- the evaluator is no more permissive than the fold, on refinements of an issued map only:
  `∀ a d m evaluateConditionFn refined, W.Consistent a d → A.conditionsAwareAuthorize a = .conditionsMap m →
  A.interpretation d = some evaluateConditionFn → refined.Refines evaluateConditionFn m →
  (A.evaluateConditions (.conditionsMap refined) d).rank ≤ (refined.evaluate evaluateConditionFn).rank`.

`LawfulOfPlainOn`: `Lawful Domain full (plainRefinements A) A` from the premises of `SoundOfPlain`
plus, each under `W.Consistent a d → Domain a d`: `authorize` is the folded-down decision; an
unconditional decision is `full`; a map's fold is `full`; the evaluator returns the fold on
refinements of the issued map.

If a premise as written is not enough or one is superfluous, find the right one and say so in the
report; the goal is the weakest premises that give the conclusion. Then:
- re-prove the existing `lawful_of_plain` from `lawful_of_plain_on` if that is short (its
  statement `LawfulOfPlain` must not change);
- in `Examples/NonVacuity.lean`, prove `failsClosedAuthorizer_lawful` by `lawful_of_plain_on`
  instead of by hand (same statement), and add one authorizer that needs the recipe in full: it
  issues a conditions map with a Deny condition and an Allow condition for some attributes, its
  `full` can be Deny, it is exact on a domain that is not everything, and outside that domain its
  `evaluateConditions` fails closed (returns the failure decision of the map). Prove it `Lawful`
  on its domain with `lawful_of_plain_on`, `Sound` everywhere, and not `Lawful` with the domain
  `fun _ _ => True`.

### 2. The unaware leaf

In Go an authorizer that does not understand conditions is lifted with
`ConditionsAwareDecisionFromParts`. Add to `Spec/Authorizer.lean`:

```lean
/-- An authorizer that does not understand conditions, lifted as Go requires ... -/
def unaware (authorize : W.Attributes → Decision) : Authorizer W where
  authorize := authorize
  conditionsAwareAuthorize a := .unconditional (authorize a)
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none
```

and the statement `LawfulOfUnaware`: it is `Lawful (fun _ _ => True) (fun a _ => authorize a)
(plainRefinements (unaware authorize)) (unaware authorize)`. In `Examples/NonVacuity.lean`: a
union of an unaware member, a member with a conditional decision (`toyAuthorizer`) and another
unaware member is `Lawful` (by `union_lawful`), with `decide` examples of `served`.

### 3. The request-level theorem

`Spec/Hypotheses.lean` defines `ConsistencyEstablished`, `EvaluatorIsIssuer`,
`CommittedIsValidated`, which no theorem uses. Make them premises of a theorem. In
`Spec/Enforcement.lean` add

```lean
/-- Whether a write is admitted when one authorizer issued the decision and another evaluates it
(after a reload the two can differ). -/
def servedWith (issuer evaluator : Authorizer W) (a : W.Attributes) (d : W.ConditionsData) : Bool := ...
```

(as `served`, with `issuer.conditionsAwareAuthorize` and `(guard evaluator).evaluateConditions`),
a statement that `servedWith A A = served A`, and in `Spec/Hypotheses.lean` (it imports
`Spec/Enforcement.lean`; check the import order and move the statement if needed) the statements
- `RequestEnforcementForward`: for a `Sound` issuer, `ConsistencyEstablished W Request attributesOf
  conditionsDataOf`, `EvaluatorIsIssuer issuer evaluator`: every request that is
  `servedWith issuer evaluator` has `full = .allow` on its attributes and data;
- `RequestEnforcementExact`: the same as an equality with `decide (full ... = .allow)` for a
  `Lawful` issuer and requests in `Domain`;
- with `CommittedIsValidated`: state the conclusion for the data of the committed object, given
  the data of the validated object was used (`conditionsDataOf : Object → W.ConditionsData`);
  one statement is enough;
- `ServedWithNeedsAllowPossible`: whatever the evaluator, a request is served only if Allow is a
  possible decision of the issued decision (the clamp survives a wrong evaluator).
And in `Examples/Counterexamples.lean` a counterexample showing `EvaluatorIsIssuer` cannot be
dropped from `RequestEnforcementForward` (a `Sound` issuer, another evaluator, a served request
whose `full` is not Allow).

## Documents

For every definition and statement you add, append an entry to
`docs/reviews/lean-spec-update/SPEC_CHANGES.md` under a new heading "Added" (name, file, one
line). Add rows to `docs/properties.md` where the similar existing rows are.

## Report

`/local/home/luxask/code/wt/kca-review/followon/part4a-recipe-report.md`: the statements as
written, premises you changed and why, the commits on `wip-recipe`, the `check.sh` result, what
is not done. If you are stuck on one item for more than 40 minutes, commit what builds, report,
and stop. Reply with the path and a three-line summary.
