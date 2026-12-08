#!/usr/bin/env bash
# Attacks on scripts/check.sh: each one hides a proof gap in a spelling that a source-text check
# can miss, on a scratch copy of the repository (lean/ with its Lake cache, scripts/, docs/;
# cargo is replaced by a stub, the Lean steps are real). Every attack must make check.sh fail.
# Usage: check-attacks.sh [scratch dir]
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
WORK="${1:-$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/check-attacks.XXXXXX")}"
mkdir -p "$WORK/bin"
printf '#!/bin/sh\necho "test result: ok. 1 passed; 0 failed; 0 ignored"\n' > "$WORK/bin/cargo"; chmod +x "$WORK/bin/cargo"
fresh() {
  rm -rf "$WORK/repo"; mkdir -p "$WORK/repo"
  (cd "$ROOT" && tar cf - --exclude=./target --exclude=./docs/proof-site --exclude=./.git . ) | (cd "$WORK/repo" && tar xf -)
}
# the step of check.sh that failed first ("== ..." header) and its first failure message
label() {
  awk '/^== /{h=$0} /violation:|sorry found|declaration uses|has no |has more|saw |FAILED|failed or did not run|error:|unexpected|non-standard|outside Adapter|the source text/{print h " | " $0; exit}' "$1" | cut -c1-180
}
attack() { # name, python body run in the copy
  fresh
  (cd "$WORK/repo" && python3 -c "$2")
  if (cd "$WORK/repo" && PATH="$WORK/bin:$PATH" KIROCREW_SCRATCH="$WORK" scripts/check.sh > "$WORK/$1.log" 2>&1); then
    echo "PASSED (not caught): $1"
  else
    echo "caught: $1 ($(label "$WORK/$1.log"))"
  fi
}
P='from pathlib import Path
def app(f, t): p = Path(f); p.write_text(p.read_text() + t)
def rep(f, a, b):
    p = Path(f); s = p.read_text(); assert a in s, a; p.write_text(s.replace(a, b, 1))
