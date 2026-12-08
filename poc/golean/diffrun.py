#!/usr/bin/env python3
"""diffrun.py GOLEAN_BIN WIRE ORACLE.txt
ORACLE.txt lines (from `go run`): "Fn ARG VALUE" or "Fn VALUE" (no argument).
Runs each through `golean native-json-run` and compares the int result. Prints counts
(match / mismatch / non-ok status) per function, and the first few mismatches."""
import json, subprocess, sys, collections
from concurrent.futures import ThreadPoolExecutor
exe, wire, orc = sys.argv[1:4]
rows = []
for ln in open(orc):
    t = ln.split()
    if len(t) == 3: rows.append((t[0], t[1], int(t[2])))
    elif len(t) == 2: rows.append((t[0], None, int(t[1])))
def run(r):
    fn, arg, want = r
    cmd = [exe, 'native-json-run', '--input', wire, '--function', fn] + (['--arg-int', arg] if arg is not None else [])
    try: p = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired: return r, 'timeout', '>900s'
    try: o = json.loads(p.stdout.strip().splitlines()[-1])
    except Exception: return r, 'badjson', p.stdout[-200:] + p.stderr[-200:]
    if o['status'] != 'ok': return r, o['status'], json.dumps(o)[:300]
    return r, 'ok', o['values'][0]['value']
with ThreadPoolExecutor(8) as ex: res = list(ex.map(run, rows))
cnt = collections.defaultdict(collections.Counter); bad = []
for (fn, arg, want), st, got in res:
    if st != 'ok': cnt[fn]['non-ok:' + st] += 1; bad.append((fn, arg, want, st, got))
    elif int(got) == want: cnt[fn]['match'] += 1
    else: cnt[fn]['MISMATCH'] += 1; bad.append((fn, arg, want, st, got))
tot = collections.Counter()
for fn, c in sorted(cnt.items()): print(f"{fn}: {dict(c)}"); tot.update(c)
print(f"TOTAL rows={len(rows)} {dict(tot)}")
for b in bad[:5]: print("  e.g.", b)
