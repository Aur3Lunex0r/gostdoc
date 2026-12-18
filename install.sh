#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${GOSTDOC_IMAGE:-gostdoc:latest}"
MODE="portable"
INSTALL_DIR="${PREFIX:-/usr/local/bin}"
RUNTIME_DIR="${GOSTDOC_RUNTIME_DIR:-${XDG_DATA_HOME:-${HOME}/.local/share}/gostdoc/runtime}"

usage() {
  cat <<'EOF'
Установка gostdoc в глобальное окружение (PATH).

По умолчанию Docker используется ОДИН РАЗ для сборки полностью автономного
нативного комплекта (статический бинарник Rust + портативный XeLaTeX + шрифты
Times New Roman / Courier New / TeX Gyre Termes Math + предкомпилированный .fmt),
который распаковывается в ~/.local/share/gostdoc/runtime.
Никакие системные пакеты (apt/pacman/dnf) на хост НЕ ставятся, а при запуске
`gostdoc report.md` Docker больше НЕ используется!

Использование:
  bash install.sh              Автономная нативная установка (рекомендуется: 0 apt на хосте, 0 Docker в рантайме)
  bash install.sh --user       Установить бинарник в ~/.local/bin (совсем без sudo)
  bash install.sh --local      Собрать нативно через локальные cargo и системный xelatex (без Docker)
  bash install.sh --docker     Классический режим: запускать каждый PDF внутри Docker-контейнера
  bash install.sh --uninstall  Удалить gostdoc и автономный runtime из системы
EOF
}

UNINSTALL=0
for arg in "$@"; do
  case "$arg" in
    --user)
      INSTALL_DIR="${HOME}/.local/bin"
      ;;
    --portable|--native)
      MODE="portable"
      ;;
    --local)
      MODE="local"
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
    echo "Требуются права sudo для установки бинарника в ${dst_dir}..."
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

chmod +x "$SCRIPT_DIR/gostdoc" "$SCRIPT_DIR/install.sh" 2>/dev/null || true

if [[ "$MODE" == "portable" ]]; then
  if [[ "$(uname -s)" != "Linux" ]]; then
    echo "ERROR: Автономный Linux-комплект поддерживается только на Linux. Используйте --local или --docker." >&2
    exit 1
  fi
  if ! detect_docker_cmd; then
    echo "ERROR: Для одноразовой сборки автономного комплекта нужен Docker (или используйте 'bash install.sh --local')." >&2
    exit 1
  fi

  PORTABLE_IMAGE="${IMAGE%%:*}-portable:latest"
  echo "[1/3] Одноразовая сборка автономного комплекта внутри Docker (Rust + тесты + XeLaTeX + шрифты + .fmt)..."
  "${DOCKER_CMD[@]}" build --target portable -t "$PORTABLE_IMAGE" "$SCRIPT_DIR"

  echo "[2/3] Извлечение автономного runtime в ${RUNTIME_DIR} (без установки системных пакетов на хост)..."
  STAGE_DIR="${RUNTIME_DIR}.new.$$"
  rm -rf "$STAGE_DIR"
  mkdir -p "$STAGE_DIR"
  trap 'rm -rf "$STAGE_DIR"' EXIT
  "${DOCKER_CMD[@]}" run --rm --entrypoint tar "$PORTABLE_IMAGE" -C /portable -cf - . \
    | tar --no-same-owner -C "$STAGE_DIR" -xf -
  rm -rf "$RUNTIME_DIR"
  mv "$STAGE_DIR" "$RUNTIME_DIR"
  trap - EXIT

  echo "[3/3] Установка нативного бинарника в ${TARGET_BIN}..."
  install_file "${RUNTIME_DIR}/bin/gostdoc" "$TARGET_BIN"

  # Warm fontconfig cache cleanly in user cache dir (pre-warmed .fmt is already inside $RUNTIME_DIR/fmt)
  "${RUNTIME_DIR}/bin/fc-cache" -f >/dev/null 2>&1 || true

elif [[ "$MODE" == "local" ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "ERROR: Не найден cargo. Установите Rust или запустите 'bash install.sh' (автономная сборка через Docker)." >&2
    exit 1
  fi
  echo "[1/3] Сборка нативного бинарника Rust через локальный cargo (тесты + release)..."
  (cd "$SCRIPT_DIR" && cargo test --release && cargo build --release)
  echo "[2/3] Установка бинарника в ${TARGET_BIN}..."
  install_file "$SCRIPT_DIR/target/release/gostdoc" "$TARGET_BIN"
  echo "[3/3] Прогрев .fmt-кэша XeLaTeX..."
  if command -v xelatex >/dev/null 2>&1; then
    "$TARGET_BIN" warmup || true
  else
    echo "WARNING: xelatex не найден в PATH — для --local нужен локальный xelatex (либо запустите без --local)." >&2
  fi
else
  if ! detect_docker_cmd; then
    echo "ERROR: Не найден docker. Установите Docker или используйте 'bash install.sh --local'." >&2
    exit 1
  fi

  echo "[1/2] Сборка Docker-образа ${IMAGE} (компиляция Rust + тесты + XeLaTeX + .fmt-кэш)..."
  "${DOCKER_CMD[@]}" build -t "$IMAGE" "$SCRIPT_DIR"

  echo "[2/2] Установка обёртки gostdoc (режим Docker) в ${TARGET_BIN}..."
  install_file "$SCRIPT_DIR/gostdoc" "$TARGET_BIN"
fi

echo
echo "Готово! Установлено: ${TARGET_BIN}"
if [[ "$MODE" == "portable" ]]; then
  echo "Автономный runtime: ${RUNTIME_DIR} (Docker при запуске больше не нужен)"
fi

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
