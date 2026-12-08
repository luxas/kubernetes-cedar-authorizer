#!/usr/bin/env python3
"""failing.py BUILD_LOG LEAN_FILE...: what the build rejected among the LEAN_FILEs, sorted, one
line: the names of the theorems with an error (an error is attributed to the last `theorem`
that starts at or before its line in the file the error names), and `FILE:not-built` for a file
that lake did not build because a file it imports failed."""
import os, re, sys

log = open(sys.argv[1]).read()
bad = set()
for lean in sys.argv[2:]:
    base = os.path.basename(lean)
    mod = base[:-len(".lean")]
    starts = [(i + 1, m.group(1)) for i, line in enumerate(open(lean).read().split("\n"))
              for m in [re.match(r"theorem (\S+)", line)] if m]
    errors = [int(n) for n in re.findall(r"error: " + re.escape(base) + r":(\d+):", log)]
    for n in errors:
        names = [name for start, name in starts if start <= n]
        bad.add(names[-1] if names else f"{base} line {n}")
    if not errors and not re.search(r"(Built|Replayed) " + re.escape(mod) + r"( |$)", log, re.M):
        bad.add(f"{mod}:not-built")
print(" ".join(sorted(bad)))
