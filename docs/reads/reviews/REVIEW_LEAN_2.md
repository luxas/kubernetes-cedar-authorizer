# Blind review 2 of the Lean read support (commit 4980506, branch 7-reads)

Scope: `git diff 74dc17d..4980506 -- lean` (22 files, +1143/-50), reviewed in a copy at
`$KIROCREW_SCRATCH/lean-review-2` (lean/ tree identical to 4980506; the worktree branch has since moved to 3c1a98d,
not reviewed). Unavailable MCP server: `chorus:chorus` (not needed).

## Checks run (all green on the unmutated copy)

| Check | Result |
|---|---|
| `lake build` | Build completed successfully (542 jobs) |
| `scripts/check-names.sh` | ok |
| `python3 scripts/check-cedar-layout.py` | cedar statements 32, audited 32, examples+proofs in axiom audit 123, #guard 112 |
| `lake env lean scripts/Axioms.lean` | 342 `#print axioms`, 0 `sorryAx`; the new read theorems use only propext, Classical.choice, Quot.sound (`selectionOfKeptRequirements_coversAll` none) |
| environment audit (printed by the build) | 2684 declarations, 71 statements, 0 violations |
| `sorry`/`admit` grep outside comments | none |
| cargo | skipped (as instructed) |

New material, counted: 20 statement `abbrev`s (K8sAuthz: SelectorsOnlyNarrow, ExactMatchIsNamed,
SelectionOfKeptRequirementsCoversAll, ReadServedIsSubset, ReadDenyIsVisible, ReadServedIsSubsetOfReturned,
ReadDecisionAllowIff/NoAnswerNeverAllows/DenyOfForbid/NoOpinionIff = 10; CedarK8s/Spec/Reads.lean = 10); 3 named
definitions that act as hypotheses (`OracleSound`, `ReadConsistencyEstablished`, `SelectionCoversSelectors`);
20 new theorems in the two `Proofs/Reads.lean` plus `readDecision_faithful`, `issueFromResiduals_ne_union`,
`valid_of_consistent` (renamed), and edits to `issued_faithful`, `issued_exact`, `conditionsAwareAuthorize_good/_ne_union`;
24 `#guard` in `CedarK8s/Examples/Reads.lean`; 10 `example` + 1 theorem in `K8sAuthz/Examples/Reads.lean`.

## Findings

### Q1/Q2 answers in short
- Every new statement is true (it builds) and says what its doc comment says. I found no vacuous one except where noted in 3 and 8.
- `Selectors.lean` matches Go: label `NotIn`/`NotEquals` matches a missing key (`labels/selector.go` `Requirement.Matches`: `!exists → true`);
  `In` needs the key; `Exists`/`DoesNotExist` as Go; the wire field operators are `In`/`NotIn` with one value
  (`webhook.go:594-626`); an absent field is `""`; `requiresExactMatch` is Go's first `In [v]` on the key
  (`requestinfo.go:246-249`); a multi-value `In` is skipped (never sent).
- `servedRead A a = (authorize a == allow)` models the filter correctly: for a request the classifier rejects
  (`config.go:299-326`: not a resource request, GR excluded, verb outside `admissionVerbs`), `authorization.go:166` calls
  `ConditionsAwareDecisionFromParts(a.Authorize(...))`, and only `IsAllow()` lets it through.
- `OracleSound` is satisfiable: any oracle whose answers are never `holds` (the default `noAnswer`/`noAnswer`) satisfies both
  clauses vacuously, so `Sound` is not vacuous for read configurations. It is not too weak: forbid-clause `full ≠ deny`
  covers an erroring forbid (`fullDecision` denies on error); the permit clause `allow ∨ deny` combined with the forbid clause
  gives `allow` (`readDecision_faithful`, Decision.lean:~180-197). Mutations g and j confirm both clauses are load-bearing.
- "No Deny condition left" in `readDecision_faithful` is sound: `hm.2 hdeny` (the issued map is `Faithful`) says `full = deny` forces
  the map to evaluate to deny, and a map with an empty deny list never does (`ConditionsMap.evaluate`).
  The `limitConditions` interaction is safe: the faithfulness `hx` is for the already-limited decision, and a map that exceeds
  the limit becomes `unconditional failureDecision`, not a map.
