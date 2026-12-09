#!/usr/bin/env bash
# Mutation check: apply one textual change to a Rust file of crates/core, re-extract with
# Charon + Aeneas, build the proofs, and report KILLED (the proofs no longer build) or SURVIVED.
# The Rust file and aeneas/Extracted are restored on exit, whatever happens.
# Usage: aeneas/scripts/mutate.sh <file under crates/core/src> <old text> <new text>
set -uo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
repo="$(cd "$here/.." && pwd)"
file="$repo/crates/core/src/$1"; old="$2"; new="$3"
restore() { git -C "$repo" checkout -q -- "crates/core/src/$1" aeneas/Extracted; }
trap 'restore "$1"' EXIT
python3 - "$file" "$old" "$new" <<'EOF' || { echo "NOT APPLIED: old text not found exactly once"; exit 2; }
import sys
path, old, new = sys.argv[1:4]
s = open(path).read()
if s.count(old) != 1:
    sys.exit(1)
open(path, "w").write(s.replace(old, new))
EOF
if ! (cd "$repo" && cargo build -q -p kca-core >/dev/null 2>&1); then echo "NOT APPLIED: the mutant does not compile"; exit 2; fi
"$here/extract.sh" > "$here/.lake/mutate-extract.log" 2>&1 || { echo "EXTRACTION FAILED (see .lake/mutate-extract.log)"; exit 3; }
source "$here/scripts/env.sh"
if (cd "$here" && lake build KcaAeneas > "$here/.lake/mutate-build.log" 2>&1); then
  echo "SURVIVED"
else
  echo "KILLED: $(grep -m1 '^error' "$here/.lake/mutate-build.log" | cut -c1-160)"
fi
