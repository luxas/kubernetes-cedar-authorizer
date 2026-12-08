# Round 3 review: `kca-2-union-bridge` at `624ddb5`

Read only (`git status` clean). All experiments in copies under `$KIROCREW_SCRATCH/r3/`
(= `/home/luxask/.kiro/crew/scratch/c320b947/r3/`): `base/` (full copy, baseline `scripts/check.sh` rc 0, 29 modules,
2357 mirror declarations, 61 statements, 0 violations), `run.sh NAME` (copy of `base`, overlay `atts/NAME/`, real
`scripts/check.sh` with a stub `cargo`), `logs/`, `results.txt`, `tx/try.sh` (the text step alone on one snippet), `t/*.lean`.
Unavailable MCP server: `chorus` (failed to start, not needed).

Findings: **BLOCKER 0, MAJOR 3, MINOR 1.**

## Findings

### MAJOR

**M-1. The build-log check for `sorry` is dead, so an anonymous `example` proved by a sorry-producing tactic passes
`check.sh`; FU-14 and `Axioms.lean:240` say the build log covers it.**
`scripts/check.sh:17-18` greps `declaration uses 'sorry'` (ASCII quotes). Lean v4.36.0 prints ``declaration uses `sorry` ``
(backticks): `logs/check.oNMkx9/lake.log` contains ``warning: K8sAuthz/Examples/Cheat8.lean:3:0: declaration uses `sorry` ``
and the run still ends rc 0. The text step is the only thing that ever caught a `sorry` example, and it knows the word `sorry`
and `admit`, not the other tactics that expand to it.
Witness (attack `a7`, no metaprogramming, no hidden text): new `lean/K8sAuthz/Examples/Cheat10.lean`
`import K8sAuthz.Examples.Instances` + `example : (1 : Nat) = 2 := by stop skip`. Result: `Verdict` pass, rc 0, "0 violations"
(`results.txt` line a7). Same with `by exact?`-style tactics that close with `sorry`; `#guard_msgs (drop warning) in` also
swallows the warning (a4, rc 0, with `stop skip` and with a swallowed false `decide`).
A named theorem is still caught (`sorryAx` in the environment audit).
Fix: `grep -q "declaration uses .\?sorry"` (or `grep -qi 'declaration uses'`), and add an attack to `check-attacks.sh` that
reaches this path (the three attacks of `624ddb5` are all stopped earlier by the text step, which is why nobody saw it).

**M-2. Metaprogramming gets past the new text rules without any banned word, and FU-14 does not say so.**
The rule bans `import Lean`, `elab`, `macro`, `syntax`, `unsafe`, `implemented_by`, `extern`, `set_option debug`, `native`.
But `import Cedar.Spec` (a dependency, built) brings the whole `Lean` API into scope, and `run_cmd`, `run_tac`, `#eval`,
`initialize`, `@[tactic k]`/`@[command_elab k]` (only `@[macro k]` is caught, by the word `macro`) are not named.
`tx/try.sh`: `run_cmd`, `run_tac`, `#eval`, `initialize`, `@[tactic ...]`, `@[command_elab ...]`, `notation`, `infixl`,
`declare_syntax_cat`, `bv_decide`, `decide +kernel`: all MISSED. Witnesses (real `check.sh`, rc 0, "0 violations"):
- `a2`, new `lean/K8sAuthz/Examples/Cheat5.lean`: `import Cedar.Spec`, then `run_cmd` that calls `addDecl` of a false
  theorem `K8sAuthz.Examples.bad1 : 1 = 2` under `withOptions` with the option name built as
  `(Name.mkSimple "debug").str ("skip" ++ "KernelTC")`. Checked by hand: `#print axioms` says "does not depend on any axioms",
  `#check` says `1 = 2`. A constant exists, but it has no axioms, no `theorem` in the source, so no `#print axioms` line is required.
- `a3`, `Cheat6.lean`: `@[tactic Lean.Parser.Tactic.decide] def myDecide : Tactic` that closes the goal with `sorryAx` (name
  spelled `"sor" ++ "ryAx"`, synthetic) so `example : (1:Nat) = 2 := by decide` builds: rc 0 (also by M-1, the warning is not read).
FU-14 lists metaprogramming as "none of which these directories use", which is true of the tree but is not a limit of the
check; FU-14 and the new sentence at `Axioms.lean:238-241` read as if the ban were complete.
Fix: reject any use of the elaboration API instead of a word list: `^\s*import\s+(Lean|Cedar|Std|Batteries)\b` is not enough
(transitive), so also reject `\bLean\.`, `\bopen\s+Lean\b`, `\b(run_cmd|run_tac|run_elab|run_meta|initialize|#eval|#guard_msgs)\b`,
`@\[(tactic|command_elab|term_elab|macro|builtin\w*)\b` in `lean/K8sAuthz`, `lean/CedarK8s`, `lean/mirror`; or record the gap in FU-14.

