#!/usr/bin/env python3
"""verbatim.py K8S_EXPORT ISOLATED_TREE: independent check of the isolate tool's claim that it
only DELETES upstream text, apart from the import block and the edits it lists.

For every .go file under ISOLATED_TREE/src (except pociter) the upstream file is found and
compared line by line (difflib). Prints the number of lines kept, and every line of the
isolated file that is not an upstream line in order ("added"), split into: import block lines,
and others. The others must be exactly the edits recorded in ISOLATION.txt."""
import difflib, os, sys

tree, out = sys.argv[1], sys.argv[2]
orig = {}
for base in ("staging/src", "vendor"):
    root = os.path.join(tree, base)
    for d, _, files in os.walk(root):
        rel = os.path.relpath(d, root)
        orig.setdefault(rel.replace(".", "_"), d)

kept = added_import = 0
other = []
nfiles = 0
for d, _, files in sorted(os.walk(os.path.join(out, "src"))):
    rel = os.path.relpath(d, os.path.join(out, "src"))
    for f in sorted(files):
        if not f.endswith(".go") or rel == "pociter":
            continue
        up = os.path.join(orig[rel], f)
        a = open(up).read().split("\n")
        b = open(os.path.join(d, f)).read().split("\n")
        nfiles += 1
        in_import = False
        for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
            if tag == "equal":
                kept += j2 - j1
        # walk the isolated file to classify the lines that are not upstream lines
        sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
        new = set()
        for tag, i1, i2, j1, j2 in sm.get_opcodes():
            if tag in ("replace", "insert"):
                new.update(range(j1, j2))
        for j, line in enumerate(b):
            if line.startswith("import ("):
                in_import = True
            if j in new:
                if in_import or line.strip() == "":
                    added_import += 1
                else:
                    other.append(f"{rel}/{f}:{j+1}: {line.strip()[:150]}")
            if in_import and line.startswith(")"):
                in_import = False

print(f"{nfiles} files; {kept} lines are upstream lines in upstream order; "
      f"{added_import} added lines are import-block or blank lines; {len(other)} other added lines:")
for o in other:
    print("  " + o)
