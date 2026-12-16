#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${GOSTDOC_IMAGE:-gostdoc:latest}"
MODE="docker"
INSTALL_DIR="${PREFIX:-/usr/local/bin}"

usage() {
  cat <<'EOF'
Установка gostdoc в глобальное окружение (PATH).

Использование:
  bash install.sh              Собрать Docker-образ (Rust + XeLaTeX) и установить gostdoc в /usr/local/bin
  bash install.sh --user       Установить в ~/.local/bin (без sudo для копирования)
  bash install.sh --local      Собрать нативно через cargo (без Docker, нужен локальный xelatex)
  bash install.sh --uninstall  Удалить gostdoc из окружения
EOF
}

UNINSTALL=0
for arg in "$@"; do
  case "$arg" in
    --user)
      INSTALL_DIR="${HOME}/.local/bin"
      ;;
    --local)
      MODE="local"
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

if [[ "$MODE" == "local" ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "ERROR: Не найден cargo. Установите Rust или запустите без --local (через Docker)." >&2
    exit 1
  fi
  if ! command -v xelatex >/dev/null 2>&1; then
    echo "WARNING: xelatex не найден в PATH — для сборки PDF потребуется установить texlive-xetex." >&2
  fi
  echo "[1/2] Сборка нативного бинарника Rust (cargo test + build --release)..."
  (cd "$SCRIPT_DIR" && cargo test --release && cargo build --release)
  echo "[2/2] Установка бинарника в ${TARGET_BIN}..."
  install_file "$SCRIPT_DIR/target/release/gostdoc" "$TARGET_BIN"
else
  if ! command -v docker >/dev/null 2>&1; then
    echo "ERROR: Не найден docker. Установите Docker или используйте 'bash install.sh --local'." >&2
    exit 1
  fi

  DOCKER_CMD=(docker)
  if ! docker info >/dev/null 2>&1; then
    DOCKER_CMD=(sudo docker)
  fi

  echo "[1/2] Сборка Docker-образа ${IMAGE} (компиляция Rust + тесты + XeLaTeX)..."
  "${DOCKER_CMD[@]}" build -t "$IMAGE" "$SCRIPT_DIR"

  echo "[2/2] Установка команды gostdoc в ${TARGET_BIN}..."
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
