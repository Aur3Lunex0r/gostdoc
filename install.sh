#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${GOSTDOC_IMAGE:-gostdoc:latest}"
MODE="native"
FORCE_DOCKER_BUILD=0
SKIP_DEPS=0
INSTALL_DIR="${PREFIX:-/usr/local/bin}"

usage() {
  cat <<'EOF'
Установка gostdoc в глобальное окружение (PATH).

По умолчанию устанавливается нативный бинарник Rust (без Docker при сборке PDF!)
с локальным XeLaTeX и предкомпилированным .fmt-кэшем преамбулы:
- если установлен cargo — компилируется нативно;
- если cargo нет, но есть docker (Linux) — Docker используется один раз
  для сборки статического бинарника и извлечения его на хост.

Использование:
  bash install.sh                 Нативная установка (рекомендуется, без Docker в рантайме)
  bash install.sh --user          Установить в ~/.local/bin (без sudo для копирования)
  bash install.sh --docker-build  Собрать статический нативный бинарник через Docker даже при наличии cargo
  bash install.sh --skip-deps     Не проверять и не устанавливать системные пакеты TeX Live / шрифты
  bash install.sh --docker        Классический режим: собрать Docker-образ и запускать PDF через Docker
  bash install.sh --local         Псевдоним нативного режима (совместимость)
  bash install.sh --uninstall     Удалить gostdoc из окружения
EOF
}

UNINSTALL=0
for arg in "$@"; do
  case "$arg" in
    --user)
      INSTALL_DIR="${HOME}/.local/bin"
      ;;
    --local|--native)
      MODE="native"
      ;;
    --docker-build)
      MODE="native"
      FORCE_DOCKER_BUILD=1
      ;;
    --skip-deps)
      SKIP_DEPS=1
      ;;
    --docker)
      MODE="docker"
      ;;
    --uninstall)
      UNINSTALL=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: Неизвестный аргумент: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

TARGET_BIN="${INSTALL_DIR}/gostdoc"

install_file() {
  local src="$1"
  local dst="$2"
  local dst_dir
  dst_dir="$(dirname "$dst")"

  local probe="$dst_dir"
  while [[ ! -e "$probe" && "$probe" != "/" ]]; do
    probe="$(dirname "$probe")"
  done

  if [[ -w "$probe" ]]; then
    mkdir -p "$dst_dir"
    install -m 0755 "$src" "$dst"
  else
    echo "Требуются права sudo для установки в ${dst_dir}..."
    sudo mkdir -p "$dst_dir"
    sudo install -m 0755 "$src" "$dst"
  fi
}

detect_docker_cmd() {
  if ! command -v docker >/dev/null 2>&1; then
    return 1
  fi
  if docker info >/dev/null 2>&1; then
    DOCKER_CMD=(docker)
  else
    DOCKER_CMD=(sudo docker)
  fi
}

install_custom_fonts() {
  local font_files=()
  if [[ -d "$SCRIPT_DIR/fonts" ]]; then
    while IFS= read -r -d '' f; do
      font_files+=("$f")
    done < <(find "$SCRIPT_DIR/fonts" -maxdepth 2 -type f \( -iname '*.ttf' -o -iname '*.otf' \) -print0 2>/dev/null || true)
  fi
  if [[ "${#font_files[@]}" -gt 0 ]]; then
    local user_fonts_dir="${HOME}/.local/share/fonts/gostdoc"
    mkdir -p "$user_fonts_dir"
    cp -f "${font_files[@]}" "$user_fonts_dir/"
    if command -v fc-cache >/dev/null 2>&1; then
      fc-cache -f "$user_fonts_dir" >/dev/null 2>&1 || true
    fi
    echo "Установлены пользовательские шрифты из ./fonts/ в ${user_fonts_dir}"
  fi
}

check_tex_packages() {
  command -v xelatex >/dev/null 2>&1 || return 1
  command -v kpsewhich >/dev/null 2>&1 || return 1
  local req
  for req in extarticle.cls unicode-math.sty polyglossia.sty fvextra.sty tocloft.sty seqsplit.sty pdflscape.sty footmisc.sty hyperref.sty icomma.sty longtable.sty; do
    kpsewhich "$req" >/dev/null 2>&1 || return 1
  done
  return 0
}

