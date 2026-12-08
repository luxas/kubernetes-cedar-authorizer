# Part 1, round 1, Brief G: Lean reference functions against the Go code

Reviewer: independent, blind. Spec worktree `/local/home/luxask/code/wt/kca-2-union-proofs` at `e4778d8`.
Go: `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review` at `f6cd4fef63d`.
Nothing was written into either checkout (`git status` of both unchanged). All experiments are in
`/home/luxask/.kiro/crew/scratch/c320b947/` (`gen/` Go overlays, `lean/` scratch copy of `Spec/`).

Result: BLOCKER 0, MAJOR 0, MINOR 5. For every Go-reachable input the Lean functions return the
Go decision, with two exceptions: the intended GO-1 (Allow effect of partial evaluation), and union
authorizer names that fail the DNS-1123 check (M-1). Both are documented in the spec.

## Findings

### MINOR

**m-1. `namesAreValid` is weaker than what Go requires, and `union.New` does not close the gap.**
`Spec/ConditionsAwareDecision.lean:23-28` (`namesAreValid`), `buildUnion` (line ~105), `Spec/Union.lean`
(`union`). Go `Add` (`conditionsunion.go:58-84`) also rejects names that are not an RFC 1123
subdomain, and `ToDecision` then returns the failure decision. `union.New` (`union.go:56-73`) checks
only empty and duplicate names, so a union with the member name `Foo` is constructed without error
and then fails every conditional decision closed. `UnionLawful`, `UnionEnforcementExact` and the
other union statements take `namesAreValid` as their hypothesis, so they say nothing about such a
union. The fail-closed result is never more permissive than `full` (it is Deny when Deny is
possible), so soundness is not at risk; exactness is.
Witness (Go, overlay test `gen/zz_gap_test.go`, run output):
`New(NamedAuthorizer{"Foo", fake{cad: CM(allow ex.io/c0)}})` returns `err = nil`, and its
`ConditionsAwareAuthorize` is `NoOpinion(reason="failed closed", err="invalid authorizerName: ...")`.
Same for `foo_bar` and for `""`; `a.b` is accepted. Lean scratch `W.lean`:
`render (buildUnion [("Foo", cmA)])` = `U[Foo:M(;;ex.io/c0)|]`, and `namesAreValid ["Foo"] = true`.
Fix: model `isDNS1123Subdomain` in `namesAreValid` (a regex predicate is enough), or land Go change 6
(`PLAN.md:330`, validate in `union.New`) and state it as the precondition of the theorems.
Recorded as: recorded, FOLLOWUPS "Design points to revisit" bullet 1, `PLAN.md:330`, `docs/properties.md:33,126`
(no id).

**m-2. `ofConditionsMap` and `ConditionsMap.wellFormed` do not model the constructor's validation and limits.**
`Spec/ConditionsMap.lean:57-60`, `Spec/ConditionsAwareDecision.lean:36-40`. Go
`ConditionsAwareDecisionConditionsMap` (`conditionsmap.go:138-185`) fails closed (Deny if there is a
Deny condition, else NoOpinion) for more than 128 conditions, a duplicate ID, an ID or type that is
not a domain-prefixed key, a condition over 10240 bytes, a description over 1024 bytes; it returns
NoOpinion for zero conditions. Lean `ofConditionsMap` keeps the map.
Effect: none on maps Go can produce (a partially evaluated map is a sub-list of a valid map, so it
cannot violate a limit), so the verdict for `partiallyEvaluate` holds. The statements range over a
superset of what Go issues, which is safe. `ofConditionsMap` itself is DIFFERENT on the constructor's
full domain.
Witness (Go, `zz_gap_test.go`): 129 deny conditions => `Deny(reason="failed closed", err="too many
conditions: 129 ...")`; 129 allow conditions => `NoOpinion(...)`; duplicate `ex.io/c0` => `NoOpinion`;
id `c0` => `NoOpinion`; Lean `ofConditionsMap` returns `.conditionsMap` for each.
Fix: say in the `ofConditionsMap` doc that it models the constructor on valid input only.
Recorded as: recorded, FOLLOWUPS "Design points" bullet 2 (no id).

