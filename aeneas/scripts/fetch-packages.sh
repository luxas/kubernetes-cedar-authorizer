#!/usr/bin/env bash
# Shallow-clone every Lake dependency of the Aeneas proof project at its pinned rev, so that Lake
# finds them in .lake/packages and does not do full clones (disk is tight on the dev host).
# Each package is its own git repository, so no Lake git command can fall through to this repo.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
pk="$here/.lake/packages"
mkdir -p "$pk"
clone() { # name url rev
  local d="$pk/$1"
  if [ -d "$d/.git" ] && [ "$(git -C "$d" rev-parse HEAD)" = "$3" ]; then return; fi
  rm -rf "$d"; mkdir -p "$d"
  git -C "$d" init -q
  git -C "$d" remote add origin "$2"
  git -C "$d" fetch -q --depth 1 origin "$3"
  git -C "$d" checkout -q FETCH_HEAD
  echo "$1 $(git -C "$d" rev-parse HEAD)"
}
clone aeneas https://github.com/AeneasVerif/aeneas 0a8562fa5bf989a4ecfd7d89af51f6b70509142b
clone mathlib https://github.com/leanprover-community/mathlib4.git fc4f59e577feb1a4956671bc04ac18aaaf8cd842
clone plausible https://github.com/leanprover-community/plausible 054b228ce0ac61d767c6e71ba73a24728f191b72
clone LeanSearchClient https://github.com/leanprover-community/LeanSearchClient 4fb58e749ef3fc0395fe274f6cab70c2ea85f1c9
clone importGraph https://github.com/leanprover-community/import-graph 8370c640afcd1cc3fb1cb9bf1560cc66eafee5e0
clone proofwidgets https://github.com/leanprover-community/ProofWidgets4 2f0f3520daeac2d9310ff25b7a877a0e5cdaa203
clone aesop https://github.com/leanprover-community/aesop 66ff77cf0c4c898799e4b94d14db55f7a02d0c5a
clone Qq https://github.com/leanprover-community/quote4 ff055a2fcc835935e0ae607339b455a5f5896b4b
clone batteries https://github.com/leanprover-community/batteries b4b25a3886a16daacaf6615c2eea7170a6e8f458
clone Cli https://github.com/leanprover/lean4-cli 50810f72af7618bee62fe9800dc26e806c188703
clone Cedar https://github.com/cedar-policy/cedar-spec 7d6298b054e70b2152c379d0b89e045b80d5a37b
