FROM node:24-bookworm-slim AS frontend
WORKDIR /build/web
COPY web/package*.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.100-bookworm AS backend
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
RUN cargo build --profile docker-release --locked -p search-hub

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 searchhub \
    && useradd --system --uid 10001 --gid searchhub --home-dir /app searchhub \
    && mkdir -p /app/data && chown searchhub:searchhub /app/data
WORKDIR /app
COPY --from=backend /build/target/docker-release/search-hub /usr/local/bin/search-hub
COPY --from=frontend /build/web/dist ./web/dist
USER searchhub
ENV SEARCH_HUB_DB=/app/data/search-hub.sqlite
EXPOSE 8080
CMD ["search-hub", "serve", "--bind", "0.0.0.0:8080"]
