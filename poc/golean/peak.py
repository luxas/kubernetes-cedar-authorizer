#!/usr/bin/env python3
"""peak.py CMD...: run CMD, then print its exit code, wall time and the largest resident set of
any of its child processes. Exits with CMD's exit code."""
import resource, subprocess, sys, time

t = time.time()
p = subprocess.run(sys.argv[1:])
r = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"rc={p.returncode} wall={time.time() - t:.0f}s peak_rss={r.ru_maxrss / 1e6:.1f} GB (largest single process)")
sys.exit(p.returncode)
