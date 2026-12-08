# Part 5, round 1, brief U: the union bridge and the Go port's theorems

Reviewed: worktree `/local/home/luxask/code/wt/kca-2-union-bridge`, `823bfb7` (read only). All
experiments in `$KIROCREW_SCRATCH/br/` (= `/home/luxask/.kiro/crew/scratch/c320b947/br/`):
`base/` (copy of `lean/`, built), `harness.py` + `muts.py` (mutation harness), `m_<id>/` (one
mutated copy each, with `build.log` and `RESULT.txt`), `probe/scratch/*.lean` (witnesses).

Findings: BLOCKER 0, MAJOR 2, MINOR 6.

## Answer to the central question

Yes for the decision component, under the stated premises. For each of the four method theorems the
statement is "translate the mirror's inputs, run the spec union, get the translation of the mirror's
output" as an equality of decisions; the proofs are free of `sorry` and use only `propext`,
`Classical.choice`, `Quot.sound` (`#print axioms`, scratch `probe/scratch/Ax.lean`). The mirror union
handler models `union.go` at every point checked (section 2). Two things are weaker than the files
say: the P-44 restatement (M-1) and the error component, which no theorem and no mirror property
pins (M-2).

## MAJOR

### M-1. `evaluateConditions_in_possibleDecisions` is strictly weaker than the mirror's P-44, and its docstring says it is not

`lean/K8sAuthz/BridgeUnionTheorems.lean:80-101`. Docstring: "Whatever the members answer ... No
premise on the members, only that the routing table routes." The mirror theorem
`union.P_44_EvaluateConditions_in_PD` (`mirror/union/union_properties.lean:170`) takes an arbitrary
handler (any table, any functions) and the premise `ChildWF` (a union child has at least two
possible decisions). The restatement adds two premises:

1. `Routes handler.nameToAuthorizer specification` (`BridgeUnion.lean:179`). Its second disjunct
   contains `Corresponds z s` for every routed member, which by `exists_corresponds_iff` means
   `EvaluatesByTranslation`. So it is a premise on the members, and the members the mirror calls
   "arbitrary, possibly adversarial" that read reason or error text are excluded.
   Witness (compiled, `probe/scratch/P44.lean`): for a table `[("m", readsReason)]`
   (`BridgeUnion.lean:131`), `¬ ∃ specification, Routes [("m", readsReason)] specification`
   (theorem `p44_restatement_excludes_text_readers`), while `P_44_EvaluateConditions_in_PD`
   applies to the same handler (the `example` in the same file).
2. `∀ child, child.2.good = true` instead of `ChildWF`. `good` includes `wellFormed` (valid and
   distinct names, well-formed maps) and "failure decision is possible". Witness (compiled):
   `ChildWF (.conditionsMap {})` holds, and `(toConditionsAwareDecision (.conditionsMap {})).good = false`.

The instance `Examples.unionOfThreeMembers_evaluateConditions_in_possibleDecisions` does not
notice, because its members are translatable and its children are good.
Fix: keep the mirror's P-44 as the Go-port theorem (it is already proved for the real handler and
needs no bridge), or state the restatement as "for members that correspond and good children" and
delete "No premise on the members" and "Whatever the members answer" from the docstring and from
the header ("the same facts follow").

### M-2. The error and reason components of the union are neither bridged nor tested: six mutations survive the bridge and the mirror's own property files

`Corresponds` (`BridgeUnion.lean:45`) and all four method theorems compare `.1` (the decision) only.
That is declared for the text (`BridgeUnion.lean:14-17`), but whether an error is present is
observable: the mirror's own enforcer theorem P-66 (`conditionsenforcer_properties.lean:280-282`)
sends "not Allow and error present" to 500 and "not Allow and no error" to 403. Mutations, each
built with `harness.py` on a full copy of `lean/`, exit code 0 with **no** declaration failing, in
the mirror property files either (so nothing anywhere checks these):

