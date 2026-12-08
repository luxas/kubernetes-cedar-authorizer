# Part 3: conformance of the Lean spec to the Go code and the KEP

Report only. Nothing in the spec worktree, in `kubernetes` or anywhere else was modified. Experiments are under `$KIROCREW_SCRATCH` (`w/` Go tests, used with `go test -overlay`; `lean/` scratch copy of `Spec/` + `Proofs/`, builds with the `mutations/` lakefile, Lean v4.36.0).

Spec: `/local/home/luxask/code/wt/kca-2-union-proofs` at `7fd512f`. Go: `kubernetes` branch `impl-conditional-authz-review`. KEP: `review/kep.md`.

Abbreviations for Lean files (all under `lean/K8sAuthz/Spec/`): D=Decision, CM=ConditionsMap, CAD=ConditionsAwareDecision, EV=Evaluate, AZ=Authorizer, UN=Union, EN=Enforcement, HY=Hypotheses. Go files are under `staging/src/k8s.io/apiserver/pkg/authorization/` (`authorizer/` and `union/`), with `endpoints/filters/authorization.go` and `admission/plugin/authorizer/conditionsenforcer/conditionsenforcer.go` as context. Class `n/a` = no effect on any decision (text, accessors); it is neither mismatch nor gap and is not counted.

## Summary of counts

Counts are rows of tables A and B (C has no class of its own; its "spec only" rows are explained in place). Findings are the distinct issues behind the rows.

| Class | Findings | Rows A | Rows B |
|---|---|---|---|
| spec defect | 1 | 1 | 1 |
| Go defect | 5 | 4 | 7 |
| KEP text defect | 4 | 0 | 4 |
| deliberate | 6 | 16 | 10 |
| gap | 9 | 4 | 11 |

Table A has 131 rows, table B 79; rows without a class are matches or `n/a`. Counts were taken with grep on the class column.

### Differential testing done (evidence for the "yes" rows)

Go generated random inputs and printed the Go result; Lean `#eval` on the real `Spec/` definitions compared. Generator: `$KIROCREW_SCRATCH/w/diff_gen_test.go`, `union_diff_test.go`; Lean output `$KIROCREW_SCRATCH/lean/Diff.lean`, `DiffFixed.lean`, `UDiff.lean`.

| Test | Cases | Result |
|---|---|---|
| `PartiallyEvaluateConditionsAwareDecision` vs `ConditionsAwareDecision.partiallyEvaluate`, plus constructor fold (`ofConditionsMap`), `buildUnion`/`addUntilUnconditionalAllowOrDeny`, `possibleDecisions`, `failureDecision`; trees of depth 2, 0-2 conditions per effect, 4 results per condition | 6000 | current Go: 34 mismatches; Go with `evaluate_fix.patch`: 0 mismatches. The 34 are GD-1. |
| `ConditionsMap.Evaluate` vs `ConditionsMap.evaluate` (total function) | 2146 maps | 0 mismatches |
| `union.New(...)`: `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions` vs `unionAuthorize`, `unionOfMembers`/`union`, 1-3 members with arbitrary (also out-of-range) member evaluation results | 4000 chains (2290 conditional evaluations) | 0 mismatches |
| KEP P-25: possible decisions of the partial evaluation are a subset of the original's | 6000 | 0 violations, current and fixed Go |

Not covered by the differential tests: DNS-1123 names, the 128/size/ID validation, errors and reason text, the condition's own `Evaluate` (SD-1 below shows it separately).

## Spec defects

**SD-1. `partiallyEvaluate` omits "condition's own `Evaluate()` first".** Go `evalCond` (`evaluate.go:122-130`) asks `cond.Evaluate(ctx,data)` and uses `evaluateConditionFn` only when that is unevaluatable; KEP `kep.md:1209-1210` says the same. `EV:partiallyEvaluate` (`Evaluate.lean:52`, `:90`) takes one function and has no such step. Witness W5: condition `x.io/c` in the Deny list with `evaluate := some (fun _ => .true)`; `(.conditionsMap ⟨[c],[],[]⟩).partiallyEvaluate (fun _ => .unevaluatable)` is `conditionsMap (unchanged)` (run in Lean); Go `PartiallyEvaluateConditionsAwareDecision(ctx, d, nil, nil)` on the same map returns `Deny(reason="condition \"x.io/c\" denied the request")` (run). The Evaluate side has the bridge (`effectiveResult`, `EffectiveResultIsInterpretation`, law `SelfEvaluationAgrees`); the partial side has none, so `PartialEvaluationSafe` and friends speak about a function Go never calls on its own. Change: in `Evaluate.lean` add `def Condition.effectiveMaybe (maybe : Condition D → ConditionEvaluationResult) (data : D) (c : Condition D) := match c.selfEvaluate data with | .unevaluatable => maybe c | r => r`, and say in the docstring of `partiallyEvaluate` (both) that Go's call is `partiallyEvaluate (effectiveMaybe maybe data)`; add a statement in `Authorizer.lean` that `AgreesWithInterpretation maybe A` and `SelfEvaluationAgrees A` give `AgreesWithInterpretation (effectiveMaybe maybe)` (a one-line consequence of the two). Lowest-cost alternative: only document the composition (then the finding becomes a gap).

## Go defects

**GD-1. Allow phase of partial evaluation (FOLLOWUPS GO-1).** `evaluate.go:182-188`: errored Allow conditions decide NoOpinion although another Allow condition is unevaluatable and may be true; the residual map (`:185-186`) drops errored conditions. Witness W6: 34 of 6000 random decisions differ from the Lean reference with current Go, 0 with the fix; the reproducer is `docs/reviews/lean-spec-update/reproducer-partial-evaluation/run.sh`. The spec follows the fixed rule on purpose (F-8, F-9), so the spec rows are not defects. The KEP rule "true > error > unevaluatable > false" (`kep.md:1271`, `:1510-1511`) is the source and has to change with the code.

**GD-2. `union.Authorize` treats a Decision outside {Deny, Allow, NoOpinion} as NoOpinion** (`union.go:91-96`: the switch has no default). `ConditionsAwareDecisionFromParts` (`conditions.go:110-116`) turns the same value into Deny. Witness W1 (run): members `a` returns `Decision(7)`, `b` returns Allow: `Authorize` = Allow, `ConditionsAwareAuthorize` = `Deny(err="a: unknown unconditional decision type: 7")`. Fail-open direction in `Authorize`. Recorded only as FU-13 ("idea"). Fix: add `default:` returning Deny.

