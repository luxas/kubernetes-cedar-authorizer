# Round 4 review: `kca-2-union-bridge` at `a5d1f6b`

Read only (`git status` clean, HEAD `a5d1f6b` confirmed). Experiments on copies under `$KIROCREW_SCRATCH/r4/`
(= `/home/luxask/.kiro/crew/scratch/c320b947/r4/`): `base/` (copy of `lean/`, `scripts/`, `docs/`; baseline `scripts/check.sh`
rc 0, replay "3938 declarations of 50 modules", audit 1581 + 2357), `run.sh NAME` (copy of `base`, overlay `atts/NAME/`, real
`check.sh`, stub `cargo`), `results.txt`, `logs/`, `rp/` (replay-only tests), `ca/` (a full run of `mutations/check-attacks.sh`).
Unavailable MCP server: `chorus` (failed to start, not needed).

Findings: **BLOCKER 0, MAJOR 0, MINOR 4.** Nothing found that an honest author's mistake can slip through while
the checks pass, except the narrow cases below.

## Findings

### MINOR

**m-1. The replay silently skips a module whose root is missing from its own list `ownRoots`.**
`lean/scripts/KernelReplay.lean:19` repeats the mirror roots a third time (also `lakefile.toml:15-18` and
`Axioms.lean:260`). `isOwn` is false for any other root, so such a module is treated as foreign: loaded into the base
environment unchecked and not replayed. The summary prints `modules.length` (the arguments), not what was replayed, and
`scripts/check.sh:125` only requires `[1-9][0-9]*`.
Witness (`n1`, real `check.sh`): add `lean/mirror/newpkg/x.lean` (`theorem newpkgOk : (1:Nat) = 1 := rfl`), add `newpkg` to
`lakefile.toml` and `Axioms.lean`, forget `KernelReplay.lean`. Result: rc 0, audit "2358 declarations in 22 modules of the
mirror", replay "3938 declarations of 51 modules ... ok" (same 3938 as the baseline, the new module contributed 0).
A realistic accident: golean regenerating the mirror with a new Go package.
Fix: in `main`, fail if any argument module is not `isOwn` (one line); better, derive "foreign" from the Lake packages.

**m-2. A char literal `'\"'` blinds the text step.** `code_only` (`scripts/check.sh:33-64`) only treats `'x'` (three
characters) as a char literal (`:52`). `'\"'` is valid Lean; the scanner sees `\`, then `"` opens a string that runs to the
next `"`. Witness (`d1`, real `check.sh`): `def quoteChar : Char := '\"'`, then `example : (2:Nat)+2=4 := by native_decide`,
then `def tail : String := "x"`: rc 0, "sorry: 0", verdict PASS. Every regex (`native`, `elab`, `set_option debug`) is blind in
between. A false `sorry` is still caught by the build log, so the reach is native code and metaprogramming words. The layout
copy (`:141-170`) has no char-literal case at all and drops newlines inside strings (line numbers in its messages shift).
FU-14 says "reads strings, raw strings and comments correctly".
Fix: char case `re.match(r"'(\\.|[^\\'])'", s[i:])` in both copies (or one shared script), and an attack in `check-attacks.sh`.

**m-3. `#guard_msgs` is not banned, and the metaprogram exemption by name composes with it.**
(a) Witness `a2`: `#guard_msgs (drop warning) in example : (1 : Nat) = 2 := by stop skip`: rc 0 (the build-log rule works
without it, `a1` rc 1). Round 3 asked for this ban; nothing in the tree uses `#guard_msgs` (grep), so banning is free.
(b) `generatedByNotation` (`KernelReplay.lean:34-36`) is `"_aux_" in name && "macroRules" in name`. Any hand-written name
with those words slips: `def evil_aux_macroRules : MacroM Unit` is not reported (`c1`: only `evil2` is). A simproc under
that name (`c2`: `simproc evil_aux_macroRules ...`, word `simproc` is not banned) returns a `sorryAx` proof; the replay says
"0 metaprograms, ok" and only the build-log `declaration uses sorry` stops it. With (a) added (`c3`, a false
`example : (1:Nat)+1 = 0 := by simp only [evil_aux_macroRules]` under `#guard_msgs (drop warning) in`) the whole `check.sh`
passes, rc 0. Hostile, so inside the stated limit; the point is that each gap is one cheap line.
Fix: ban `\#guard_msgs\b` and `\bsimproc\b|\bdsimproc\b` in the text step; restrict the exemption to constants whose type is
exactly `Lean.Macro` (what `notation` generates).

