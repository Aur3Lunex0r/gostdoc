# syntax=docker/dockerfile:1

# --- Stage 1: Build native Rust binary (used by full Docker runtime image) ---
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

# --- Stage 1b: Build fully static musl Linux binary for host execution (zero Docker at runtime) ---
FROM rust:bookworm AS static-builder

ARG TARGETARCH
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools \
    && rm -rf /var/lib/apt/lists/*
RUN case "${TARGETARCH:-$(dpkg --print-architecture)}" in \
      amd64) echo "x86_64-unknown-linux-musl" > /tmp/musl-target ;; \
      arm64) echo "aarch64-unknown-linux-musl" > /tmp/musl-target ;; \
      *) echo "Unsupported architecture: ${TARGETARCH:-unknown}" >&2; exit 1 ;; \
    esac \
    && rustup target add "$(cat /tmp/musl-target)"

WORKDIR /src
COPY Cargo.toml ./
RUN mkdir -p src \
    && echo "pub fn _dummy() {}" > src/lib.rs \
    && echo "fn main() {}" > src/main.rs \
    && cargo build --release --target "$(cat /tmp/musl-target)" \
    && rm -rf src

COPY src ./src
RUN TARGET="$(cat /tmp/musl-target)" \
    && touch src/lib.rs src/main.rs \
    && cargo test --release --target "$TARGET" \
    && cargo build --release --target "$TARGET" \
    && mkdir -p /out \
    && cp "/src/target/${TARGET}/release/gostdoc" /out/gostdoc

# --- Stage 2: Minimal XeLaTeX + GOST runtime (optional `--docker` mode) ---
FROM debian:bookworm-slim AS runtime

ENV DEBIAN_FRONTEND=noninteractive

RUN set -eux; \
    if [ -f /etc/apt/sources.list.d/debian.sources ]; then \
        sed -i '/^Components:/ { /contrib/! s/$/ contrib/; }' /etc/apt/sources.list.d/debian.sources; \
    elif [ -f /etc/apt/sources.list ]; then \
        sed -i '/contrib/! s/ main/ main contrib/g' /etc/apt/sources.list; \
    fi; \
    apt-get update; \
    apt-get install -y --no-install-recommends \
        ca-certificates \
        debconf-utils \
        cabextract \
        fontconfig; \
    echo "ttf-mscorefonts-installer msttcorefonts/accepted-mscorefonts-eula select true" | debconf-set-selections; \
    apt-get install -y --no-install-recommends \
        ttf-mscorefonts-installer \
        texlive-xetex \
        texlive-lang-cyrillic \
        texlive-latex-recommended \
        texlive-latex-extra \
        texlive-fonts-recommended \
        texlive-science \
        fonts-texgyre-math \
        fonts-liberation; \
    rm -rf /var/lib/apt/lists/*

# Optional: custom .ttf overrides in ./fonts/ (genuine Times New Roman, Courier New & TeX Gyre Termes Math are installed above)
COPY fonts /usr/local/share/fonts/custom/
RUN fc-cache -fv \
    && fc-list : family | grep -Fq "Times New Roman" \
    && fc-list : family | grep -Fq "Courier New" \
    && fc-list : family | grep -Fq "TeX Gyre Termes Math"

COPY --from=builder /src/target/release/gostdoc /usr/local/bin/gostdoc

# Pre-warm XeLaTeX .fmt preamble cache inside the image for faster Docker runs too
RUN mkdir -p /opt/gostdoc-cache \
    && GOSTDOC_CACHE_DIR=/opt/gostdoc-cache /usr/local/bin/gostdoc warmup || true \
    && chmod -R a+rX /opt/gostdoc-cache
ENV GOSTDOC_SYSTEM_FMT_DIR=/opt/gostdoc-cache/fmt

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/gostdoc"]
