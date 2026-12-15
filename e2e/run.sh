#!/usr/bin/env bash
# Builds the webhook image and runs the end-to-end cases (see README.md). Extra arguments go to harness/run.py.
set -euo pipefail
cd "$(dirname "$0")/.."
NODE_IMAGE="${NODE_IMAGE:-kindest/node:luxas_conditional_authz_4_latest}"
if ! docker image inspect "${NODE_IMAGE}" >/dev/null 2>&1; then
  echo "node image ${NODE_IMAGE} not found: run 'make node-image' first" >&2
  exit 2
fi
IMG="kca-e2e-webhook:$(git rev-parse --short=12 HEAD 2>/dev/null || echo local)"
docker build -t "${IMG}" .
exec python3 e2e/harness/run.py --node-image "${NODE_IMAGE}" --webhook-image "${IMG}" "$@"
