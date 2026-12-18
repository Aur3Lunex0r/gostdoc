# syntax=docker/dockerfile:1

# --- Stage 1: Build fully static musl Linux binary (works on any Linux host & inside Docker) ---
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
# Cache crate dependencies separately from application source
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

# --- Stage 2: Cached XeLaTeX + GOST fonts base (never rebuilds when only Rust code changes) ---
FROM debian:bookworm-slim AS tex-base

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

# Optional: custom .ttf/.otf overrides in ./fonts/ (genuine Times New Roman, Courier New & TeX Gyre Termes Math are installed above)
COPY fonts /usr/local/share/fonts/custom/
RUN fc-cache -fv \
    && fc-list : family | grep -Fq "Times New Roman" \
    && fc-list : family | grep -Fq "Courier New" \
    && fc-list : family | grep -Fq "TeX Gyre Termes Math"

# --- Stage 3: Assemble fully self-contained relocatable Linux bundle inside Docker ---
FROM tex-base AS portable-builder

RUN set -eux; \
    mkdir -p /portable/bin /portable/libexec /portable/libexec/xdv /portable/lib /portable/fonts/ttf \
             /portable/texmf/web2c /portable/texmf/texmf-local /portable/fmt; \
    cp -L /usr/bin/xetex /portable/libexec/xetex; \
    ln -sf xetex /portable/libexec/xelatex; \
    # Keep raw xdvipdfmx out of /portable/libexec so xetex never auto-executes it via SELFAUTOLOC without ld-linux.so
    cp -L /usr/bin/xdvipdfmx /portable/libexec/xdv/xdvipdfmx; \
    cp -L /usr/bin/kpsewhich /portable/libexec/kpsewhich; \
    cp -L /usr/bin/fc-cache /portable/libexec/fc-cache; \
    cp -L /usr/bin/fc-list /portable/libexec/fc-list; \
    chmod 0755 /portable/libexec/xetex /portable/libexec/xdv/xdvipdfmx \
               /portable/libexec/kpsewhich /portable/libexec/fc-cache /portable/libexec/fc-list; \
    \
    # Bundle dynamic linker and all required shared libraries (zero host library/glibc dependency)
    LD_SO="$(ldd /usr/bin/xetex | awk '/ld-linux/ {print $1; exit}')"; \
    cp -L "$LD_SO" /portable/lib/ld-linux.so; \
    chmod 0755 /portable/lib/ld-linux.so; \
    ln -sf ld-linux.so "/portable/lib/$(basename "$LD_SO")"; \
    for bin in /usr/bin/xetex /usr/bin/xdvipdfmx /usr/bin/kpsewhich /usr/bin/fc-cache /usr/bin/fc-list; do \
        ldd "$bin" | awk '/=> \// {print $1, $3}' | while read -r soname realpath; do \
            if [ -f "$realpath" ] && [ ! -e "/portable/lib/$soname" ]; then \
                cp -L "$realpath" "/portable/lib/$soname"; \
            fi; \
        done; \
    done; \
    \
    # Bundle TeX Live trees (strip docs/sources to keep bundle fast & compact)
    cp -a /usr/share/texlive/texmf-dist /portable/texmf/texmf-dist; \
    rm -rf /portable/texmf/texmf-dist/doc /portable/texmf/texmf-dist/source; \
    cp -a /var/lib/texmf /portable/texmf/var; \
    if [ -d /usr/share/texmf ]; then cp -a /usr/share/texmf /portable/texmf/texmf-debian; else mkdir -p /portable/texmf/texmf-debian; fi; \
    if [ -d /etc/texmf ]; then cp -a /etc/texmf /portable/texmf/config; else mkdir -p /portable/texmf/config; fi; \
    \
    # Dereference absolute symlinks so the bundle never points outside /portable
    find /portable/texmf -type l | while IFS= read -r link; do \
        target="$(readlink "$link")"; \
        case "$target" in \
            /*) \
                if [ -f "$target" ]; then \
                    rm -f "$link" && cp -L "$target" "$link"; \
                elif [ -d "$target" ]; then \
                    rm -f "$link" && cp -rL "$target" "$link"; \
                fi ;; \
        esac; \
    done; \
    \
    # Generate relocatable texmf.cnf (overrides Debian absolute paths via $GOSTDOC_TEXMFROOT)
    printf '%s\n' \
        '% Portable relocatable TeX Live configuration for gostdoc' \
        'TEXMFROOT = $GOSTDOC_TEXMFROOT' \
        'TEXMFDIST = $TEXMFROOT/texmf-dist' \
        'TEXMFDEBIAN = $TEXMFROOT/texmf-debian' \
        'TEXMFLOCAL = $TEXMFROOT/texmf-local' \
        'TEXMFSYSVAR = $TEXMFROOT/var' \
        'TEXMFSYSCONFIG = $TEXMFROOT/config' \
        'TEXMFVAR = $HOME/.cache/gostdoc/texmf-var' \
        'TEXMFCONFIG = $HOME/.cache/gostdoc/texmf-config' \
        'TEXMF = {$TEXMFCONFIG,$TEXMFVAR,!!$TEXMFSYSCONFIG,!!$TEXMFSYSVAR,!!$TEXMFLOCAL,!!$TEXMFDEBIAN,!!$TEXMFDIST}' \
        'TEXMFDBS = {!!$TEXMFSYSCONFIG,!!$TEXMFSYSVAR,!!$TEXMFLOCAL,!!$TEXMFDEBIAN,!!$TEXMFDIST}' \
        'SYSTEXMF = $TEXMFSYSVAR;$TEXMFLOCAL;$TEXMFDEBIAN;$TEXMFDIST' \
        'TEXFONTMAPS = .;$TEXMF/{fonts/map,}/{$progname,pdftex,dvips,}//' \
        'OPENTYPEFONTS = .;$TEXMF/fonts/opentype//;$OSFONTDIR//' \
        'TTFONTS = .;$TEXMF/fonts/truetype//;$OSFONTDIR//' \
        > /portable/texmf/web2c/texmf.cnf; \
    if [ -f /usr/share/texlive/texmf-dist/web2c/texmf.cnf ]; then \
        cat /usr/share/texlive/texmf-dist/web2c/texmf.cnf >> /portable/texmf/web2c/texmf.cnf; \
    fi; \
    mktexlsr /portable/texmf/texmf-dist /portable/texmf/var /portable/texmf/texmf-debian /portable/texmf/config; \
    \
    # Bundle genuine Times New Roman, Courier New, Liberation, TeX Gyre Termes Math & custom ./fonts/
    mkdir -p /portable/fonts/direct; \
    find /usr/share/fonts /usr/local/share/fonts -type f \( -iname '*.ttf' -o -iname '*.otf' \) | while IFS= read -r f; do \
        base="$(basename "$f")"; \
        [ -e "/portable/fonts/ttf/$base" ] || cp -L "$f" "/portable/fonts/ttf/$base"; \
    done; \
    link_direct_font() { \
        pattern="$1"; dest="$2"; \
        src="$(fc-match --format='%{file}\n' "$pattern" 2>/dev/null | head -n 1)"; \
        if [ -n "$src" ] && [ -f "$src" ]; then \
            base="$(basename "$src")"; \
            [ -e "/portable/fonts/ttf/$base" ] || cp -L "$src" "/portable/fonts/ttf/$base"; \
            ln -sf "../ttf/$base" "/portable/fonts/direct/$dest"; \
        fi; \
    }; \
    link_direct_font "Times New Roman:style=Regular" "gost-main-regular.ttf"; \
    link_direct_font "Times New Roman:style=Bold" "gost-main-bold.ttf"; \
    link_direct_font "Times New Roman:style=Italic" "gost-main-italic.ttf"; \
    link_direct_font "Times New Roman:style=Bold Italic" "gost-main-bolditalic.ttf"; \
    link_direct_font "Courier New:style=Regular" "gost-mono-regular.ttf"; \
    link_direct_font "Courier New:style=Bold" "gost-mono-bold.ttf"; \
    link_direct_font "Courier New:style=Italic" "gost-mono-italic.ttf"; \
    link_direct_font "Courier New:style=Bold Italic" "gost-mono-bolditalic.ttf"; \
    link_direct_font "TeX Gyre Termes Math" "gost-math.otf"; \
    xelatex --version | head -n 1 > /portable/fmt/engine-sig.txt; \
    printf '%s\n' \
        '<?xml version="1.0"?>' \
        '<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">' \
        '<fontconfig>' \
        '  <dir prefix="relative">ttf</dir>' \
        '  <dir prefix="relative">../texmf/texmf-dist/fonts/opentype</dir>' \
        '  <dir prefix="relative">../texmf/texmf-dist/fonts/truetype</dir>' \
        '  <cachedir prefix="xdg">gostdoc-fontconfig</cachedir>' \
        '</fontconfig>' \
        > /portable/fonts/fonts.conf; \
    \
    # Generate relocatable POSIX wrappers invoking bundled ld-linux.so (used by xdvipdfmx & CLI tools)
    for tool in xelatex xdvipdfmx kpsewhich fc-cache fc-list; do \
        target_rel="libexec/$tool"; \
        if [ "$tool" = "xdvipdfmx" ]; then target_rel="libexec/xdv/xdvipdfmx"; fi; \
        printf '%s\n' \
            '#!/bin/sh' \
            'ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"' \
            'export PATH="$ROOT/bin:$PATH"' \
            'export GOSTDOC_TEXMFROOT="$ROOT/texmf"' \
            'export TEXMFCNF="$ROOT/texmf/web2c"' \
            'export OSFONTDIR="$ROOT/fonts/ttf"' \
            'export FONTCONFIG_FILE="$ROOT/fonts/fonts.conf"' \
            'export FONTCONFIG_PATH="$ROOT/fonts"' \
            'export HOME="${HOME:-/tmp}"' \
            "exec \"\$ROOT/lib/ld-linux.so\" --library-path \"\$ROOT/lib\" \"\$ROOT/$target_rel\" \"\$@\"" \
            > "/portable/bin/$tool"; \
        chmod 0755 "/portable/bin/$tool"; \
    done; \
    # xetex prepends SELFAUTOLOC (/portable/libexec/) when spawning xdvipdfmx, so place the wrapper there too
    cp /portable/bin/xdvipdfmx /portable/libexec/xdvipdfmx; \
    chmod 0755 /portable/libexec/xdvipdfmx

# Copy static gostdoc binary last so Rust edits reuse the cached TeX bundle layer above
COPY --from=static-builder /out/gostdoc /portable/bin/gostdoc
RUN chmod 0755 /portable/bin/gostdoc

# --- Stage 4: Clean self-verification & export (ZERO TeX Live / ZERO fonts installed in base!) ---
FROM debian:bookworm-slim AS portable

COPY --from=portable-builder /portable /portable

RUN set -eux; \
    test -f /portable/fonts/direct/gost-main-regular.ttf; \
    test -f /portable/fonts/direct/gost-mono-regular.ttf; \
    test -f /portable/fonts/direct/gost-math.otf; \
    test -s /portable/fmt/engine-sig.txt; \
    GOSTDOC_CACHE_DIR=/portable /portable/bin/gostdoc warmup; \
    printf -- '---\npreset: none\n---\n# ВВЕДЕНИЕ\nПроверка автономной сборки без формул.\n' > /tmp/check_nomath.md; \
    GOSTDOC_CACHE_DIR=/tmp/check-cache /portable/bin/gostdoc /tmp/check_nomath.md -o /tmp/check_nomath.pdf --timings; \
    test -s /tmp/check_nomath.pdf; \
    printf -- '---\npreset: none\n---\n# ВВЕДЕНИЕ\nПроверка автономной сборки с формулой $E = mc^2$.\n' > /tmp/check_math.md; \
    GOSTDOC_CACHE_DIR=/tmp/check-cache /portable/bin/gostdoc /tmp/check_math.md -o /tmp/check_math.pdf --timings; \
    test -s /tmp/check_math.pdf; \
    rm -rf /tmp/check_nomath.md /tmp/check_nomath.pdf /tmp/check_math.md /tmp/check_math.pdf /tmp/check-cache /portable/aux /portable/fmt/*.skip; \
    chmod -R a+rX /portable

# --- Stage 5: Optional `--docker` container-per-run runtime image ---
FROM tex-base AS runtime

COPY --from=static-builder /out/gostdoc /usr/local/bin/gostdoc

RUN mkdir -p /opt/gostdoc-cache \
    && GOSTDOC_CACHE_DIR=/opt/gostdoc-cache /usr/local/bin/gostdoc warmup || true \
    && chmod -R a+rX /opt/gostdoc-cache
ENV GOSTDOC_SYSTEM_FMT_DIR=/opt/gostdoc-cache/fmt

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/gostdoc"]
