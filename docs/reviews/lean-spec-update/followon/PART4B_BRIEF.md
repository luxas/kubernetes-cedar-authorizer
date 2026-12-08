# Brief: the mirror's union handler against the spec union (part 4b)

You write Lean 4 proofs. Deliverable: a new file `lean/K8sAuthz/BridgeUnion.lean` (namespace
`K8sAuthz.Bridge`), imported by `lean/K8sAuthz.lean`, that proves the mirror's union handler
(`lean/mirror/union/union.lean`, a hand transliteration of Go `union.go`) equal to the spec union
(`lean/K8sAuthz/Spec/Union.lean`) under translation. No `sorry`, no axiom, no `native_decide`.

## Where to work

Your own git worktree, already created for you:
`/local/home/luxask/code/wt/kca-2-union-bridge` on branch `wip-union-bridge` (cut from
`2-lean-union-proofs`). Work only there. Commit there when a theorem group builds (message via
`git commit -F <file>`, last line after a blank line:
`Co-authored-by: Claude <noreply@anthropic.com>`). Do not push. Do not touch any other worktree.
Do not edit `lean/mirror` (verbatim vendored), `lean/CedarK8s`, `crates/`, or anything under
`lean/K8sAuthz/Spec`. If you believe a spec definition is wrong, stop and report it instead.

Environment: `export PATH="$HOME/.elan/bin:$PATH"`, Lean v4.36.0, `cd lean && lake build K8sAuthz`
(the worktree has a warm `.lake`; about a minute). `scripts/check.sh` (75 s, needs cargo) must
pass before your last commit; it also requires a `#print axioms` line in
`lean/scripts/Axioms.lean` for the headline theorems you add (add them). Naming rule
(`CLAUDE.md`): exact Go/KEP names, no abbreviations in declaration names (`loopB`, `anyE`, `caa`,
`eval`, `aux` and the like are not allowed in names you declare; mirror identifiers you only
refer to are fine). Run builds in the foreground; never wait with `pgrep -f`.

## What exists

- Mirror: `union.Authorizer` (three functions returning `Decision × String × Option Err`,
  respectively a `ConditionsAwareDecision`), `union.NamedAuthorizer`, `union.unionAuthzHandler`
  (`chain`, `nameToAuthorizer`), `union.New`, `unionAuthzHandler.Authorize`,
  `.ConditionsAwareAuthorize`, `.EvaluateConditions`, `.toAuthorizer`, with the loops
  `authorizeLoop`, `caaLoop`, `evaluateLoop`, `evalChild`, `evaluateAndClamp`, `lookup`,
  `buildNameToAuthorizer`. Properties already proved about them:
  `lean/mirror/union/union_properties.lean` (`caaLoop_dec`, `buildNameToAuthorizer_lookup`,
  `P_46_New_lookup`, `evaluateLoop_shape`, `Inv41`, ...) and
  `lean/mirror/authorizer/conditionsunion_properties.lean` (`Reachable`, `Add_inner`, `Add_flag`,
  `ToDecision_cases`, ...).
- Spec: `K8sAuthz.Authorizer W`, `NamedAuthorizer W`, `union`, `unionAuthorize`,
  `unionConditionsAwareAuthorize`, `evaluateChild` (uses `guard`), `unionEvaluateConditions`,
  `findAuthorizer`, `ConditionsAwareDecision.buildUnion`, `namesAreValid`.
- Bridge so far (`lean/K8sAuthz/Bridge.lean`, `BridgePartialEvaluation.lean`): `toDecision`,
  `toDecisionSet`, `toConditionsAwareDecision`, `toConditionsAwareDecisionChildren`,
  `possibleDecisions_toConditionsAwareDecision` (also gives `containsUnconditionalAllowOrDeny`),
  `failureDecision_toConditionsAwareDecision`, `isUnconditional_toConditionsAwareDecision`,
  `namesAreValid_of_nodup`, `toDecisionSet_theOnly`, `toDecisionSet_theOnly_none`, and
  `partiallyEvaluate_union_toConditionsAwareDecision`, whose proof shows how the mirror's
  `ConditionsAwareDecisionUnion.Add` / `ToDecision` are related to the spec's `buildUnion`
  (reuse that pattern for `caaLoop`).

## Design to implement

World: `mirrorWorld : World := ⟨union.Attributes, authorizer.ConditionsData, fun _ _ => True⟩`.

