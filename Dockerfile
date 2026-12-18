# syntax=docker/dockerfile:1
# Build with BuildKit (the default in current Docker); TARGETARCH is set by BuildKit.
# The builder and the runtime image must agree on glibc: trixie (2.41) on both sides.
# Base images are pinned by the digest of their multi-arch index; update tag and digest together.
FROM rust:1.89-slim-trixie@sha256:8cffb8fe4e8a95cf0d6a2060375e5a28aff4c752155aa9f1f9193530769bdf66 AS builder

ARG TARGETARCH
ARG CVC5_VERSION=1.4.1
ARG CVC5_SHA256_AMD64=2f8efe58fe27ba7bccbb504533f690b9312d69da14192712460e4a19231f02a1
ARG CVC5_SHA256_ARM64=0939d2c47612391af49b6113edeef92352f46839f6b16cb2521eaf7c673cbc82

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl unzip \
    && rm -rf /var/lib/apt/lists/*

# Download cvc5, check its checksum and keep only the binary
RUN case "${TARGETARCH}" in \
      amd64) arch=x86_64; sum="${CVC5_SHA256_AMD64}" ;; \
      arm64) arch=arm64;  sum="${CVC5_SHA256_ARM64}" ;; \
      *) echo "unsupported TARGETARCH '${TARGETARCH}': build with BuildKit on amd64 or arm64" >&2; exit 1 ;; \
    esac \
    && curl -fsSL -o /tmp/cvc5.zip "https://github.com/cvc5/cvc5/releases/download/cvc5-${CVC5_VERSION}/cvc5-Linux-${arch}-static.zip" \
    && echo "${sum}  /tmp/cvc5.zip" > /tmp/cvc5.sha256 \
    && sha256sum -c /tmp/cvc5.sha256 \
    && unzip -q /tmp/cvc5.zip -d /tmp/cvc5-extracted \
    && mv "/tmp/cvc5-extracted/cvc5-Linux-${arch}-static/bin/cvc5" /tmp/cvc5

WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
# The other members of the cargo workspace, all under tests/: cargo needs them to load the workspace, even for a
# build of one package.
COPY tests/ tests/

# The cache mounts keep downloaded crates between builds. There is none for target/: cargo does not
# track the glibc of the builder, so a stale target/ can link against the wrong one.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo build --release --locked -p kca-webhook --bin kubernetes-cedar-authorizer \
    && cp target/release/kubernetes-cedar-authorizer /tmp/kubernetes-cedar-authorizer

# Minimal runtime image (glibc and libgcc only; cvc5 is a static binary), as the nonroot user (uid 65532)
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd

COPY --from=builder /tmp/kubernetes-cedar-authorizer /usr/local/bin/
COPY --from=builder /tmp/cvc5 /usr/local/bin/

ENV RUST_BACKTRACE=1
ENV RUST_LOG=debug,h2=error

USER 65532:65532

ENTRYPOINT ["/usr/local/bin/kubernetes-cedar-authorizer"]
