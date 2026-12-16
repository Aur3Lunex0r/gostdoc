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

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/gostdoc"]
