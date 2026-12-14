FROM rust:1.100-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY generated generated
COPY src src
COPY scripts/index.rs scripts/index.rs
ARG PACKAGE_VERSION=0.0.0+docker
RUN PACKAGE_VERSION="${PACKAGE_VERSION}" cargo build --locked --release --bin mcp-server-appwrite

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/mcp-server-appwrite /usr/local/bin/
COPY licenses/appwrite-console/LICENSE /usr/share/doc/appwrite-console/LICENSE
ENV HOST=0.0.0.0 PORT=8000 MCP_TRANSPORT=http APPWRITE_ENDPOINT=https://cloud.appwrite.io/v1
EXPOSE 8000
USER 65532:65532
CMD ["mcp-server-appwrite", "--transport", "http"]
