# Brief: the Go port's theorems, from the spec's (part 4c)

Continuation of your work on `lean/K8sAuthz/BridgeUnion.lean`. Same rules as before (no `sorry`,
axiom or `native_decide`; no edits to `lean/mirror`, `lean/CedarK8s`, `crates/`,
`lean/K8sAuthz/Spec`; exact names, no abbreviations in declared names; `scripts/check.sh` passes
at every commit and the regenerated `docs/status.md` is committed; commit message via
`git commit -F`, trailer `Co-authored-by: Claude <noreply@anthropic.com>`; never push).

## Where

Worktree `/local/home/luxask/code/wt/kca-2-union-bridge`, branch `wip-union-bridge`. It has been
reset to the current tip of `2-lean-union-proofs`, which contains your two commits (two lemmas
were renamed: `conditionsAwareAuthorizeLoop_eq_toDecision`, `evaluateChild_toDecision`) and new
spec material you can use:
- `Spec/Authorizer.lean`: `Sound` has the clause `selfEvaluationAgrees`; `unaware`,
  `LawfulOfUnaware` / `lawful_of_unaware`; `SoundOfPlain`, `LawfulOfPlainOn`;
  `PartialEvaluationExact` / `partialEvaluation_exact`, `PartialEvaluationAllowSound`.
- `Spec/Union.lean` and `Proofs/Union.lean`: `union_sound`, `union_lawful`,
  `union_partialEvaluationSafe`, `union_evaluateConditions_clamped`, `UnionMember`,
  `unionOfMembers`, `unionFull`, `unionDomain`, `unionRefinements`.
- `Spec/Enforcement.lean`: `served`, `servedWith`, `union_enforcement_forward`,
  `union_enforcement_exact`.
- `Spec/Evaluate.lean` and `Proofs/EvaluateDecision.lean`: decision-level
  `partiallyEvaluate_possibleDecisions`, `_good`, `_idempotent`, `_booleanOrError`.
- `BridgePartialEvaluation.lean`: `partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision`
  (premises: mirror `WF d`, `NoAllowErrorWithUnevaluatable p d`).

## Goal

The mirror (`lean/mirror/union/union_properties.lean`,
`lean/mirror/authorizer/evaluate_properties.lean`,
`lean/mirror/conditionsenforcer/conditionsenforcer_properties.lean`) proves facts about the Go
port directly on the mirror. With your bridge, the same facts now follow from the spec's
theorems. State them for the mirror's union handler and prove them **by the spec theorem plus
the bridge equalities**, not by reasoning on the mirror again. New file
`lean/K8sAuthz/BridgeUnionTheorems.lean` (namespace `K8sAuthz.Bridge`, imported by
`lean/K8sAuthz.lean`). Setting for all of them: `handlers : List union.NamedAuthorizer`,
`union.New handlers = .ok handler`, spec members `members : List (UnionMember mirrorWorld)` with
`NamedCorresponds handlers (members.map (·.namedAuthorizer))`; add the DNS-1123 premise only
where the theorem uses `ConditionsAwareAuthorize`.

1. **P-41 on the Go port** (mirror `P_41_CAA_agrees_with_Authorize`, proved there only for
   legacy-lifted members): for `Lawful` members and a datum `d` with `unionDomain members a d`,
   `toDecision (handler.Authorize a).1 =
   (toConditionsAwareDecision (handler.ConditionsAwareAuthorize a)).foldDown`.
   From `union_lawful` (`authorizeFoldDown`). Also the `Sound`-only form: no more permissive and
   Deny kept (`authorizeNotMorePermissive`), with no domain.
2. **P-44 on the Go port** (mirror `P_44_EvaluateConditions_in_PD`,
   `P_44_never_allow_unless_possible`): for any decision `.union inner` whose translated children
   are `good`, the handler's `EvaluateConditions` result, translated, is one of the possible
   decisions of the translated decision. From `union_evaluateConditions_clamped`. No premise on
   the members other than routing.
3. **Whatever the Go union admits is allowed** (the union part of mirror `end_to_end_safety`,
   which has no `full` at all): for `Sound` members, if the handler's decision
   `handler.ConditionsAwareAuthorize a`, translated, is an unconditional Allow, or is conditional
   and `handler.EvaluateConditions` of it with data `d` is Allow, then `unionFull members a d =
   .allow`. And the exact form for `Lawful` members in `unionDomain`: the handler's unconditional
   decision is `unionFull`, and its evaluation of its own conditional decision is `unionFull`.
   From `union_sound` / `union_lawful` (or `union_enforcement_*`).
4. **P-27 on the Go port, for the fixed rule's domain** (mirror `P_27_confluence` and its
   counterexample): let `issued := handler.ConditionsAwareAuthorize a` and
   `evaluated := authorizer.PartiallyEvaluateConditionsAwareDecision issued p`. For `Lawful`
   members in `unionDomain members a d`, mirror `WF issued`,
   `NoAllowErrorWithUnevaluatable p issued`, and every member
   `PartialEvaluationSafe (fun _ => toMaybeEvaluateConditionFunc p)` for its refinements: if
   `evaluated` is unconditional its decision is `unionFull members a d`, otherwise
   `toDecision (handler.EvaluateConditions evaluated d).1 = unionFull members a d`. From
   `union_partialEvaluationSafe` and `partialEvaluation_exact` through
   `partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision`. If `WF issued` can be
   derived from the members' decisions being `WF` with what the mirror already proves
   (`WF_ToDecision`, `Reachable`), derive it; otherwise keep it as a premise and say so.
5. **P-25 on the Go port**: under the premises of the bridge
   (`WF d`, `NoAllowErrorWithUnevaluatable p d`), the translated possible decisions of the
   mirror's partially evaluated decision are among those of `d`. From the spec's
   `ConditionsAwareDecision.partiallyEvaluate_possibleDecisions`; you need that a mirror `WF`
   decision translates to a `wellFormed` one (`Bridge.wellFormed_toConditionsAwareDecision`).
6. **Instances** in `lean/K8sAuthz/Examples/BridgeUnionExamples.lean`: apply 1, 2 and 3 to your
   three-member union. For that you need spec `UnionMember`s for the three mirror members with
   their `full`, `Domain`, `refinements`, proved `Lawful` (use `lawful_of_unaware` for the two
   unconditional members if `unaware` corresponds to them; for the conditional member prove
   `Lawful` with `lawful_of_plain`, or hand-prove it with `refinements` you choose). Show by
   `rfl`/`decide` what `unionFull` is on the instance.

If a statement as written is false or needs another premise, do not weaken it silently: say what
is true, prove that, and give the counterexample. Add `#print axioms` lines for the headline
theorems and every `Examples` theorem to `lean/scripts/Axioms.lean`, and rows to the table
"Bridge to the mirror" / a new subsection of `docs/properties.md` naming, for each mirror
theorem (`P_41_...`, `P_44_...`, `end_to_end_safety`, `P_27_confluence`, `P_25_monotone`), the
new theorem that restates it from the spec.

## Report

Append a section "Part 4c" to `/local/home/luxask/code/wt/kca-review/followon/part4b-report.md`:
theorems as stated, premises, what is not proved, commits, `check.sh` result. If stuck on one
item for more than 40 minutes, commit what builds, report, stop. Reply with a three-line summary.
