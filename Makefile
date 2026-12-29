SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c

IMG ?= kubernetes-cedar-authorizer:latest

DOCKER ?= docker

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

# The config is inline because `openssl req -addext` needs OpenSSL 1.1.1 or newer.
localdev/mount/certs/server.crt:
	@echo "Generating self-signed certificate and key..."
	@mkdir -p localdev/mount/certs
	openssl req -x509 -newkey rsa:4096 -keyout localdev/mount/certs/server.key \
		-out localdev/mount/certs/server.crt -days 365 -nodes \
		-config <(printf '[req]\ndistinguished_name=dn\nprompt=no\nx509_extensions=ext\n[dn]\nCN=kubernetes-cedar-authorizer\nO=kubernetes-cedar-authorizer\n[ext]\nsubjectAltName=DNS:localhost,DNS:kubernetes-cedar-authorizer,IP:127.0.0.1\n')

.PHONY: certs
certs: localdev/mount/certs/server.crt

# Builds the webhook image, deletes a cluster of the same name, and creates the cluster with the webhook, the
# policies localdev/mount/e2e.cedar and the schema localdev/mount/e2e.cedarschema. kubectl reaches it through the
# context kind-${KIND_CLUSTER}.
.PHONY: kind
kind: image-build
	$(CLUSTER_TOOL) start --webhook-image ${IMG}

.PHONY: kind-delete
kind-delete:
	$(CLUSTER_TOOL) stop

.PHONY: demo
demo:
	./localdev/demo.sh

# The kind end-to-end tests on a cluster of their own; needs the node image from `make node-image` (see
# tests/e2e/README.md). Pass options to the harness with E2E_ARGS, for example E2E_ARGS="--repeat 5 --keep".
E2E_IMG ?= kca-e2e-webhook:$(shell git rev-parse --short=12 HEAD 2>/dev/null || echo local)
.PHONY: e2e
e2e:
	$(DOCKER) build -t ${E2E_IMG} .
	$(CLUSTER_TOOL) e2e --webhook-image ${E2E_IMG} $(E2E_ARGS)

.PHONY: reviewable
reviewable:
	cargo fmt
	cargo test --locked --all-targets

# Fails if a test target lists no tests. The bin targets hold no tests by design. Needs jq.
.PHONY: check-test-targets
check-test-targets:
	@cargo test --locked --all-targets --no-run --message-format=json 2>/dev/null \
		| jq -r 'select(.reason=="compiler-artifact" and .profile.test==true and .executable!=null) | [.target.name,.executable] | @tsv' \
		| while IFS=$$'\t' read -r name exe; do \
			case "$$name" in kubernetes-cedar-authorizer|schema_gen) continue;; esac; \
			n=$$("$$exe" --list 2>/dev/null | grep -c ': test$$' || true); \
			echo "$$name: $$n tests"; \
			if [[ "$$n" -lt 1 ]]; then echo "test target $$name lists no tests" >&2; exit 1; fi; \
		done

SCHEMA_FILE=./localdev/mount/e2e.cedarschema
POLICY_FILE=./localdev/mount/e2e.cedar
SCHEMA_FILENAME=$(shell basename $(SCHEMA_FILE) )

## Run a local docker container. docker needs absolute paths for -v. CURDIR is set by make to the directory it runs in
## (also with `make -C <dir>`).
.PHONY: local-docker
local-docker: certs image-build
	docker run -p 8443:8443 \
		-it \
		--name kubernetes-cedar-authorizer-local \
		--rm \
		 -v $(CURDIR)/localdev/mount/certs:/kubernetes-cedar-authorizer/certs \
		 -v $(abspath ${SCHEMA_FILE}):/kubernetes-cedar-authorizer/${SCHEMA_FILENAME} \
		 -v $(abspath ${POLICY_FILE}):/kubernetes-cedar-authorizer/local.cedar \
		 -e TLS_CERT_PATH=/kubernetes-cedar-authorizer/certs/server.crt \
		 -e TLS_KEY_PATH=/kubernetes-cedar-authorizer/certs/server.key \
		 -e CEDAR_SCHEMA_FILE=/kubernetes-cedar-authorizer/${SCHEMA_FILENAME} \
		 -e CEDAR_POLICY_FILE=/kubernetes-cedar-authorizer/local.cedar \
		 -e AUTHORIZATION_RESPONSE_TYPE=cel \
		 -e RUST_BACKTRACE=full \
		 -e TRACE_STDOUT=true \
		 ${IMG}
