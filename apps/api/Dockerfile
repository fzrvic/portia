# Rust Axum Backend Dockerfile
FROM rust:1.80-slim as builder

WORKDIR /app
COPY apps/api/Cargo.toml apps/api/Cargo.lock ./

# Pre-fetch and build dependencies cache
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Copy source code and migrations
COPY apps/api/migrations ./migrations
COPY apps/api/src ./src
RUN touch src/main.rs && cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/learnsql-api /app/learnsql-api
COPY --from=builder /app/migrations /app/migrations

EXPOSE 4000
CMD ["/app/learnsql-api"]
