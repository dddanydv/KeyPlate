# Multi-arch production build for keyplate-spooler (linux/amd64, linux/arm64)
FROM rust:1-bookworm AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY profiles ./profiles
COPY apps/keyplate-spooler ./apps/keyplate-spooler
COPY apps/keyplate-cli ./apps/keyplate-cli
COPY apps/keyplate-sim ./apps/keyplate-sim

# Compila solo il demone spooler (senza WebKitGTK/Tauri)
RUN cargo build --release --manifest-path apps/keyplate-spooler/Cargo.toml

FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home keyplate \
    && mkdir -p /data /data/hotfolder \
    && chown -R keyplate:keyplate /data

COPY --from=builder /src/target/release/keyplate-spooler /usr/local/bin/keyplate-spooler

USER keyplate
WORKDIR /data

ENV KEYPLATE_SPOOLER_BIND=0.0.0.0:8740
ENV KEYPLATE_SPOOLER_DATA=/data
ENV KEYPLATE_SPOOLER_HOT_FOLDER=/data/hotfolder

EXPOSE 8740
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8740/api/health || exit 1

ENTRYPOINT ["/usr/local/bin/keyplate-spooler"]