**GD-3. `ConditionsMap.Evaluate` with a nil `evaluateConditionFn` panics** (`evaluate.go:104-110` calls it unguarded) for a condition whose own `Evaluate` is unevaluatable; the doc comment (`:100-101`) says "secondarily using evaluateConditionFn, if set". Witness W3 (run): map with one `GenericCondition{ID:"a.io/x"}` in Allow, `Evaluate(ctx, nil, nil)` panics with nil pointer dereference. Fix: nil check returning an error result, or document non-nil.

**GD-4. Union tree width and depth are unbounded** though the KEP says bounded (`kep.md:1476`, `:2620`s, `:4471`). `conditionsunion.go:58-84` has no limit. The KEP's own alpha note (`kep.md:1478`) says not implemented.

**GD-5. The enforcer evaluates with the stored reloadable authorizer, not the issuing chain** (KEP `kep.md:712`, `:3982`; `filters/authorization.go` stores the reloadable authorizer). After a configuration reload the evaluator can differ from the issuer. The spec assumes equality (`HY:EvaluatorIsIssuer`, `Hypotheses.lean:36`). Acknowledged in the KEP.

## KEP text defects

**KD-1. PossibleDecisions "can evaluate to, for some request data"** (`kep.md:526-528`). The Go and Lean value is a syntactic over-approximation (`conditionsmap.go:103-112`): a map with one Allow condition that is false for all data still lists Allow. Say "may evaluate to" or "superset of what it can evaluate to". The KEP calls FailureDecision a "conservative approximation" (`:1063`), so the intent is clear.

**KD-2. Property 4 has no premise on names** (`kep.md:1278-1280`). With a name that is not a DNS-1123 subdomain, `union.New` succeeds (`union.go:56-73`) and `ConditionsAwareAuthorize` fails closed while `Authorize` allows. Witness W2 (run): one member `"Bad_Name"` returning Allow: `Authorize`=Allow, `ConditionsAwareAuthorize`=`NoOpinion(reason="failed closed", err="invalid authorizerName ...")`; with a Deny member the result is Deny. The union section (`kep.md:2604-2607`) documents the run-time rejection; P4 should carry "valid names" as P2 (`:1264`) does.

**KD-3. Silent on `EvaluateConditions` called with a decision the authorizer did not issue or an unconditional one.** Rule 2 (`kep.md:841`, `:3548`) says "does not support conditions: Deny". The union (`union.go:134-136`) and `Guarded.unconditionalFailsClosed` (`Authorizer.lean:156`) return `FailureDecision()` (NoOpinion for an Allow input). Spec and Go agree; the text should say what a conditions-aware authorizer returns.

**KD-4. "this function panics if any condition is nil"** (`kep.md:1042`, copied from the Go comment `conditionsmap.go:137`). Witness W4 (run): `ConditionsAwareDecisionConditionsMap(nil, []Condition{nil}, nil)` returns NoOpinion without panic (fold happens before IDs are read, `:160-162`); with a nil in the Allow list it panics. Also the zero-condition and >128 paths return first.

## Table A: Go to spec

Columns: Go `file:line` [branch] | effect on the decision | Lean declaration | match | class. Lean refs are `file:line` under `Spec/`.

