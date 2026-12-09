#!/usr/bin/env python3
"""Layout of lean/CedarK8s, the same rule as lean/K8sAuthz: statements (abbrev ... : Prop) and definitions in
Spec/, proofs in Proofs/, examples in Examples/; every statement has a line in Proofs/Audit.lean and every
audited proof and every theorem under Examples/ has a '#print axioms' line in lean/scripts/Axioms.lean.
Only CedarK8s/Adapter.lean may import Cedar.TPE / Cedar.Thm.TPE (checked by check.sh)."""
import re, pathlib, sys

def code_only(s):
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
        if ch == '"': in_str = True; i += 1; continue
        out.append(ch); i += 1
    return "".join(out)

root = pathlib.Path("lean/CedarK8s")
bad, statements = [], []
for p in sorted((root / "Spec").rglob("*.lean")) + [root / "Spec.lean"]:
    if not p.exists(): continue
    text = code_only(p.read_text())
    for n, line in enumerate(text.split("\n"), 1):
        m = re.match(r"^\s*(?:(?:public|private|meta)\s+)*import\s+(?:all\s+)?(\S+)", line)
        if m and not (m.group(1).startswith("CedarK8s.Spec.") or m.group(1) == "CedarK8s.Adapter"
                      or m.group(1).startswith("K8sAuthz.Spec.")):
            bad.append(f"{p}:{n}: Spec may import only CedarK8s.Spec.*, CedarK8s.Adapter, K8sAuthz.Spec.* (found {m.group(1)})")
        m = re.search(r"(?<![A-Za-z0-9_.'])(theorem|lemma|example|axiom)(?![A-Za-z0-9_.'])", line)
        if m:
            bad.append(f"{p}:{n}: no {m.group(1)} under CedarK8s/Spec/ (state a Prop, prove it under Proofs/)")
    for m in re.finditer(r"(?m)^([ \t]*)((?:@\[[^\]]*\]\s*)?(?:(?:private|protected|noncomputable)\s+)*)abbrev\s+([^\s:(\[{]+)(.*?):=", text, flags=re.S):
        indent, modifiers, name, signature = m.groups()
        if not re.search(r":\s*Prop\s*$", signature): continue
        n = text.count("\n", 0, m.start()) + 1
        if not re.fullmatch(r":\s*Prop", signature.strip()):
            bad.append(f"{p}:{n}: statement {name} takes parameters; quantify inside")
        else:
            statements.append(name)
audit = root / "Proofs" / "Audit.lean"
audited = re.findall(r"^example\s*:\s*([A-Za-z0-9_.']+)\s*:=\s*@?([A-Za-z0-9_.']+)",
                     code_only(audit.read_text()) if audit.exists() else "", flags=re.M)
names = [a for a, _ in audited]
for s in statements:
    if s not in names: bad.append(f"statement {s} has no line in {audit}")
if len(statements) != len(audited):
    bad.append(f"{len(statements)} statements under CedarK8s/Spec/ but {len(audited)} lines in {audit}")
printed = set(re.findall(r"^#print axioms (\S+)", pathlib.Path("lean/scripts/Axioms.lean").read_text(), flags=re.M))
wanted = [f"CedarK8s.{proof}" for _, proof in audited]
guards = 0
for p in sorted((root / "Examples").rglob("*.lean")):
    text = code_only(p.read_text())
    namespace = re.search(r"(?m)^namespace\s+(\S+)", text).group(1)
    wanted += [f"{namespace}.{n}" for n in re.findall(r"(?m)^(?:@\[[^\]]*\]\s*)?theorem\s+([^\s:(\[{]+)", text)]
    guards += len(re.findall(r"(?m)^#guard\b", text))
for w in wanted:
    if w not in printed: bad.append(f"{w} has no '#print axioms' line in lean/scripts/Axioms.lean")
if guards == 0: bad.append("no #guard under lean/CedarK8s/Examples (the end-to-end checks are gone)")
print(f"cedar statements: {len(statements)}, audited: {len(audited)}, examples+proofs in axiom audit: {len(wanted)}, evaluated checks (#guard): {guards}")
print("\n".join(bad))
sys.exit(1 if bad else 0)