| id | one-line change in `mirror/union/union.lean` | result |
|---|---|---|
| V1_clamp_error_dropped | clamp fallback in `evaluateAndClamp` (`:139`) returns `none` instead of `some "evaluated to decision ..."` | nothing breaks |
| V2_nonunion_error_dropped | non-union input of `EvaluateConditions` (`:178`) returns `none` | nothing breaks |
| V3_unknown_name_error_dropped | unknown name in `evaluateConditions` (`:128`) returns `none` | nothing breaks |
| V4_authorize_errors_not_aggregated | `authorizeLoop` end (`:91`) returns `none` instead of `aggregate errlist` | nothing breaks |
| V5_evalchild_leaf_error_dropped | `evalChild` Deny leaf (`:149`) returns `none` instead of the child's error | nothing breaks |
| U27_text_only_reason_dropped | `authorizeLoop` returns `""` instead of the child's reason on Allow/Deny (`:97`) | nothing breaks |

The three fail-closed paths (V1-V3) are exactly where Go reports misconfiguration through an error;
no theorem says an error is returned there. The example members also differ from Go in this
component: `alwaysNoOpinionMember.EvaluateConditions` returns `(.Deny, "", none)`
(`Examples/BridgeUnionExamples.lean:29`), Go's `AuthorizerFunc.EvaluateConditions`
(`interfaces.go:143-145`) returns `ErrorConditionEvaluationNotSupported`.
Not recorded (FU-11 is about error counts in partial evaluation).
Fix: add mirror properties for "a fail-closed result from the clamp, an unknown name or a non-union
input carries an error" and "`Authorize` returns the aggregate of the errors" (these are loop
facts, provable without a spec), and record that the bridge covers decisions only.

## MINOR

### m-1. The Go-port restatements are not restatements of the mirror's originals (statement-by-statement)

`BridgeUnionTheorems.lean:6-12` says "the same facts follow". Compared with the mirror statements:

| restatement | mirror original | relation |
|---|---|---|
| `authorize_eq_foldDown_of_lawful` (`:38`) | `P_41_CAA_agrees_with_Authorize` (`union_properties.lean:360`): premises `LegacyLifted` members, `NameValid`, `Nodup`; conclusion `(CAA).dec? = some (Authorize).1` | different premise class (Lawful members with `Domain`, `New`, DNS). At the overlap (legacy-lifted members, which are `unaware` and `Lawful`) the conclusion is weaker: it does not say the decision is unconditional. Neither implies the other. |
| `possibleDecisions_partiallyEvaluate` (`:177`) | `P_25_monotone` (`evaluate_properties.lean:475`): no premise on `p` | extra premise `NoAllowErrorWithUnevaluatable p d` (recorded as GO-1c), so strictly weaker. |
| `allowed_is_full_allow_of_sound` (`:108`) | `end_to_end_safety` (`conditionsenforcer_properties.lean:380`): any authorizer, any config, conclusion `IsAllow ∨ (PD has Allow ∧ evaluate = Allow)` | different statement: premises `Sound` members and `New`, conclusion `unionFull = allow`. The docstring says "The union part", which is accurate; the header is not. |
| `partiallyEvaluate_is_full_of_lawful` (`:227`) | `P_27_confluence` (`evaluate_properties.lean:643`): `refSem o (peval d p) = refSem o d` for `p ⊑ o`, `o` total, no errors | different statement (spec `unionFull` instead of the reference semantics under a total oracle). |

All are proved from the spec theorem plus the bridge as claimed, with one exception: header line 12
"Nothing here reasons on the mirror's loops again" is false for `builder_reachable_of` (`:194`) and
`wellFormed_conditionsAwareAuthorize` (`:211`), which induct on the bridge's copy of the
`ConditionsAwareAuthorize` loop and use the mirror's `WF_ToDecision`. Fix: reword the header to
"related to", with this table.

### m-2. `evaluateConditions_needs_routing` / `Routes` and the DNS premise are sufficient, not necessary

