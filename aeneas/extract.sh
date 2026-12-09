#!/usr/bin/env bash
# Extract a slice of crates/core to Lean with Charon + Aeneas.
# Usage: aeneas/extract.sh                 (KcaCore, items from extract-items.txt)
#        aeneas/extract.sh <name> <charon --start-from pattern>... [-- <extra charon args>]
# Writes aeneas/llbc/<name>.llbc, aeneas/llbc/<name>.{charon,aeneas}.log and aeneas/Extracted/<Name>/*.lean.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tools="${AENEAS_TOOLS:-/local/home/luxask/code/aeneas-tools}"
start=(); extra=()
if [ $# -eq 0 ]; then
  name=KcaCore
  while read -r item; do
    case "$item" in
      ''|'#'*) ;;
      --*) extra+=(${item%% *} "${item#* }");;
      *) start+=(--start-from "$item");;
    esac
  done < "$here/extract-items.txt"
else
  name="$1"; shift
fi
while [ $# -gt 0 ]; do
  if [ "$1" = "--" ]; then shift; extra=("$@"); break; fi
  start+=(--start-from "$1"); shift
done
export PATH="$tools/charon/bin:$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="$here/.lake/target-charon"
mkdir -p "$here/llbc"
(cd "$here/../crates/core" && charon cargo --preset=aeneas ${start[@]+"${start[@]}"} ${extra[@]+"${extra[@]}"} \
   --dest-file "$here/llbc/$name.llbc") > "$here/llbc/$name.charon.log" 2>&1 || { echo "charon failed"; tail -n 40 "$here/llbc/$name.charon.log"; exit 1; }
out="$here/Extracted"
mkdir -p "$out"
"$tools/aeneas/bin/aeneas" -backend lean -split-files -no-progress-bar -subdir "$name" -dest "$out" \
  "$here/llbc/$name.llbc" > "$here/llbc/$name.aeneas.log" 2>&1 || { echo "aeneas failed"; tail -c 4000 "$here/llbc/$name.aeneas.log"; exit 1; }
grep -cE "Error|Warn" "$here/llbc/$name.aeneas.log" || true
if [ "$name" = KcaCore ]; then python3 "$here/scripts/gen-externals.py"; fi
ls "$out/$name"
