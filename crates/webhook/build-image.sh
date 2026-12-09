#!/usr/bin/env bash
# Build the webhook image from the current checkout and tag it with the git sha, so that an image
# always names the source it was built from. A tree with uncommitted changes gets the suffix -dirty.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
sha="$(git -C "$root" rev-parse --short=12 HEAD)"
if [ -n "$(git -C "$root" status --porcelain --untracked-files=no -- crates Cargo.toml Cargo.lock spike)" ]; then
  sha="$sha-dirty"
fi
docker build -f "$root/crates/webhook/Dockerfile" -t "kca-webhook:$sha" "$root"
echo "kca-webhook:$sha"