**m-4. `mutations/check-attacks.sh` does not exercise the new rules, and its label hides which rule fired.** Full run (`ca/`):
baseline passes, all 17 attacks "caught". But `elab-anonymous-sorry` and `run-cmd-false-theorem` append to `Counterexamples.lean`,
which does not import `Lean`, so the build fails first (`error: build failed`); `anonymous-example-stop` is shown as
"environment audit: ... 0 violations" because the label greps `violation`, which matches "0 violations". Only
`elab-false-theorem` reaches the replay (`kernel replay violation: while replaying declaration 'K8sAuthz.Examples.falseTheorem'`),
and the text step stops it first as well. The replay is exercised alone by `kernel-replay-test.sh` (re-run: forged
`usesForged` "does not depend on any axioms", replay "FAILED"), not through `check.sh`. Fix: make the label print the first
failing step header, give the two attacks `import Cedar.Spec` so they build, and add attacks for m-1..m-3.

## Question 1: every finding of `round3-review.md`

| Round 3 | State at `a5d1f6b` | Evidence (real `check.sh` on a full copy) |
|---|---|---|
| M-1 build-log rule dead (`'` vs backtick) | **fixed** | `scripts/check.sh:17-18` matches `.sorry.`; `a1` (`by stop skip`, anonymous) rc 1 "a declaration uses sorry"; `a6` (`stop` then `rfl`) rc 1. A cached module is also reported (rule reads the Lake log). Remaining swallow: `#guard_msgs` (m-3). |
| M-2 metaprogramming without a banned word | **fixed for the cases named and for named theorems; gap list now true** | `run_cmd`/`run_tac`/`#eval`/`tactic`/`command_elab`/`attribute` banned (`:75`); `initialize` (not banned) caught by the replay as a metaprogram (`b7`: `initFn... is a metaprogram`); `elab-false-theorem` fails with a replay violation. Residual: simproc/`#guard_msgs` composition, hostile only (m-3). |
| M-3 raw string blinds the text step | **fixed** | `a3` (`r"\"` ... `-- "` then `native_decide`) rc 1 "sorry found"; `a4` (`r#"abc"def\"#`) rc 1; the new raw-string case is in both copies. Related blind spot: char literal `'\"'` (m-2). |
| m-1 attacks do not reach the build-log path | **partly fixed** | three attacks added; see m-4 (two stopped by a build error, labels misleading). |
| FU-14 said the build log covers anonymous examples (false) | **now true** for `sorry`, `stop`, tactics that elaborate to `sorry` | `a1`, `a6`; the sentence "text step reads strings ... correctly" is false for `'\"'` (m-2). |

## Question 2: the kernel replay

- **Does it send every own declaration to the kernel?** Independent count (`cnt.lean`, `cnt2.lean`: every `constNames` entry
  of the passed modules, each looked up in the environment): 3942 unique names; 2 of them are `Except.toOption.eq_1/_2`
  (equation lemmas of a Cedar constant, realised again in an own module; with the root modules `K8sAuthz`, `CedarK8s` in the
  argument list they resolve to the Cedar module and are not own), leaving 3940, which is the replay's count when the root
  modules are not passed (3940) and 3938 when they are, as `check.sh` does. The audit's 1581 + 2357 = 3938 agrees.
  101 duplicated names (`authorizer.X.eq_n` repeated in `union.union_properties` module data) are the same constant, replayed once.
- **Unsafe, partial, opaque, inductive, recursor, quotient:** `rp/` copy with a module declaring `partial def`, `opaque`,
  `unsafe def`, a nested inductive, a mutual pair of inductive predicates, a structure, a well-founded recursion with
  `decreasing_by`, a `Quot` type, an instance: builds, replay "4022 declarations ... ok" (constructors and recursors are
  replayed with their inductive). The forged-`1 = 2` test fails the replay as claimed.
