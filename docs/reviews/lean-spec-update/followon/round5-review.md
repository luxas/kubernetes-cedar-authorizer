# Round 5 review: `kca-2-union-bridge` at `c02c852`

Read only (`git status` clean, HEAD `c02c852`). Experiments on copies under `$KIROCREW_SCRATCH/r5/`
(= `/home/luxask/.kiro/crew/scratch/c320b947/r5/`): `base/` (copy of the worktree: `lean/` with `.lake`,
`scripts/`, `docs/`, top-level files), `run.sh NAME` (copy of `base`, round-4 witness overlay from `atts/`, real
`scripts/check.sh`, stub `cargo`), `results.txt`, `logs/`, `sc/` (scanner comparison), `ca/` (partial `check-attacks.sh`).
Unavailable MCP server: `chorus` (failed to start, not needed).

Findings: **BLOCKER 0, MAJOR 0, MINOR 0.** Nothing actionable is left before hand-over.

## Findings

None. Two observations that are not findings (accepted limits, already inside FU-14's "not a hostile author"):

- The scanner blanks the whole of `s!"...{ code }..."` as one string, so code inside an interpolation hole is not
  scanned (`def h := s!"a{"b"}" native_decide` is handled, `s!"{by native_decide}"` is not). It needs a deliberate,
  absurd construction and the build log, audit and replay still see the result. Not in the tree (grep). No action.
- `check-attacks.sh` reaches the replay's "forged declaration is rejected" path only through
  `mutations/kernel-replay-test.sh`, not through `check.sh`, because the text step stops `run_cmd` first. The log's
  step labels say so truthfully (`run-cmd-false-theorem` is shown as "sorry, admit and native code check"). No action.

## Question 1: m-1 to m-4 of round 4

| Round 4 | State at `c02c852` | Evidence (real `check.sh` on a full copy) |
|---|---|---|
| m-1 replay skips a module outside `ownRoots` | **fixed**, on the intended step | `n1` re-built by hand (module `newpkg/x.lean`, `newpkg` added to `lakefile.toml` and `Axioms.lean`, `KernelReplay.lean` untouched): rc 1; audit sees 2358 declarations in 22 mirror modules (passes), then "kernel replay violation: [newpkg.x] are not under the roots [...]; add the new root to `ownRoots`", "kernel replay: FAILED", "kernel replay failed or did not run". The printed count is now `replayedModules.size` (46 on the clean tree, modules that own a constant), not the argument count. |
| m-2 `'\"'` blinds the text step | **fixed**, on the intended step | `d1` (`'\"'`, then `native_decide`, then a string): rc 1, "sorry found: ...Cheat12.lean:3". Same for the layout step, which now shares the scanner. |
| m-3 `#guard_msgs` not banned; exemption by name | **fixed**, on the intended step | `a2` (`#guard_msgs (drop warning) in ... by stop skip`): rc 1, text step "Cheat2.lean:2 (metaprogramming or a kernel option)". `c1` (`def evil_aux_macroRules : MacroM Unit`): replay now reports both `evil_aux_macroRules` and `evil2` as metaprograms (round 4: only `evil2`). `c2` (simproc under that name): rc 1, text step "Cheat10.lean:4" (and the build log). `c3` (simproc plus `#guard_msgs`, the composition that passed `check.sh` in round 4): rc 1, text step at lines 4 and 7. |
| m-4 attacks did not reach their rule, label hid the step | **fixed, truthfully recorded** | `label()` prints the first failing `==` header with the first failure line; `grep violation` mismatch is gone. The new `import Cedar.Spec` attacks build (`elab-anonymous-sorry`: build log "declaration uses sorry"; `run-cmd-false-theorem`: text step). I re-ran 8 of the 22 attacks (`elab-anonymous-sorry`, `anonymous-example-stop`, `run-cmd-false-theorem` and the five round-4 ones) through the script itself, on a copy: baseline passes, all caught, with exactly the steps and messages of `check-attacks-results.log`. The other 14 were not re-run (unchanged attacks; the 22-line log is consistent with the script). |

Also re-run on the new tree: `a1` (`stop skip` anonymous) and `a6` rc 1 at "lake build: a declaration uses sorry"; `a3`, `a4`
(raw strings) rc 1 at the text step. The round-3 fixes still hold.

## Question 2: did `c02c852` break anything?

- **Clean tree:** `scripts/check.sh` rc 0. Audit "1581 declarations in 29 modules of K8sAuthz and CedarK8s, 2357 declarations
  in 21 modules of the mirror, 9 modules under K8sAuthz.Spec, 61 statements, 0 violations". Replay "3938 declarations of 46
  modules sent to the kernel, 0 metaprograms, ok": 3938 equals round 4's figure, so the narrower `notation` exemption
  (type exactly `Lean.Macro`) still passes the two `local notation` rules in `mirror/encoding/encoding_properties.lean`.
  The layout step reports "statements: 61, audited: 61", as before.
- **Shared scanner against the two old copies:** I extracted both old `code_only` functions from `a5d1f6b:scripts/check.sh` and
  ran old text copy, old layout copy and `scripts/code_only.py` over all 48 `.lean` files of `lean/K8sAuthz`, `lean/CedarK8s`
  and `lean/mirror`: the blanked text is byte-identical to the old text copy in every file (0 differences), and the line
  count equals the old layout copy's. So no word is lost on the real tree and the layout step sees the same statements.
- **Prime followed by a quote:** `CHAR` is only tried when the previous character is not an identifier character
  (`alnum _ ' . ! ?`). Checked by hand: `exact h' "s" native_decide` keeps `h'` and `native_decide` and blanks `"s"`;
  `x'\n native_decide`, `α₁' 'a' sorry` and `(h')'"' sorry "` keep `sorry`/`native_decide` visible. Char forms `'a'`, `'\''`,
  `'\\'`, `'\n'`, `'\x41'`, `'\u{3bb}'`, `'λ'`, `'"'` are blanked and cannot swallow code (the match is at most one
  character or one escape). A string gap (`"a\<newline>b"`) now keeps its newline, so line numbers in messages stay right.
- **Replay:** the new `notOwn` guard runs before `importModules`; it only refuses, so it cannot hide a declaration. The
  modules list comes from the files (`check.sh:92`), so a new package that is not in `ownRoots` fails there, one that is
  missing from the audit list fails the count (`check.sh:86-89`, as FU-30 says).
- **Docs:** FU-14 and FU-30 match the code (ban list `#guard_msgs`, `simproc`, `dsimproc`; three root lists; the hypothesis
  consistency limit). README of `mutations/` describes the attacks that exist.

## Question 3: is anything actionable left?

No. Everything left is an accepted, recorded limit: FU-14 (hostile author; `bv_decide`; hypothesis consistency), FU-18,
FU-27 and FU-30 (three root lists, now failing loudly on the replay side instead of silently). A hand-over can go ahead.

## What was checked and what was not

Checked: `git show c02c852` in full (check.sh, `code_only.py`, `KernelReplay.lean`, `check-attacks.sh` and its log,
FOLLOWUPS diff, README diff); baseline `check.sh` on a full copy; real `check.sh` runs of `n1 d1 a1 a2 a3 a4 a6 c1 c2 c3`
(all rc 1 at the intended step); scanner equivalence on 48 files; 13 hand-made scanner inputs; 8 attacks through
`check-attacks.sh` on a copy.
Not checked: the other 14 attacks of `check-attacks.sh` (unchanged); `cargo test` (stubbed); Go code; `bv_decide` (no
solver); code inside `s!"{...}"` holes (observation above); non-ASCII identifier characters that are not `alnum` in
Python's sense before a prime (none in the tree, the equivalence run shows no difference). Risk: all counts depend on
Lean v4.36.0 on this host.