The translation of an authorizer is a relation, because the mirror's `EvaluateConditions` takes a
mirror decision, which carries reason and error text the spec decision does not have:

```lean
structure Corresponds (mirror : union.Authorizer) (spec : K8sAuthz.Authorizer mirrorWorld) : Prop where
  authorize : ∀ a, spec.authorize a = toDecision (mirror.Authorize a).1
  conditionsAwareAuthorize : ∀ a,
    spec.conditionsAwareAuthorize a = toConditionsAwareDecision (mirror.ConditionsAwareAuthorize a)
  evaluateConditions : ∀ x d,
    spec.evaluateConditions (toConditionsAwareDecision x) d = toDecision (mirror.EvaluateConditions x d).1
```

and a list version for named members (same names in the same order, authorizers correspond).

Theorems wanted (names are suggestions; keep them descriptive):

1. **Which mirror authorizers have a translation.** Exactly those whose `EvaluateConditions`
   decision does not depend on reason and error text:
   `(∃ spec, Corresponds mirror spec) ↔ ∀ x y d, toConditionsAwareDecision x = toConditionsAwareDecision y →
   (mirror.EvaluateConditions x d).1 = (mirror.EvaluateConditions y d).1`.
   For the direction right to left build the spec authorizer (a `noncomputable` definition with
   `Classical.choice` on a preimage is fine; `interpretation _ := none`). Also give a concrete mirror
   authorizer that reads a reason text and therefore has no translation.
2. **`New`.** `union.New handlers` succeeds exactly when the spec's `namesAreValid` of the names
   holds; then `chain = handlers`, and `lookup nameToAuthorizer name` is the authorizer of the
   first handler with that name, which is the spec's `findAuthorizer` on corresponding members.
3. **`Authorize`.** For corresponding members (no other premise),
   `toDecision (handler.Authorize a).1 = (union specMembers).authorize a`.
4. **`ConditionsAwareAuthorize`.** For corresponding members whose names are all DNS-1123
   subdomains (`authorizer.IsDNS1123Subdomain name = true`),
   `toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) = (union specMembers).conditionsAwareAuthorize a`.
   Find out which premises are really needed (does it need `New` to have succeeded, or does it
   hold for any chain?) and state the weakest you can prove. The DNS-1123 premise is needed:
   prove a counterexample (the mirror's builder fails closed on a name that is not a DNS-1123
   subdomain, the spec does not; `IsDNS1123Subdomain` is opaque, so take
   `IsDNS1123Subdomain name = false` as a hypothesis of the counterexample, as the mirror's
   `P_42_New_accepts_non_DNS1123` does).
5. **`EvaluateConditions`.** For a handler built by `New` from corresponding members,
   `toDecision (handler.EvaluateConditions x d).1 = (union specMembers).evaluateConditions (toConditionsAwareDecision x) d`
   for every decision `x` (union or not). No DNS premise should be needed. If `New` having
   succeeded is needed (for the routing table), show by a counterexample with a hand-built
   handler that it is.
6. **The handler corresponds.** Put 3-5 together:
   `Corresponds handler.toAuthorizer (union specMembers)`, so that a mirror union used as a member
   of another mirror union is covered by the same theorems (nesting).
7. **Concrete instances** (in `lean/K8sAuthz/Examples/BridgeUnionExamples.lean`, namespace
   `K8sAuthz.Examples`): a mirror union of three members, the first always NoOpinion, the middle
   one returning a conditions map (so the union's decision is conditional), the third
   unconditional; apply theorems 3-5 to it, and show with `decide`, `rfl` or `simp` what the
   decisions are for at least one request, so that the instances are not vacuous. A nested one
   (a mirror union as the middle member) using theorem 6. DNS-1123 and condition validity are
   opaque in the mirror; take them as explicit hypotheses of the instance where needed.

Every premise must be exact: state the weakest you can prove, and for each premise give either
the converse or a counterexample theorem showing it cannot be dropped. If one of the equalities
turns out false as stated, do not weaken it silently: prove the counterexample, state the
strongest true version, and say so in your report.

## Report

When done (or when stuck for more than about 40 minutes on one step), write
`/local/home/luxask/code/wt/kca-review/followon/part4b-report.md`: the theorems as stated (copy
the signatures), every premise with its converse or counterexample, what is not proved and why,
the commits on `wip-union-bridge`, the result of `scripts/check.sh`. Reply with the path and a
three-line summary.