- **Module nothing imports:** `check.sh:121` builds the module list from the files, not from imports; `a1`/`d1`/`n1` modules
  that nothing imports raise the module count by one; `kernel-replay-test.sh` replays an orphan module alone and fails it.
- **A theorem added without the kernel check:** cannot survive; the replay re-checks the constant from the `.olean`.
  It still passes anything the kernel accepts, so `sorryAx` is the audit's job (it reports it).
- **Exemption for `notation`-generated rules:** too wide in form (m-3 b), harmless for honest code; the tree has two
  `local notation` (`mirror/encoding/encoding_properties.lean:26-27`) that need it.
- **Not covered by design:** a module not under the four own roots, and a new Lake library added to `lakefile.toml`:
  both become "foreign" and trusted (m-1 is the accidental form).

## Question 3: is the FU-14 limit fair, and what can an honest author still get past?

The sentence "against mistakes and accidental gaps, not a hostile author" is a fair account: every bypass I found needs
deliberate construction (`#guard_msgs (drop warning)`, a simproc named `*_aux_*macroRules*`, `r"\"`-style hiding). The
honest mistakes I tried and the result:

| Mistake | Result |
|---|---|
| forgotten `sorry` in a named theorem / `example` / `instance` | caught (audit `sorryAx`; build log; text step) |
| unfinished proof (`skip` after `constructor`) | build error, not a pass |
| `native_decide`, `decide +native`, `Lean.ofReduceBool` left from debugging | caught by word, also anonymous; hidden only behind m-2 |
| `decide +kernel` | not run; not banned, kernel-checked, no axiom (round 3: harmless) |
| new `axiom`, `opaque`, `partial` Prop-valued, `unsafe` | audit / text step |
| import of `K8sAuthz.Examples.*` into `Spec/` (also split over two lines) | caught (`spec-imports-examples-two-lines`; the layout regex and the audit) |
| module nobody imports with a named false theorem or axiom | caught (`orphan-module-axiom`; replay list built from files) |
| unproved statement as `abbrev X : Prop` without a proof, or as `def`/`structure` | `abbrev` by reading `check.sh` (Audit.lean line count), not run; `def`/`structure ... : Prop` not caught (FU-27, true) |
| theorem proved from inconsistent hypotheses, or for the wrong reason | not detectable by any such check; named in the mutation work, not in FU-14 (a one-clause addition would be fair) |
| new mirror package | m-1 |

## Question 4: what is actionable before hand-over

Before hand-over, one small commit: **m-1** (one line in `KernelReplay.lean`), **m-2** (char literal in the two scanners),
**m-3** (two words and the exemption), **m-4** (the attack file and its labels). None changes a spec statement or a proof;
none is needed for the guard's stated purpose except m-1 and m-2, which are accidental-gap cases. Everything else is an
accepted limit that is truthfully recorded: FU-14 (the sentence about reading strings is the only false claim, m-2),
FU-18, FU-27, `bv_decide` (not run here), `Lean.reduceBool` as a term (needs a hostile `rfl`).
Follow-ups, not blockers: derive the three root lists from the lakefile (m-1 root cause); share one `code_only` between the two
Python blocks; add the hypothesis-consistency limit to FU-14.

## What was checked and what was not

Checked: `git show a5d1f6b` (check.sh, KernelReplay.lean, FU-14 diff, Axioms.lean comment, attack scripts); baseline `check.sh`
on a copy; 15 real `check.sh` runs (`a1 a2 a3 a4 a5 a6 a7 b5 b7 b8 c1 c2 c3 d1 n1`; `a5`, `b5`, `b8`, `a7` failed to build for
my own errors, so they show nothing); the replay alone on a 49-module list with seven declaration kinds; `kernel-replay-test.sh`;
`check-attacks.sh` in full (baseline passes, 17 caught); the text step's scanner on `'\"'`; an independent constant count.
Not checked: `bv_decide` (no solver); `cargo test` (stubbed, `crates/` not copied); Go code; round-2 mutation tables (no Spec
statement changed since); a forged inductive through `skipKernelTC` (the replay re-adds inductives with the kernel, not
tried); `Lean.reduceBool` as a bare `rfl` term (my attempt did not build). Risk: all counts depend on Lean v4.36.0 on this host.