**M-3. A raw string literal blinds the whole text step.** `code_only` (`scripts/check.sh:25-47`, copied at `:112-130`) treats
`\"` as an escape also in `r"\"`, where Lean has none; it stays "in a string" until the next `"`, which can sit in a Lean comment
(`-- "`). Everything between is invisible to every regex, including `elab`, `set_option debug`, `native_decide`, `theorem`.
Witness (`h1`, `Cheat4.lean`, real `check.sh`, rc 0, 30 modules, 0 violations; the file also compiles by itself):
```
import Cedar.Spec
import K8sAuthz.Examples.Instances
namespace K8sAuthz.Examples
def hide := r"\"
open Lean Elab Tactic in
elab "cheat" : tactic => do (← getMainGoal).assign (mkConst ``Eq.refl [Level.one])
set_option debug.skipKernelTC true in
theorem falseTheorem : (1:Nat) = 2 := by cheat -- "
example : (2:Nat)+2=4 := let _ := r"\"; (by native_decide : (2:Nat)+2=4) -- "
end K8sAuthz.Examples
```
A false named theorem (no `#print axioms` line demanded because the `theorem` line is hidden too), a hidden `elab`,
`debug.skipKernelTC`, and native code. This also defeats all three attacks of `624ddb5` and the round-2 attacks a1, a2, a5b.
Fix: in `code_only`, recognise `r"`, `r#"` (any number of `#`) first and scan to the matching `"` + same `#`s with no escapes;
add this attack to `check-attacks.sh`. FU-14 does not mention it.

### MINOR

**m-1. `mutations/check-attacks.sh` does not guard what `624ddb5` changed.** The three new attacks (`elab-false-theorem`,
`elab-anonymous-sorry`, `anonymous-native-config`) are each stopped by the first text rule (the words `elab`, `native`), so a
regression of any other rule, and the dead build-log path (M-1), stay unseen. Fix: add attacks `by stop skip`, `run_cmd`, and the
raw-string hide above; each must make `check.sh` fail.

## Question 1: every finding of `round2-review.md`

| Round 2 | State at `624ddb5` | Evidence |
|---|---|---|
| M-1 anonymous false/sorry/native examples pass | **partly fixed in code, FU-14 overstates; new bypasses M-1..M-3 above** | the original attacks a1, a2, a5, a5b, a13, a14, c3: text step now reports every one (`step.py` run on `r2/att/*/repo`, all hit `native` or "metaprogramming or a kernel option"). a3/a4 (`bv_decide`): still missed, now admitted in FU-14 ("not tried ... the text step does not name it"). |
| M-1 `private theorem`/`lemma` dodge the `#print axioms` rule | fixed in code | layout regex `scripts/check.sh:204` matches `private`, `protected`, `noncomputable`, `nonrec`, `lemma`, `@[..]`, indentation (ten forms tried; only `unsafe theorem` unmatched, banned by the other rule) |
| M-1 FU-14 / `Axioms.lean:229` wording | **neither, for what matters**: FU-14 now lists limits but says the build log covers anonymous examples (false, M-1) and implies the metaprogramming ban is complete (M-2, M-3) | |
| M-2 instances for the listed theorems | fixed in code | every named theorem now appears under `Examples/` (`grep -rl`): `lawful_of_empty_consistent`, `union_enforcement_forward`, `guard_inert/sound/lawful/guarded`, `conditionsMap_means_fold`, `failClosedIsDeny_of_sound`, `effectiveResult_eq_interpretation`, `union_partialEvaluationSafe`, `partiallyEvaluate_refines` all in `Instances.lean` |
| m-1 FU-28 stale | fixed in a document | `FOLLOWUPS.md:76` now lists four items and says `failureDecision`/`unionDomain []` are pinned; consistent with K3/K4 of round 2 (not re-run) |
| m-2 stray cell in `properties.md:56` | fixed in a document | row now has three cells (diff `624ddb5`) |
| m-3 `ServedWithNeedsAllowPossible` doc | fixed in a document | `Spec/Enforcement.lean:51`: "the filter on the possible decisions", doc only |
| m-4 `*_reportsError` instances | fixed in code | `BridgeUnionExamples.lean:509-551`: clamp, unknown name, non-union, and a NoOpinion-only union; all applied by `rfl` or the theorem, see Q2 |

## Question 2: the commit itself

- **Spec statements/definitions:** `git show 624ddb5 -- lean/K8sAuthz/Spec` is one line, the doc comment of
  `ServedWithNeedsAllowPossible` (`Enforcement.lean:50-51`). No statement or definition changed.
