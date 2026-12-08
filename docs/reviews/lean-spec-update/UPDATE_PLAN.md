# Update plan (living document)

Implemented on `2-lean-interface`; `WORK_LOG.md` lists the commits per stage. Feedback entries are in `REVIEW_FEEDBACK.md` (F-n), Go findings and open design points in `FOLLOWUPS.md`, work left for later in `WORK_LOG.md`. Section 2 describes the design as planned; where the implemented names differ, the Lean sources and `docs/properties.md` are authoritative.

Revision 13, 2026-12-08. Revision 12 was the consolidated rewrite after F-15; revision 13 fixes the implementation order after the user's go-ahead (F-16: "Implement the order that you see fit") and four details found while preparing it (section 2.11). Earlier revisions accumulated three alternative designs for the union; this revision is written for one of them (section 2.5, "refinements as a parameter"). The user has not said "use C" in so many words; F-14 and F-15 build on it, so it is treated as the working decision (open point O-7).

Baseline: `2-lean-interface` at `f3e11b1`, `viz-proofs` at `73310b3`. On the baseline, `lean/K8sAuthz` has 204 declarations (128 theorems, 3 examples), 32 `K8sAuthz` axiom reports, and 61 declarations that mention the cons encoding of the union.

## 1. Decisions

| Topic | Decision | Source |
|---|---|---|
| Union shape | The union is `List (String × ConditionsAwareDecision)`. | F-2, F-4 |
| Reference data | The spec owns concrete reference types. `ConditionsMap` is data: three lists of conditions. | F-5 |
| Condition | `Condition` is data, not a type parameter: the Go fields plus an optional evaluate function for ready evaluation. | F-11 |
| Condition results | `ConditionEvaluationResult` has the four Go variants. The result of Go `EvaluateConditionFunc` is the three-variant `BooleanOrError`. With a three-variant function, map evaluation never leaves a conditional decision; this is a theorem. | F-6, F-7 |
| Interpretation | It is per authorizer, by definition of the KEP, and a field of the authorizer. It is an option: a function for the conditions of a ConditionsMap the authorizer issues, `none` for an authorizer that issues none (a union). Nothing condition-related is on `World`. | F-6, F-11, F-13 |
| Self-evaluation | A condition returned by an authorizer may supply an evaluate function; if it does, the function matches the authorizer's interpretation. | F-11 |
| Union's burden | The union proves the same properties as every authorizer, from its members' lawfulness. | F-14 |
| Webhook | A webhook is within `Lawful`, also in front of a remote union: its `conditionsAwareAuthorize` (SubjectAccessReview) and `evaluateConditions` (AuthorizationConditionsReview) come from another authorizer that is `Lawful`. | F-15 |
| Evaluation clauses | Stated for `evaluateConditions` itself; the stronger `Sound` that results is intended. Both the one-sided clause (`Sound`) and the exact clause (`Lawful`) are kept. | F-11, F-12 |
| Names | The authorizer has no name. Names belong to the union (Go `union.NamedAuthorizer`). | F-6 |
| Partial evaluation | The Lean reference uses the fixed rule, which proves correctly; Go is fixed later. In the Allow phase, errored conditions count as unevaluated and stay in the residual map. | F-8, F-9 |
| Deciding early | The Deny and NoOpinion phases decide on an error. That error counts are then not always preserved is recorded as a counterexample; deciding early is its own theorem. | F-10 |
| Cross-authorizer function | A function applied across authorizers must carry a proof of its soundness: whenever it answers something other than unevaluatable, that agrees with the interpretation of every authorizer in the union. | F-7 |
| Layout | Theorems are stated next to their data types as `Prop` definitions; proofs are in a separate directory; examples are a sibling of the spec; no import path from spec to examples, enforced. | F-7, F-11 |
| Scope | Reference spec for the Go packages `authorizer` and `union`. Webhook and enforcer bridging are follow-ups. Goal: a solid core spec now, Go-like Lean proved against it later. | F-6 |
| Where it lands | Additional commits on `2-lean-interface`; `viz-proofs` rebased afterwards. Order of work: as the implementer sees fit (section 3). | F-6, F-8, F-16 |

