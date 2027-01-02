FROM rust:1.101-bookworm@sha256:2c873f08f668851095c2df73442a1a3097ba696d5a3ad46b05b52b69cf6b2e19 AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY generated generated
COPY src src
COPY scripts/index.rs scripts/index.rs
ARG PACKAGE_VERSION=0.0.0+docker
RUN PACKAGE_VERSION="${PACKAGE_VERSION}" cargo build --locked --release --bin mcp-server-appwrite

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/mcp-server-appwrite /usr/local/bin/
COPY licenses/appwrite-console/LICENSE /usr/share/doc/appwrite-console/LICENSE
ENV HOST=0.0.0.0 PORT=8000 MCP_TRANSPORT=http APPWRITE_ENDPOINT=https://cloud.appwrite.io/v1
EXPOSE 8000
USER 65532:65532
CMD ["mcp-server-appwrite", "--transport", "http"]
