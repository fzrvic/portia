# Rust Axum Backend Dockerfile
FROM rust:1.88-slim AS builder

ARG CARGO_BUILD_JOBS=1
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}

RUN apt-get update && apt-get install -y --no-install-recommends python3 protobuf-compiler libprotobuf-dev mold && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY apps/api/Cargo.toml apps/api/Cargo.lock ./

# Pre-fetch and build dependencies cache
RUN mkdir -p src/bin && touch src/lib.rs && echo "fn main() {}" > src/main.rs && echo "fn main() {}" > src/bin/worker.rs && DUCKDB_DOWNLOAD_LIB=1 RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo build --release && rm -rf src

# Copy source code and migrations
COPY apps/api/migrations ./migrations
COPY apps/api/src ./src
COPY apps/api/seed_all_datasets.py ./seed_all_datasets.py
RUN python3 seed_all_datasets.py \
    && touch src/main.rs src/bin/worker.rs src/lib.rs \
    && DUCKDB_DOWNLOAD_LIB=1 RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo build --release \
    && find target/duckdb-download -name libduckdb.so -exec cp {} /usr/local/lib/libduckdb.so \;

# Extensions are downloaded during the image build, never by a running API.
RUN mkdir -p /duckdb-home && HOME=/duckdb-home DUCKDB_DOWNLOAD_LIB=1 RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo run --release --bin install_extensions

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y libssl-dev ca-certificates git && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/learnsql-api /app/learnsql-api
COPY --from=builder /app/target/release/learnsql-worker /app/learnsql-worker
COPY --from=builder /app/migrations /app/migrations
COPY --from=builder /app/data/templates /app/data/templates
COPY --from=builder /usr/local/lib/libduckdb.so /usr/local/lib/libduckdb.so
COPY --from=builder /duckdb-home/.duckdb /app/.duckdb

ENV LD_LIBRARY_PATH=/usr/local/lib
ENV HOME=/app

EXPOSE 4000
CMD ["/app/learnsql-api"]