- Non-empty witnesses: the `Consistent` guards at `CedarK8s/Examples/Reads.lean:~196-201` show witnesses for selected tiers,
  rejection for non-selected, and a `consistent` rejection for a wrong namespace and an unknown verb (but see finding 2).
- `Domain` excluding reads costs nothing that Lean claims: `Lawful` for a read is impossible (an unconditional decision cannot
  equal an object-dependent `full`), the read statements are stated for `Sound`.
- Misclassification of `isRead` is safe in both directions (a read marked non-read takes the write path and the filter calls
  `Authorize`, which folds the map fail-closed; a classified write marked `isRead` gets a stricter unconditional answer). The doc says
  this only in prose (nit 9).

### 1. minor: operator semantics of Selectors.lean are not pinned by any test (mutations k, l, q survive)
`K8sAuthz/Spec/Selectors.lean:56-65`. Only label `NotIn` on a missing key has an example (`K8sAuthz/Examples/Reads.lean:96`).
Flipping field `NotIn` (`∉`→`∈`, line 65), field `DoesNotExist` (`= ""`→`≠ ""`, line 67), or making label `In` universal
(`∃`→`∀`, line 55) leaves the whole build green. These are the exact semantics the brief asks to match Go.
Fix: one `decide`/`example` per operator, e.g. `In` on a present and an absent key, field `NotIn` with the value present, `Exists`/`DoesNotExist` on `""`.

### 2. minor: the selection conjunct of `Consistent` is not exercised by any proof or by `Consistent` itself (mutation p survives)
`CedarK8s/Spec/Authorizer.lean:~146-149` (the `isRead a = true → ∃ policy, selection a = some policy ∧ ...isTrue` conjunct).
No proof uses it (`valid_of_consistent` takes `h.1`), which is fine for soundness, but it means the claim "Consistent includes the selection"
is tested only through `Examples/Reads.lean:~185-197`, whose `consistent` is a hand-written Bool copy of the definition, not
`(cedarWorld configuration).Consistent`. Weakening the real definition (mutation p: the conjunct made `True ∨ ...`) builds green, all 24 guards pass.
Fix: prove `consistent a d = true ↔ (cedarWorld configuration).Consistent a d` for the example (or one `example : Consistent ..` and one `¬ Consistent ..` by `simp`/`decide` on the real definition).

### 3. minor: selectors and the read statements are not connected for Cedar
`K8sAuthz/Spec/Reads.lean:~46-66` (`ReadConsistencyEstablished`, `ReadServedIsSubsetOfReturned`) and `Selectors.lean`
(`SelectionCoversSelectors`, `SelectionOfKeptRequirementsCoversAll`). The `selection` field of `EntityBuilder` is an arbitrary Cedar policy;
nothing relates it to `LabelSelectorRequirement`/`FieldSelectorRequirement`. `ReadServedIsSubsetOfReturned` is generic and has no
`CedarRead…OfReturned` instance; no example instantiates `ReadConsistencyEstablished` or `SelectionCoversSelectors`.
So the end-to-end claim "a served Cedar read is allowed for every object the server returns" holds only under the builder obligation, which is
stated in docs but not as a Lean statement over the Cedar world. `SelectorsOnlyNarrow`/`SelectionOfKept…` are proved but used nowhere.
Fix: add `CedarReadServedIsSubsetOfReturned` (one line from `read_served_isSubsetOfReturned`), and a toy example (the Examples world already has tiers) that
proves `SelectionCoversSelectors` for its selector, so the named hypothesis has an instance.

### 4. minor: write statements take the read hypothesis globally
`CedarK8s/Spec/Authorizer.lean:~404 (CedarPartialEvaluationExact)`, `~496 (CedarEnforcementExact)`, `~533 (CedarUnionLawful)`, `~365 (CedarAuthorizerLawful)`.
`OracleSound` constrains only `a` with `isRead a = true`. `CedarPartialEvaluationExact` and `CedarEnforcementExact` quantify only over `Domain`
(which now implies `isRead a = false`), so for them `OracleSound` is an unnecessary premise (it is needed only because `issued_faithful` is proved for
all `a`). Not unsound, but a write guarantee now reads as conditioned on the solver. `Lawful`/`Sound`-based ones legitimately need it.
Fix: make the premise pointwise (`isRead a = true → OracleSoundAt a`) in `issued_faithful`, and drop it from the two statements.

