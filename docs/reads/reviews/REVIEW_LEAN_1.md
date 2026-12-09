# Blind review 1 of the Lean read support (branch 7-reads, commit ba9e6f3, base 74dc17d)

Copy: `$KIROCREW_SCRATCH/lean-review-1` (= /home/luxask/.kiro/crew/scratch/cba0e6a9/lean-review-1). Worktree untouched.
Baseline in the copy: `lake build` OK (542 jobs), `scripts/check-names.sh` ok, `check-cedar-layout.py` ok
(32 cedar statements, 32 audited, 123 examples+proofs in axiom audit, 112 `#guard`), 0 `sorry`, axiom audit
(`lake env lean scripts/Axioms.lean`): only propext / Classical.choice / Quot.sound, no `sorryAx`.
New: 18 statements (K8sAuthz 8: SelectorsOnlyNarrow, ExactMatchIsNamed, ReadServedIsSubset, ReadDenyIsVisible,
ReadDecision{AllowIff,NoAnswerNeverAllows,DenyOfForbid,NoOpinionIff}; CedarK8s 10: WriteIssuedUnchanged, ReadIsUnconditional,
ReadOfUnconditionalIsItself, CedarRead{NoAnswerNeverAllows,OpenForbidIsDeny,NoOpenForbidNeverDenies,ServedIsSubset,DenyIsVisible},
CedarUnionReadServedIsSubset, OracleSoundOfNoReads), 1 new named hypothesis def (`OracleSound`), 19 statement theorems plus
`readDecision_faithful`.

## Findings

