#!/usr/bin/env bash
# Builds the webhook of another commit and of this tree, and compares their answers (see README.md).
# usage: tests/parity/run.sh <base commit> [--all-types]
set -euo pipefail
cd "$(dirname "$0")/../.."
base=${1:?usage: tests/parity/run.sh <base commit> [--all-types]}
shift
work=${PARITY_WORKDIR:-tests/parity/.work}
mkdir -p "${work}"
work=$(cd "${work}" && pwd)

# The base commit, in a worktree of its own. Its target directory is kept between runs.
git worktree remove --force "${work}/base" 2> /dev/null || true
git worktree prune
git worktree add --detach --force "${work}/base" "${base}" > /dev/null
trap 'git worktree remove --force "${work}/base"' EXIT
(cd "${work}/base" && CARGO_TARGET_DIR="${work}/base-target" \
    cargo build --locked --bin kubernetes-cedar-authorizer)
cp "${work}/base-target/debug/kubernetes-cedar-authorizer" "${work}/base-binary"

# This tree, in a target directory of its own, so that a CARGO_TARGET_DIR elsewhere cannot leave an old binary here.
CARGO_TARGET_DIR="${work}/head-target" cargo build --locked --bin kubernetes-cedar-authorizer
cargo run --locked --quiet --manifest-path tests/parity/Cargo.toml -- \
    "${work}/base-binary" "${work}/head-target/debug/kubernetes-cedar-authorizer" "$@"