Ground rules for the implementing session:

- `lean/mirror` stays verbatim. Naming follows `CLAUDE.md` (exact KEP/Go names, first letter lower-case for functions as in the existing spec).
- Every commit builds and passes `scripts/check.sh`. No `sorry`. Axioms within `propext`, `Classical.choice`, `Quot.sound`.
- Every commit carries `Co-authored-by: Claude <noreply@anthropic.com>`, written with `git commit -F`.
- Before each stage a fresh plan subagent re-checks the stage against the code, and the user approves and commits the plan. After each stage a fresh blind reviewer, including a Go-equivalence review of each new reference function against the `kubernetes` branch `impl-conditional-authz-review`.

## 2. Target design

### 2.1 Layout

```
lean/K8sAuthz/
  Spec/        data types, reference functions, theorem STATEMENTS. No proofs. Imports only K8sAuthz.Spec.*
  Proofs/      one file per Spec file, same name; helper lemmas live here; Proofs/Audit.lean
  Examples/    sibling of Spec: toy worlds and authorizers (non-vacuity), counterexamples (today's Negative.lean)
  Bridge.lean, BridgePartialEvaluation.lean
```

A statement is a `Prop` in the spec file, directly under the definitions it is about; its proof is a theorem of that type in `Proofs/`:

```lean
-- Spec/ConditionsMap.lean
/-- A map without Allow conditions never evaluates to Allow.
Proof: `ConditionsMap.evaluate_ne_allow` in `Proofs/ConditionsMap.lean`. -/
abbrev ConditionsMap.EvaluateNeAllow : Prop := ∀ {ConditionsData} (f) (m : ConditionsMap ConditionsData), …
-- Proofs/ConditionsMap.lean
theorem ConditionsMap.evaluate_ne_allow : ConditionsMap.EvaluateNeAllow := by …
```

Rules:
- Statement names are UpperCamelCase (`UnionLawful`), proofs the usual theorem names (`union_lawful`).
- A property is stated in `Spec/` if it is listed in `docs/properties.md` or the axiom audit and mentions only `Spec/` definitions. Helper lemmas exist only in `Proofs/`. Properties of toy instances are theorems in `Examples/`.
- `Proofs/Audit.lean` has one line per statement, `example : Statement := @theorem_name`.
- `K8sAuthz/Spec.lean` imports only `Spec/*`; `K8sAuthz.lean` imports `Spec`, `Proofs`, `Examples` and the bridge modules.
- `scripts/check.sh` gains three checks: every import under `Spec/` names a `K8sAuthz.Spec.` module; no `theorem` or `lemma` under `Spec/`; the number of `Prop` statements under `Spec/` equals the number of lines in `Proofs/Audit.lean`.

Probe: `probes/LayoutProbe/`.

### 2.2 Data types

```lean
inductive Decision | allow | deny | noOpinion
inductive ConditionEvaluationResult | true | false | error | unevaluatable     -- Go, evaluate.go:38-45
inductive BooleanOrError | true | false | error                               -- result of Go `EvaluateConditionFunc`

/-- Go `Condition` (interfaces.go:262-296) as data -/
structure Condition (ConditionsData : Type) where
  id : String
  type : String
  condition : String
  description : String
  evaluate : Option (ConditionsData → ConditionEvaluationResult)   -- Go `Condition.Evaluate`; none: cannot evaluate itself

def Condition.selfEvaluate (c : Condition ConditionsData) (data : ConditionsData) : ConditionEvaluationResult   -- unevaluatable for none

structure ConditionsMap (ConditionsData : Type) where
  denyConditions noOpinionConditions allowConditions : List (Condition ConditionsData)

inductive ConditionsAwareDecision (ConditionsData : Type) where
  | unconditional (d : Decision)
  | conditionsMap (m : ConditionsMap ConditionsData)
  | union (inner : List (String × ConditionsAwareDecision ConditionsData))

structure World where
  Attributes ConditionsData : Type
  Consistent : Attributes → ConditionsData → Prop

structure Authorizer (W : World) where            -- flat record, no name
  authorize : W.Attributes → Decision
  conditionsAwareAuthorize : W.Attributes → ConditionsAwareDecision W.ConditionsData
  evaluateConditions : ConditionsAwareDecision W.ConditionsData → W.ConditionsData → Decision
  interpretation : W.ConditionsData → Option (Condition W.ConditionsData → BooleanOrError)   -- spec-only

structure NamedAuthorizer (W : World) where       -- Go `union.NamedAuthorizer`
  authorizerName : String
  authorizer : Authorizer W
```

