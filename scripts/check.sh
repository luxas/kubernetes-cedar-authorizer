#!/usr/bin/env bash
# Build and audit everything; write docs/status.md. Exit non-zero on any failure.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
cd "$ROOT"
fail=0
LOG="$(mktemp -d "${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/check.XXXXXX")"

echo "== naming lint"
scripts/check-names.sh || fail=1

echo "== lake build"
( cd lean && lake build ) >"$LOG/lake.log" 2>&1; lake_rc=$?
# an anonymous `example` proved by `sorry` or `admit` is not a constant of the environment, so the
# audit below cannot see it; Lake reports it as a warning (also when the module was cached)
if grep -qE "declaration uses .sorry." "$LOG/lake.log"; then
  echo "lake build: a declaration uses sorry:"; grep -E -B2 "declaration uses .sorry." "$LOG/lake.log" | head -6; fail=1
fi
tail -1 "$LOG/lake.log"; [ $lake_rc -eq 0 ] || fail=1

echo "== cargo test --workspace"
cargo test --workspace >"$LOG/cargo.log" 2>&1; cargo_rc=$?
[ $cargo_rc -eq 0 ] || { fail=1; tail -30 "$LOG/cargo.log"; }
rust_pass=$(grep -E '^test result' "$LOG/cargo.log" | sed -E 's/.* ([0-9]+) passed.*/\1/' | awk '{s+=$1} END {print s+0}')
rust_ign=$(grep -E '^test result' "$LOG/cargo.log" | sed -E 's/.* ([0-9]+) ignored.*/\1/' | awk '{s+=$1} END {print s+0}')
rust_fail=$(grep -E '^test result' "$LOG/cargo.log" | sed -E 's/.* ([0-9]+) failed.*/\1/' | awk '{s+=$1} END {print s+0}')
[ "${rust_pass:-0}" -gt 0 ] || { echo "VACUOUS: 0 Rust tests ran"; fail=1; }

echo "== sorry, admit and native code check (outside comments and strings)"
sorry_out=$(python3 - <<'PY'
import re, sys, pathlib
def code_only(s):
    """Blank out (nested) block comments, line comments and string literals; keep the line structure.
    Strings are recognised first, so a "/-" or "--" inside a string does not start a comment."""
    out, depth, i, in_str = [], 0, 0, False
    while i < len(s):
        ch = s[i]
        if in_str:
            if ch == "\\": i += 2; continue
            if ch == '"': in_str = False
            if ch == "\n": out.append(ch)
            i += 1; continue
        if s.startswith("/-", i): depth += 1; i += 2; continue
        if s.startswith("-/", i) and depth: depth -= 1; i += 2; continue
        if depth:
            if ch == "\n": out.append(ch)
            i += 1; continue
        if s.startswith("--", i):
            while i < len(s) and s[i] != "\n": i += 1
            continue
        if ch == "'" and i + 2 < len(s) and s[i + 2] == "'": out.append("' '"); i += 3; continue
        # raw string r"...", r#"..."#: no escapes inside
        if ch == "r" and (i == 0 or not (s[i-1].isalnum() or s[i-1] in "_'.")):
            j = i + 1
            while j < len(s) and s[j] == "#": j += 1
            if j < len(s) and s[j] == '"':
                close = '"' + "#" * (j - i - 1)
                end = s.find(close, j + 1)
                end = len(s) if end < 0 else end + len(close)
                out.append("\n" * s.count("\n", i, end)); i = end; continue
        if ch == '"': in_str = True; i += 1; continue
        out.append(ch); i += 1
    return "".join(out)
hits = []
for root in ("lean/K8sAuthz", "lean/CedarK8s", "lean/mirror"):
    for p in pathlib.Path(root).rglob("*.lean"):
        for n, line in enumerate(code_only(p.read_text()).split("\n"), 1):
            # also native code: an anonymous `example` by `native_decide` adds no constant the audit sees
            if re.search(r"\b(sorry|admit|sorryAx|native_decide|ofReduceBool|native)\b|\bdecide\s*\+native\b", line):
                hits.append(f"{p}:{n}")
            # and the ways around the kernel and the audit: user tactics and commands can build a proof
            # term (even `sorryAx`) that no word above names; `debug.*` options can skip kernel checking.
            # None of them is used in these directories.
            if re.search(r"^\s*import\s+Lean\b|\b(elab|macro|macro_rules|elab_rules|syntax|unsafe|implemented_by|extern|run_cmd|run_tac|run_elab|run_meta|tactic|command_elab|term_elab)\b|#(eval|exit|print\s+prefix)\b|^\s*attribute\b|\bset_option\s+(debug|trace\.Kernel|Elab\.async)|\bskipKernelTC\b", line):
                hits.append(f"{p}:{n} (metaprogramming or a kernel option)")
print("\n".join(hits))
PY
)
if [ -n "$sorry_out" ]; then echo "sorry found:"; echo "$sorry_out"; fail=1; sorry_n=$(echo "$sorry_out" | wc -l); else sorry_n=0; fi
echo "sorry: $sorry_n"

echo "== axioms"
# The script is run with an import of every own module added: a module that nothing imports is
# built by the Lake globs, and must be audited as well.
own_files=$(find lean/K8sAuthz lean/CedarK8s lean/K8sAuthz.lean lean/CedarK8s.lean -name '*.lean' | sort)
own_file_count=$(echo "$own_files" | wc -l)
mirror_files=$(find lean/mirror -name '*.lean' | sort)
mirror_file_count=$(echo "$mirror_files" | wc -l)
{
  grep -E '^import ' lean/scripts/Axioms.lean
  echo "$own_files" | sed -E 's|^lean/||; s|\.lean$||; s|/|.|g; s|^|import |'
  echo "$mirror_files" | sed -E 's|^lean/mirror/||; s|\.lean$||; s|/|.|g; s|^|import |'
  grep -vE '^import ' lean/scripts/Axioms.lean
} >"$LOG/AxiomsAllModules.lean"
( cd lean && lake env lean "$LOG/AxiomsAllModules.lean" ) >"$LOG/axioms.log" 2>&1 || { fail=1; cat "$LOG/axioms.log"; }
# Lean wraps a long report over several lines; join them so that every axiom name is checked
awk '/^ /{printf "%s", $0; next} {if (NR > 1) printf "\n"; printf "%s", $0} END{print ""}' "$LOG/axioms.log" >"$LOG/axioms.joined"
grep -q "reauthorize_is_sound' depends on axioms: \[propext, Classical.choice, Quot.sound\]" "$LOG/axioms.joined" \
  || { echo "reauthorize_is_sound axioms unexpected"; fail=1; }
grep -c "depends on axioms" "$LOG/axioms.joined" | sed 's/^/axiom reports: /'
if grep -E "^'K8sAuthz\." "$LOG/axioms.joined" | grep -q sorryAx; then echo "sorryAx in a K8sAuthz headline theorem"; fail=1; fi
k8s_ax=$(grep -cE "^'K8sAuthz\." "$LOG/axioms.joined")
k8s_nonstd=$(grep -E "^'K8sAuthz\." "$LOG/axioms.joined" | grep "depends on axioms" | sed 's/.*axioms: //' | tr -d '[],' | tr ' ' '\n' | grep -vxE 'propext|Classical.choice|Quot.sound|' | wc -l)
[ "$k8s_nonstd" -eq 0 ] || { echo "K8sAuthz theorem with non-standard axioms"; fail=1; }
# the audit of the compiled environment at the end of lean/scripts/Axioms.lean: every own declaration
# (not only the listed ones) is free of other axioms, Spec imports only Spec, Spec holds no proof,
# every statement is the type of a theorem
grep "environment audit" "$LOG/axioms.joined"
grep -qE "^environment audit: [1-9][0-9]* declarations in [1-9][0-9]* modules of K8sAuthz and CedarK8s, [1-9][0-9]* declarations in [1-9][0-9]* modules of the mirror, [1-9][0-9]* modules under K8sAuthz.Spec, [1-9][0-9]* statements, 0 violations$" "$LOG/axioms.joined" \
  || { echo "environment audit failed or did not run"; fail=1; }
audit_modules=$(grep -E "^environment audit:" "$LOG/axioms.joined" | sed -E 's/.* declarations in ([0-9]+) modules of K8sAuthz.*/\1/')
audit_mirror_modules=$(grep -E "^environment audit:" "$LOG/axioms.joined" | sed -E 's/.* declarations in ([0-9]+) modules of the mirror.*/\1/')
audit_statements=$(grep -E "^environment audit:" "$LOG/axioms.joined" | sed -E 's/.*, ([0-9]+) statements, .*/\1/')
[ "${audit_modules:-0}" = "$own_file_count" ] \
  || { echo "environment audit saw ${audit_modules:-0} own modules, but there are $own_file_count files under lean/K8sAuthz and lean/CedarK8s"; fail=1; }
[ "${audit_mirror_modules:-0}" = "$mirror_file_count" ] \
  || { echo "environment audit saw ${audit_mirror_modules:-0} mirror modules, but there are $mirror_file_count files under lean/mirror"; fail=1; }

echo "== kernel replay (every own declaration sent to the kernel again, lean4checker's method)"
replay_modules=$( (echo "$own_files" | sed -E 's|^lean/||'; echo "$mirror_files" | sed -E 's|^lean/mirror/||') | sed -E 's|\.lean$||; s|/|.|g')
# shellcheck disable=SC2086
( cd lean && lake env lean --run scripts/KernelReplay.lean $replay_modules ) >"$LOG/replay.log" 2>&1
grep -E "^kernel replay" "$LOG/replay.log" | head -20
grep -qE "^kernel replay: [1-9][0-9]* declarations of [1-9][0-9]* modules sent to the kernel, 0 metaprograms, ok$" "$LOG/replay.log" \
  || { echo "kernel replay failed or did not run"; tail -5 "$LOG/replay.log"; fail=1; }

echo "== Cedar import isolation"
leaks=$(grep -rlE '^import +Cedar\.(TPE|Thm\.TPE)' lean --include='*.lean' --exclude-dir=.lake | grep -v -e '^lean/CedarK8s/Adapter.lean$' -e '^lean/scripts/Axioms.lean$' || true)
[ -z "$leaks" ] || { echo "Cedar.TPE imported outside Adapter.lean: $leaks"; fail=1; }
cleaks=$(grep -rlE 'cedar_policy' crates/core --include='*.rs' | grep -v '^crates/core/src/cedar_adapter.rs$' || true)
[ -z "$cleaks" ] || { echo "cedar_policy named outside cedar_adapter.rs: $cleaks"; fail=1; }

# This step reads the source text. The audit of the compiled environment (the axioms step above)
# asks the same of the environment, where no spelling gets past. Neither counts a `def` of type
# `... → Prop` as a statement: those are the predicates and hypotheses of the spec, on purpose.
echo "== spec layout (statements in Spec/, proofs in Proofs/, examples outside)"
layout_out=$(python3 - <<'PY'
import re, pathlib

def code_only(s):
    """Blank out (nested) block comments, line comments and string literals; keep the line structure."""
    out, depth, i, in_str = [], 0, 0, False
    while i < len(s):
        ch = s[i]
        if in_str:
            if ch == "\\": i += 2; continue
            if ch == '"': in_str = False
            i += 1; continue
        if s.startswith("/-", i): depth += 1; i += 2; continue
        if s.startswith("-/", i) and depth: depth -= 1; i += 2; continue
        if depth:
            if ch == "\n": out.append(ch)
            i += 1; continue
        if s.startswith("--", i):
            while i < len(s) and s[i] != "\n": i += 1
            continue
        # raw string r"...", r#"..."#: no escapes inside
        if ch == "r" and (i == 0 or not (s[i-1].isalnum() or s[i-1] in "_'.")):
            j = i + 1
            while j < len(s) and s[j] == "#": j += 1
            if j < len(s) and s[j] == '"':
                close = '"' + "#" * (j - i - 1)
                end = s.find(close, j + 1)
                end = len(s) if end < 0 else end + len(close)
                out.append("\n" * s.count("\n", i, end)); i = end; continue
        if ch == '"': in_str = True; i += 1; continue
        out.append(ch); i += 1
    return "".join(out)

spec = pathlib.Path("lean/K8sAuthz/Spec")
bad, statements = [], []
for p in sorted(spec.rglob("*.lean")) + [pathlib.Path("lean/K8sAuthz/Spec.lean")]:
    if not p.exists(): continue
    text = code_only(p.read_text())
    for n, line in enumerate(text.split("\n"), 1):
        # every import on the line: Lean accepts several
        for m in re.finditer(r"(?<![A-Za-z0-9_.'])import\s+(?:all\s+)?(\S+)", line):
            if not m.group(1).startswith("K8sAuthz.Spec."):
                bad.append(f"{p}:{n}: Spec may import only K8sAuthz.Spec.* (found {m.group(1)})")
        # a proof or an assumption has no place under Spec/, whatever precedes the keyword on the line
        m = re.search(r"(?<![A-Za-z0-9_.'])(theorem|lemma|example|axiom)(?![A-Za-z0-9_.'])", line)
        if m:
            bad.append(f"{p}:{n}: no {m.group(1)} under Spec/ (state a Prop, prove it under Proofs/)")
    # a statement is `abbrev Name : Prop := ...`; the signature may span lines
    # the namespace in force at each line, so that statements are matched by their full name
    namespace_at, stack = [], []
    for line in text.split("\n"):
        mm = re.match(r"^\s*namespace\s+(\S+)", line)
        if mm: stack.append(mm.group(1))
        mm = re.match(r"^\s*end\s+(\S+)\s*$", line)
        if mm and stack and stack[-1] == mm.group(1): stack.pop()
        namespace_at.append(".".join(stack))
    for m in re.finditer(r"(?m)^([ \t]*)((?:@\[[^\]]*\]\s*)?(?:(?:private|protected|noncomputable)\s+)*)abbrev\s+([^\s:(\[{]+)(.*?):=", text, flags=re.S):
        indent, modifiers, name, signature = m.groups()
        namespace = namespace_at[text.count("\n", 0, m.start())]
        name = re.sub(r"^K8sAuthz\.", "", ".".join(x for x in (namespace, name) if x))
        if not re.search(r":\s*\(?\s*(?:Prop|Sort 0)\s*\)?\s*$", signature): continue
        n = text.count("\n", 0, m.start()) + 1
        if not re.fullmatch(r":\s*\(?\s*(?:Prop|Sort 0)\s*\)?", signature.strip()):
            bad.append(f"{p}:{n}: statement {name} takes parameters; quantify inside so that Proofs/Audit.lean can name it")
        elif "private" in modifiers:
            bad.append(f"{p}:{n}: statement {name} is private, so Proofs/Audit.lean cannot name it")
        else:
            statements.append(name)
audit = pathlib.Path("lean/K8sAuthz/Proofs/Audit.lean")
audit_text = code_only(audit.read_text()) if audit.exists() else ""
audited = re.findall(r"^example\s*:\s*([A-Za-z0-9_.']+)\s*:=\s*@?([A-Za-z0-9_.']+)", audit_text, flags=re.M)
audited_names = [a for a, _ in audited]
# Audit.lean is in namespace K8sAuthz; a line names a statement relative to it, and an `open`
# namespace may shorten it, so a line matches a statement if it is a suffix of the full name.
matched = set()
for s in statements:
    hits = [a for a in audited_names if (a == s or s.endswith("." + a)) and a not in matched]
    if not hits:
        bad.append(f"statement {s} has no line in lean/K8sAuthz/Proofs/Audit.lean")
    else:
        matched.add(max(hits, key=len))
for a in audited_names:
    if audited_names.count(a) > 1:
        bad.append(f"{a} has more than one line in lean/K8sAuthz/Proofs/Audit.lean")
if len(statements) != len(audited):
    bad.append(f"{len(statements)} statements under Spec/ but {len(audited)} lines in Proofs/Audit.lean")
# every audited proof and every theorem under Examples/ is in the axiom audit
axioms_text = code_only(pathlib.Path("lean/scripts/Axioms.lean").read_text())
printed = set(re.findall(r"^#print axioms (\S+)", axioms_text, flags=re.M))
wanted = [f"K8sAuthz.{proof}" for _, proof in audited]
for p in sorted(pathlib.Path("lean/K8sAuthz/Examples").rglob("*.lean")):
    wanted += [f"K8sAuthz.Examples.{name}" for name in
               re.findall(r"(?m)^\s*(?:@\[[^\]]*\]\s*)?(?:(?:private|protected|noncomputable|nonrec)\s+)*(?:theorem|lemma)\s+([^\s:(\[{]+)", code_only(p.read_text()))]
for w in wanted:
    if w not in printed:
        bad.append(f"{w} has no '#print axioms' line in lean/scripts/Axioms.lean")
print(f"statements: {len(statements)}, audited: {len(audited)}")
print("\n".join(bad))
PY
)
echo "$layout_out" | head -1
spec_statements=$(echo "$layout_out" | head -1 | sed -E 's/statements: ([0-9]+),.*/\1/')
layout_bad=$(echo "$layout_out" | tail -n +2 | grep -v '^$' || true)
[ -z "$layout_bad" ] || { echo "$layout_bad"; fail=1; }
# the compiled environment and the source text must agree on what a statement is
[ "${audit_statements:-0}" = "${spec_statements:-x}" ] \
  || { echo "the environment has ${audit_statements:-0} statements under Spec, the source text ${spec_statements:-none}: write every statement as 'abbrev Name : Prop :='"; fail=1; }

mods=$(find lean/mirror -name '*.lean' | wc -l)
thms=$(grep -rhE '^theorem ' lean/mirror --include='*.lean' | wc -l)
thms_all=$(grep -rhE '^(@\[[^]]*\] )?(private |protected )?(theorem|lemma) ' lean/mirror lean/K8sAuthz lean/CedarK8s --include='*.lean' | wc -l)
axs=$(grep -rhE '^axiom ' lean/mirror --include='*.lean' | wc -l)
own_mods=$(find lean/K8sAuthz lean/CedarK8s -name '*.lean' | wc -l)
k8s_thms=$(grep -rhE '^(@\[[^]]*\] )?(private |protected )?(theorem|lemma) ' lean/K8sAuthz --include='*.lean' | wc -l)
k8s_ex=$(grep -rhE '^example' lean/K8sAuthz --include='*.lean' --exclude=Audit.lean | wc -l)
if [ $fail -eq 0 ]; then verdict=PASS; else verdict=FAIL; fi

cat > docs/status.md <<EOT
# Status (generated by scripts/check.sh; do not edit)

Verdict: **$verdict**

| Item | Value |
|---|---|
| Lean toolchain | $(cat lean/lean-toolchain) |
| cedar-spec pin | $(grep -m1 'rev =' lean/lakefile.toml | cut -d'"' -f2) |
| \`lake build\` | $([ $lake_rc -eq 0 ] && echo ok || echo FAILED) |
| Mirror modules (\`lean/mirror\`) | $mods (STATUS.md claims 23, see lean/mirror/ADAPTATIONS.md) |
| Mirror theorems (\`^theorem \`) | $thms (STATUS.md: 347) |
| Theorems incl. \`@[..]\`/private, mirror + K8sAuthz + CedarK8s | $thms_all |
| Mirror axiom declarations | $axs (STATUS.md: 2) |
| Own Lean modules (K8sAuthz, CedarK8s) | $own_mods |
| K8sAuthz theorems / examples | $k8s_thms / $k8s_ex |
| Statements under \`lean/K8sAuthz/Spec/\`, each with a proof in \`Proofs/Audit.lean\` | ${spec_statements:-0} |
| K8sAuthz headline theorems audited (standard axioms only) | $k8s_ax |
| \`sorry\` outside comments | $sorry_n |
| Rust tests passed / ignored / failed | ${rust_pass:-0} / ${rust_ign:-0} / ${rust_fail:-0} |

## Axiom audit

\`\`\`
$(cat "$LOG/axioms.log")
\`\`\`
EOT
echo "== summary ($verdict)"; cat docs/status.md
exit $fail
