#!/usr/bin/env python3
"""stage.py K8S_TREE PKG OUTDIR [--stub STUBDIR] [--drop-file RELPATH]...
K8S_TREE holds `staging/src/k8s.io/...` and `vendor/...` exported from the
pinned kubernetes commit (git archive).  PKG (e.g. k8s.io/apiserver/pkg/authorization/authorizer)
is copied (non-test .go files) to OUTDIR as the root package; the transitive
closure of its non-stdlib imports goes to OUTDIR/<path with dots in the first
element replaced by '_'> (golean's frontend resolves only dotless local import
paths).  Import strings are the ONLY text rewritten.
--stub STUBDIR: a package found at STUBDIR/<rewritten path> replaces the real one (reported).
--only f1.go,f2.go: for the root package keep only these files.
--fmt-w-to-v: in packages under k8s.io/apiserver/pkg/authorization/ only, rewrite the verb %w to %v inside fmt.Errorf format strings
(golean's fmt model has no %w; this drops error wrapping, nothing else).
--drop-file REL: skip a staged file, REL relative to OUTDIR (reported)."""
import os, re, shutil, subprocess, sys
MATCH = os.environ['MATCHFILES']  # built from tools/matchfiles (gc file selection, linux/amd64, go1.26)
a = sys.argv[1:]; stub = None; drops = []
while '--stub' in a: i = a.index('--stub'); stub = a[i+1]; del a[i:i+2]
only = None
wtov = False
if '--fmt-w-to-v' in a: wtov = True; a.remove('--fmt-w-to-v')
while '--only' in a: i = a.index('--only'); only = a[i+1].split(','); del a[i:i+2]
while '--drop-file' in a: i = a.index('--drop-file'); drops.append(a[i+1]); del a[i:i+2]
tree, pkg, out = a
if os.path.exists(out):
    # safety: only ever delete a directory this script staged itself
    if not os.path.exists(os.path.join(out, '.deselected.txt')): sys.exit(f"refusing to delete {out}: not a staged dir")
    shutil.rmtree(out)
GO = os.environ.get('GOROOT_SRC', '')
def nonstd(p): return '.' in p.split('/')[0]
def rw(p):
    return p.replace('.', '_')  # TypeId keys reserve '.', so every dot goes
def srcdir(p):
    for c in ([os.path.join(tree, 'staging/src', p)] if p.startswith('k8s.io/') else []) + [os.path.join(tree, 'vendor', p)]:
        if os.path.isdir(c): return c
imp = re.compile(r'^\s*(?:[\w.]+\s+)?"([^"]+)"', re.M)
def rewrite(t):
    def f(m):
        s = m.group(0); p = m.group(1)
        return s.replace('"' + p + '"', '"' + rw(p) + '"') if nonstd(p) else s
    # only inside import declarations
    def blk(m): return imp.sub(f, m.group(0))
    t = re.sub(r'^import\s*\(.*?^\)', blk, t, flags=re.S | re.M)
    return re.sub(r'^import\s+(?:[\w.]+\s+)?"[^"]+"', lambda m: imp.sub(f, m.group(0)[len('import'):]) and ('import' + imp.sub(f, m.group(0)[len('import'):])), t, flags=re.M)
def imports(t):
    o = set(); m = re.search(r'^import\s*\((.*?)^\)', t, re.S | re.M)
    if m: o |= set(imp.findall(m.group(1)))
    o |= set(re.findall(r'^import\s+(?:[\w.]+\s+)?"([^"]+)"', t, re.M)); return {i for i in o if nonstd(i)}
seen, todo, stubbed, dropped, missing, deselected = set(), [pkg], [], [], [], []
while todo:
    p = todo.pop()
    if p in seen: continue
    seen.add(p)
    dst = out if p == pkg else os.path.join(out, rw(p))
    sd = os.path.join(stub, rw(p)) if stub else None
    if sd and os.path.isdir(sd) and p != pkg: d = sd; stubbed.append(p)
    else: d = srcdir(p)
    if not d: missing.append(p); continue
    os.makedirs(dst, exist_ok=True)
    sel = {os.path.basename(x) for x in subprocess.run([MATCH, d], capture_output=True, text=True, check=True).stdout.split()}
    for f in sorted(os.listdir(d)):
        if not f.endswith('.go') or f.endswith('_test.go'): continue
        if f not in sel: deselected.append(os.path.relpath(os.path.join(dst, f), out)); continue
        rel = os.path.relpath(os.path.join(dst, f), out)
        if p == pkg and only and f not in only: continue
        if rel in drops: dropped.append(rel); continue
        t = open(os.path.join(d, f)).read()
        # gc already selected this file for linux/amd64 go1.26: drop its (now vacuous) constraint lines,
        # which golean's frontend refuses by name; `//go:fix inline` is a gofix hint with no effect on the program.
        if wtov and p.startswith('k8s.io/apiserver/pkg/authorization/'): t = re.sub(r'(fmt\.Errorf\("[^"]*?)%w', lambda m: m.group(1) + '%v', t)
        t2 = re.sub(r'^(//go:build .*|// \+build .*|//go:fix .*)\n', '', t, flags=re.M)
        open(os.path.join(dst, f), 'w').write(rewrite(t2)); todo += sorted(imports(t))
print(f"gc-deselected files (not staged): {len(deselected)}")
open(os.path.join(out, '.deselected.txt'), 'w').write('\n'.join(deselected) + '\n')
print(f"staged {len(seen)-len(missing)} packages into {out}; stubbed={stubbed}; dropped={dropped}; missing={missing}")
