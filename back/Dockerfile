FROM node:26.13.1-trixie-slim AS dashboard
WORKDIR /build
COPY --from=dashboard_source package.json package-lock.json ./
RUN npm ci
COPY --from=dashboard_source index.html tsconfig.json vite.config.ts ./
COPY --from=dashboard_source src/ src/
RUN npm run build

FROM rust:1.100.0-trixie AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo build --locked --release --package izvod-server

FROM debian:13.7-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/izvod-server /usr/local/bin/izvod-server
WORKDIR /opt/izvod
COPY --from=dashboard /build/dist/ dashboard/
USER 10001:10001
ENV IZVOD_BIND_ADDR=0.0.0.0:3000
ENTRYPOINT ["izvod-server"]