| # | Go | effect | Lean | match | class |
|---|---|---|---|---|---|
| A1 | conditions.go:71-79 | `ConditionsAwareDecisionDeny` builds unconditional Deny | CAD:16-18 `unconditional` | yes (reason, error not modelled) | — |
| A2 | conditions.go:82-88 | `...Allow` | CAD:16-18 | yes | — |
| A3 | conditions.go:91-97 | `...NoOpinion` | CAD:16-18 | yes | — |
| A4 | conditions.go:102-118 [1] :104 | `FromParts` Allow stays Allow | CAD:16-18 | yes | — |
| A5 | same [2] :106 | NoOpinion stays | CAD:16-18 | yes | — |
| A6 | same [3] :108 | Deny stays | CAD:16-18 | yes | — |
| A7 | same [4] :110-116 | out-of-range Decision becomes Deny + error | none (AZ:26 says not modelled) | not modelled | deliberate (FU-13) |
| A8 | conditions.go:121-151, :36, :57, :132 | discriminators; zero value is Deny | CAD:16-22 (variants); zero value none | variants yes, zero value not modelled | gap |
| A9 | conditions.go:143-145 | `ConditionsMap()` | CAD:20 | yes | — |
| A10 | conditions.go:154-156 | `IsUnconditional` | CAD:35 | yes | — |
| A11 | conditions.go:162-173 [1-3] :164,166,168 | `UnconditionalPartsOrError`, unconditional | CAD:75 `foldDown` | yes | — |
| A12 | same [4] :170 | conditional: FailureDecision + error | CAD:75-77 | yes (error not modelled) | — |
| A13 | conditions.go:181-198 [1-3] :183,185,187 | `UnconditionalPartsOrFailClosed`, unconditional | CAD:75 | yes | — |
| A14 | same [4] :189-196 | conditional: FailureDecision, no error | CAD:75-77 | yes | — |
| A15 | conditions.go:204-217 [1] :206 | PossibleDecisions(Allow)={Allow} | CAD:48-49 | yes | — |
| A16 | same [2] :208 | {NoOpinion} | CAD:48-49 | yes | — |
| A17 | same [3] :210 | map: `ConditionsMap.PossibleDecisions` | CAD:50, CM:50 | yes | — |
| A18 | same [4] :212 | union: builder PossibleDecisions | CAD:51-53 | yes (6000 cases) | — |
| A19 | same [5] :214 | default {Deny} | CAD:48-49 | yes | — |
| A20 | conditions.go:224-229 | FailureDecision: Deny iff Deny possible | CAD:70 | yes | — |
| A21 | conditions.go:233-241 [1] :234 | Allow/Deny leaf: true | CAD:59-60 | yes | — |
| A22 | same [2] :237 | NoOpinion/map: false | CAD:59-61 | yes | — |
| A23 | same [3] :240 | union: builder flag | CAD:62-65 (recursion) | yes for builder-built decisions | — |
| A24 | conditions.go:246-254 | `UnionedDecisions` | CAD:22 | yes | — |
| A25 | conditions.go:259-268 | `Reason`, `Error` | none | text only; error decides 500 vs 403, `served` ignores it (HY:25) | n/a |
| A26 | conditions.go:271-321 | `String` | none | presentation | n/a |
| A27 | conditionsmap.go:50-56 [1-2] | ConditionsMap.FailureDecision | CM:54 | yes | — |
| A28 | conditionsmap.go:59 | `Length` | none | no effect | n/a |
| A29 | conditionsmap.go:65-95 | condition iterators, order kept | CM:37-40 | yes | — |
| A30 | conditionsmap.go:103-112 | map PossibleDecisions | CM:50 | yes | — |
| A31 | conditionsmap.go:138-185 [1] :140-146 | `makeFailClosedError`: Deny iff Deny conditions | none | not modelled | deliberate (FOLLOWUPS "Design points": validation not modelled) |
| A32 | same [2] :150-153 | zero conditions: NoOpinion + error | CAD:41 `ofConditionsMap` | yes | — |
| A33 | same [3] :154-156 | >128: fail closed | none | not modelled | deliberate (same) |
| A34 | same [4] :160-162 | no Deny and no Allow: NoOpinion | CAD:41, CM:61 | yes (tested) | — |
| A35 | same [5] :166,169,172 | validation error in a list: fail closed | none | not modelled | deliberate (same) |
| A36 | same [6] :176-184 | `conditionsMap` decision | CAD:20 | yes | — |
| A37 | conditionsmap.go:187-219 [1] :191 | duplicate ID | none | not modelled | deliberate (same) |
| A38 | same [2] :197 | bad ID key | none | not modelled | deliberate (same) |
| A39 | same [3] :202 | condition >10240 bytes | none | not modelled | deliberate (same) |
| A40 | same [4] :207 | bad type key | none | not modelled | deliberate (same) |
| A41 | same [5] :214 | description >1024 bytes | none | not modelled | deliberate (same) |
| A42 | conditionsmap.go:234-247 | `GenericCondition` getters | CM:20-28 | yes | — |
| A43 | conditionsmap.go:249-254 [1] :250 | nil `EvaluateFunc`: unevaluatable | CM:30-34 `selfEvaluate` | yes | — |
| A44 | same [2] :253 | else the function's result | CM:30-34 | yes | — |
| A45 | conditionsunion.go:58-84 [1] :59 | flag set: `Add` is a no-op | CAD:102-107 | yes | — |
| A46 | same [2] :63 | empty name: error | CAD:26-28 | yes | — |
| A47 | same [3] :66 | duplicate name: error | CAD:26-28 | yes | — |
| A48 | same [4] :70 | not DNS-1123: error | none | not modelled (consequence: W2, KD-2) | deliberate (FOLLOWUPS "Design points") |
| A49 | same [5] :75 | flag set when child contains Allow/Deny | CAD:59-65 | yes | — |
| A50 | same [6] :78-83 | append, memoise possible decisions | CAD:55-57 | yes | — |
| A51 | conditionsunion.go:86-90 | `hasConditionalAuthorizerName` | CAD:26-28 | yes | — |
| A52 | conditionsunion.go:98-103 | builder FailureDecision | CAD:70 | yes | — |
| A53 | conditionsunion.go:108-110 | builder ContainsUnconditionalAllowOrDeny | CAD:59-65 | yes | — |
| A54 | conditionsunion.go:116-129 [1-3] :119,121,125 | NoOpinion default, children's union, minus NoOpinion if flag | CAD:48-53 | yes | — |
| A55 | conditionsunion.go:135-185 [1] :138-141 | recorded errors: FromParts(FailureDecision) | CAD:113-116 `buildUnion` | yes except DNS (A48) | — |
| A56 | same [2] :159,163,167 | one possible decision: collapse | CAD:113-118, D:53 `theOnly` | yes (tested) | — |
| A57 | same [3] :171 | unreachable default | none | unreachable | n/a |
| A58 | same [4] :176-184 | union decision | CAD:113-118 | yes | — |
| A59 | conditionsunion.go:187-208 | `collectReasonsAndErrors` | none | text only | n/a |
| A60 | evaluate.go:48-95 | ConditionEvaluationResult, predicates, zero = unevaluatable | D:64-79 | yes | — |
| A61 | evaluate.go:57-61 | `Error(nil)` message | none | text | n/a |
| A62 | evaluate.go:102-112 [1] :106-110 | adapter (bool, err) to result | D:99 `toConditionEvaluationResult` | yes | — |
| A63 | same [2] :106 | nil `evaluateConditionFn`: panic | none | no (W3) | Go defect (GD-3) |
| A64 | same [3] :111 | decision via UnconditionalPartsOrError | CM:69 `evaluate`, EV:157 | yes (2146 cases) | — |
| A65 | evaluate.go:122-130 [1] :125 | own `Evaluate()` first (Evaluate path) | CM:30, EV:75 `effectiveResult` | partly: connected by law `SelfEvaluationAgrees` | deliberate (F-11) |
| A66 | same [2] :126 | fallback to function (partial path) | EV:52, EV:90 | no (W5) | spec defect (SD-1) |
| A67 | evaluate.go:121-192 Deny [1] :138 | true: Deny | EV:33 | yes | — |
| A68 | same Deny [2] :144 | error: Deny (before unevaluatable) | EV:34-35 | yes | — |
| A69 | same Deny [3] :147 | unevaluatable: map(unev denies, noops, allows) | EV:36-38 | yes | — |
| A70 | same NoOp [1] :158 | true: NoOpinion | EV:39 | yes | — |
| A71 | same NoOp [2] :162 | error: NoOpinion | EV:40-41 | yes | — |
| A72 | same NoOp [3] :165 | unevaluatable: map(nil, unev, allows), folds | EV:42-44, CAD:41 | yes | — |
| A73 | same Allow [1] :177 | true: Allow | EV:45 | yes | — |
| A74 | same Allow [2] :182 | error: NoOpinion although another Allow condition is unevaluatable | EV:46-49 | no (Lean returns a residual) | Go defect (GD-1; spec deliberate F-8/F-9) |
| A75 | same Allow [3] :185 | unevaluatable: map(nil,nil,unev), errored dropped | EV:46-48 | no (Lean keeps errored) | Go defect (GD-1) |
| A76 | same default :191 | NoOpinion | EV:49 | yes | — |
| A77 | evaluate.go:197-225 [1] :204 | first true short-circuits, earlier errors dropped | CM:78-80 | yes | — |
| A78 | same [2] :211 | false: continue | CM:69-76 | yes | — |
| A79 | same [3] :213 | unevaluatable collected in order | EV:37,43,47 (`filter`) | yes | — |
| A80 | same [4] :216 | error collected | CM:78-87 | yes | — |
| A81 | same [5] :219 | unknown variant treated as error | none | closed enum | n/a |
| A82 | evaluate.go:235-282 [1] :237 | map leaf | EV:93 | yes except A66/A74/A75 | — |
| A83 | same [2] :252-255 | tail added unevaluated | EV:103, CAD:102-107 | yes | — |
| A84 | same [3] :262-263 | evaluated child added | EV:99-103 | yes | — |
| A85 | same [4] :266-268 | child contains Allow/Deny: stop | EV:99-100 | yes | — |
| A86 | same [5] :271-273 | child conditional: collect tail | EV:103 | yes | — |
| A87 | same [6] :277 | end: ToDecision | EV:94 | yes | — |
| A88 | same [7] :278 | unconditional returned as is | EV:92 | yes | — |
| A89 | interfaces.go:103-124 | `Authorizer` three methods | AZ:45-49 | yes (ctx, reason, error dropped) | — |
| A90 | interfaces.go:128 | `ErrorConditionEvaluationNotSupported` | none | text | n/a |
| A91 | interfaces.go:133-145 [1] :135 | `AuthorizerFunc.Authorize` | none | not modelled | gap |
| A92 | same [2] :139-141 | `ConditionsAwareAuthorize` = FromParts | none | not modelled | gap |
| A93 | same [3] :143-145 | `EvaluateConditions` = Deny | none (nearest: AZ:156 `unconditionalFailsClosed`) | not modelled | gap |
| A94 | interfaces.go:231-255 [1-3] | Decision constants | D:15 | yes | — |
| A95 | same [4] | values outside constants | none | not modelled | deliberate (FU-13) |
| A96 | interfaces.go:262-296 | Condition interface | CM:20-28 | yes | — |
| A97 | interfaces.go:299 | `EvaluateConditionFunc` (bool, error) | D:85 `BooleanOrError` | yes | — |
| A98 | interfaces.go:302 | `MaybeEvaluateConditionFunc` | EV:31 (function parameter) | yes | — |
| A99 | interfaces.go:35-82,159-227,313-375 | Attributes, ConditionsData, CEL, builtin evaluator | AZ:33 `World` | abstract | n/a |
| A100 | rule.go:19-73 | rule resolver structs | none | no decision | n/a |
| A101 | union.go:56-73 [1] :59 | empty name: error | CAD:26 | partly: validity is a premise | deliberate (FOLLOWUPS design points) |
| A102 | same [2] :63 | duplicate: error | CAD:26 | partly | deliberate (same) |
| A103 | same [3] :69-72 | chain + name map | UN:99 | yes | — |
| A104 | same [4] | DNS-1123 and nil authorizer not checked | none | no | deliberate (same; consequence W2) |
| A105 | union.go:76-100 [1] :92-93 | Allow/Deny returned | UN:32-34 | yes (4000) | — |
| A106 | same [2] :94-95 | NoOpinion: next | UN:32-34 | yes | — |
| A107 | same [3] :91-96 | out-of-range: treated as NoOpinion | none | no (W1) | Go defect (GD-2) |
| A108 | same [4] :99 | end: NoOpinion | UN:33 | yes | — |
| A109 | union.go:104-127 [1] :114-115 | Add member decision | UN:68-76 | yes | — |
| A110 | same [2] :118-120 | contains Allow/Deny: ToDecision | UN:72-73, CAD:113 | yes | — |
| A111 | same [3] :126 | end: ToDecision | UN:101 | yes | — |
| A112 | union.go:131-186 [1] :134-136 | non-union: FailureDecision + error | UN:105 | yes | — |
| A113 | same [2] :152,154 | Deny/Allow child | UN:83 | yes | — |
| A114 | same [3] :157 | NoOpinion child: continue | UN:91-95 | yes | — |
| A115 | same [4] :160-161 | map/union child routed by name | UN:84-86 | yes (2290) | — |
| A116 | same [5] :163-165 | clamp to child's possible decisions | AZ:165-169 `guard` | yes | — |
| A117 | same [6] :166-167 | unreachable default | none | unreachable | n/a |
| A118 | same [7] :171-172 | Allow/Deny after switch: return | UN:95 | yes | — |
| A119 | same [8] :173-181 | NoOpinion: continue | UN:95 | yes | — |
| A120 | same [9] :185 | end: NoOpinion | UN:93 | yes | — |
| A121 | union.go:188-194 [1] :190-191 | name missing: child's FailureDecision | UN:87 | yes | — |
| A122 | same [2] :193 | route | UN:26-29, 86 | yes | — |
| A123 | union.go:200-231 | rule resolvers | none | no decision | n/a |
| A124 | filters/authorization.go:190-199 (context) | unconditional Allow: serve | EN:19-22 `served` | yes | — |
| A125 | filters/authorization.go:202-209 (context) | Allow possible: serve | EN:20-22 | yes | — |
| A126 | filters/authorization.go:211-218 (context) | else 500/403: not served | EN:20 | yes (status in HY:25) | — |
| A127 | conditionsenforcer.go:92-96 (context) | Deny/NoOpinion/Allow impossible: 500 | EN:20 | yes | — |
| A128 | conditionsenforcer.go:99-100 (context) | unconditional Allow: admit | EN:21 | yes | — |
| A129 | conditionsenforcer.go:112,145-153 (context) | evaluation clamped, impossible becomes Deny | AZ:161-169 (doc: same for `served`) | yes | — |
| A130 | conditionsenforcer.go:115-139 (context) | Allow admits even with error; else 500 or 403 | EN:22 | yes | — |
| A131 | conditionsenforcer.go (context) evaluator = stored reloadable authorizer | evaluator may differ from issuer | HY:36 `EvaluatorIsIssuer` | spec assumes equal | deliberate (Hypotheses; GD-5) |

