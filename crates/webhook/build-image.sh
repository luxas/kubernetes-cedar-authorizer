#!/usr/bin/env bash
# Build the webhook image from the current checkout and tag it with the git sha, so that an image
# always names the source it was built from. A tree with uncommitted changes gets the suffix -dirty.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# cvc5, the solver of the reads, a static build: downloaded once, checked, and copied into the build context
cvc5_version=1.4.1
cvc5_archive_sha256=2f8efe58fe27ba7bccbb504533f690b9312d69da14192712460e4a19231f02a1
cvc5_dir="$root/crates/webhook/cvc5"
if [ ! -x "$cvc5_dir/cvc5" ]; then
  mkdir -p "$cvc5_dir"
  work="${KIROCREW_SCRATCH:-${TMPDIR:-/tmp}}/cvc5-download"
  mkdir -p "$work"
  curl -fsSL -o "$work/cvc5.zip" "https://github.com/cvc5/cvc5/releases/download/cvc5-$cvc5_version/cvc5-Linux-x86_64-static.zip"
  echo "$cvc5_archive_sha256  $work/cvc5.zip" | sha256sum -c - >/dev/null
  unzip -q -o -j "$work/cvc5.zip" "cvc5-Linux-x86_64-static/bin/cvc5" -d "$cvc5_dir"
  chmod 0755 "$cvc5_dir/cvc5"
fi
cvc5_binary_sha256=bb4eb7d260e620d778bc864214f64c964618cebc8a391685d47a17a936d70890
echo "$cvc5_binary_sha256  $cvc5_dir/cvc5" | sha256sum -c - >/dev/null
sha="$(git -C "$root" rev-parse --short=12 HEAD)"
if [ -n "$(git -C "$root" status --porcelain --untracked-files=no -- crates Cargo.toml Cargo.lock spike)" ]; then
  sha="$sha-dirty"
fi
docker build -f "$root/crates/webhook/Dockerfile" -t "kca-webhook:$sha" "$root"
echo "kca-webhook:$sha"
