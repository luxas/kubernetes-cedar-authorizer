# The Cedar authorizer webhook. Build from the repository root:
#   crates/webhook/build-image.sh        (tags the image kca-webhook:<git sha>)
# Both base images are pinned by digest; cvc5 by the sha256 of its release archive (build-image.sh).
FROM rust:1.89-slim@sha256:8cffb8fe4e8a95cf0d6a2060375e5a28aff4c752155aa9f1f9193530769bdf66 AS builder
WORKDIR /build
# the whole workspace: cargo reads the manifest of every member
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY spike spike
RUN cargo build --release --locked -p kca-webhook

# the builder is Debian 13 (trixie): a binary that spawns a process (the solver) refers to glibc 2.39 symbols (pidfd_spawnp),
# so the runtime image is Debian 13 too
FROM gcr.io/distroless/cc-debian13@sha256:2ff50a5ca32d33e00b1889977ea63e1baec14ae20cc6e0d4eb7559cf788934a0
COPY --from=builder /build/target/release/kca-webhook /usr/local/bin/kca-webhook
# the solver of the reads: cvc5, a static build (build the image with build-image.sh: it downloads cvc5, checks its sha256 and puts
# the binary here; a plain `docker build` fails for want of this file)
COPY crates/webhook/cvc5/cvc5 /usr/local/bin/cvc5
ENV CVC5=/usr/local/bin/cvc5
# distroless "nonroot" is uid 65532; the files the webhook reads must be readable by it
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/kca-webhook"]