## Table B: KEP to spec

Columns: KEP claim (≤25 words) | Lean | match | Go does it? | class.

| # | KEP | Lean | match | Go | class |
|---|---|---|---|---|---|
| B1 | kep.md:510-511 "The zero value is `Deny`." | none | no | yes, conditions.go:36,57 | gap |
| B2 | kep.md:509-510 "five variants: Allow, Deny, NoOpinion, ConditionsMap and Union" | CAD:16-22 | yes | yes, conditions.go:33-47 | — |
| B3 | kep.md:1316 "There is no effect field and no effect enum: a condition's effect is the list it is placed in." | CM:37-40 | yes | yes, conditionsmap.go:355-364 | — |
| B4 | kep.md:515 "at most 128 conditions in total and IDs unique across all three lists" | none | no | yes, conditionsmap.go:154,166-172 | deliberate (FOLLOWUPS design points) |
| B5 | kep.md:516 "evaluated with precedence Deny > NoOpinion > Allow" | CM:69 | yes | yes, evaluate.go:134-191 | — |
| B6 | kep.md:520 "folded to NoOpinion on construction" (NoOpinion-only map) | CAD:41 | yes | yes, conditionsmap.go:160-162 | — |
| B7 | kep.md:523 "DNS-1123 subdomain, unique within that union" | CAD:26 | partly (no DNS) | yes, conditionsunion.go:63-72 | deliberate (FOLLOWUPS) |
| B8 | kep.md:524-526 union "in order, the first Allow or Deny wins, and NoOpinion continues" | UN:91 | yes | yes, union.go:144-185 | — |
| B9 | kep.md:526-528 PossibleDecisions "that a decision can evaluate to, for some request data" | CM:50, CAD:48, CM:101 (upper bound only) | partly | Go over-approximates, conditionsmap.go:103-112 | KEP text defect (KD-1) |
| B10 | kep.md:529-531 unconditional "exactly when PossibleDecisions is a singleton" (built decisions) | none (only CAD:133,140) | no | yes by construction | gap |
| B11 | kep.md:534 FailureDecision "Deny if Deny is in PossibleDecisions, otherwise NoOpinion" | CAD:70 | yes | yes, conditions.go:224-229 | — |
| B12 | kep.md:535-540 evaluation result "true, false, an error, or unevaluatable" | D:64 | yes | yes, evaluate.go:48-95 | — |
| B13 | kep.md:550 conditions-aware only: "must not return a conditional decision to any other caller; it folds the decision to its FailureDecision" | AZ:94-96, AZ:116 | partly: `Sound` allows Deny where FailureDecision is NoOpinion; `Lawful` exact | yes for union (union.go:92-95) | deliberate (F-12) |
| B14 | kep.md:564 "Only an Allow result admits the request." | EN:19 | yes | yes, conditionsenforcer.go:115-121 | — |
| B15 | kep.md:563 enforcer "evaluates it by calling the root authorizer's EvaluateConditions" | HY:36 | spec assumes issuer = evaluator | no after reload (kep.md:712) | Go defect (GD-5) |
| B16 | kep.md:726 "The final decision must always be the same in this two-phase model as in a one-phase model" | EN:34, EN:48 | yes (for Lawful) | authorizer-dependent | — |
| B17 | kep.md:838-841 rule 1: non-aware authorizer MUST implement CAA as FromParts | none | no | yes, interfaces.go:139-141 | gap |
| B18 | kep.md:841 rule 2: no conditions support "MUST fail closed in EvaluateConditions and return Deny" | AZ:156 | partly | yes, interfaces.go:143-145; union returns FailureDecision for unconditional input (union.go:134) | KEP text defect (KD-3) |
| B19 | kep.md:842-843 rule 3 "A caller calls only one of Authorize or ConditionsAwareAuthorize" | none | not observable (pure) | n/a | n/a |
| B20 | kep.md:845 rule 4 "only the given decision and data may influence the outcome" | HY:31 | yes (hypothesis) | not checkable | deliberate (Hypotheses) |
| B21 | kep.md:851 rule 5 "MUST forward all three methods" | UN:99-106 | yes (union) | yes, union.go:76,104,131 | — |
| B22 | kep.md:1085 "Authorize method must never return Allow for a request it would only conditionally allow" | AZ:94-96 | yes | yes for union; GD-2 for out-of-range members | — |
| B23 | kep.md:1257 P1 "A conditional decision never becomes Allow for a consumer that did not request conditions" | EN:58 | yes | yes | — |
| B24 | kep.md:1260 P1 "a conditions-unaware authorizer's EvaluateConditions fails closed (P-10, P-11, P-49)" | AZ:156 | partly | yes, interfaces.go:143-145 | gap |
| B25 | kep.md:1262-1263 P2 "Evaluating a decision with any total evaluator yields one of its PossibleDecisions() (P-18, P-37)" | CM:101, UN:113 | partly: maps, union clamp; no statement for every decision tree | yes (tested) | gap |
| B26 | kep.md:1264 P2 "Partial evaluation never adds a possible outcome (P-25)" | none at decision level | no | yes (0/6000) | gap |
| B27 | kep.md:1264-1265 P2 "holds for unions whose names are well-formed (non-empty, unique, DNS-1123)" | CAD:26 | partly | yes | deliberate (FOLLOWUPS) |
| B28 | kep.md:1265-1267 P2 "union authorizer's EvaluateConditions clamps each sub-authorizer's answer ... never fails open (P-44)" | UN:113 | yes | yes, union.go:163-165 | — |
| B29 | kep.md:1268-1269 P2 "needs every conditional child to be well-formed, i.e. to have at least two possible outcomes" | CAD:97 `good` | yes (Lean premise weaker) | n/a | — |
| B30 | kep.md:1270-1272 P3 "within one effect, true > error > unevaluatable > false, and the first true condition short-circuits" | CM:69, EV:31-49 | no for the Allow effect | yes, evaluate.go:182-188 | Go defect (GD-1) |
| B31 | kep.md:1272-1274 P3 "an error in the deny phase yields Deny with the error, ... noOpinion or allow phase NoOpinion" | CM:69, CM:78 | yes | yes, evaluate.go:144,162,182 | — |
| B32 | kep.md:1278-1280 P4 "For a union whose leaves are all unconditional, ConditionsAwareAuthorize returns the same decision as the legacy Authorize" | AZ:116 (valid names) | yes for valid names | no for non-DNS names (W2) and out-of-range decisions (W1) | KEP text defect (KD-2) |
| B33 | kep.md:1297-1303 confluence of partial and full evaluation "holds only when the partial evaluator returns no errors" | EV:114, AZ:206 (no error premise) | no: Lean states it unconditionally (fixed rule) | no (GD-1) | Go defect (GD-1) |
| B34 | kep.md:1305-1307 "partial evaluation with a total evaluator equals full evaluation (P-28) only for unions with well-formed names" | EV:157 (maps), AZ:206 | partly | yes (tested) | gap |
| B35 | kep.md:1439 constructor "Zero conditions: NoOpinion with an error." | CAD:41 | yes | yes, conditionsmap.go:150-153 | — |
| B36 | kep.md:1440 "More than 128 conditions in total: fails closed" | none | no | yes, :154-156 | deliberate (FOLLOWUPS) |
| B37 | kep.md:1441-1444 "Only NoOpinion conditions: folds to an unconditional NoOpinion without an error" | CAD:41 | yes | yes, :160-162 | — |
| B38 | kep.md:1445-1448 "A duplicate ID ..., an invalid ID or type, or an oversized condition or description: fails closed to Deny if the map has any Deny condition" | none | no | yes, :166-172,187-219 | deliberate (FOLLOWUPS) |
| B39 | kep.md:1476 "A union tree is bounded in width and depth." | none | no | no limit, conditionsunion.go:58-84 | Go defect (GD-4) |
| B40 | kep.md:1490-1492 step 2 "the first true condition short-circuits; the remaining conditions of that effect are not evaluated" | none | not observable | yes, evaluate.go:204-206 | n/a |
| B41 | kep.md:1503 table: Deny any true: Deny, no error | EV:33 | yes | yes, :138-140 | — |
| B42 | kep.md:1504 Deny none true, any error: Deny + errors | EV:34 | yes | yes, :144-145 | — |
| B43 | kep.md:1505-1506 Deny none true/error, any unevaluatable: map of unevaluatable Deny + all NoOpinion and Allow | EV:36-38 | yes | yes, :147-148 | — |
| B44 | kep.md:1507 NoOpinion any true: NoOpinion | EV:39 | yes | yes, :158-159 | — |
| B45 | kep.md:1508 NoOpinion none true, any error: NoOpinion + errors | EV:40 | yes | yes, :162-163 | — |
| B46 | kep.md:1509 NoOpinion unevaluatable: map of unevaluatable NoOpinion + all Allow, folds | EV:42-44 | yes | yes, :165-168 | — |
| B47 | kep.md:1510 Allow any true: Allow | EV:45 | yes | yes, :177-180 | — |
| B48 | kep.md:1511 Allow none true, any error: NoOpinion + errors | EV:46-49 | no (residual when unevaluatable remain) | yes, :182-183 | Go defect (GD-1) |
| B49 | kep.md:1512 Allow none true/error, any unevaluatable: map of unevaluatable Allow | EV:46-48 | no (keeps errored) | yes, :185-186 | Go defect (GD-1) |
| B50 | kep.md:1513 all false: NoOpinion "no conditions matched" | EV:49 | yes | yes, :191 | — |
| B51 | kep.md:1516 "Errors from conditions evaluated before the first true condition are dropped" | CM:78-87 | yes | yes, :204-206 | — |
| B52 | kep.md:1554 "A NoOpinion is skipped (even if it carries an error) and the next authorizer is consulted" | UN:91-95 | yes | yes, union.go:94,173-181 | — |
| B53 | kep.md:1556-1558 chain "NoOpinion,…,Allow still returns a concrete Allow; ...Deny returns Deny" | CAD:140 | yes | yes (tested) | — |
| B54 | kep.md:1562-1564 "stops at the first answer that contains an unconditional Allow or Deny leaf; later authorizers are not called" | UN:68-76 | yes (not calling unobservable) | yes, union.go:117-120 | — |
| B55 | kep.md:1565-1571 "If exactly one outcome is possible, the union folds into that unconditional decision" | CAD:113-118 | yes | yes, conditionsunion.go:144-174 | — |
| B56 | kep.md:1572-1574 union PossibleDecisions "union of its leaves' possible outcomes, without NoOpinion once a leaf is an unconditional Allow or Deny" | CAD:48-53 | yes | yes, :116-129 | — |
| B57 | kep.md:1575 "An empty, duplicate or invalid sub-authorizer name fails closed to the union's FailureDecision()" | CAD:113-116 | partly (no DNS) | yes, :138-141 | deliberate (FOLLOWUPS) |
| B58 | kep.md:1591-1597 evaluation: Allow/Deny leaf as is; NoOpinion continues; map or union routed by name | UN:81-95 | yes | yes, union.go:152-161 | — |
| B59 | kep.md:1597-1599 "If that decision is not in the leaf's PossibleDecisions(), the union replaces it with the leaf's FailureDecision" | AZ:165, UN:86 | yes | yes, union.go:163-165 | — |
| B60 | kep.md:1600-1603 "the two-phase result equals what a single-phase chain would have returned" | UN:171, EN:48 | yes (Lawful members) | yes (tested) | — |
| B61 | kep.md:1632-1640 filter lets request proceed on unconditional Allow or conditional decision whose PossibleDecisions include Allow | EN:19-22 | yes | yes, filters/authorization.go:190,202 | — |
| B62 | kep.md:1640 "Otherwise it answers 500 if the decision carries an error, and 403 if not." | HY:25 | status not modelled; "not served" is | yes | deliberate (Hypotheses) |
| B63 | kep.md:1731 enforcer "none in the context: returns an error" | none | no | yes, conditionsenforcer.go:75-80 | deliberate (Hypotheses) |
| B64 | kep.md:1732-1733 enforcer "Allow: admits" | EN:21 | yes | yes, :99-100 | — |
| B65 | kep.md:1733-1734 "Deny, NoOpinion, or a conditional decision that cannot become Allow: HTTP 500" | EN:20 | yes | yes, :92-96 | — |
| B66 | kep.md:1736 "The evaluated decision is guarded to the stored decision's PossibleDecisions()" | AZ:165 | yes | yes, :145-153 | — |
| B67 | kep.md:3560-3563 "Only ever produce a conditional response if producing an unconditional response is not possible" | none | no | authorizer-specific | gap |
| B68 | kep.md:3575-3579 "normalises only two cases itself" (NoOpinion-only map; singleton union) | CAD:41, CAD:113 | yes | yes | — |
| B69 | kep.md:3579 "can only return allowConditions if there is a path for the request to become authorized" | none | no | authorizer-specific | gap |
| B70 | kep.md:3617 "An authorizer only ever evaluates its own conditions. The union routes each sub-decision by authorizerName" | UN:26,81 | yes | yes, union.go:188-194 | — |
| B71 | kep.md:3620 "An authorizer must be able to evaluate any condition it authored" | AZ:87 (premise in AZ:256,285, not in `Sound`) | partly | authorizer-specific | gap |
| B72 | kep.md:1052 builder "Add is a no-op if ContainsUnconditionalAllowOrDeny() is true" | CAD:102 | yes | yes, :59 | — |
| B73 | kep.md:1042 "this function panics if any condition is nil" | none | no | no (W4) | KEP text defect (KD-4) |
| B74 | kep.md:1209-1210 partial evaluation "primarily using any conditions' own Evaluate() function, and secondarily ... evaluateConditionFn, if set" | EV:52, EV:90 | no | yes, evaluate.go:122-130 | spec defect (SD-1) |
| B75 | kep.md:1210-1212 "If evaluateConditionFn is non-nil and never returns unevaluatable, the returned decision is guaranteed to be Allow/Deny/NoOpinion" | EV:157 (maps) | partly | yes (tested) | gap |
| B76 | kep.md:1237 ConditionsMap.Evaluate "secondarily using evaluateConditionFn, if set" (Go doc, evaluate.go:100) | none | no | no: nil panics (W3) | Go defect (GD-3) |
| B77 | kep.md (Glossary) condition with `EvaluateFunc` nil: Evaluate returns unevaluatable | CM:30 | yes | yes, conditionsmap.go:250 | — |
| B78 | kep.md (Technical Requirements) "Capabilities and decision logic must be exactly the same for in-tree and out-of-tree authorizers" | UN:121-135 (members abstract) | yes | out of scope for webhook | — |
| B79 | kep.md:1085-1090 Authorize on unrequested conditional decision returns FailureDecision "together with an error" (webhook) | AZ:94 | out of scope (webhook) | not in scope files | — |

