# syntax=docker/dockerfile:1
# © 2026 aiaiaiai · aiaiaiai.org
# SPDX-License-Identifier: Apache-2.0

# The Prism state service. It opens no port: it serves a Unix socket in a volume it shares with the
# hub only, and reaches PostgreSQL through that database's socket.
FROM rust:1.94-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
RUN cargo build --locked --release -p prism-state-server

FROM debian:bookworm-slim
# The same uid as the hub, so the socket can stay owner-and-group only and the hub can still open it.
RUN useradd --system --no-create-home --uid 1927 prism \
    && install -d -o prism -m 0750 /run/prism-state
COPY --from=build /src/target/release/prism-state /usr/local/bin/prism-state
USER prism
CMD ["prism-state"]
