# syntax=docker/dockerfile:1
# Build with BuildKit (the default in current Docker); TARGETARCH is set by BuildKit.
# The builder and the runtime image must agree on glibc: bookworm (2.36) on both sides.
# Base images are pinned by the digest of their multi-arch index; update tag and digest together.
FROM rust:1.89-slim-bookworm@sha256:d7fc7de78bb8c1469933aeecbf801314d30d7d6e9f0578bba4cfa285bfa37fe6 AS builder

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

# The cache mounts keep downloaded crates between builds. There is none for target/: cargo does not
# track the glibc of the builder, so a stale target/ can link against the wrong one.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo build --release --locked -p kca-webhook --bin kubernetes-cedar-authorizer \
    && cp target/release/kubernetes-cedar-authorizer /tmp/kubernetes-cedar-authorizer

# Minimal runtime image (glibc and libgcc only; cvc5 is a static binary), as the nonroot user (uid 65532)
FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f

COPY --from=builder /tmp/kubernetes-cedar-authorizer /usr/local/bin/
COPY --from=builder /tmp/cvc5 /usr/local/bin/

ENV RUST_BACKTRACE=1
ENV RUST_LOG=debug,h2=error

USER 65532:65532

ENTRYPOINT ["/usr/local/bin/kubernetes-cedar-authorizer"]
