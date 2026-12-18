#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${GOSTDOC_IMAGE:-gostdoc-portable:latest}"
INSTALL_DIR="${PREFIX:-/usr/local/bin}"
RUNTIME_DIR="${GOSTDOC_RUNTIME_DIR:-${XDG_DATA_HOME:-${HOME}/.local/share}/gostdoc/runtime}"
UNINSTALL=0

usage() {
  cat <<'EOF'
Установка gostdoc в глобальное окружение (PATH).

Docker используется ОДИН РАЗ для сборки полностью автономного комплекта
(статический бинарник Go + портативный XeLaTeX + шрифты Times New Roman /
Courier New / TeX Gyre Termes Math + предпрогретые .fmt-кэши).
На хост НЕ ставятся системные пакеты, а при сборке PDF Docker НЕ запускается.

Использование:
  bash install.sh              Установить gostdoc в /usr/local/bin
  bash install.sh --user       Установить gostdoc в ~/.local/bin (без sudo)
  bash install.sh --uninstall  Удалить gostdoc, автономный runtime и кэш
EOF
}

for arg in "$@"; do
  case "$arg" in
    --user)
      INSTALL_DIR="${HOME}/.local/bin"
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
  local dst_dir probe
  dst_dir="$(dirname "$dst")"
  probe="$dst_dir"
  while [[ ! -e "$probe" && "$probe" != "/" ]]; do
    probe="$(dirname "$probe")"
  done
  if [[ -w "$probe" ]]; then
    mkdir -p "$dst_dir"
    install -m 0755 "$src" "$dst"
  else
    echo "Требуются права sudo для установки бинарника в ${dst_dir}..."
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
      echo "Удалён бинарник: $cand"
      removed=1
    fi
  done
  if [[ -d "$RUNTIME_DIR" ]]; then
    rm -rf "$RUNTIME_DIR"
    echo "Удалён автономный runtime: $RUNTIME_DIR"
    removed=1
  fi
  CACHE_DIR="${GOSTDOC_CACHE_DIR:-${XDG_CACHE_HOME:-${HOME}/.cache}/gostdoc}"
  if [[ -d "$CACHE_DIR" ]]; then
    rm -rf "$CACHE_DIR"
    echo "Удалён кэш: $CACHE_DIR"
    removed=1
  fi
  if [[ "$removed" == "0" ]]; then
    echo "gostdoc не найден в стандартных каталогах."
  fi
  exit 0
fi

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "ERROR: Автономный комплект поддерживается только на Linux." >&2
  exit 1
fi

if ! command -v docker >/dev/null 2>&1; then
  echo "ERROR: Для одноразовой сборки автономного комплекта нужен Docker." >&2
  exit 1
fi

if docker info >/dev/null 2>&1; then
  DOCKER_CMD=(docker)
else
  DOCKER_CMD=(sudo docker)
fi

echo "[1/3] Сборка автономного комплекта в Docker (Go + тесты + XeLaTeX + шрифты + .fmt)..."
"${DOCKER_CMD[@]}" build --target portable -t "$IMAGE" "$SCRIPT_DIR"

echo "[2/3] Распаковка автономного runtime в ${RUNTIME_DIR}..."
STAGE_DIR="${RUNTIME_DIR}.new.$$"
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR"
trap 'rm -rf "$STAGE_DIR"' EXIT
"${DOCKER_CMD[@]}" run --rm --entrypoint tar "$IMAGE" -C /portable -cf - . \
  | tar --no-same-owner -C "$STAGE_DIR" -xf -
rm -rf "$RUNTIME_DIR"
mv "$STAGE_DIR" "$RUNTIME_DIR"
trap - EXIT

echo "[3/3] Установка нативного бинарника в ${TARGET_BIN}..."
install_file "${RUNTIME_DIR}/bin/gostdoc" "$TARGET_BIN"
"${RUNTIME_DIR}/bin/fc-cache" -f >/dev/null 2>&1 || true

echo
echo "Готово: ${TARGET_BIN}"
echo "Runtime: ${RUNTIME_DIR} (Docker при сборке PDF больше не используется)"

if [[ ":${PATH}:" != *":${INSTALL_DIR}:"* ]]; then
  echo "Добавьте каталог в PATH (~/.bashrc или ~/.zshrc):"
  echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
else
  "$TARGET_BIN" --version || true
fi

echo "Использование: gostdoc path/to/report.md"
