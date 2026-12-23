# Rust + Node + Laravel CLI; ook gebruikt door compose.yml voor ontwikkelen en testen.
FROM node:24-bookworm-slim AS node

FROM rust:1-bookworm AS dev
RUN rustup component add clippy rustfmt
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx
WORKDIR /app

FROM node:24-bookworm-slim AS assets
WORKDIR /app
COPY package.json package-lock.json .npmrc vite.config.js ./
RUN npm ci
COPY resources resources
COPY public public
RUN npm run build

FROM dev AS build
COPY Cargo.toml Cargo.lock build.rs ./
COPY src src
COPY database database
COPY resources resources
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/takkie /usr/local/bin/takkie
COPY resources/views resources/views
COPY resources/naar-takkie resources/naar-takkie
COPY lang lang
COPY storage storage
COPY --from=assets /app/public public
RUN useradd -r takkie && chown -R takkie storage
USER takkie
ENV SERVER_HOST=0.0.0.0 SERVER_PORT=8000
EXPOSE 8000
HEALTHCHECK CMD curl -fsS http://localhost:8000/up || exit 1
CMD ["takkie"]