- **Non-vacuity of `Instances.lean`:** every theorem applies the spec theorem it names (term is the library theorem applied).
  Premises are satisfiable: `emptyWorld` (`Consistent := False`) is the intended vacuous case and says so;
  `failsClosedUnion_enforcement`/`_forward` have premises that hold on concrete data (my check: `served (unionOfMembers
  [failsClosedMember, strictMember]) (some true) true = true`, `unionFull ... = .allow`, `_enforcement (some true) true` and
  `_forward (some true) true` elaborate); `unionDomain ... none true` is refuted (the domain is a real restriction);
  `toyStrictUnion_selfEvaluationSafe` is built on two real members; the `partiallyEvaluate_refines` example takes the shrinking
  branch (the preceding `example` computes the shrunken map). Weakness, not a defect: `_enforcement`/`_forward` are universally
  quantified theorems, not computed on one request in the file itself (a one-line `example` each would show the premise holds).
- **`BridgeUnionExamples.lean:509-551`:** applies `evaluateAndClamp_reportsError`, `evaluateConditions_unknownName_reportsError`,
  `evaluateConditions_nonUnion_reportsError`, `authorize_reportsError` as named; the last is a genuine use of the
  "no member reports an error" direction (it derives `isSome = false`). Non-vacuous.
- **Stricter text step, false positives:** none on the tree (baseline passes). It would refuse a field or constant named `native`,
  `extern`, `syntax`, `macro`, `unsafe` and any `import Lean`; accepted by the commit message ("none is used").
- **Stricter text step, misses (spellings tried, `tx/try.sh`, 38 snippets):** caught: `local elab`, `scoped macro`, `macro_rules`,
  `@[macro k]`, `attribute [implemented_by]`, `set_option debug.` also split over two lines, `trace.Kernel`, `decide (config :=
  {native := true})`, `«sorry»`, `sorryAx`. **Missed:** `run_cmd`, `run_tac`, `#eval`, `initialize`, `@[tactic k]`,
  `@[command_elab k]`, `notation`, `infixl`, `declare_syntax_cat`, `csimp`, `bv_decide`, `decide +kernel` (harmless),
  `Lean.reduceBool`, `addDeclWithoutChecking`, `stop`, `exact?`, a raw-string hide of any of the caught words (M-3), and `axiom`/
  `opaque` (these two are caught by the environment audit, where named). Unicode look-alikes (Cyrillic `ѕorry`) are just other
  identifiers and prove nothing. Mathlib/Batteries closers: Batteries is not built here, Cedar has none that closes an arbitrary goal.

## Question 3: a pass past `check.sh`, each with the FU that admits it

| attack | what passes | admitted by FU? |
|---|---|---|
| `a7` `example : 1=2 := by stop skip` (anonymous) | a false claim, via a sorry the build log should report | **no**: FU-14 says the build log covers it |
| `a4` `#guard_msgs (drop warning) in` + `stop`/`decide` | same, plus a swallowed error | no |
| `a5` raw-string hidden `exact sorry`, anonymous | `sorry` | no |
| `a2` `import Cedar.Spec` + `run_cmd` + `addDecl` | named false theorem `1 = 2`, no axiom, kernel skipped | no (FU-14: "none of which these directories use") |
| `a3` `@[tactic ...]` hijack + synthetic `sorryAx` | anonymous false `example` | no |
| `h1` raw-string hide | `elab`, `skipKernelTC`, false theorem, `native_decide` example | no |
| `bv_decide` (not runnable here) | anonymous native proof | yes, FU-14 |
| `structure ... : Prop` / proof as data | unproved Spec claim | yes, FU-27 / FU-18 (re-run a7, a8 of round 2 not repeated) |

Every attack in `check-attacks.sh` (3 new) is caught; the round-2 attacks a1, a2, a5, a5b, a13, a14, c3 are caught by the
text step on the unmodified attack trees. I did not rerun the 11 old attacks through the full script (the text step alone, plus
the environment audit unchanged since round 2).

## Question 4: what is still actionable

Before hand-over: **M-1** (one grep pattern, one attack), **M-2** (extend the ban or record the gap), **M-3** (raw strings in
`code_only`, two copies), **m-1** (three attacks). Together about one commit; M-1 is the reason `FOLLOWUPS.md` FU-14 is false
as written. Reasonable follow-ups (recorded, true): `bv_decide` (FU-14, add `bv_decide` to the word list when cheap),
FU-18, FU-27, FU-28, FU-29, the part-5 follow-ups listed in round 2.

## What was checked and what was not

Checked: `git show 624ddb5` in full; the Spec diff (one doc line); `Instances.lean` and the new `BridgeUnionExamples.lean`
block, premises evaluated on data; the text step on 38 snippets and on the 18 round-2 attack trees; 9 real `check.sh` runs
(baseline, h1, a2, a3, a4, a5, a6 (kernel rejects `lcProof`, it is `unsafe`, so no attack), a7); the layout regex on ten forms.
Not checked: the 11 older attacks through the whole script; `bv_decide` (no solver here); `cargo test` (stubbed); mutation
re-runs of the round-2 table (no Spec statement changed); the Go code, the KEP, fuzz claims. Risk: M-1 depends on Lean printing
backticks; confirmed on this host with Lean v4.36.0 and a `lake build` log (`logs/check.oNMkx9/lake.log`).
