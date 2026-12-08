# Lean mutation checks, round 3

Commit 445550c (`3-lean-cedar`), Lean v4.36.0, scratch worktree, one hunk each, `git checkout -- .` after each, runner `/tmp/mut3/run.py` (logs `/tmp/mut3/<id>.{P,E}.log`). Each mutant got two independent builds.
P = `lake build CedarK8s.Proofs.Audit` (failing declarations are in upstream modules, so Audit itself is not reached); E = `lake build CedarK8s.Examples.EndToEnd` (imports only `CedarK8s.Spec`; first failing item).
"E: ... `exact`/`refine`/`rcases`/`· exact`/`consistent a d ...`" entries are errors in the **proof** blocks of EndToEnd.lean (lines 113-176), not in a `#guard`: those mutants change a definition's shape (Domain, SameResidualPolicy, CodecRoundTrip, Consistent), which the file's own lemmas pin. Only "#guard" rows are evaluated-behaviour kills.
Unavailable MCP server: chorus:chorus (not used).

M1..M28 as specified; O1..O35 are my own, 32 real (O14 and O18 are no-op controls that must survive; O29 was dropped).

| id | change | P: failing declarations | E: first failure |
|---|---|---|---|
| M1 | fullDecision: forbid fires only if isTrue | full_eq_fullOfResiduals, fullDecision_le_isAuthorized, fullDecision_eq_isAuthorized_of_no_erroring_forbid | E.lean:298 `#guard fullOn ⟨"default", 2, true⟩ = .deny` |
| M2 | conditionsMapOfResiduals: denyConditions := [] | deny_any_iff | E.lean:218 `#guard shape (issued (unknownObject "default")) =` |
| M3 | staticResult: hasError gives .false | staticResult_agrees | E.lean:227 `#guard shape (issued (knownObject "default" 2 true)) = "Deny"` |
| M4 | conditionOutcome: undecodable gives .false | conditionOutcome_conditionOf, staticConditionResult_agreesOn | E.lean:270 `#guard conditionOutcome (configuration) ⟨"default", 0, true⟩ (conditionOf (configuration) unencodable) = .erro` |
| M5 | evaluateConditions: map evaluated with denyConditions emptied | cedarAuthorizer_sound, cedarAuthorizer_lawful, cedarAuthorizer_guarded | E.lean:281 `#guard evaluated (unknownObject "default") ⟨"default", 1, true⟩ = .deny` |
| M6 | conditionsAwareAuthorize: partial-eval failure gives .unconditional .noOpinion | issued_faithful | E.lean:243 `#guard shape (conditionsAwareAuthorize (configurationWith policiesWithIllTyped 128) (knownObject "default" 0 t` |
| M7 | limitConditions returns x | limitConditions_good, issued_faithful | E.lean:235 `#guard shape (issued (unknownObject "default") 2) = "Deny"` |
| M8 | limitConditions clamps to .unconditional .allow | issued_faithful | E.lean:235 `#guard shape (issued (unknownObject "default") 2) = "Deny"` |
| M9 | fullDecision: erroring permit counts as satisfied | fullDecision_le_isAuthorized, fullDecision_eq_isAuthorized_of_no_erroring_forbid, full_eq_fullOfResiduals | E.lean:300 `#guard fullOn ⟨"default", -1, false⟩ = .noOpinion` |
| M10 | Domain := True | issued_exact | E.lean:172 `refine ⟨residualPolicies, hresiduals, fun r hr hfalse => ?_, h.2⟩` |
| M11 | staticResult: open residual gives .true | staticResult_agrees | E.lean:218 `#guard shape (issued (unknownObject "default")) =` |
| M12 | interpretation always none | interpretation_of_issued_map | **survives** |
| M13 | map drops forbid residual that is exactly error | deny_any_iff, allow_any_iff | E.lean:227 `#guard shape (issued (knownObject "default" 2 true)) = "Deny"` |
| M14 | evaluateConditions: non-map decision gives .allow | cedarAuthorizer_guarded | E.lean:289 `#guard evaluateConditions (configuration) (.unconditional .allow) ⟨"default", 0, true⟩ = .noOpinion` |
| M15 | limit comparison < instead of ≤ | limitConditions_ne_union, issued_faithful, issued_exact | E.lean:233 `#guard shape (issued (unknownObject "default") 3) =` |
| M16 | staticConditionResult: undecodable gives .unevaluatable | staticConditionResult_conditionOf, staticConditionResult_agreesOn | E.lean:271 `#guard staticConditionResult (configuration) (conditionOf (configuration) unencodable) = .error` |
| M17 | decodeCondition ignores condition type | decodeCondition_conditionOf_none | E.lean:275 `#guard issuedConditions.all (fun c =>` |
| M18 | over limit: always .unconditional .deny | issued_faithful | E.lean:239 `#guard shape (conditionsAwareAuthorize (configurationWith permitPolicies 1) (unknownObject "default")) = "NoOp` |
| M19 | conditionOf: evaluate := some (fun _ => .true) | conditionOf_carries_policy | E.lean:261 `#guard issuedConditions.all (fun c => c.type == residualPolicyType && c.evaluate.isNone && c.condition != "")` |
| M20 | residualPolicyType := "x" | **survives** | E.lean:249 `#guard residualPolicyType = "kubernetes.cedarpolicy.com/residual-policy"` |
| M21 | conditionOf: unencodable carries condition := "junk" | conditionOf_carries_policy | E.lean:267 `#guard (conditionOf (configuration) unencodable).condition = ""` |
| M22 | cedarUnionMember: authorizerName := name ++ "x" | cedarUnionMember_is | **survives** |
| M23 | SameResidualPolicy: drop hasError conjunct | sameResidualPolicy_refl, staticResult_of_same, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| M24 | SameResidualPolicy: evaluation-outcome conjunct := True | sameResidualPolicy_refl, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| M25 | SameResidualPolicy: drop satisfied conjunct | sameResidualPolicy_refl, staticResult_of_same, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| M26 | CodecRoundTrip := True | decodeCondition_conditionOf_some | E.lean:113 `intro r text h` |
| M27 | conditionsMapOfResiduals keeps false residuals | deny_any_iff, allow_any_iff | E.lean:245 `#guard (conditionsMapOfResiduals (configuration) (residualsOf policies (knownObject "default" 0 false))).all.l` |
| M28 | staticResult: satisfied gives .unevaluatable | staticResult_agrees | E.lean:221 `#guard shape (issued (unknownObject "kube-system")) = "Deny"` |
| O1 | allowConditions list reversed | allow_any_iff | E.lean:218 `#guard shape (issued (unknownObject "default")) =` |
| O2 | unencodableResidualPolicyType := "y" | **survives** | E.lean:250 `#guard unencodableResidualPolicyType = "kubernetes.cedarpolicy.com/unencodable-residual-policy"` |
| O3 | cedarWorld.Consistent := True | full_eq_fullOfResiduals | E.lean:153 `consistent a d = true ↔ (cedarWorld (configuration conditionLimit)).Consistent a d := by` |
| O4 | partiallyEvaluated := conditionsAwareAuthorize (no re-evaluation) | cedar_partialEvaluation_exact, cedar_partialEvaluation_allowSound | **survives** |
| O5 | Domain: drop limit conjunct | issued_exact | E.lean:172 `refine ⟨residualPolicies, hresiduals, fun r hr hfalse => ?_, h.2⟩` |
| O6 | limitConditions counts denyConditions only | limitConditions_ne_union, issued_faithful, issued_exact | E.lean:235 `#guard shape (issued (unknownObject "default") 2) = "Deny"` |
| O7 | staticResult: test isFalse before satisfied | staticResult_agrees | **survives** |
| O8 | allow filter: effect != .forbid instead of == .permit | allow_any_iff | **survives** |
| O9 | decodeCondition also accepts the unencodable type | decodeCondition_conditionOf_none | **survives** |
| O10 | issueFromResiduals: limit before partial evaluation (Domain counts the first map) | conditionsAwareAuthorize_good, conditionsAwareAuthorize_ne_union, issued_faithful, issued_exact | **survives** |
| O11 | Adapter.evaluationOutcome: non-bool ok value gives .error | hasError_iff_isError | **survives** |
| O12 | conditionOf: description := "" (encodable) | conditionOf_carries_policy | E.lean:218 `#guard shape (issued (unknownObject "default")) =` |
| O13 | conditionOf: description := "" (unencodable) | conditionOf_carries_policy | **survives** |
| O14 | CONTROL: no-op edit | **survives** | **survives** |
| O15 | cedarUnionMember: full := fun _ _ => .noOpinion | cedarUnionMember_is, cedar_union_sound, cedar_union_lawful | **survives** |
| O16 | full: policies reversed | full_eq_fullOfResiduals | **survives** |
| O17 | Domain: encodable-or-satisfied | issued_exact | E.lean:176 `· exact Or.inr henc` |
| O18 | CONTROL: no-op edit | **survives** | **survives** |
| O19 | Domain: drop the hasError disjunct (smaller Domain) | issued_exact | E.lean:175 `· exact Or.inl he` |
| O20 | Domain: limit < instead of ≤ | issued_exact | E.lean:172 `refine ⟨residualPolicies, hresiduals, fun r hr hfalse => ?_, h.2⟩` |
| O21 | partiallyEvaluated uses fun _ => .unevaluatable | cedar_partialEvaluation_exact, cedar_partialEvaluation_allowSound | **survives** |
| O22 | authorize := failureDecision instead of foldDown | cedarAuthorizer_sound, cedarAuthorizer_lawful | **survives** |
| O23 | interpretation always some | cedarAuthorizer_sound | **survives** |
| O24 | SameResidualPolicy: drop id conjunct | sameResidualPolicy_refl, staticResult_of_same, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| O26 | SameResidualPolicy: drop isFalse conjunct | sameResidualPolicy_refl, staticResult_of_same, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| O27 | Adapter.reauthorize := Cedar.TPE.isAuthorized | **survives** | **survives** |
| O28 | evaluateConditions: allowConditions emptied | cedarAuthorizer_sound, cedarAuthorizer_lawful, cedarAuthorizer_guarded | E.lean:280 `#guard evaluated (unknownObject "default") ⟨"default", 0, true⟩ = .allow` |
| O25 | SameResidualPolicy: drop effect conjunct | sameResidualPolicy_refl, staticResult_of_same, conditionOutcome_conditionOf | E.lean:118 `exact ⟨r, hfound, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩` |
| O30 | denyConditions list reversed | deny_any_iff | **survives** |
| O31 | staticResult: isFalse gives .error | staticResult_agrees | **survives** |
| O32 | conditionOf: condition := text ++ " " | decodeCondition_conditionOf_some | E.lean:218 `#guard shape (issued (unknownObject "default")) =` |
| O33 | staticResult: hasError tested before isFalse | staticResult_agrees | **survives** |
| O34 | evaluateConditions non-map: foldDown | cedarAuthorizer_guarded | E.lean:289 `#guard evaluateConditions (configuration) (.unconditional .allow) ⟨"default", 0, true⟩ = .noOpinion` |
| O35 | limitConditions over limit: m.failureDecision | issued_faithful | **survives** |