### 5. nit: satisfiability of `OracleSound` is not exhibited, and the model oracle is sound only by luck
`CedarK8s/Examples/Reads.lean:~140-155`. `OracleSoundOfNoReads` (read-free configuration) is the only instance; the silent oracle satisfies it trivially but there is no theorem for that.
`modelOracle` enumerates tiers a, b, restricted while `Consistent` admits any tier string; it is sound here only because every open-forbid/`holds` case
has a selector inside the model. Fix: add `oracleSound_of_silent : OracleSound (configurationWith silentOracle)`; say in the comment that the model is finite.

### 6. nit: the condition limit applies to reads
`CedarK8s/Spec/Authorizer.lean:211-215, 250-252`. For a read the map is never sent, yet `issueFromResiduals` still turns a map above `conditionLimit` into
`unconditional failureDecision` before the oracle is asked. Fail-closed, so safe; it costs availability for large policy sets. Either accept (and say so in `readOfIssued`'s doc) or apply the limit only on the write branch.

### 7. nit: `ReadDecisionNoOpinionIff` name/doc
`K8sAuthz/Spec/Reads.lean:~100`. Doc says "the read is not denied" but the statement is `= noOpinion ↔ forbid = holds ∧ permit ≠ holds`. True and equivalent (with `ReadDecisionAllowIff` and `…DenyOfForbid` it partitions), but the doc names a different property. Reword.

### 8. nit: `SelectorsOnlyNarrow` does not describe the converter
`K8sAuthz/Spec/Selectors.lean:~76-85`, proof `Proofs/Reads.lean:10-12` is two one-liners from the definition of `AllMatch`. It is true and non-vacuous, but it says nothing about
`webhook.go:594-626` (Equals/In → `In[v]`, NotEquals/NotIn → `NotIn[v]`, rest dropped; label `Gt`/`Lt` dropped). The doc says "the webhook client drops a requirement it cannot express" which is the Go behaviour, not a Lean fact. Reword the doc to "a sub-list only broadens", or model the converter as a `filterMap`.

### 9. nit: `isRead` is a free builder field
`CedarK8s/Spec/Authorizer.lean:~72-78`. No statement ties `isRead` to the classifier (verb ∉ `admissionVerbs`, non-resource, GR excluded; GET `connect` is also unclassified per kep-delta). Safe in both directions (see above); state that in the field doc, since the field doc currently only describes the intended case.

### 10. nit: `conditionsAwareAuthorizeForWrite` is a clone used only by `WriteIssuedUnchanged`
`CedarK8s/Spec/Reads.lean:~27-38`. It reproduces the pre-change body, so the statement documents the diff but would not follow a later edit of the write branch. Accept, or define the write branch of `conditionsAwareAuthorize` through it.

## Q3 faithfulness (read decision path)
- Out of scope (`toPartial = none`): NoOpinion, same as writes. OK.
- Partial evaluation failure (`residualPolicies = .error`): `unconditional .deny`, also for reads (`Authorizer.lean:~247`). Fail-closed, consistent with the write path; note that a Deny stops the chain (RBAC cannot rescue a read).
- Erroring forbid: counted as "true or errors" in the forbid query (`OracleSound` via `full`), so it denies. Matches `fullDecision`.
- Forbid `noAnswer` with an open Deny condition: Deny; permit `noAnswer`: NoOpinion; no open Deny and any forbid answer: forbid not asked. All three covered by `CedarReadNoAnswerNeverAllows`, `CedarReadOpenForbidIsDeny`, `CedarReadNoOpenForbidNeverDenies`, and `#guard`s with `silentOracle`.
- Not modelled and documented: selector parse errors and the Go-to-wire operator conversion (finding 8).

## MUTATIONS (one at a time, reverted after each; copy rebuilt green afterwards)

| # | Mutation | Result | First failing declaration(s) |
|---|---|---|---|
| a | swap allow/noOpinion in `readDecision` | FAILS | `K8sAuthz/Proofs/Reads.lean:74,88` (`readDecision_allow_iff`, `readDecision_noOpinion_iff`); `CedarK8s/Examples/Reads.lean` #guards 211,213,215,253 |
| b | `readDecision` returns noOpinion when forbid not holds | FAILS | `K8sAuthz/Proofs/Reads.lean:84,88` (`readDecision_deny_of_forbid`, `…_noOpinion_iff`); #guards 217,219,229,230 |
| c | `readOfIssued` passes `.holds` as forbid answer always | FAILS | `CedarK8s/Proofs/Decision.lean` (`readDecision_faithful`); `Examples/Reads.lean` #guards 217,219,229,230,253,263 (`#guard`: silent oracle and Deny cases) |
| d | drop the `isRead` branch of `conditionsAwareAuthorize` | FAILS | `CedarK8s/Examples/Reads.lean` #guards 211-230 (reads get a map); proofs of `read_is_unconditional` etc. |
| e | example `selectionPolicy` ignores the selector (`some _ => true`) | FAILS | `CedarK8s/Examples/Reads.lean` #guards at 199, 252, 262 (`!consistent … ["a"] … "b"`, `subsetHolds`) |
| f | label `NotIn` requires the key to exist | FAILS | `K8sAuthz/Examples/Reads.lean:96` (the missing-key `NotIn` example) |
| g | forbid clause of `OracleSound` flipped to `= .deny` | FAILS | `CedarK8s/Proofs/Decision.lean:187` (`readDecision_faithful`) |
| h | `Domain` includes reads (conjunct removed) | FAILS | `CedarK8s/Proofs/Decision.lean:241` (`issued_exact`), `CedarK8s/Examples/EndToEnd.lean:218` |
| i | own: forbid answer asked only when no Deny condition (condition inverted) | FAILS | #guards 217,219,229,230,253,263; `Proofs/Decision.lean` |
| j | own: permit clause of `OracleSound` `allow ∨ deny` → `allow ∨ noOpinion` | FAILS | `CedarK8s/Proofs/Decision.lean:193` |
| k | own: field `NotIn` `∉` → `∈` | **SURVIVED** | (finding 1) |
| l | own: field `DoesNotExist` `= ""` → `≠ ""` | **SURVIVED** | (finding 1) |
| m | own: `requiresExactMatch` ignores the key | FAILS | `K8sAuthz/Proofs/Reads.lean:35` (`exactMatch_is_named`) |
| n | own: `servedRead` is `authorize != deny` | FAILS | `K8sAuthz/Proofs/Reads.lean:46` (`read_served_isSubset`) |
| o | own: permit answer replaced by `.holds` in `readOfIssued` | FAILS | `Proofs/Decision.lean:224`; #guards 215,253 |
| p | own: selection conjunct of `Consistent` weakened (`∧ True ∨ …`) | **SURVIVED** | (finding 2) |
| q | own: label `In` `∃` → `∀` | **SURVIVED** | (finding 1) |
| r | own: `modelOracle.forbidAnswer := .holds` | FAILS | #guards 217,219,253,263 (wrong forbid oracle serves a denied read) |

Survivors: k, l, p, q (4 of 18). Every mutation that touches the decision table, the oracle hypotheses or the read branch is killed.

## Summary
1. Build, naming lint, layout check and axiom audit pass; no `sorry`; 20 new statements, 20+ theorems, 24 new `#guard`s.
2. All new statements are true and match their docs, apart from doc wording in 7 and 8.
3. `Selectors.lean` matches Go (`NotIn` on missing key, absent field = "", wire operators, `RequiresExactMatch`).
4. `servedRead` models the non-classified filter path; `ReadDenyIsVisible` and `ReadServedIsSubset` follow from `Sound` alone.
5. `OracleSound` is satisfiable (silent oracle) and its two clauses are both load-bearing (mutations g, j).
6. "No Deny condition left" case of `readDecision_faithful` is sound; the condition limit cannot break it.
7. Weak spot: Selectors and `Consistent`'s selection conjunct are untested at operator level (mutations k, l, p, q survive).
8. Weak spot: `ReadConsistencyEstablished`/`SelectionCoversSelectors` are never instantiated, and no Cedar-level `…OfReturned` corollary exists.
9. Write statements carry the read oracle premise globally (finding 4); not unsound.
10. Not checked: cargo/Rust oracle, `docs/reads/READS_PLAN.md`, commits after 4980506.

ACTIONABLE: 4
