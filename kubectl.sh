#!/usr/bin/env bash
# Runs kubectl against a kind cluster that `make kind` (the cluster tool in tests/e2e) made, with all arguments
# passed through: ./kubectl.sh get pods -A, or CLUSTER=<name> ./kubectl.sh get nodes for another cluster.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The same default cluster name as KIND_CLUSTER in the Makefile; keep the two identical.
cluster="${CLUSTER:-kubernetes-cedar-authorizer}"
kubeconfig="${root}/.e2e/${cluster}/kubeconfig.yaml"
if [[ ! -f "${kubeconfig}" ]]; then
	echo "${kubeconfig} does not exist: run make kind first" >&2
	exit 1
fi
exec kubectl --kubeconfig "${kubeconfig}" "$@"