## Survivors

Survive P only (E kills):
- M20 `residualPolicyType := "x"` and O2 `unencodableResidualPolicyType := "y"`: (b) harmless wire detail for the proofs (the strings are only compared with themselves); E pins both strings (`E.lean:249`, `:250`). Killed by E, no gap.

Survive E only (P kills): M12, M22, O4, O7, O8, O9, O10, O11, O13, O15, O16, O21, O22, O23, O30, O31, O33, O35. E has no guard for union-member names (M22, O15), `interpretation` (M12, O23), `partiallyEvaluated` (O4, O21), `authorize` via `failureDecision` (O22), `full` on reversed policies (O16), or the Adapter's non-bool value case (O11). Not gaps, since P kills each; if E is meant to be independent of the proofs, adding `#guard`s for these would make it so.

Survive BOTH P and E:
- O14, O18: no-op controls, survive as expected.
- O27 `Adapter.reauthorize := @Cedar.TPE.isAuthorized`: **(a) dead code.** The abbrev is referenced nowhere outside Adapter.lean (grep over CedarK8s and K8sAuthz). It changes no behaviour of the authorizer. Cleanup candidate, no statement needed.

No class (c) gap found: none of the 32 own mutants is a wrong authorizer that survives both.

Notes on kills that are not semantic:
- O7, O33 (test order in `staticResult`) and O8 (`!= .forbid` for `== .permit`) are behaviour-preserving (a satisfied or erroring residual is never `isFalse`, see `Adapter.not_isFalse_of_*`; `Effect` has two constructors). P still kills them, so P is brittle to such refactors, which is an inconvenience only. O1, O30 (list reversal) are wire-order details; P pins the order through `allow_any_iff` / `deny_any_iff`.
- O10 (limit before partial evaluation) differs from the original only when the first map is over the limit but the evaluated one is not, which `Domain` excludes; P kills it through `issued_faithful`/`issued_exact` (the faithfulness statement, outside the Domain), E does not.
- O19, O20, O5, O17 (changes to `Domain`) are killed by the Domain-use proof in `E.lean:172-176` and by `Decision.issued_exact`.

