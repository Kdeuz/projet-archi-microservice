# Build multi-étapes. Contexte : la racine du dépôt (workspace Cargo).
FROM rust:1.100-slim-trixie AS build
RUN apt-get update && apt-get install -y --no-install-recommends gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY services ./services
# `sqlx` sans macros vérifiées à la compilation : aucune base requise au build.
RUN cargo build --release --locked -p core

FROM debian:trixie-slim
RUN useradd --system --no-create-home core
COPY --from=build /src/target/release/core /usr/local/bin/core
USER core
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/core"]
