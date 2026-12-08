#!/usr/bin/env python3
"""wirestats.py WIRE.json : size/decl counts of a golean wire and, for the root package
(id.package == ""), one line per declaration: ok or STUB(quarantine cause).
Also per-package counts for every other (imported) package."""
import json, sys, collections
w = json.load(open(sys.argv[1]))
fs = [('func', f) for f in w['funcs']] + [('method', m) for m in w['methods']]
def label(f):
    n = f['id']['name'] if isinstance(f.get('id'), dict) else f.get('name', '?')
    return (f['recvType'] + '.' if f.get('recvType') else '') + n
def pkg(f):
    p = f['id'].get('package', '') if isinstance(f.get('id'), dict) else ''
    if p: return p
    r = f.get('recvType') or ''
    return r.rsplit('.', 1)[0] if '.' in r else ''
def is_root(k, f):
    # methods: receiver type is declared in the root package; funcs: unqualified name
    if k == 'method': return (f.get('recvType') or '').startswith(w['package'] + '.')
    return '.' not in label(f) and '/' not in label(f) and not label(f).startswith(('$', 'goleanShim'))
print(f"package={w['package']} funcs={len(w['funcs'])} methods={len(w['methods'])} types={len(w['types'])} quarantined={sum('unsupported' in f for _, f in fs)}")
per = collections.defaultdict(lambda: [0, 0])
for k, f in fs:
    p = pkg(f); per[p][0] += 1; per[p][1] += 'unsupported' in f
for p, (n, s) in sorted(per.items()): print(f"  pkg {p or '(root)'}: {n} decls, {s} quarantined")
print("root package (%s) declarations:" % w["package"])
for k, f in fs:
    if is_root(k, f):
        print(("  STUB " if 'unsupported' in f else "  ok   ") + k.ljust(7) + label(f) + (" :: " + f['unsupported'][:150] if 'unsupported' in f else ""))