`Routes` quantifies over all names (needed, because `x` is any decision), so it is not too strong
for the method theorem. The DNS premise `hdns` of `conditionsAwareAuthorize_toConditionsAwareDecision`
(`BridgeUnion.lean:565`) is stronger than needed in one direction: when the kept children are
valid but one name is not a DNS-1123 subdomain, mirror and spec still agree whenever the
fail-closed decision equals the spec's result (all children NoOpinion, or possible decisions
exactly {Deny}). The counterexample `conditionsAwareAuthorize_needs_dns1123` (`:662`) uses a child
that allows, so it shows "cannot be dropped", not "exactly". In `corresponds_toAuthorizer`
(`:635`) and in every `BridgeUnionTheorems` theorem the premise is on all chain names, also those
after the first unconditional Allow/Deny that the builder never `Add`s. Both are conservative.
Both counterexamples are real: they satisfy every other premise (`NamedCorresponds`,
`namesAreValid`; empty table with a corresponding valid member list). Related: FU-17 (different
subject). Not recorded.

### m-3. No instance of P-25 or P-27 in the repository; one exists

`Examples/BridgeUnionExamples.lean` covers P-41, P-44, the end-to-end theorem and the exact form,
not `possibleDecisions_partiallyEvaluate` or `partiallyEvaluate_is_full_of_lawful`. The premises of
P-27 are jointly satisfiable, with a conditional residual. Built and compiled
(`probe/scratch/P27.lean`, no error, no `sorry`): the three-member union of the examples, oracle
`pUnev := fun _ => .unevaluatable`, `hwellFormed` from `oneAllowCondition`,
`hsafe` from `plain_partialEvaluationSafe` for the two `unaware` members and the conditional one,
`hnoAllowError` from `noAllowErrorWithUnevaluatable_of_noError`, `hdomain` from
`unionOfThreeMembers_unionDomain`. Theorems `p27_instance` (the statement with all premises
discharged) and `p27_conditional_fires` (the partially evaluated decision is not unconditional, so
the second conjunct is not vacuous). Hypotheses left: the three DNS facts and
`IsDomainPrefixedKey "example.com/allow" = true` (opaque predicate). With an oracle that answers
`true` everywhere the first conjunct is the one exercised (the residual is an unconditional Allow).
Fix: add `p27_instance` and `p27_conditional_fires` to the examples. Not recorded.

### m-4. The examples hold over opaque types and opaque predicates, and say so only partly

