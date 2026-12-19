# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Stage 1: Build the release binary with a cached dependency layer
# ---------------------------------------------------------------------------
FROM rust:1-slim-bookworm AS builder

WORKDIR /app

# Copy manifest files first so dependency compilation is cached across code edits.
# (Cargo.lock* allows building whether or not a lockfile has been committed yet.)
COPY Cargo.toml Cargo.lock* ./

# Build a dummy crate to download and compile all external dependencies.
RUN mkdir -p src \
    && printf "pub fn _dummy() {}\n" > src/lib.rs \
    && printf "fn main() {}\n" > src/main.rs \
    && cargo build --release \
    && rm -rf src

# Copy application sources and compile-time embedded assets (templates, CSS/JS, SQL).
COPY src ./src
COPY templates ./templates
COPY static ./static
COPY migrations ./migrations

# Remove only our dummy crate artifacts so cached dependencies are reused.
RUN rm -rf target/release/deps/gather* target/release/deps/libgather* target/release/.fingerprint/gather* target/release/gather \
    && touch src/lib.rs src/main.rs \
    && cargo build --release

# ---------------------------------------------------------------------------
# Stage 2: Minimal runtime image running as a non-root user
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 gather \
    && useradd --system --uid 10001 --gid gather --home-dir /data --shell /usr/sbin/nologin gather \
    && mkdir -p /data \
    && chown -R gather:gather /data

COPY --from=builder /app/target/release/gather /usr/local/bin/gather

USER gather
WORKDIR /data

ENV GATHER_BIND=0.0.0.0:3000 \
    GATHER_DATABASE_URL=sqlite:///data/gather.db?mode=rwc \
    GATHER_BASE_URL=http://localhost:3000 \
    GATHER_MAX_BODY_BYTES=262144 \
    RUST_LOG=info,gather=info

VOLUME ["/data"]
EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3000/healthz >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/gather"]