## Table C: spec to Go and KEP

Every definition or statement under `Spec/`. "spec only" says why it exists.

| Lean declaration | Go | KEP |
|---|---|---|
| D:15 `Decision` | interfaces.go:231-242 | kep.md:802-815 |
| D:19 `Decision.rank` | spec only: orders permissiveness for `authorizeNotMorePermissive` | none |
| D:25 `firstNonNoOpinion` | union.go:91-96, 152-182 | kep.md:1554, 2610 |
| D:29-50 `DecisionSet`, `has`, `singleton`, `union`, `empty` | `sets.Set[Decision]` (conditions.go:204) | kep.md:526 |
| D:53 `DecisionSet.theOnly` | conditionsunion.go:144-145 `Len()==1` | kep.md:1565 |
| D:64-77 `ConditionEvaluationResult`, `isTrue/isError/isUnevaluatable` | evaluate.go:48-95 | kep.md:535-540 |
| D:85-99 `BooleanOrError`, `isTrue`, `isError`, `toConditionEvaluationResult` | interfaces.go:299, evaluate.go:106-110 | kep.md:1189 |
| CM:20 `Condition` | interfaces.go:262-296, conditionsmap.go:234-254 | kep.md:1311-1330 |
| CM:30 `Condition.selfEvaluate` | conditionsmap.go:249-254 | kep.md:1335-1340 |
| CM:37 `ConditionsMap` | conditionsmap.go:355-364 | kep.md:1355 |
| CM:45 `ConditionsMap.all` | spec only: evaluation order Deny, NoOpinion, Allow (evaluate.go:134-188) | none |
| CM:50 `possibleDecisions` | conditionsmap.go:103-112 | kep.md:526 |
| CM:54 `failureDecision` | conditionsmap.go:50-56 | kep.md:534 |
| CM:61 `wellFormed` | invariant comment conditionsmap.go:36 | kep.md:1358 |
| CM:69 `evaluate` | evaluate.go:102-112, 121-192 | kep.md:516, 1503-1513 |
| CM:78 `evaluateErrorCount` | spec only: counts the errors Go aggregates (evaluate.go:144,162,182) | kep.md:1516 |
| CM:91 `Refines` | spec only: "only removes already-decided parts" | kep.md:706 |
| CM:101 `EvaluateMemPossibleDecisions` | tested (2146 maps) | kep.md:1262 (P-18) |
| CM:108 `RefinesRefl` | spec only: sanity | none |
| CAD:16 `ConditionsAwareDecision` | conditions.go:60-68 | kep.md:509 |
| CAD:26 `namesAreValid` | conditionsunion.go:63-68, union.go:59-66 (no DNS-1123, :70) | kep.md:523, 1575 |
| CAD:35 `isUnconditional` | conditions.go:154 | kep.md:529 |
| CAD:41 `ofConditionsMap` | conditionsmap.go:150-162 | kep.md:1439-1444 |
| CAD:48-57 `possibleDecisions`, `childrenPossibleDecisions` | conditions.go:204, conditionsunion.go:116 | kep.md:526, 1572 |
| CAD:59-65 `containsUnconditionalAllowOrDeny` | conditions.go:233, conditionsunion.go:108 | kep.md:1562 |
| CAD:70 `failureDecision` | conditions.go:224 | kep.md:534 |
| CAD:75 `foldDown` | conditions.go:162, 181 | kep.md:550, 1257 |
| CAD:85-91 `wellFormed`, `childrenWellFormed` | spec only: shape the constructors guarantee | kep.md:1268 |
| CAD:97 `good` | spec only: `failureDecision` is possible; used for the clamp argument | kep.md:1268 (P-44 premise) |
| CAD:102 `addUntilUnconditionalAllowOrDeny` | conditionsunion.go:59 | kep.md:1052, 1562 |
| CAD:113 `buildUnion` | conditionsunion.go:135-185 | kep.md:1565-1575 |
| CAD:121 `FailureDecisionNeAllow` | conditions.go:224 | kep.md:1257 |
| CAD:126 `PossibleDecisionsOfContainsUnconditionalAllowOrDeny` | conditionsunion.go:125 | kep.md:1572 |
| CAD:133 `GoodBuildUnion` | spec only | kep.md:1268 |
| CAD:140 `FoldDownBuildUnion` | conditions.go:181-198 on a built union | kep.md:1556, 1257 |
| EV:31 `partiallyEvaluateWithErrorCount` | evaluate.go:121-192 (Allow phase differs: GD-1) | kep.md:1503-1513 |
| EV:52 `ConditionsMap.partiallyEvaluate` | evaluate.go:121-192 | kep.md:1209 |
| EV:58 `errorCountAfterPartialEvaluation` | spec only: states GO-2 | none |
| EV:68 `AgreesOn` | spec only | kep.md:1297-1303 |
| EV:75 `effectiveResult` | evaluate.go:122-130 (Evaluate path only) | kep.md:1209 |
| EV:90-103 `ConditionsAwareDecision.partiallyEvaluate`, `partiallyEvaluateChildren` | evaluate.go:235-282 (misses own-Evaluate-first: SD-1) | kep.md:1209 |
| EV:114 `PartiallyEvaluateRefines` | spec only (fixed rule; Go fails: GD-1) | kep.md:706, 1297 |
| EV:126 `PartiallyEvaluateDecidesEarly` | evaluate.go:144,162 | kep.md:1504, 1508 |
| EV:145 `PartiallyEvaluateDoesNotPreserveErrorCount` | spec only (GO-2) | none |
| EV:157 `PartiallyEvaluateBooleanOrError` | evaluate.go:102-112 | kep.md:1210 |
| AZ:33 `World` | spec only: abstract Attributes, ConditionsData, Consistent | kep.md:556 ("data unknown at authorization time") |
| AZ:45 `Authorizer` | interfaces.go:103-124 | kep.md:790-815 |
| AZ:53 `Refinements` | spec only | none |
| AZ:61 `AgreesWithInterpretation` | spec only | kep.md:3620 |
| AZ:72 `SelfEvaluationAgrees` | spec only (F-11) | kep.md:1335 |
| AZ:78 `Sound` and clauses AZ:81 `issuedGood`, 83 `issued`, 85 `refinementsGood`, 87 `interpretationNone`, 91 `selfEvaluationAgrees`, 94 `authorizeNotMorePermissive`, 98 `allowSoundUnconditional`, 101 `allowSoundEvaluate`, 105 `denyFaithful` | spec only (contract); 94 ~ kep.md:550, 1085; 105 ~ kep.md:1257 | see rows B13, B22, B23 |
| AZ:111 `Lawful` and clauses 114, 116, 119, 122, 125 | spec only (contract); 116 ~ kep.md:550; 125 ~ kep.md:726 | B16 |
| AZ:131 `LawfulOfEmptyConsistent` | spec only: vacuity guard | none |
| AZ:145 `LawfulOfIssuedOnly` | spec only | none |
| AZ:153 `Guarded` (154, 156, 158) | union.go:134-136, 163-165; conditionsenforcer.go:145-153 | kep.md:1736, 1597 |
| AZ:165 `guard` | union.go:163-165, conditionsenforcer.go:145-153 | kep.md:1597, 1736 |
| AZ:172-189 `GuardGuarded`, `GuardInert`, `GuardSound`, `GuardLawful` | spec only | kep.md:1265 |
| AZ:196 `PartialEvaluationSafe` | spec only | kep.md:1297 |
| AZ:206 `PartialEvaluationExact` | spec only | kep.md:1297-1307 |
| AZ:221 `PartialEvaluationAllowSound` | spec only | none |
| AZ:239 `plainRefinements`, 256 `LawfulOfPlain`, 276 `ConditionsMapMeansFold`, 285 `PlainPartialEvaluationSafe` | spec only: recipe for authorizers with own conditions | kep.md:3620 |
| AZ:297 `EffectiveResultIsInterpretation` | evaluate.go:122-130 | kep.md:1209 |
| UN:21 `NamedAuthorizer` | union.go:50-53 | kep.md:851 |
| UN:26 `findAuthorizer` | union.go:189-190 | kep.md:3617 |
| UN:32 `unionAuthorize` | union.go:76-100 | kep.md:1554 |
| UN:39, 49, 60 `FirstNonNoOpinion*`, `FailClosedToNoOpinionIsFailOpen` | spec only (lemmas on `firstNonNoOpinion`) | kep.md:1267 |
| UN:68 `unionConditionsAwareAuthorize` | union.go:104-127 | kep.md:1562 |
| UN:81 `evaluateChild`, 91 `unionEvaluateConditions` | union.go:131-194 | kep.md:1591-1600 |
| UN:99 `union` | union.go:56-73 | kep.md:2574 |
| UN:113 `UnionEvaluateConditionsClamped` | union.go:163-165 | kep.md:1265 (P-44) |
| UN:121-142 `UnionMember`, `namedAuthorizer`, `unionOfMembers`, `unionFull`, `unionDomain` | spec only: reference objects for union theorems | kep.md:726 |
| UN:148-159 `childrenRefine`, `unionRefinements` | spec only | kep.md:706 |
| UN:163-193 `UnionSound`, `UnionLawful`, `UnionPartialEvaluationSafe`, `UnionOfPlainPartialEvaluationSafe` | spec only | kep.md:1600 |
| EN:19 `served` | filters/authorization.go:190-209, conditionsenforcer.go:92-139 | kep.md:564, 1632, 1731-1740 |
| EN:26-48 `EnforcementForward`, `EnforcementExact`, `UnionEnforcement*` | spec only | kep.md:726, 1600 |
| EN:58 `UnawareFailClosed`, 65 `UnawareAllowIsFull` | union.go:76-100 | kep.md:1257 |
| HY:19 `ConsistencyEstablished` | spec only (request corpus) | none |
| HY:25 `StatusAgreement` | filters/authorization.go:211-218, conditionsenforcer.go:124-139 | kep.md:1640, 1738 |
| HY:31 `EvaluateConditionsSnapshotIndependent` | interfaces.go:116-122 comment | kep.md:844 |
| HY:36 `EvaluatorIsIssuer` | filters/authorization.go (stores authorizer) | kep.md:712 |
| HY:42 `CommittedIsValidated` | spec only | none |
| HY:47 `FailClosedIsDeny`, 54 `FailClosedIsDenyOfSound` | spec only | kep.md:1267 |

## Skipped KEP headings (out of scope)

Release Signoff Checklist; Abstract; Example Use Cases; Goals / Non-goals; Background and Major Considered Alternatives (all subsections except "What is partial evaluation?"); Why propagate the conditions with the request; Changes to `(Self)SubjectAccessReview`; Supporting webhooks through `AuthorizationConditionsReview`; Reason format; Worked example; Built-in CEL conditions evaluator; Feature availability and version skew (all subsections); Other enforcement points (Connectible resources, update/patch to create, Constrained Impersonation, Node authorizer, ValidatingAdmissionPolicies, deletecollection, list of `Authorize` calls); Risks and Mitigations; Test Plan; Graduation Criteria; Version Skew Strategy; Production Readiness Review (all); Alternatives Considered; Drawbacks; Appendices A and B. Properties item 5 (gate off) and the HTTP status / audit / reason text claims were skipped as outside decisions. The webhook authorizer, CEL, `rule.go` rule resolvers, `unionAuthzRulesHandler`, `String`, reasons and errors were not compared.

Not checked: DNS-1123 behaviour in Lean (not modelled), the proofs under `Proofs/` (statements only), and `Examples/`.
