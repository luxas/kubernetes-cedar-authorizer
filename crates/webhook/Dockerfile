# The Cedar authorizer webhook. Build from the repository root:
#   crates/webhook/build-image.sh        (tags the image kca-webhook:<git sha>)
# Both base images are pinned by digest.
FROM rust:1.89-slim@sha256:8cffb8fe4e8a95cf0d6a2060375e5a28aff4c752155aa9f1f9193530769bdf66 AS builder
WORKDIR /build
# the whole workspace: cargo reads the manifest of every member
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY spike spike
RUN cargo build --release --locked -p kca-webhook

FROM gcr.io/distroless/cc-debian12@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=builder /build/target/release/kca-webhook /usr/local/bin/kca-webhook
# distroless "nonroot" is uid 65532; the files the webhook reads must be readable by it
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/kca-webhook"]
