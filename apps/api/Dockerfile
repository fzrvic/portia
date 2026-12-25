# The locked SQLx 0.8.0 relies on the older never-type fallback.
FROM rust:1.96.0-slim-bookworm AS builder

ARG CARGO_BUILD_JOBS=1
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS} \
    DUCKDB_DOWNLOAD_LIB=1 \
    RUSTFLAGS="-C link-arg=-fuse-ld=mold"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates python3 protobuf-compiler libprotobuf-dev mold \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build/apps/api
COPY crates/engine /build/crates/engine
COPY apps/api/Cargo.toml apps/api/Cargo.lock apps/api/seed_all_datasets.py ./
COPY apps/api/migrations ./migrations
COPY apps/api/src ./src

RUN cargo build --release --locked --bins \
    && duckdb_lib="$(find target/duckdb-download -name libduckdb.so -print -quit)" \
    && install -m 755 "$duckdb_lib" /usr/local/lib/libduckdb.so \
    && python3 seed_all_datasets.py

# Package version-matched extensions for the API and worker.
RUN mkdir -p /duckdb-home \
    && HOME=/duckdb-home LD_LIBRARY_PATH=/usr/local/lib target/release/install_extensions

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends libssl3 ca-certificates git \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /build/apps/api/target/release/portia-api /app/portia-api
COPY --from=builder /build/apps/api/target/release/portia-worker /app/portia-worker
COPY --from=builder /build/apps/api/migrations /app/migrations
COPY --from=builder /build/apps/api/data/templates /app/data/templates
COPY --from=builder /usr/local/lib/libduckdb.so /usr/local/lib/libduckdb.so
COPY --from=builder /duckdb-home/.duckdb /app/.duckdb

ENV LD_LIBRARY_PATH=/usr/local/lib \
    HOME=/app

EXPOSE 4000
CMD ["/app/portia-api"]