check_gost_fonts() {
  command -v fc-list >/dev/null 2>&1 || return 0
  local families
  families="$(fc-list : family 2>/dev/null || true)"
  local has_serif=0 has_mono=0 has_math=0
  if grep -Fq "Times New Roman" <<<"$families" || grep -Fq "Liberation Serif" <<<"$families"; then
    has_serif=1
  fi
  if grep -Fq "Courier New" <<<"$families" || grep -Fq "Liberation Mono" <<<"$families"; then
    has_mono=1
  fi
  if grep -Fq "TeX Gyre Termes Math" <<<"$families" || kpsewhich texgyretermes-math.otf >/dev/null 2>&1; then
    has_math=1
  fi
  [[ "$has_serif" == "1" && "$has_mono" == "1" && "$has_math" == "1" ]]
}

ensure_host_xelatex_and_fonts() {
  install_custom_fonts

  local tex_ok=0 fonts_ok=0
  if check_tex_packages; then tex_ok=1; fi
  if check_gost_fonts; then fonts_ok=1; fi

  if [[ "$tex_ok" == "1" && "$fonts_ok" == "1" ]]; then
    echo "Локальный XeLaTeX и ГОСТ-шрифты уже установлены."
    return 0
  fi

  echo "Требуются локальные пакеты XeLaTeX и/или шрифты ГОСТ (один раз на систему)..."

  if command -v apt-get >/dev/null 2>&1; then
    echo "Установка пакетов TeX Live и шрифтов через apt-get (потребуется sudo)..."
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
      fontconfig \
      texlive-xetex \
      texlive-lang-cyrillic \
      texlive-latex-recommended \
      texlive-latex-extra \
      texlive-fonts-recommended \
      texlive-science \
      fonts-texgyre-math \
      fonts-liberation

    # Install genuine Times New Roman & Courier New if contrib/multiverse repo is available
    if ! fc-list : family 2>/dev/null | grep -Fq "Times New Roman"; then
      if apt-cache show ttf-mscorefonts-installer >/dev/null 2>&1; then
        echo "Установка оригинальных шрифтов Times New Roman / Courier New (ttf-mscorefonts-installer)..."
        echo "ttf-mscorefonts-installer msttcorefonts/accepted-mscorefonts-eula select true" | sudo debconf-set-selections || true
        sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends cabextract ttf-mscorefonts-installer || true
      else
        echo "INFO: Пакет ttf-mscorefonts-installer не найден в репозиториях apt."
        echo "      Сейчас будет использован метрический аналог Liberation Serif/Mono."
        echo "      Для оригинального Times New Roman положите times*.ttf / cour*.ttf в ./fonts/ и перезапустите install.sh"
        echo "      или включите репозиторий contrib (Debian) / multiverse (Ubuntu)."
      fi
    fi
    fc-cache -f >/dev/null 2>&1 || true
  elif command -v pacman >/dev/null 2>&1; then
    echo "WARNING: Не найдены все пакеты XeLaTeX/шрифты. Установите их одной командой (Arch Linux):" >&2
    echo "  sudo pacman -S --needed texlive-xetex texlive-langcyrillic texlive-latexrecommended texlive-latexextra texlive-fontsrecommended texlive-mathscience ttf-liberation tex-gyre-fonts" >&2
  elif command -v dnf >/dev/null 2>&1; then
    echo "WARNING: Не найдены все пакеты XeLaTeX/шрифты. Установите их одной командой (Fedora/RHEL):" >&2
    echo "  sudo dnf install -y texlive-xetex texlive-collection-langcyrillic texlive-collection-latexrecommended texlive-collection-latexextra texlive-collection-fontsrecommended texlive-collection-mathscience liberation-serif-fonts liberation-mono-fonts tex-gyre-math-fonts" >&2
  elif [[ "$(uname -s)" == "Darwin" ]]; then
    echo "WARNING: Не найдены все пакеты XeLaTeX/шрифты. Установите MacTeX/BasicTeX (macOS):" >&2
    echo "  brew install --cask mactex-no-gui" >&2
  else
    echo "WARNING: Не удалось определить пакетный менеджер. Установите texlive-xetex, кириллические пакеты и шрифты Times New Roman / Liberation + TeX Gyre Termes Math вручную." >&2
  fi
}

