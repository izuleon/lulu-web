# diesel_cli for generating migrations / schema.rs without installing libpq
# locally (painful on Windows). Built automatically by `just migration-new`:
#   docker build -t hoopoe/diesel-cli docker/diesel-cli
FROM rust:1.99-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends libpq-dev pkg-config \
 && rm -rf /var/lib/apt/lists/* \
 && cargo install diesel_cli --version 2.4.1 --no-default-features --features postgres --locked
WORKDIR /app
