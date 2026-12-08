#!/usr/bin/env python3
"""closure.py SRC_ROOT PKG... : print the transitive closure of k8s.io/* imports
(non-test .go files, linux/amd64 build tags ignored) and the non-k8s non-std imports."""
import os, re, sys
src = sys.argv[1]; todo = list(sys.argv[2:]); seen = {}; ext = {}
imp = re.compile(r'^\s*(?:[\w.]+\s+)?"([^"]+)"', re.M)
def files(p):
    d = os.path.join(src, p.replace('k8s.io/', 'k8s.io/'))
    return [os.path.join(d, f) for f in sorted(os.listdir(d)) if f.endswith('.go') and not f.endswith('_test.go')] if os.path.isdir(d) else []
def imports(path):
    t = open(path).read(); m = re.search(r'import\s*\((.*?)\)', t, re.S); out = set()
    if m: out |= set(imp.findall(m.group(1)))
    out |= set(re.findall(r'^import\s+(?:[\w.]+\s+)?"([^"]+)"', t, re.M)); return out
while todo:
    p = todo.pop()
    if p in seen: continue
    fs = files(p); seen[p] = fs
    for f in fs:
        for i in imports(f):
            if i.startswith('k8s.io/'): todo.append(i)
            elif '.' in i.split('/')[0]: ext.setdefault(i, set()).add(p)
print("k8s packages:", len(seen), "files:", sum(len(v) for v in seen.values()))
for p in sorted(seen): print("  ", p, len(seen[p]))
print("third-party imports:")
for i, s in sorted(ext.items()): print("  ", i, "<-", sorted(s)[:2])
