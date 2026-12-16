# syntax=docker/dockerfile:1

# --- Stage 1: Build static-linked Rust binary ---
FROM rust:bookworm AS builder

WORKDIR /src
COPY Cargo.toml ./
# Cache crate dependencies separately from application source
RUN mkdir -p src \
    && echo "pub fn _dummy() {}" > src/lib.rs \
    && echo "fn main() {}" > src/main.rs \
    && cargo build --release \
    && rm -rf src

COPY src ./src
RUN touch src/lib.rs src/main.rs && cargo test --release && cargo build --release

# --- Stage 2: Minimal XeLaTeX + GOST runtime (no Rust, no Python) ---
FROM debian:bookworm-slim AS runtime

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    texlive-xetex \
    texlive-lang-cyrillic \
    texlive-latex-recommended \
    texlive-latex-extra \
    texlive-fonts-recommended \
    texlive-science \
    fonts-liberation \
    fontconfig \
    && rm -rf /var/lib/apt/lists/*

# Optional: drop genuine Times New Roman / Courier New .ttf files into ./fonts/ before build
COPY fonts /usr/local/share/fonts/custom/
RUN fc-cache -fv

COPY --from=builder /src/target/release/gostdoc /usr/local/bin/gostdoc

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/gostdoc"]
