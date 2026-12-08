#!/usr/bin/env bash
# Validates the Cedar policies of the e2e cases against the e2e schema (strict mode), with the
# repository's pinned cedar-policy. Needs cargo; builds into $CARGO_TARGET_DIR (default: a
# directory under ${KIROCREW_SCRATCH:-/tmp}).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${KIROCREW_SCRATCH:-/tmp}/kca-e2e-validate-target}"
cargo build -q --manifest-path "$here/validate/Cargo.toml"
exec "$CARGO_TARGET_DIR/debug/kca-e2e-validate" "$here/cases/cedar/schema.cedarschema" "$here/cases/cedar/policies"