M23, M24, M25 (SameResidualPolicy conjuncts), precisely:
- M23 (drop `hasError`) fails `staticResult_of_same` (a real use: `staticResult` reads `hasError`), `sameResidualPolicy_refl`, `conditionOutcome_conditionOf`.
- M25 (drop `satisfied`) fails `staticResult_of_same` (real use), `sameResidualPolicy_refl`, `conditionOutcome_conditionOf`.
- M24 (evaluation conjunct := True) fails `conditionOutcome_conditionOf` (real use: the outcome of the decoded policy equals the original's) and `sameResidualPolicy_refl` (its anonymous-constructor shape).
- O24, O25, O26 (drop `id`, `effect`, `isFalse`) are also killed, by the same three theorems. Part of that is only the arity of the tuples in `sameResidualPolicy_refl` and `E.lean:118`; I did not test whether the id/effect/isFalse conjuncts would be needed if those proofs were adapted. So M23, M24 and M25 do not survive P here, and the id/effect/isFalse conjuncts are not shown to be necessary.

## Count

62 mutants run: 60 real (M1-M28 and 32 own) plus 2 no-op controls (O14, O18). P kills 57 of 60 (all 28 M-mutants, 29 of 32 own); E kills 41 of 60; killed by neither: 1 (O27, dead code, class a); class (c) gaps: 0. M20 and O2 survive P and are killed by E.
