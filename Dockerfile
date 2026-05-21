FROM rust:1-bookworm AS builder
WORKDIR /app
COPY . .
RUN cargo build --release -p stchess-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl \
  && rm -rf /var/lib/apt/lists/* \
  && useradd --create-home --uid 10001 stchess
WORKDIR /app
COPY --from=builder /app/target/release/stchess-api /usr/local/bin/stchessd
USER stchess
ENV STCHESS_BIND=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD ["curl", "-fsS", "http://127.0.0.1:8080/healthz"]
CMD ["stchessd"]