1. **MAJOR. The claim "every object the server can return is covered" has no Lean hypothesis behind it.**
   `READS_PLAN.md:75-81` and `READS_PLAN_REVIEW.md` B3 promise a named hypothesis `ReadConsistencyEstablished` with
   `SelectionCoversSelectors`. `grep -rn SelectionCovers lean` finds nothing; `ConsistencyEstablished` (Hypotheses.lean) is still
   per request. `Consistent a d` only says "`builder.selection a` is true on `d`" (CedarK8s/Spec/Authorizer.lean:~138-141).
   `Selectors.lean` is not used by any theorem on the Cedar path (it is imported only through K8sAuthz/Spec/Reads.lean). So
   `ReadServedIsSubset` (K8sAuthz/Spec/Reads.lean:41-45, doc "the set of objects the selectors match is a subset of the set `full`
   allows") and `CedarReadServedIsSubset` prove "allowed for every Consistent d", and nothing in Lean says the objects a request
   returns are Consistent. The doc comments overclaim. Fix: add `SelectionCoversSelectors` / `ReadConsistencyEstablished` as a
   named hypothesis in Spec/Hypotheses.lean (or the Cedar spec), tie `Selectors.lean` to it (an object that `AllMatch`es the wire
   requirements makes `selection a` true), and reword the docs to "for every consistent object".

2. **MAJOR. A read whose builder has `selection a = none` makes `Consistent` empty, so `Sound` and `OracleSound` hold vacuously.**
   `isRead` and `selection` both default (`fun _ => false` / `fun _ => none`), Authorizer.lean:72-78. `cedarWorld.Consistent`
   (Authorizer.lean:~133-141) requires `∃ policy, selection a = some policy ∧ …` when `isRead a = true`. A builder with
   `isRead := true` and `selection := none` (the default) has no consistent `d` for that `a`, so every "for all consistent d"
   statement is trivially true while `readDecision` can still Allow with any oracle. Same when the selection policy errors on an
   object (`.isTrue` is false for an error, so that object is dropped from the set to be checked). Fix: make `selection` total for
   reads (field proof `isRead a = true → (selection a).isSome` in `EntityBuilder`), or state a hypothesis; add an example with a
   consistent witness for each read (the toy example has one, the structure does not enforce it).

3. **MINOR. `OracleSound` is never instantiated for a configuration that has reads.** Only `oracleSound_of_no_reads` (vacuous).
   `CedarK8s/Examples/Reads.lean` uses `modelOracle` (finite tiers a,b,restricted) only through `#guard`s. It is not `OracleSound`
   for `selection = none`: `d.tier` ranges over all strings, `Consistent` accepts tier "zzz", the model enumerates three. The
   examples show `wrongOracle` is unsound and `modelOracle` agrees on probes, but nothing shows `OracleSound` can be met by
   a real-looking oracle. Fix: prove `OracleSound` for the model on a configuration whose builder restricts tiers to the model
   (add the tier set to `Consistent` via `selection`), or state in the doc that it is only a probe. On strength: the forbid clause
   (`full ≠ deny` for all consistent d) and permit clause (`full ∈ {allow, deny}`) match what SymCC `verifyAlwaysMatches` / `verifyImplies`
   give over a superset of the Lean `Consistent` set (the oracle quantifies over schema-valid envs, which includes the Lean
   `isValidAndConsistent` set), so they are satisfiable, not too strong; the permit clause is weaker than "allow" on purpose (the
   forbid answer supplies the rest). Not too weak: `readDecision` Allow needs both, proof `readDecision_faithful` Decision.lean:~169-198.

4. **MINOR. `OracleSound` is now a premise of the write-only exactness statements.** `CedarPartialEvaluationExact`,
   `CedarEnforcementExact`, `CedarAuthorizerLawful`, `CedarUnionLawful` (Authorizer.lean:350-360, 389-395, 480-490) have `OracleSound
   configuration →` although their `Domain` excludes reads; the premise is needed only because `Lawful` contains `Sound`. A mixed
   configuration (reads and writes) gets no write exactness without trusting the solver. Fix: either accept and say so in the doc
   of `Domain`, or split `Sound` for writes (`isRead a = false` premise) so write theorems do not depend on the oracle.

5. **MINOR. `ReadDenyIsVisible` doc is wrong for a chain.** K8sAuthz/Spec/Reads.lean:49-53: "so the read is not served and no other
   authorizer's Allow can serve it". In Go the union is first-non-NoOpinion: an earlier authorizer (RBAC) that Allows serves the read
   whatever Cedar says. The statement itself (`A.authorize a = .deny`) is right; only the sentence about other authorizers is
   true for later members only. There is also no union counterpart of `CedarReadDenyIsVisible` (only the served-subset one).
   Fix: reword; add the union deny statement for members after Cedar if wanted.

6. **MINOR. `isRead` is not tied to Go's classifier.** `conditionalRequestClassifier` (config.go:299-326) is false for
   non-resource requests, resources excluded from admission, and verbs outside `create/update/patch/delete/deletecollection`
   (so also connect/proxy and writes on excluded GroupResources). Lean's `isRead` is a free builder field with a doc listing
   get/list/watch/non-resource. A write on an excluded resource, `isRead = false`, still gets conditions in Lean but goes through
   `Authorize` in Go (`authorization.go:163-167`). `WriteIssuedUnchanged` is therefore true by construction, whatever `isRead` means.
   Fix: name the builder obligation `isRead a = true ↔ ¬ classifier a` (hypothesis or doc), or rename the field `unclassified`.

7. **MINOR. Selectors.lean is a model of the wire, not of the Go matching; two gaps.**
   a. Label ops match Go `labels.Requirement.Matches` (In needs the key and a listed value; NotIn matches a missing key; Exists; DoesNotExist).
      Field ops match `fields.Set.Get` ("" for absent). OK. But a field `Exists`/`DoesNotExist` identifies "present but empty" with absent
      (Selectors.lean:63-66); Go never produces these two for fields (webhook.go:594-626 only emits In/NotIn with one value), so unreachable;
      mention it or drop the two constructors' semantics comment.
   b. `selection.In` / `NotIn` with several values for a field is not produced by the webhook client (single value); `Matches` allows
      lists. Harmless.
   c. Parse errors: `GetLabelSelector()/GetFieldSelector()` return an error with an empty requirement list (webhook.go:595-598, 628-631),
      which the webhook uses to request unrestricted checking; not modelled (follows from SelectorsOnlyNarrow if the builder treats it as
      "no requirements", but nothing says so).

8. **NIT. `SelectorsOnlyNarrow` is `List.Sublist` monotonicity of `∀`.** True and non-vacuous, but it says nothing about the webhook's
   dropping or the builder's dropping (no definition of the wire conversion in Lean). Doc "the webhook client drops ... and so does the
   builder" is a narrative, not a statement. `ExactMatchIsNamed` is true, non-vacuous, matches `RequiresExactMatch` (first `In [v]`
   requirement on the field), but `requestinfo.go:246-249` additionally requires `IsPathSegmentName(name)` to be empty-error; names with
   `/` or `..` are not put in the request, so the doc "why a policy sees a known `resource.name`" holds only for valid segment names.

9. **NIT. `ReadOfUnconditionalIsItself`, `CedarReadNoOpenForbidNeverDenies` and the four `ReadDecision*` lemmas are table facts.**
   They are true and non-vacuous (each mutation of the table breaks them, see below) and say what their docs say. `ReadOfUnconditionalIsItself`
   is about `readOfIssued`, not about `conditionsAwareAuthorize`; "the oracle is not asked" is definitional (no oracle mention in the
   branch), fine.