**m-3. Wrong line citation.** `Spec/ConditionsMap.lean:58` cites `conditionsmap.go:170-175` for the
"not NoOpinion-only" fold. The fold is `conditionsmap.go:158-162`; lines 170-175 are the
validation calls. Other citations are within one or two lines of the code (`union.go:48-54` is
50-54, `77-99` is 76-100, `103-126` is 104-127, `187-190` is 188-194, `57-73` is 56-73,
`conditionsenforcer.go:145-153` is 144-153); only this one points at unrelated code.
Fix: cite `conditionsmap.go:158-162`.
Recorded as: not recorded.

**m-4. `wellFormed` and `good` accept shapes the Go builder never returns; the doc says it is the shape the Go constructors guarantee.**
`Spec/ConditionsAwareDecision.lean:79-92` (doc of `wellFormed`), `good`. Accepted by Lean, never
produced by Go: `.union []`, a union whose possible decisions are one element
(`.union [("a", .unconditional .noOpinion)]`), a union with children after an unconditional Allow or
Deny, a map with duplicate condition IDs. Scratch `W2.lean`: `(.union []).good = true`,
`(.union [("a", noOpinion)]).good = true`, `(.union [("a", allow), ("b", CM)]).good = true`.
No decision differs (Lean evaluates such a value the way Go's loop would), and the statements hold for
a superset. But a reader of the doc takes `good` to describe Go output, and a counterexample that is
`good` in Lean can be one Go cannot produce.
Fix: change the doc to "at most the shape Go guarantees" or add `builderOutput` as a separate predicate.
Recorded as: not recorded.

**m-5. Go `Decision` outside the three constants (FU-13).** `Spec/Decision.lean:20`. Go: `union.Authorize`
(`union.go:84-97`) continues past an unknown value like NoOpinion; `ConditionsAwareDecisionFromParts`
(`conditions.go:102-118`) gives Deny with an error; the enforcer clamp (`conditionsenforcer.go:148`)
gives Deny. Witness: `union.Authorize` with member 1 returning `Decision(7)` and member 2 Allow
returns Allow, while `FromParts(7)` is `Deny(err="unknown unconditional decision type: 7")`. So
for such a member `Authorize` and `ConditionsAwareAuthorize` of the union differ, outside the model.
Recorded as: recorded as FU-13.

## Verdict table

Method column: R = random differential test, Go real vs Lean scratch copy (see "what was checked"),
H = by hand / reading. "Fixed Go" = `evaluate.go` with `reproducer-partial-evaluation/evaluate_fix.patch`.

| Lean function | Go function (file:line) | Verdict | Differing input |
|---|---|---|---|
| `Decision`, `firstNonNoOpinion` | `interfaces.go:231-262`, `union.go:84-97,166-176` | EQUIVALENT (R G3,G4) | out-of-range int, m-5 (not constructible) |
| `DecisionSet` and `has/singleton/union/empty/theOnly` | `sets.Set[Decision]`; `conditionsunion.go:116-129,135-170` (`Len()==1`) | EQUIVALENT (R G0,G3) | none |
| `ConditionEvaluationResult` (+`isTrue/isError/isUnevaluatable`) | `evaluate.go:42-97` | EQUIVALENT (H) | Go zero value = unevaluatable, as Lean `.unevaluatable`; `ConditionEvaluationResultError(nil)` becomes an error, as `.error` |
| `BooleanOrError`, `toConditionEvaluationResult` | `evaluate.go:48-67,102-112` | EQUIVALENT (H, R G2) | `(true, err != nil)` is Go's error; Lean has no such pair, maps to `.error` |
| `Condition`, `Condition.selfEvaluate` | `interfaces.go:262-296`, `conditionsmap.go:249-254` | EQUIVALENT (R G1,G2: 30% own-evaluate conditions) | none |
| `ConditionsMap.possibleDecisions` | `conditionsmap.go:103-112` | EQUIVALENT (R) | none |
| `ConditionsMap.failureDecision` | `conditionsmap.go:50-56` | EQUIVALENT (R G3,G4) | none |
| `ConditionsMap.wellFormed` | `conditionsmap.go:138-185` | DIFFERENT on constructor domain, EQUIVALENT on what Go returns (m-2) | 129 conditions, duplicate ID, bad ID |
| `ConditionsMap.evaluate` (decision) | `evaluate.go:102-112` + `121-191` (`ConditionsMap.Evaluate`) | EQUIVALENT (R G2, 4 seeds, about 5400 maps) | none |
| `ConditionsMap.evaluateErrorCount` | `evaluate.go:134-191`, `len(Aggregate.Errors())` | EQUIVALENT (R G2) | none |
| `effectiveResult` | `evaluate.go:122-131` | EQUIVALENT (R G2) | `nil` `evaluateConditionFn` panics in Go when a condition has no own function; Lean total |
| `ConditionsAwareDecision` type | `conditions.go:60-68` | EQUIVALENT (H) | Go zero value is Deny, Lean has no zero |
| `namesAreValid` | `conditionsunion.go:58-84` | DIFFERENT | name failing DNS-1123, e.g. `Foo`, `foo_bar` (m-1) |
| `isUnconditional` | `conditions.go:154-156` | EQUIVALENT (H) | none |
| `ofConditionsMap` | `conditionsmap.go:138-185` | DIFFERENT on validation (m-2), EQUIVALENT on valid input (R G1,G2b) | 129 conditions etc. |
| `ConditionsAwareDecision.possibleDecisions` | `conditions.go:204-221`, `conditionsunion.go:116-129` | EQUIVALENT (R G0,G3,G4) | none |
| `containsUnconditionalAllowOrDeny` | `conditions.go:233-241`, `conditionsunion.go:108-110` | EQUIVALENT (R) | none |
| `ConditionsAwareDecision.failureDecision` | `conditions.go:224-230`, `conditionsunion.go:98-104` | EQUIVALENT (R) | none |
| `foldDown` | `conditions.go:181-198` (`UnconditionalPartsOrFailClosed`) | EQUIVALENT (H) | none |
| `wellFormed`, `good` | spec only (Go constructors) | spec-only; wider than Go output (m-4) | `.union []` |
| `addUntilUnconditionalAllowOrDeny` | `conditionsunion.go:58-62` (`Add` early return) | EQUIVALENT (R G0) | none |
| `buildUnion` | `conditionsunion.go:135-185` (`ToDecision`) | EQUIVALENT for valid DNS names (R G0, G3, G4), DIFFERENT otherwise (m-1) | `Foo` |
| `ConditionsMap.partiallyEvaluateWithErrorCount` | `evaluate.go:121-191` | EQUIVALENT except GO-1 (R G1, G2b; with fixed Go 0 differences) | Allow effect: no true Allow, one errored and one unevaluatable condition, all Deny/NoOpinion conditions false |
| `ConditionsMap.partiallyEvaluate` | same | same as above | same |
| `errorCountAfterPartialEvaluation` | `evaluate.go:121-191` then `Evaluate` on the residual | EQUIVALENT except GO-1 (R G2b) | GO-1 input |
| `ConditionsAwareDecision.partiallyEvaluate`, `partiallyEvaluateChildren` | `evaluate.go:235-282` | EQUIVALENT except GO-1 (R G1, 4 seeds x 1500 trees, depth 3; fixed Go 0 differences) | any tree that reaches a GO-1 map |
| `Authorizer` structure | `interfaces.go:103-124` | EQUIVALENT for the decision of each method; reason, error, ctx not modelled | m-5 |
| `guard` | `union.go:163-165` (union clamp), `conditionsenforcer.go:144-153` (enforcer clamp) | EQUIVALENT in the union (R G3,G4: random members that answer outside the possible set); the enforcer's clamp returns Deny, Lean's `failureDecision`, same for `served` | none |
| `findAuthorizer` | `union.go:188-194` (map lookup) | EQUIVALENT for distinct names; Go `New` rejects duplicates, Lean takes the first | duplicate names (excluded by `namesAreValid`) |
| `unionAuthorize` | `union.go:76-100` | EQUIVALENT (R G3,G4) | none |
| `unionConditionsAwareAuthorize` | `union.go:104-127` | EQUIVALENT (R G3,G4, nested real unions) | none |
| `evaluateChild` | `union.go:144-176` | EQUIVALENT (R G3,G4: unknown name `q`, members answering outside the possible set) | none |
| `unionEvaluateConditions` | `union.go:144-185` | EQUIVALENT (R G3,G4) | none |
| `union` (all fields) | `union.go:56-185` | EQUIVALENT for valid names; non-union input gives `failureDecision` as `union.go:135` (R G3, `zz_gap_test.go`) | DNS-invalid name (m-1) |
| `served` | `authorization.go:189-215` + `conditionsenforcer.go:90-141` | EQUIVALENT for a classified write (H) | not modelled: unclassified requests, gate off, conversion failure (fails closed) |

## GO-1, the intended difference

Go (`evaluate.go:171-190`): with Deny and NoOpinion all false, in the Allow phase a true condition
gives Allow, then `errored != 0` gives NoOpinion with the errors, only then `unevaluated != 0` keeps a
map. Lean (`Spec/Evaluate.lean:36-45`) tests unevaluatable before error and keeps the errored
conditions in the residual map.

1. Only difference of the function. Go real code against Lean on random inputs, same seeds:
   - Current `evaluate.go`: seed 1: G1 8 differences, G2b 16; seed 13: G1 8, G2b 4; seed 22: G1 5, G2b 8.
   - With `evaluate_fix.patch`: 0 differences in G1 and G2b on seeds 1, 11, 12, 13, 21 (about 1500 trees and
     1350 maps each).
   With the fix every function in G0 to G4 agrees with Lean, including the error count of the
   residual map. Every differing G2b case (16 on seed 1) satisfies the Allow-error-with-unevaluatable
   predicate recomputed in Lean (`go1`), and the number of `go1` cases equals the number of differences
   (16 = 16): the predicate is both sufficient and necessary for maps in this distribution.
2. `Bridge.AllowErrorWithUnevaluatable` (`BridgePartialEvaluation.lean:125-128`) is
   `allF deny ∧ allF noOpinion ∧ anyT allow = false ∧ anyE allow = true ∧ unevOf allow ≠ []`, with
   `allF L p := anyT L p = false ∧ anyE L p = false ∧ unevOf L p = []`
   (`mirror/authorizer/evaluate_internal_properties.lean:86`). That reads as Go's path: Deny and
   NoOpinion phases fall through only when no condition is true, errored or unevaluated; the Allow
   phase has no true condition, one errored, one unevaluated. It matches the Go code line by line.
3. `partiallyEvaluateConditionsMapInternal_toConditionsMap` (T5: not in the case => equal) and
   `partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable` (in the case => differ) together say
   "differ exactly in that case", and my Go/Lean experiment agrees. Caveat: they talk about the
   mirror, not about Go; I checked the mirror's claim only through the Go behaviour above, not by
   reading the mirror. T5 needs `m.WF`; the divergence theorem does not.
4. At decision level `NoAllowErrorWithUnevaluatable` is sufficient, not necessary (FU-17, recorded).

## Go behaviour that changes a decision and has no counterpart in the spec

1. DNS-1123 check of authorizer names (m-1). Recorded.
2. Condition map validation and limits (m-2). Recorded.
3. `union.New` returns an error for empty and duplicate names (no failure in `union`; covered by
   `namesAreValid` as a hypothesis). Also accepts a nil authorizer; a nil member panics at call time.
4. Out-of-range `Decision` (m-5, FU-13).
5. `ConditionsMap.Evaluate` with `evaluateConditionFn == nil` panics for a condition without own function
   (`evaluate.go:106`, the closure always calls it); nil condition in the constructor panics. Panics are
   recovered by the HTTP stack as 500, so not served; no counterpart in Lean.
6. Unclassified requests: `withConditionsAwareAuthorization` (`authorization.go:163-167`) uses `Authorize`,
   not `ConditionsAwareAuthorize`, and the enforcer is skipped when the gate is off (`Handles`,
   `conditionsenforcer.go:74-76`). `served` models a classified write only. The `Lawful.authorizeFoldDown`
   clause is what ties the two paths.
7. Enforcer failure paths that fail closed: missing decision in the context (`:84-88`),
   `NewVersionedAttributes` error (`:106-109`), `GetAuthorizerAttributes` error. All are "not served" in
   Go; the spec has no such path, which is consistent for `served = false`.
8. Error with a non-Allow decision gives HTTP 500 instead of 403 (`authorization.go:211-215`,
   `conditionsenforcer.go:126-129`): same "not served", different status (`StatusAgreement` hypothesis).

## What was checked and what was not

Checked.
- Read both sides, line by line, for: `Decision.lean`, `ConditionsMap.lean`, `ConditionsAwareDecision.lean`,
  `Evaluate.lean`, `Authorizer.lean` (`Authorizer`, `guard`), `Union.lean` (the reference functions),
  `Enforcement.lean` (`served`), against `interfaces.go`, `conditions.go`, `conditionsmap.go`,
  `conditionsunion.go`, `evaluate.go`, `union/union.go`, `authorization.go`, `conditionsenforcer.go`,
  `request/context.go`. Every cited file and line was checked (m-3 for the one wrong one).
- Differential test, real Go against Lean scratch copy (`Spec/` only, built with the
  `mutations` lakefile). Go test `gen/zz_diff_test.go` is overlaid into the `union` package with
  `go test -overlay` (nothing written to the checkout). It generates random inputs through the public Go
  API, renders Go's answer in a normal form and writes a Lean file; `lean/header.lean` +
  `lean/run3.sh <overlay> <seed>` evaluates the Lean reference function on the same input and
  counts mismatches. Groups, 1500 cases each, seeds 1, 11, 12, 13, 21, 22:
  G0 builder over a child list (names `a b c ""`, duplicates, empty), G1 `PartiallyEvaluateConditionsAwareDecision`
  on trees of depth 3 (up to 3 children per union, up to 2 conditions per effect, 30% conditions with their
  own evaluate function, oracle answers true/false/error/unevaluatable), G2 `ConditionsMap.Evaluate`
  decision and error count, G2b partial evaluation with error count and
  `errorCountAfterPartialEvaluation`, G3 a real `union.New` of 0-4 fake authorizers
  (`Authorize`, `ConditionsAwareAuthorize` rendering, `EvaluateConditions` on its own decision or on a random
  tree with unknown names and non-union input), G4 nested real unions (depth 3) with fake leaves.
  Sanity: in one G3 file 879 of 1500 results are unions and 621 unconditional; in G4 880 unions, 218 maps.
- Commands: current Go
  `bash $KIROCREW_SCRATCH/lean/run3.sh $KIROCREW_SCRATCH/gen/overlay.json 22`; with the patch applied
  `... overlay_fixed.json 21`. Result lines: current seed 22 `G1 bad 5, G2b bad 8, all others 0`; fixed seed 21
  `all six groups bad 0`.
- `zz_gap_test.go` (overlay, `go test -run TestZZGap -v`): the output quoted in m-1, m-2, m-5.
- Lean scratch `W.lean`, `W2.lean`, `Z.lean`: `namesAreValid ["Foo"]`; `.union []` is good; all random Go inputs
  and partial-evaluation outputs are `good`; partial evaluation is idempotent on them.

Not checked.
- The mirror (`lean/mirror`) against Go, and every theorem in `Proofs/` (only the reference functions were
  compared; proofs were not read).
- `ConditionsMap.Refines`, `Sound`, `Lawful` and the other statements: spec-only, no Go counterpart.
- Concurrency, context cancellation, reasons and error text, `Decision` values outside the constants,
  condition data dependence (all oracle answers are a pure function of the condition ID; Go requires
  purity, `interfaces.go:286-291`).
- The enforcer and filter were read, not run: no end-to-end test of `served` through the HTTP filter and
  admission chain. `served` is EQUIVALENT by reading only.
- The random generator uses 6 condition IDs, at most 2 conditions per effect and at most 4 union members;
  it does not reach a 128-condition map or a union nested deeper than 3 levels.
- G3/G4 fake authorizers answer `EvaluateConditions` with one fixed decision, so a member whose answer
  depends on the decision it is given is not exercised (the clamp is).

## Recorded or not (after reading `docs/reviews/lean-spec-update/FOLLOWUPS.md`)

| Finding | Status |
|---|---|
| m-1 DNS-1123 | recorded ("Design points to revisit", bullet 1; `PLAN.md:330`) |
| m-2 constructor validation and limits | recorded ("Design points to revisit", bullet 2) |
| m-3 wrong line citation | not recorded |
| m-4 `wellFormed`/`good` wider than Go output | not recorded |
| m-5 out-of-range `Decision` | recorded as FU-13 |
| GO-1 confirmed as the only difference | recorded as GO-1, GO-1a to GO-1c; FU-17 for the sufficient-not-necessary premise |
