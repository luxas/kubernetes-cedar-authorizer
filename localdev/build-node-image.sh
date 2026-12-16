#!/usr/bin/env bash
# Build the kind node image for the pinned Kubernetes prerelease from its release tarball.
# The tarball is downloaded here and checked against the pinned sha512 before kind sees it.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=versions.env
source "$here/versions.env"
if docker image inspect "$NODE_IMAGE" >/dev/null 2>&1; then
  echo "node image $NODE_IMAGE already present"
  exit 0
fi
have_kind="$(kind version | awk '{print $2}')"
[ "$have_kind" = "$KIND_VERSION" ] || { echo "need kind $KIND_VERSION, found $have_kind" >&2; exit 1; }
tmp="$(mktemp -d "${TMPDIR:-/tmp}/kca-node-XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL -o "$tmp/kubernetes-server-linux-amd64.tar.gz" "$KUBERNETES_SERVER_URL"
got="$(sha512sum "$tmp/kubernetes-server-linux-amd64.tar.gz" | cut -d' ' -f1)"
[ "$got" = "$KUBERNETES_SERVER_SHA512" ] || { echo "sha512 mismatch: $got" >&2; exit 1; }
kind build node-image --type file --base-image "$KIND_BASE_IMAGE" --image "$NODE_IMAGE" \
  "$tmp/kubernetes-server-linux-amd64.tar.gz"
