# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS builder
WORKDIR /app
COPY . .
RUN cargo build --release --locked -p elarumi-server

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 elarumi \
    && useradd --system --uid 10001 --gid elarumi --home-dir /app elarumi \
    && mkdir -p /var/data \
    && chown -R elarumi:elarumi /var/data
WORKDIR /app
COPY --from=builder /app/target/release/elarumi-server /usr/local/bin/elarumi-server
USER 10001:10001
ENV ELARUMI_HOST=0.0.0.0
ENV ELARUMI_PORT=10000
EXPOSE 10000
CMD ["elarumi-server"]