`union.Attributes`, `authorizer.ConditionsData`, `IsDNS1123Subdomain` and `IsDomainPrefixedKey` are
`opaque`. Every example statement is `∀ a`, `∀ data`, or assumes the DNS facts as hypotheses; none
can be shown non-empty or satisfiable inside Lean. The header of the example file states the
hypotheses; it does not state that an empty `Attributes` would make `unionOfThreeMembers_authorize`,
`..._evaluateConditions` and the nesting theorem vacuous. The computations themselves are not
degenerate: `(Authorize a).1 = .Deny` and `(EvaluateConditions ...).1 = .Allow` are `rfl` and do not
use `a` or `data`. Only `unionOfThreeMembers_lawful (request)` takes a witness explicitly, with a
comment. A middle member that is conditional and a nested union are exercised as claimed (the middle
`conditionalMember` issues a map, `unionOfThreeMembersDecision` is a union of three children; the
nested union's middle member is the inner handler's `toAuthorizer`, and `rfl` evaluates through both
tables). In the nested instance `outer-last` is never reached: the inner decision contains an
unconditional Deny, so the outer builder stops after it; its `EvaluateConditions` is not exercised.
Fix: record this in `FOLLOWUPS.md` ("examples are conditional on a request and on the DNS facts; to
discharge, give the mirror an inhabited `Attributes` or parametrise the mirror's union over it").
Not recorded.

### m-5. `mirrorWorld.Consistent := fun _ _ => True`

`BridgeUnion.lean:39`. Correct for the union (it never reads consistency), but the spec premises the
Go-port theorems take (`Lawful`, `Sound`, `PartialEvaluationSafe` of members) are then required for
every pair of attributes and data, and `Lawful` for a real member needs a `full` defined on pairs
that do not describe the same request. The theorems are sound; they are stronger in their premises
than the spec's own union theorems on a world with a real `Consistent`, and the bridge cannot reuse
the spec world of a webhook or enforcer. Not recorded.

### m-6. `Corresponds` does not constrain the spec authorizer off the image of the translation

`translate` (`BridgeUnion.lean:100`) answers `.noOpinion` for a spec decision that is not the
translation of any mirror decision (for example a map whose condition carries its own evaluate
function; the translation sets `evaluate := none`, FU-12). No union theorem passes such a decision
to a member, so nothing is lost; it is the reason a spec `Sound`/`Lawful` premise on `translate m`
says nothing about those decisions. Recorded as FU-12 (partly).

## 1. The four method theorems and the notion of correspondence (items 1 of the brief)

- `authorize_toDecision` (`BridgeUnion.lean:169`): premise `NamedCorresponds handler.chain spec`
  only. Counterexample not needed; no premise could be dropped further (the loop reads only `chain`).
- `conditionsAwareAuthorize_toConditionsAwareDecision` (`:565`): extra premise `hdns`, with the
  condition "whenever the spec accepts the kept names" (see m-2). Real counterexample (`:662`).
- `evaluateConditions_toDecision` (`:286`): premise `Routes`. Holds for every mirror decision `x`,
  union or not. Real counterexample (`:694`).
- `new_of_namedCorresponds` (`:384`): `New` succeeds iff `namesAreValid` (proved from
  `new_ok_iff_namesAreValid`), `handler.chain = chain`, `Routes` (from the mirror's
  `P_46_New_lookup`, which compiles). No premise unsatisfiable: `NamedCorresponds [] []` is an
  instance but is not the only one; the example uses three members; the DNS hypotheses are separate
  facts about an opaque predicate and do not contradict each other.
- `Corresponds` is enough for the union: `evaluateConditions` is required for every mirror `x` (the
  clause is `∀ x d`, translated on the left), and the union only ever passes a member a mirror decision,
  which is a translation of itself. `exists_corresponds_iff` (`:118`) is proved in both directions,
  `toDecision_injective` is the only fact needed, `readsReason` is a real witness (needs a datum
  `d`, which the mirror leaves opaque).

## 2. Mirror against Go (item 2)

Read `mirror/union/union.lean` against `union.go`, and `mirror/authorizer/conditionsunion.lean`
against `authorizer/conditionsunion.go`. `New` (`:60-74` / `:56-73`): same two checks, same order,
no DNS-1123 check in either. `authorizeLoop` (`:88-98` / `:82-99`), `caaLoop` (`:107-114` /
`:107-126`), the builder `Add` and `ToDecision` (`conditionsunion.lean:47-100`), and
`EvaluateConditions` with `evalChild`, `evaluateAndClamp`, `evaluateConditions` (`:123-179` /
`:131-194`): same order of checks, same stop conditions, same fail-closed values, same clamp (also
after an unknown name), errors and reasons appended only for NoOpinion results in the evaluation
loop. Differences that change no decision: `lookup` is `find?` on an association list (unique
after `New`); `.union l` is a free constructor, so the theorems cover more inputs than Go builds;
texts approximate; no `context`. The one divergence that matters is the error component: Go's
`AuthorizerFunc.EvaluateConditions` returns an error that the example member omits (M-2).

## 3. Mutations (item 3)

Procedure: full copy of `lean/` (`base/`), one edit by `harness.py`, build
`K8sAuthz.Examples.BridgeUnionExamples` (which imports `BridgeUnion`, `BridgeUnionTheorems`,
the mirror's property files and the spec), replace the proof of each declaration that fails by
`sorry` in the copy, rebuild, repeat; the list is the declarations whose own proof failed, in the
order found. A declaration that only depends on a broken one then compiles through its `sorry`; the
root is what is listed. `M` = mirror property file, `P` = `Proofs/Union.lean`, `B` =
`BridgeUnion.lean`, `T` = `BridgeUnionTheorems.lean`, `E` = `Examples/BridgeUnionExamples.lean`.
Method theorem hit: A = `authorize_toDecision`, C = `conditionsAwareAuthorize_...`, V =
`evaluateConditions_toDecision`, N = `new_*`, K = `corresponds_toAuthorizer`.

Mirror `union.lean` (27 mutations, 26 detected):

| id (edit) | bridge declarations that break | via |
|---|---|---|
| U01 `authorizeLoop`: Deny does not stop | B `authorizeLoop_toDecision`; E 3 | A (M: `caaLoop_dec`) |
| U02 `authorizeLoop` end value Deny | B `authorizeLoop_toDecision` | A |
| U03 `authorize` on the reversed chain | B `authorize_toDecision`; E | A |
| U04-U07 `caaLoop` never stops / stops only on Allow / stops before `Add` / child renamed in `Add` | B `conditionsAwareAuthorizeLoop_eq_toDecision` (each) | C |
| U08-U11 clamp removed / clamp fallback Allow / unknown name NoOpinion / unknown name Allow | B `evaluateAndClamp_toDecision` (each; U11 also `evaluateConditions_needs_routing`) | V |
| U12-U13 non-union input NoOpinion / check off | B `evaluateConditions_toDecision` | V |
| U14-U15 `New` accepts empty names / duplicates | B `buildNameToAuthorizer_ok_iff` | N |
| U16 `New` prepends to the table | B `buildNameToAuthorizer_ok_iff`; E `*_new` (equivalent semantics; proof brittleness) | N |
| U17 `New` keeps the reversed chain | B `new_chain`; E | N |
| U18 `evaluateLoop`: Deny does not stop | B `evaluateLoop_toDecision` | V |
| U19 `evaluateLoop` end value Deny | B `evaluateLoop_toDecision`, `evaluateConditions_needs_routing` | V |
| U20-U22 Deny leaf NoOpinion / Allow leaf NoOpinion / NoOpinion leaf Allow; U24 union children not clamped | B `evaluateChild_toDecision` (each) | V |
| U23 routing to the first authorizer | B `evaluateAndClamp_toDecision`; E | V |
| U25 `toAuthorizer.Authorize` constant | B `corresponds_toAuthorizer`; T `authorize_eq_foldDown_of_lawful`, `authorize_notMorePermissive_of_sound`; E | K |
| U26 `toAuthorizer.EvaluateConditions` constant | B `corresponds_toAuthorizer`; T `partiallyEvaluate_is_full_of_lawful`, `decision_is_full_of_lawful`, `allowed_is_full_allow_of_sound`; E | K |
| U27 reason dropped on Allow/Deny | **none** | text only (M-2) |

Mirror error-component mutations V1-V5: **none** (M-2).

Spec `Spec/Union.lean` (14 mutations; every one breaks `Proofs/Union.lean`, and these bridge declarations):

| id (edit) | bridge declarations |
|---|---|
| S01 `unionAuthorize` arguments swapped | B `authorizeLoop_toDecision` |
| S02 `unionConditionsAwareAuthorize` never stops | B `builder_inner`; E |
| S03 stop case drops the member | B `builder_inner`, `unionConditionsAwareAuthorize_names_mem`, `conditionsAwareAuthorize_needs_dns1123`; E |
| S04-S05, S10 unknown name NoOpinion / `guard` removed / unconditional child NoOpinion | B `evaluateChild_toDecision` (each) |
| S06 non-union evaluates to NoOpinion | B `evaluateConditions_toDecision` |
| S07 `unionEvaluateConditions` end value Deny | B `evaluateLoop_toDecision` |
| S08 `findAuthorizer` last hit wins | B `routes_find` (equivalent for unique names) |
| S09 CAA children reversed | B `conditionsAwareAuthorize_toConditionsAwareDecision`; E |
| S11 `unionAuthorize` end value Deny | B `authorizeLoop_toDecision` |
| S12 `unionFull` arguments swapped | E only (`unionOfThreeMembers_unionFull`); no `B`/`T` declaration |
| S13 `unionDomain` uses `∨` | E only (`unionOfThreeMembers_unionDomain`); no `B`/`T` declaration |
| S14 `unionOfMembers` on the reversed list | T 5 declarations (`authorize_eq_foldDown_of_lawful`, `authorize_notMorePermissive_of_sound`, `allowed_is_full_allow_of_sound`, `decision_is_full_of_lawful`, `partiallyEvaluate_is_full_of_lawful`) |

S12 and S13 are not bridge findings: `BridgeUnion.lean` never mentions `unionFull`/`unionDomain`,
and `BridgeUnionTheorems` takes their meaning from `union_lawful`/`union_sound` (which break in `P`
and fail the build; in the harness they are `sorry`'d). Consequence worth knowing: `BridgeUnionTheorems`
by itself detects only mutations of `toAuthorizer` (U25/U26) and of `unionOfMembers` (S14); everything
else is caught one level below, as designed.

## 4. `BridgeUnionTheorems.lean` (item 4)

- Each theorem is derived from a spec theorem plus `corresponds_toAuthorizer` /
  `evaluateConditions_toDecision` (checked by reading and by U25/U26/S14 above); exception in m-1.
- Strength against the mirror: see M-1 and m-1.
- Satisfiability of premises: P-41 and the end-to-end form are instantiated by the repository
  (`unionOfThreeMembers_authorize_eq_foldDown`, `..._allowed_is_full`). P-44 yes. P-25 and P-27: no
  instance in the repository; the scratch instance exists (m-3) with a conditional residual.
  P-27's premises have no hidden inconsistency; the one that needed care is
  `hsafe` for the conditional member, which holds for an oracle that answers only `unevaluatable`.

## 5. Examples (item 5)

See m-4 (vacuity) and m-3 (P-25/P-27). The first union has an unconditional NoOpinion first member,
a conditional middle member (map with one Allow condition) and an unconditional Deny last;
`Authorize` = Deny, `ConditionsAwareAuthorize` = a union of three children with possible decisions
{Allow, Deny}, `EvaluateConditions` = Allow. The nesting theorem uses its `toAuthorizer` as the
middle member of a second union and checks all three methods against the spec through two tables.

## What was checked and what was not

Checked: all four method theorems and `Corresponds`/`EvaluatesByTranslation`/`exists_corresponds_iff`
by reading and by `#print axioms`; the mirror union against `union.go` and the builder against
`conditionsunion.go` by reading; 27 + 5 mirror mutations and 14 spec mutations by compilation;
the P-44 weakness and the P-27 instance by compilation (`probe/scratch/P44.lean`, `P27.lean`);
`Axioms.lean` lists every new theorem of the three files (lines 138-174).
Not checked: `scripts/check.sh`, `docs/status.md`; `SPEC_CHANGES.md` against the spec diff and the
new spec definitions (the other brief); `BridgeUnionTheorems` against mirror proofs beyond the five
named theorems; Go execution of any witness (all witnesses are Lean); the theorems of the mirror
property files themselves (only used where the bridge calls `P_46_New_lookup` and
`P_42_New_accepts_non_DNS1123`, both compile on `base/`). Mutations that break a mirror proof by
metavariable errors only (for example `caaLoop_dec`) were counted as detected by the bridge only
when a `BridgeUnion` declaration also failed.

## Follow-ups cross-check (`docs/reviews/lean-spec-update/FOLLOWUPS.md`, read last)

| finding | state |
|---|---|
| M-1 | not recorded |
| M-2 | not recorded (FU-11 concerns error counts in partial evaluation; "Name validity ... DNS-1123 not modelled" in Design points is the DNS point only) |
| m-1, P-25 row | recorded as GO-1c (the extra premise goes away after the Go fix); the other rows not recorded |
| m-2 | not recorded |
| m-3 | not recorded |
| m-4 | not recorded |
| m-5 | not recorded |
| m-6 | recorded as FU-12 (translation of conditions with an evaluate function) |
