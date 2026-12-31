SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c

IMG ?= kubernetes-cedar-authorizer:latest

DOCKER ?= docker

# The same default as in kubectl.sh; keep the two identical.
KIND_CLUSTER ?= kubernetes-cedar-authorizer
export KIND_CLUSTER
# The kind node image, built from the conditional_authz_4 branch of https://github.com/luxas/kubernetes.
NODE_IMAGE ?= kindest/node:luxas_conditional_authz_4_latest
export NODE_IMAGE
# Checkout of that branch, used by `make node-image`
K8S_SRC ?= ../kubernetes

# The cluster tool (tests/e2e/src/main.rs): `start` and `stop` are the only way to create and delete the kind cluster.
CLUSTER_TOOL = cargo run --locked --quiet -p e2e --

.PHONY: node-image
node-image:
	@if [[ ! -d "${K8S_SRC}/.git" && ! -f "${K8S_SRC}/.git" ]]; then \
		echo "K8S_SRC=${K8S_SRC} is not a git checkout. Clone https://github.com/luxas/kubernetes, check out conditional_authz_4 and pass K8S_SRC=<path>" >&2; exit 1; \
	fi
	kind build node-image "${K8S_SRC}" --image "${NODE_IMAGE}"

.PHONY: image-build
image-build:
	$(DOCKER) build -t ${IMG} .

# Builds the webhook image and creates the cluster with the webhook, the policies demo/e2e.cedar and the schema
# demo/e2e.cedarschema. Run it again to load a rebuilt image or changed files into the running cluster: the webhook
# restarts only when its image or files changed. kubectl reaches it through the kubeconfig
# .e2e/${KIND_CLUSTER}/kubeconfig.yaml. The cluster tool runs from this directory: its paths are relative to it.
.PHONY: kind
kind: image-build
	$(CLUSTER_TOOL) start --webhook-image ${IMG}

.PHONY: kind-delete
kind-delete:
	$(CLUSTER_TOOL) stop

.PHONY: demo
demo:
	./demo/demo.sh

# The kind end-to-end tests on a cluster of their own; needs the node image from `make node-image` (see
# tests/e2e/README.md). Pass options to the harness with E2E_ARGS, for example E2E_ARGS="--repeat 5 --keep".
E2E_IMG ?= kubernetes-cedar-authorizer-e2e:$(shell git rev-parse --short=12 HEAD 2>/dev/null || echo local)
.PHONY: e2e
e2e:
	$(DOCKER) build -t ${E2E_IMG} .
	$(CLUSTER_TOOL) e2e --webhook-image ${E2E_IMG} $(E2E_ARGS)

# Compares the answers of this tree with those of another commit: make parity BASE=<commit> (see tests/parity/README.md).
.PHONY: parity
parity:
	./tests/parity/run.sh $(BASE)

.PHONY: reviewable
reviewable:
	cargo fmt
	cargo test --locked --all-targets

# Fails if a test target lists no tests. The bin targets hold no tests by design. Needs jq.
.PHONY: check-test-targets
check-test-targets:
	@cargo test --workspace --locked --all-targets --no-run --message-format=json 2>/dev/null \
		| jq -r 'select(.reason=="compiler-artifact" and .profile.test==true and .executable!=null) | [.target.name,.executable] | @tsv' \
		| while IFS=$$'\t' read -r name exe; do \
			case "$$name" in kubernetes-cedar-authorizer|schema_gen) continue;; esac; \
			n=$$("$$exe" --list 2>/dev/null | grep -c ': test$$' || true); \
			echo "$$name: $$n tests"; \
			if [[ "$$n" -lt 1 ]]; then echo "test target $$name lists no tests" >&2; exit 1; fi; \
		done