10. **NIT. Faithfulness of the decision path.** Out of scope: `toPartial a = none` gives NoOpinion for reads too (Authorizer.lean, matches the
    write path and the examples `delete`). Partial-evaluation failure: Deny for reads (as for writes; KEP/Go fail closed). Erroring forbid:
    partial evaluation turns it into an unconditional Deny or a deny condition; with a deny condition left the forbid query counts an
    erroring forbid as not holding (OracleSound forbid clause is `full ≠ deny`, and `full` denies on an erroring forbid). Case "no Deny
    condition left" in `readDecision_faithful` (Decision.lean:~176-186) is sound: it uses `hm.2` (the map is faithful to `full` at this
    `d`) so `full = deny` would force a Deny condition, none exists. It needs no oracle. `readOfIssued` vs `limitConditions`: `readOfIssued`
    looks at the map after `limitConditions`; Faithful of the limited map is used (`hx.conditionsMap`), so dropping or merging
    conditions cannot create a false "empty deny list" (`issueFromResiduals_faithful` is the guard). No gap found. One residual doubt:
    `noOpinionConditions` of the map are ignored by `readOfIssued` (only `denyConditions` is inspected); proof holds through `Faithful`
    anyway, but the permit query would have to cover them if the Cedar authorizer ever emitted any.

## Mutations (one at a time, reverted; each by `lake build` in the copy)

| # | Mutation | Result |
|---|---|---|
| a | swap allow/noOpinion in `readDecision` | FAILS: theorems `K8sAuthz.readDecision_allow_iff` (Proofs/Reads.lean:64), `readDecision_noOpinion_iff` (:78); plus #guards CedarK8s/Examples/Reads.lean (210,212,214,252,266,267…) |
| b | `readDecision` noOpinion instead of deny when forbid not holds | FAILS: theorems `readDecision_deny_of_forbid` (Proofs/Reads.lean:74), `readDecision_noOpinion_iff` (:78); #guards Examples/Reads.lean (216,218,228,229,262) |
| c | `readOfIssued` passes `.holds` as forbid answer | FAILS: theorem `CedarK8s.issued_faithful` (Proofs/Decision.lean:224, type mismatch against `readDecision_faithful`); #guards Examples/Reads.lean (216,218,228,229,252,262). Caught partly by shape, but the #guards catch it semantically |
| d | drop the `isRead` branch of `conditionsAwareAuthorize` | FAILS: `CedarK8s.issued_faithful` (Proofs/Decision.lean:214, simp no progress), `read_is_unconditional` chain; #guards Examples/Reads.lean (210–231) |
| e | `selectionPolicy` ignores the selector | FAILS: only #guards CedarK8s/Examples/Reads.lean (the `!consistent … ["a"] ⟨dev,b⟩` guard and two later ones); no theorem notices (expected: it is an example builder) |
| f | `LabelSelectorOpNotIn` requires the key to exist | FAILS: only the `example` K8sAuthz/Examples/Reads.lean:96 (NotIn matches no label); no theorem/statement notices |
| g | `OracleSound` forbid clause `= .deny` | FAILS (type shape): `readDecision_faithful` Decision.lean:187 (`Function expected`). Fails by shape, not by an assertion that the clause is satisfiable (see finding 3) |
| h | `Domain` includes reads | FAILS (shape): `issued_exact` Decision.lean:241 (`cases` on the dropped conjunct), `Examples/EndToEnd.lean:218`. No statement says "exactness is false for reads", so a proof refactor that kept shape would survive |

SURVIVED: none. Mutations e, f, g, h are caught only by build shape or examples, not by a named theorem.

ACTIONABLE: 7

## Summary
1. Build, check-names, layout audit and axiom audit are clean; 0 `sorry`; 18 new statements, all proved.
2. Major: `SelectionCoversSelectors` / `ReadConsistencyEstablished` (promised in READS_PLAN R-2 and review B3) is absent from Lean; `Selectors.lean` is used by no Cedar theorem.
3. Major: `isRead = true` with `selection = none` (the default) makes `Consistent` empty and every read theorem vacuous; `EntityBuilder` does not rule it out.
4. Doc comments of `ReadServedIsSubset` / `CedarReadServedIsSubset` claim "objects the selectors match", the statements say "Consistent objects".
5. `OracleSound` is satisfiable in principle (matches SymCC over a superset of `Consistent`) but no Lean instance exists for a configuration with reads; `modelOracle` is not `OracleSound` for `selection = none`.
6. `OracleSound` is now a premise of the write exactness statements though `Domain` excludes reads.
7. `ReadDenyIsVisible` doc is false for earlier chain members; `isRead` is not tied to `conditionalRequestClassifier` (excluded resources, connect).
8. Selectors.lean matches Go for label In/NotIn/Exists/DoesNotExist and absent field = ""; selector parse errors are not modelled.
9. Case "no Deny condition left" in `readDecision_faithful` and `readOfIssued` vs `limitConditions` are sound (go through `Faithful`).
10. All 8 mutations break the build (a–d by theorems and guards; e–h by guards or proof shape only).