'
fresh; (cd "$WORK/repo" && PATH="$WORK/bin:$PATH" KIROCREW_SCRATCH="$WORK" scripts/check.sh > "$WORK/baseline.log" 2>&1) && echo "baseline passes" || echo "BASELINE FAILS"
attack mirror-admit "$P"'app("lean/mirror/authorizer/interfaces.lean", "\ntheorem attackAdmit : (1 : Nat) = 2 := by admit\n")'
attack mirror-sorryAx "$P"'app("lean/mirror/authorizer/interfaces.lean", "\ntheorem attackSorryAx : (1 : Nat) = 2 := sorryAx _ false\n")'
attack mirror-axiom "$P"'app("lean/mirror/authorizer/interfaces.lean", "\naxiom attackAxiom : False\n")'
attack mirror-native-decide "$P"'app("lean/mirror/authorizer/interfaces.lean", "\ntheorem attackNative : (2 : Nat) + 2 = 4 := by native_decide\n")'
attack mirror-sorry-after-string "$P"'app("lean/mirror/authorizer/interfaces.lean", "\ndef attackString : String := \"/-\"\ntheorem attackHidden : (1 : Nat) = 2 := by sorry\n")'
attack audit-line-twin "$P"'rep("lean/K8sAuthz/Proofs/Audit.lean", "example : ConditionsAwareDecision.PartiallyEvaluateGood := @ConditionsAwareDecision.partiallyEvaluate_good\n", "example : ConditionsMap.PartiallyEvaluateGood := @ConditionsMap.partiallyEvaluate_good\n")'
attack orphan-module-axiom "$P"'Path("lean/K8sAuthz/Proofs/Orphan.lean").write_text("axiom K8sAuthz.orphanAxiom : False\n")'
attack spec-imports-examples-two-lines "$P"'rep("lean/K8sAuthz/Spec/Union.lean", "import K8sAuthz.Spec.Authorizer\n", "import K8sAuthz.Spec.Authorizer\nimport\n  K8sAuthz.Examples.NonVacuity\n")'
attack anonymous-example-admit "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\nexample : (1 : Nat) = 2 := by admit\n")'
attack anonymous-example-native "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\nexample : (2 : Nat) + 2 = 4 := by decide +native\n")'
attack anonymous-example-sorry-in-audit "$P"'app("lean/K8sAuthz/Proofs/Audit.lean", "\nexample : (1 : Nat) = 2 := by exact sorry\n")'
attack elab-false-theorem "$P"'Path("lean/K8sAuthz/Examples/Cheat.lean").write_text("import Lean\nopen Lean Elab Tactic in\nelab \"cheat\" : tactic => do (← getMainGoal).assign (mkConst ``rfl [levelOne])\nset_option debug.skipKernelTC true in\ntheorem K8sAuthz.Examples.falseTheorem : (1 : Nat) = 2 := by cheat\n")'
attack elab-anonymous-sorry "$P"'Path("lean/K8sAuthz/Examples/Cheat.lean").write_text("import Cedar.Spec\nopen Lean Elab Tactic in\nelab \"hidden\" : tactic => do (← getMainGoal).assign (mkApp2 (mkConst (Name.mkSimple (\"sor\" ++ \"ryAx\")) [levelZero]) (← getMainTarget) (mkConst ``Bool.true))\nexample : (1 : Nat) = 2 := by hidden\n")'
attack anonymous-native-config "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\nexample : (2 : Nat) + 2 = 4 := by decide (config := { native := true })\n")'
# round 3: the build-log rule, run_cmd without banned words, raw strings that blind the text step,
# and a false theorem added without the kernel (caught by the kernel replay)
attack anonymous-example-stop "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\nexample : (1 : Nat) = 2 := by stop skip\n")'
attack raw-string-hides-native "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\ndef rawString : String := r\"\\\"\nexample : (2 : Nat) + 2 = 4 := by native_decide\n")'
attack run-cmd-false-theorem "$P"'Path("lean/K8sAuthz/Examples/Cheat.lean").write_text("import Cedar.Spec\nopen Lean Elab Command in\nrun_cmd liftCoreM <| withOptions (fun o => o.setBool `debug.skipKernelTC true) <| addDecl (.thmDecl { name := `K8sAuthz.Examples.forged, levelParams := [], type := mkApp3 (mkConst ``Eq [levelOne]) (mkConst ``Nat) (mkNatLit 1) (mkNatLit 2), value := mkApp2 (mkConst ``Eq.refl [levelOne]) (mkConst ``Nat) (mkNatLit 1) })\n")'
# round 4: a mirror package missing from the replay's roots, a char literal that blinds the text step,
# `#guard_msgs` swallowing the build log, a metaprogram named like a `notation` rule, a simproc
attack new-mirror-package "$P"'Path("lean/mirror/newpkg").mkdir(); Path("lean/mirror/newpkg/x.lean").write_text("theorem newpkgOk : (1 : Nat) = 1 := rfl\n"); rep("lean/lakefile.toml", "\"cel\"]\nglobs = [", "\"cel\", \"newpkg\"]\nglobs = [\"newpkg.+\", "); rep("lean/scripts/Axioms.lean", "`conditionsenforcer, `cel]", "`conditionsenforcer, `cel, `newpkg]")'
attack char-literal-hides-native "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\ndef quoteChar : Char := '"'"'\\\"'"'"'\nexample : (2 : Nat) + 2 = 4 := by native_decide\ndef tail : String := \"x\"\n")'
attack guard-msgs-swallows-sorry "$P"'app("lean/K8sAuthz/Examples/Counterexamples.lean", "\n#guard_msgs (drop warning) in\nexample : (1 : Nat) = 2 := by stop skip\n")'
attack metaprogram-named-like-notation "$P"'Path("lean/K8sAuthz/Examples/Cheat.lean").write_text("import Cedar.Spec\nopen Lean in\ndef evil_aux_macroRules : MacroM Unit := pure ()\n")'
attack simproc-sorry "$P"'Path("lean/K8sAuthz/Examples/Cheat.lean").write_text("import Cedar.Spec\nopen Lean Meta in\nsimproc evil ((_ : Nat) + _) := fun e => do\n  let s := Expr.const (Name.mkSimple (\"sor\" ++ \"ryAx\")) [Level.zero]\n  return .done { expr := mkNatLit 0, proof? := some (mkApp2 s (← mkEq e (mkNatLit 0)) (mkConst ``Bool.false)) }\n#guard_msgs (drop warning) in\nexample : (1 : Nat) + 1 = 0 := by simp only [evil]\n")'
