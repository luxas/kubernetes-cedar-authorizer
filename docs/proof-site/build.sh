#!/usr/bin/env bash
# Build the proof site from a clean checkout. Output: docs/proof-site/_out/ (static HTML).
# Needs network on the first run (Lake fetches Verso Blueprint, Cedar, ...; revisions are pinned
# in lake-manifest.json). Serve locally with:
#   python3 -m http.server --bind 127.0.0.1 --directory docs/proof-site/_out 8000
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
export PATH="$HOME/.elan/bin:$PATH"
START=$(date +%s)

# The toolchain's bundled clang needs glibc >= 2.29. On older hosts (this devbox has 2.26) fall
# back to the system gcc/ar and to the toolchain's static libs for linking Verso's precompiled
# shared libraries. Nothing here changes what is proved or rendered.
SYSROOT="$(lean --print-prefix)"
if ! "$SYSROOT/bin/clang" --version >/dev/null 2>&1; then
  echo "== toolchain clang does not run on this host; using gcc/ar and static libs"
  SHIM="$HERE/.lake/libshim"; mkdir -p "$SHIM"
  for l in c++ c++abi gmp uv; do ln -sf "$SYSROOT/lib/lib$l.a" "$SHIM/lib$l.a"; done
  export LEAN_CC=gcc LEAN_AR=ar LIBRARY_PATH="$SHIM"
fi

rm -rf _out; mkdir -p _out

echo "== lake build (lean/ proofs, Cedar TPE theorems, Verso Blueprint, site library)"
if ! lake build K8sMirror K8sAuthz CedarK8s Cedar.Thm.TPE ProofSite > _out/lake.log 2>&1; then
  grep -E "^error|✖" _out/lake.log | head -20; echo "lake build FAILED (see _out/lake.log)"; exit 1
fi
tail -n 1 _out/lake.log

echo "== render blueprint (fails if a node names a missing Lean declaration)"
lake exe vbp build > _out/vbp.log 2>&1 || { grep -E "^error|errors were" _out/vbp.log | head -20; echo "vbp build FAILED (see _out/vbp.log)"; exit 1; }
cp -r _out/site/html-multi _out/blueprint

echo "== extract facts from the compiled environment"
MODS="K8sAuthz CedarK8s Cedar.Thm.TPE $(cd ../../lean/mirror && find . -name '*.lean' | sed 's|^\./||;s|\.lean$||;s|/|.|g' | sort | tr '\n' ' ')"
# shellcheck disable=SC2086
lake env lean --run tools/Facts.lean $MODS > _out/facts.json

echo "== generate facts.html, graph.svg, graph.txt, index.html"
python3 tools/site_extras.py "$HERE"

END=$(date +%s)
{
  echo "built: $(date -u +%FT%TZ)  seconds: $((END-START))"
  echo "lean: $(lean --version)"
  echo "lake: $(lake --version)"
  echo "repo commit: $(git -C "$HERE" rev-parse --short HEAD)"
  grep -E '"(name|rev)"' lake-manifest.json | paste - - | sed 's/[ \t]\+/ /g'
  dot -V 2>&1 || true
  python3 --version
} > _out/versions.txt
cat _out/versions.txt | head -5
echo "OK: $HERE/_out/index.html"