`Condition`, the map and the decision name one type: the data an evaluate function takes (Go's `ConditionsData` interface). `Condition` holds a function, so it has no decidable equality and no `Repr`; nothing needs either. The interpretation does not depend on the request attributes, because Go's `EvaluateConditionFunc` sees only the condition and the data. Toy worlds must be `abbrev`s so that `W.ConditionsData` reduces. Probes: `probes/ConcreteConditionProbe.lean`, `probes/NestedUnionProbe.lean`.

### 2.3 Reference functions

Decision shape only. Reason and error text stay unmodelled, except the number of errors reported by map evaluation.

| Spec | Go | Meaning |
|---|---|---|
| `ConditionsMap.possibleDecisions`, `ConditionsMap.failureDecision` | conditionsmap.go:103, :50 | from which lists are non-empty |
| `ConditionsAwareDecision.ofConditionsMap` | `ConditionsAwareDecisionConditionsMap`, conditionsmap.go:138 | a map without Deny and Allow conditions is an unconditional NoOpinion |
| `ConditionsMap.evaluate f` | `ConditionsMap.Evaluate`, evaluate.go:102 | Deny > NoOpinion > Allow; within one effect true > error > false |
| `ConditionsMap.evaluateErrorCount f` | same | the errors of the phase that decided; none when that phase had a true condition |
| `ConditionsMap.partiallyEvaluateWithErrorCount r`, `ConditionsMap.partiallyEvaluate r` | `partiallyEvaluateConditionsMapInternal`, evaluate.go:121 | Deny and NoOpinion conditions: true > error > unevaluatable > false. Allow conditions, fixed rule: true > unevaluatable > error > false, and the residual map keeps the unevaluatable and the errored conditions. Differs from today's Go in the Allow phase (GO-1) |
| `effectiveResult` | `evalCond`, evaluate.go:122-131 | `Condition.selfEvaluate` first, the `evaluateConditionFn` only when that is unevaluatable |
| `possibleDecisions`, `failureDecision`, `containsUnconditionalAllowOrDeny`, `isUnconditional`, `foldDown`, `wellFormed`, `good` | conditions.go | as today, with list helpers |
| `buildUnion` | `ConditionsAwareDecisionUnion.Add` / `ToDecision`, conditionsunion.go | stop adding after a child that contains an unconditional Allow or Deny; invalid names fail closed; a single possible decision collapses to unconditional |
| `partiallyEvaluate` (decision) | `PartiallyEvaluateConditionsAwareDecision`, evaluate.go:235 | one function for every map; maps in place; a union is rebuilt child by child |
| `union members` | `union.New`, `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions`, union.go | flat n-member union; routing by name; clamp into `possibleDecisions`; fail closed on an unknown name or a non-union input; `interpretation := fun _ => none` |

Name validity: `authorizerName ≠ ""` and pairwise distinct, as in today's spec. The DNS-1123 subdomain check of the Go builder, and map validation and limits (128 conditions, byte sizes, unique IDs), are not modelled.

### 2.4 Map-level statements (`Spec/ConditionsMap.lean`)

`ConditionsMap.Refines f m' m`: the three lists of `m'` are sublists of those of `m`, `m'` is well-formed, and `m'.evaluate f = m.evaluate f`.

| Statement | Says | Probe |
|---|---|---|
| `ConditionsMap.PartiallyEvaluateRefines` | for a function that agrees with `f` wherever it answers, partial evaluation followed by full evaluation of what is left gives `m.evaluate f`. No error premise. | proved |
| `ConditionsMap.PartiallyEvaluateDecidesEarly` | a true or errored Deny condition gives an unconditional Deny at once; the same for NoOpinion once every Deny condition is false; a true Allow condition gives Allow once every Deny and NoOpinion condition is false | proved |
| `ConditionsMap.PartiallyEvaluateDoesNotPreserveErrorCount` | counterexample: NoOpinion conditions `[n1, n2]`, `n1` errors, `n2` is true but unevaluatable for the partial function; same decision, different error count | proved |
| `ConditionsMap.PartiallyEvaluateBooleanOrError` | with a three-variant function the result is `unconditional (m.evaluate f)` | proved |
| `ConditionsMap.EvaluateMemPossibleDecisions` | `m.evaluate f` is one of `m.possibleDecisions` | not probed |
| `ConditionsMap.PartiallyEvaluateIsRefinement` | the residual map of partial evaluation is a `ConditionsMap.Refines` of the original | not probed |

Probe: `probes/FixedPartialEvaluationProbe.lean`. Go evidence for the fixed rule: `reproducer-partial-evaluation/`.

### 2.5 The contract: refinements as a parameter

`Sound` and `Lawful` take three reference objects the authorizer is judged against: `Domain` and `full` as today, and the set of refined decisions it must evaluate correctly.

```lean
/-- the refined forms of its own decision at (a, d) that an authorizer has to evaluate correctly -/
abbrev Refinements (W : World) := W.Attributes → W.ConditionsData → ConditionsAwareDecision W.ConditionsData → Prop

structure Sound  (full) (refinements : Refinements W) (A : Authorizer W) : Prop
structure Lawful (Domain) (full) (refinements : Refinements W) (A : Authorizer W) : Prop
```

Write `x₀` for `A.conditionsAwareAuthorize a` and `R` for `refinements a d`. Every clause is under `W.Consistent a d`; the `Lawful` clauses also under `Domain a d`.

| Clause | Statement | Was |
|---|---|---|
| `issued` | `R x₀` | new |
| `refinementsGood` | `R x` implies `good x` | S1 |
| `interpretationNone` | an authorizer that never issues a ConditionsMap has `interpretation d = none`. The guard of F-13; no theorem depends on it | new (F-13) |
| S2 | `authorize a` is no more permissive than `foldDown x₀`, and a Deny is preserved | S2 |
| `allowSound` | `R (unconditional allow)` implies `full a d = allow`; for a conditional `x` with `R x`, `evaluateConditions x d = allow` implies `full a d = allow` | S3, S3e |
| `denyFaithful` | if `full a d = deny` then for every `x` with `R x`: Deny is one of `possibleDecisions x`; an unconditional `x` is Deny; a conditional `x` evaluates to Deny | S4, S4e |
| L2 | `authorize a = foldDown x₀` | L2 |
| `fullPossible` | `R x` implies that `full a d` is one of `possibleDecisions x` | part of L3 |
| `exactUnconditional` | `R (unconditional y)` implies `y = full a d` | L3 |
| `exactEvaluate` | for a conditional `x` with `R x`: `evaluateConditions x d = full a d` | L4 |

`Sound` is the first six; it holds on every consistent pair, including where a remote call fails and the authorizer fails closed. `Lawful` adds the last four on `Domain`. `Guarded` and `guard` are unchanged.

Partial evaluation is a separate predicate, so that the union's `Sound` and `Lawful` do not depend on it:

```lean
/-- partially evaluating the authorizer's decision with `fn` gives a refinement it accepts -/
def PartialEvaluationSafe (fn : W.ConditionsData → Condition W.ConditionsData → ConditionEvaluationResult)
    (refinements : Refinements W) (A : Authorizer W) : Prop :=
  ∀ a d, W.Consistent a d → refinements a d (partiallyEvaluate (fn d) (A.conditionsAwareAuthorize a))
```

Self-evaluation is the instance `fn d c := c.selfEvaluate d`.

Why a parameter. `Lawful` of a union is the same predicate applied to the union. A clause such as `exactEvaluate` has to say which refined forms of the union's decision count, and that depends on each child's issuer. The union's record has no interpretation (`none`), so the set cannot be read off the record. As a parameter it is composed by the union theorem from the members' parameters, exactly as `full` and `Domain` already are. Probe: `probes/RefinementsAsParameterProbe.lean` (simplified two-member union, a nested union, a webhook).

### 2.6 Authorizers that define their own conditions

```lean
def plainRefinements (A : Authorizer W) : Refinements W := fun a d x =>
  match A.conditionsAwareAuthorize a with
  | .unconditional y => x = .unconditional y
  | .conditionsMap m => match A.interpretation d with
    | some f => x = .unconditional (m.evaluate f) ∨ ∃ m', x = .conditionsMap m' ∧ m'.Refines f m
    | none => False
  | .union _ => False
```

The interpretation is consulted only for a ConditionsMap: the guard of F-13.

Statements in `Spec/Authorizer.lean`:
- `LawfulOfPlain`, the recipe (replaces `lawful_of_natural`): the decisions are `good`; `authorize` is the fold-down; an unconditional decision equals `full`; for a map `m` the interpretation is `some f`, `full a d = m.evaluate f`, and each condition's `selfEvaluate` agrees with `f` wherever it answers; no union decisions; `evaluateConditions (conditionsMap m') d = m'.evaluate f`. Then `Lawful Domain full (plainRefinements A) A`.
- `ConditionsMapMeansFold`: for `Lawful Domain full (plainRefinements A) A` and a map decision, `full a d = m.evaluate f`.
- `EffectiveResultIsInterpretation`: under self-evaluation agreement, Go's "condition first, function second" evaluation of a condition equals the interpretation (proved in `probes/ConcreteConditionProbe.lean`).
- `PlainPartialEvaluationSafe`: a function that agrees with the interpretation on the conditions of every map the authorizer issues is `PartialEvaluationSafe` for `plainRefinements A`. From 2.4.
- `SelfEvaluationAgrees A` (the law of F-11: a condition's own evaluate function, where it answers, answers what the interpretation answers) and `SelfEvaluationSafe`: under it, self-evaluation is `PartialEvaluationSafe`.

### 2.7 The union

```lean
def unionRefinements (members : List (NamedAuthorizer W × Refinements W)) : Refinements W
def unionFull (fulls) : W.Attributes → W.ConditionsData → Decision        -- first non-NoOpinion of the member fulls
```

`unionRefinements` accepts `buildUnion` of a list of children that follows the members in order, each child accepted by its own member's refinements, cut after the first child that contains an unconditional Allow or Deny. It is defined child by child, so no inversion lemma is needed.

Statements in `Spec/Union.lean`:
- `UnionSound`, `UnionLawful`: if every member is `Sound` (`Lawful`) for its own `full`, `Domain` and refinements, and the names are valid, the union is `Sound` (`Lawful`) for `unionFull`, the conjunction of the domains, and `unionRefinements`.
- `UnionPartialEvaluationSafe`: a function that is `PartialEvaluationSafe` for every member is `PartialEvaluationSafe` for the union. With `PlainPartiallyEvaluateIsSafe` this is the cross-authorizer statement of F-7: the function has to agree with each member's own interpretation.
- Decision-level facts kept: `firstNonNoOpinion_allowSound` (was `chain_sound_of_deny_faithful`), `fail_closed_to_noOpinion_is_fail_open`, `firstNonNoOpinion_notMorePermissive` (was `firstNonNoOpinion_S2`).

### 2.8 The webhook (design check only; the theorem is a follow-up)

A webhook forwards `conditionsAwareAuthorize` and `evaluateConditions` to a remote authorizer. If the remote is `Lawful Domain full refinements`, the webhook is `Sound full refinements` everywhere and `Lawful` for the same `full` and refinements on the part of `Domain` where the remote call succeeds. The remote may be a union: the refinements parameter is inherited whatever its shape. Proved for a failure-free, serialization-free webhook in the probe. Left for the follow-up: failures, and serialization, which erases evaluate functions (FU-5, FU-8).

### 2.9 Enforcement

`served`, `enforcement_forward`, `enforcement_exact`, `unaware_fail_closed`, `unaware_allow_is_full` keep their statements up to the extra parameter. `enforcement_exact` uses `issued`, `fullPossible`, `exactUnconditional`, `exactEvaluate` and `guard_inert`.

### 2.10 Removed

- The cons encoding (`emptyUnion`, `unionCons`, `isList`, `Info`), the flags and `clamp`, the abstract map parameter, `World.truth`, `Authorizer.name`, `Lawful.rename`, `chainOfTwo`, `chainOfMembers`.
- The decision-level `referenceSemantics` and the relation `Step`/`Steps`/`Refines`, with `refines_referenceSemantics`, `refinement_closed`, `steps_unionCons`, `chain_refine_shape`. A ConditionsMap means the fold under its issuer's interpretation; a union decision means `unionFull`; every accepted refinement evaluates to `full`.

### 2.11 Details fixed while preparing the implementation

- `selfEvaluationSafe` is not a clause of `Sound`. Partial-evaluation safety is the separate predicate `PartialEvaluationSafe` (section 2.5), so that the union's `Sound` and `Lawful` do not depend on the least-probed proof.
- Name validity is non-empty and distinct. Revision 12 planned an abstract predicate for the DNS-1123 check; it would have been an extra argument of every statement about unions and partial evaluation, and today's spec does not model it either. Recorded in `FOLLOWUPS.md`.
- The evaluation functions live in `Spec/Evaluate.lean` (Go `evaluate.go`), after the decision type they return.
- A union decision is `wellFormed` only if its names are valid, since Go can only build a union through the validating builder.

Found by the blind review after implementation (reports under `reviews/`), all kept as implemented:

- Section 2.6 put "each condition's `selfEvaluate` agrees with the interpretation" among the premises of `LawfulOfPlain`. The first implementation left it out and kept `SelfEvaluationAgrees` as a separate predicate. Since the follow-on review it is implemented as the user asked in F-11: `SelfEvaluationAgrees A` is a clause of `Sound` (`selfEvaluationAgrees`) and a premise of `LawfulOfPlain`. The union satisfies it trivially, since it has no interpretation; its children are held to it by their own members. `SelfEvaluationSafe` of section 2.6 is the instance `PartialEvaluationSafe (fun d c => c.selfEvaluate d)`, as in `Examples.toyAuthorizer_selfEvaluationSafe`.
- `Sound` and `Lawful` mention the interpretation only in `interpretationNone`; the tie to `evaluateConditions` goes through `plainRefinements`. This follows from "refinements as a parameter" (section 2.5). Added after the review: `LawfulOfIssuedOnly` states that `refinements` is part of the claim, and `PartialEvaluationExact`, `PartialEvaluationAllowSound` state what `Lawful` and `Sound` give together with `PartialEvaluationSafe`.
- The bridge premise is weaker than planned in stage 5: not "the oracle returns no error" but "the map is not in the case `Bridge.AllowErrorWithUnevaluatable`" (the Allow conditions are reached, none is true, one errors, another is unevaluatable), and the two differ in that case. Error presence is bridged too.
- Section 2.4 lists `PartiallyEvaluateRefines` and `PartiallyEvaluateIsRefinement` as two statements. They are one: `ConditionsMap.PartiallyEvaluateRefines` says the result is the map's meaning, or a map that `Refines` the original. `ConditionsMap.RefinesRefl` was added; the proofs need it.
- Section 2.3 describes `buildUnion` as also stopping after a child that contains an unconditional Allow or Deny. The stop is the separate function `addUntilUnconditionalAllowOrDeny` (Go `Add`); `buildUnion` is Go `ToDecision` on the children that were added. `GoodBuildUnion` and `FoldDownBuildUnion` therefore hold for every list of children, also ones `Add` would have cut.
- `Sound` has a clause the table in section 2.5 does not list: `issuedGood`, the issued decision is good for every attribute value, without `Consistent`.
- `Proofs/` has helper lemmas that are not statements under `Spec/`; only the statements are tied to a proof one by one in `Proofs/Audit.lean`; the environment audit covers every declaration.

## 3. Commit series on `2-lean-interface`

Order chosen by the implementer (F-16). Almost every definition changes and most existing proofs are replaced (section 2.10), so adapting the old modules step by step would mean converting proofs that a later stage deletes. The new spec is therefore written directly in its final layout, next to the old one, and the old one is deleted when the bridge has moved over. Every commit builds and passes `scripts/check.sh`.

### Stage 0: plan in the repository, old spec moved aside

Commit this plan and its records under `docs/reviews/lean-spec-update/`. Move `lean/K8sAuthz/Spec/` and `Spec.lean` to `lean/K8sAuthz/Legacy/` and `Legacy.lean` (imports changed, nothing else); the bridge keeps importing it. The Lake library builds every module under `K8sAuthz/`.

### Stage 1: decisions as data

`Spec/Decision.lean`, `Spec/ConditionsMap.lean`, `Spec/ConditionsAwareDecision.lean`, `Spec/Evaluate.lean`, with `Proofs/` of the same names and `Proofs/Audit.lean`: sections 2.2 to 2.4, with the union as a list from the start. The three layout checks go into `scripts/check.sh`.

### Stage 2: the contract

`Spec/Authorizer.lean` and its proofs: sections 2.5 and 2.6, `Guarded`, `guard` and the guard theorems.

### Stage 3: the union, enforcement, hypotheses

`Spec/Union.lean`, `Spec/Enforcement.lean`, `Spec/Hypotheses.lean` and their proofs: sections 2.7 and 2.9.

### Stage 4: examples and counterexamples

`Examples/NonVacuity.lean`, `Examples/Counterexamples.lean`: toy authorizers with real conditions, unions of two and three members, a nested union, a webhook in front of a union, two members that read one condition differently, and the negative theorems restated for the new definitions.

### Stage 5: the bridge moves over, the old spec is deleted

`Bridge.lean` and `BridgePartialEvaluation.lean` target the new spec:
- `Bridge.possibleDecisions_toConditionsAwareDecision` (today `info_toConditionsAwareDecision`), `Bridge.good_toConditionsAwareDecision`;
- map evaluation: the mirror's `partiallyEvaluateConditionsMapInternal` under a total oracle has the decision `ConditionsMap.evaluate` (from mirror `pmap_total`);
- map partial evaluation: for an oracle that returns no error, the mirror's result translates to `ConditionsMap.partiallyEvaluate`; the Allow-phase counterexample is kept as a divergence theorem until GO-1 is done;
- decision partial evaluation: for a well-formed decision and an oracle that returns no error, the mirror's `PartiallyEvaluateConditionsAwareDecision` translates to the spec's `partiallyEvaluate`.

Then delete `lean/K8sAuthz/Legacy/` and update `lean/scripts/Axioms.lean`. Not in this series: the mirror's union handler, webhook and enforcer (`WORK_LOG.md`).

### Stage 6: documents and restack

`PLAN.md` section 3.1 and the stage table, `docs/interface.md`, `docs/properties.md`, `docs/status.md`. Rebase `viz-proofs` onto the new tip and update the proof-site chapters there. Each branch is published with its own literal command, after checking that no open pull request head becomes an ancestor of its base. `poc-golean` (PR #6, based on `viz-proofs`) belongs to another chat and is not touched.

## 4. Ordering and dependencies

Stage 0 to 6 in order. Stages 1 to 4 only add files; the old spec and the bridge stay proved until stage 5 replaces them in one step.

## 5. Risks

| Risk | Stage | Note |
|---|---|---|
| `unionRefinements` for the real union | 3 | Must cover truncation and the collapse to unconditional, and stay tight enough for `exactEvaluate`. Only a simplified two-member union is probed (FU-7). |
| Decision-level `partiallyEvaluate` lands in `unionRefinements` | 3 | Not probed (FU-7). |
| Bridge restated as function equalities | 5 | Three new proofs over the mirror in place of the existing refinement proofs. Not probed. |
| Reference functions drift from Go | 1, 3 | Go-equivalence review per function; later a differential check against the mirror. |
| The contract is stronger than today's | 2 | Intended (F-12). The Cedar instance must prove `PLAN.md` C-3 and map an erroring policy to `false`, not `error` (D-2). |
| Axiom set gains `Classical.choice` | 1 to 3 | Seen in probes (from `simp` lemmas). Within the allowed three; report it. |
| Proof-site node ids go stale | 6 | Statement and proof pairs, and renamed theorems, change the generated pages. |

## 6. Verification, per stage

- `scripts/check.sh` PASS: naming lint, `lake build`, Rust tests with a non-zero count, `sorry` scan, axiom audit, Cedar import isolation, and from stage 0 the three layout checks.
- Axiom audit: every headline name present or listed as renamed or removed with its replacement.
- Theorem count with the list of added, deleted and renamed theorems against the 128 baseline.
- Non-vacuity: a map with all three lists non-empty and an erroring condition; a plain authorizer with a self-evaluating condition; a three-member union with a conditional middle member; a nested union; two members that read one condition differently.
- Mutation checks in a scratch worktree, each must break a named theorem: swap Deny and NoOpinion precedence in `ConditionsMap.evaluate`; restore today's Go order in the Allow phase of `ConditionsMap.partiallyEvaluate`; drop the cut after an unconditional Allow or Deny in `unionRefinements`; remove the clamp in the union's `evaluateConditions`; drop the name check in `buildUnion`; let `plainRefinements` accept a map with a different evaluation.
- Counterexamples in `Examples/Counterexamples.lean` and `Proofs/` still proved.

## 7. Open points

- O-7: closed by F-16; the design of section 2.5 (refinements as a parameter) is implemented. The alternatives were the authorizer as data and the interpretation as data; their probes are `probes/AuthorizerAsDataProbe.lean` and `probes/InterpretationAsDataProbe.lean`.
- O-8: closed by F-16. The order of section 3 is used.

## 8. Probes (Lean v4.36.0, outside the repository, under `probes/`)

| File | Shows |
|---|---|
| `LayoutProbe/` | statements as `Prop`, proofs elsewhere, audit file |
| `NestedUnionProbe.lean` | list encoding, mutual definitions, custom induction principle |
| `FixedPartialEvaluationProbe.lean` | the four proved map-level statements of 2.4 |
| `ConcreteConditionProbe.lean` | `Condition` as data, self-evaluation agreement and its consequence |
| `RefinementsAsParameterProbe.lean` | the contract of 2.5 on a flat record: plain recipe, union from its members, nested union, webhook |
| `AuthorizerAsDataProbe.lean`, `InterpretationAsDataProbe.lean`, `ReferenceSemanticsProbe.lean`, `ConcreteConditionsMapProbe.lean` | alternatives and earlier steps, kept for reference |

Go reproducer: `reproducer-partial-evaluation/` (`run.sh`).
