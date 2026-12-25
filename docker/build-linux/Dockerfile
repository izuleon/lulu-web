# Release builder matching the Ubuntu 20.04 LTS (x86_64, glibc 2.31) VPS.
# Used by `cargo xtask build-linux` and `cargo xtask deploy`.
#   docker build --build-arg RUST_VERSION=1.99.0 -t hoopoe/build-linux docker/build-linux
FROM ubuntu:20.04

ARG DEBIAN_FRONTEND=noninteractive
ARG RUST_VERSION=1.99.0

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      build-essential \
      ca-certificates \
      curl \
      pkg-config \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
 | sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}" \
 && rustc --version && cargo --version

WORKDIR /app