if [[ "$UNINSTALL" == "1" ]]; then
  removed=0
  for cand in "$TARGET_BIN" "/usr/local/bin/gostdoc" "${HOME}/.local/bin/gostdoc"; do
    if [[ -e "$cand" || -L "$cand" ]]; then
      if [[ -w "$(dirname "$cand")" ]]; then
        rm -f "$cand"
      else
        sudo rm -f "$cand"
      fi
      echo "Удалён: $cand"
      removed=1
    fi
  done
  if [[ "$removed" == "0" ]]; then
    echo "gostdoc не найден в стандартных каталогах PATH."
  fi
  exit 0
fi

chmod +x "$SCRIPT_DIR/gostdoc" "$SCRIPT_DIR/install.sh" 2>/dev/null || true

if [[ "$MODE" == "native" ]]; then
  BUILT_BIN=""

  if [[ "$FORCE_DOCKER_BUILD" == "0" ]] && command -v cargo >/dev/null 2>&1; then
    echo "[1/4] Сборка нативного бинарника Rust через локальный cargo (тесты + release)..."
    (cd "$SCRIPT_DIR" && cargo test --release && cargo build --release)
    BUILT_BIN="$SCRIPT_DIR/target/release/gostdoc"
  elif [[ "$(uname -s)" == "Linux" ]] && detect_docker_cmd; then
    echo "[1/4] Одноразовая сборка статического Linux-бинарника Rust через Docker (тесты + musl release)..."
    BUILDER_IMAGE="${IMAGE%%:*}-static-builder:latest"
    "${DOCKER_CMD[@]}" build --target static-builder -t "$BUILDER_IMAGE" "$SCRIPT_DIR"
    mkdir -p "$SCRIPT_DIR/target/release"
    CID="$("${DOCKER_CMD[@]}" create "$BUILDER_IMAGE" true)"
    trap '"${DOCKER_CMD[@]}" rm -f "$CID" >/dev/null 2>&1 || true' EXIT
    "${DOCKER_CMD[@]}" cp "${CID}:/out/gostdoc" "$SCRIPT_DIR/target/release/gostdoc"
    "${DOCKER_CMD[@]}" rm -f "$CID" >/dev/null 2>&1 || true
    trap - EXIT
    chmod 0755 "$SCRIPT_DIR/target/release/gostdoc"
    BUILT_BIN="$SCRIPT_DIR/target/release/gostdoc"
  else
    echo "ERROR: Для нативной сборки нужен либо локальный cargo (Rust), либо Docker на Linux." >&2
    echo "       Установите Rust (https://rustup.rs) или используйте 'bash install.sh --docker'." >&2
    exit 1
  fi

  if [[ "$SKIP_DEPS" == "0" ]]; then
    echo "[2/4] Проверка локального XeLaTeX и ГОСТ-шрифтов..."
    ensure_host_xelatex_and_fonts
  else
    echo "[2/4] Проверка зависимостей пропущена (--skip-deps)."
  fi

  echo "[3/4] Установка нативного бинарника в ${TARGET_BIN}..."
  install_file "$BUILT_BIN" "$TARGET_BIN"

  echo "[4/4] Прогрев предкомпилированного .fmt-кэша XeLaTeX..."
  if command -v xelatex >/dev/null 2>&1; then
    "$TARGET_BIN" warmup || true
  else
    echo "INFO: xelatex пока не найден в PATH — кэш .fmt соберётся автоматически при первом запуске."
  fi
else
  if ! detect_docker_cmd; then
    echo "ERROR: Не найден docker. Установите Docker или запустите нативную установку 'bash install.sh'." >&2
    exit 1
  fi

  echo "[1/2] Сборка Docker-образа ${IMAGE} (компиляция Rust + тесты + XeLaTeX + .fmt-кэш)..."
  "${DOCKER_CMD[@]}" build -t "$IMAGE" "$SCRIPT_DIR"

  echo "[2/2] Установка обёртки gostdoc (режим Docker) в ${TARGET_BIN}..."
  install_file "$SCRIPT_DIR/gostdoc" "$TARGET_BIN"
fi

echo
echo "Готово! Установлено: ${TARGET_BIN}"

if [[ ":${PATH}:" != *":${INSTALL_DIR}:"* ]]; then
  echo "Внимание: каталог ${INSTALL_DIR} не найден в PATH."
  echo "Добавьте в ~/.zshrc или ~/.bashrc:"
  echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
else
  echo "Проверка версии:"
  "$TARGET_BIN" --version || true
fi

echo
echo "Использование из любой папки:"
echo "  gostdoc path/to/report.md"
