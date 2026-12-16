# gostdoc (Rust + XeLaTeX + Docker)

Автономный компилятор отчётов по ГОСТ 7.32–2017 напрямую из **Obsidian Markdown (`.md`)** через нативный **XeLaTeX** (без Typst-трансляции, без Python-рантайма и без зависимостей от ОС хоста).

## Что изменилось по сравнению с Python/Typst-версией

- **Нативный LaTeX (XeLaTeX):** формулы `$...$` и `$$...$$` из Obsidian передаются в XeLaTeX напрямую, без костылей трансляции LaTeX → Typst и без `pandoc`.
- **Один бинарник на Rust:** быстрый парсер, интерполяция `{{var}}`, ГОСТ-типографика и генератор `.tex` собраны в один статический бинарник (~3–5 МБ).
- **Docker multi-stage:** в финальном образе только бинарник `gostdoc` + минимальный `texlive-xetex` с кириллицей и шрифтами. Не засоряет систему.
- **Только структурный линтер:** удалены все проверки содержимого текста (местоимения «я/мы», шаблоны сокращений, стиль, «Википедия», типографические придирки). `gostdoc lint` проверяет только реальные поломки сборки: битые пути к картинкам, отсутствующие JSON-ключи `{{var}}`, битые якоря `@eq`/`@fig`/`@tbl`/`@sec`/`@app`/`[@bib]`/`[^fn]`, незакрытые блоки ` ``` `/`$$`/`:::` и запрещённые ГОСТом буквы приложений.

## Быстрый старт (Docker)

### 1. Установка одной командой (сборка образа + добавление `gostdoc` в `PATH`)

```bash
bash gostdoc-rs/install.sh
```

Скрипт соберёт Docker-образ `gostdoc:latest` (Rust + тесты + XeLaTeX) и установит команду `gostdoc` глобально в `/usr/local/bin/gostdoc`.

Полезные флаги:
- `bash gostdoc-rs/install.sh --user` — установить в `~/.local/bin/gostdoc`
- `bash gostdoc-rs/install.sh --local` — собрать нативный бинарник через локальный `cargo` (без Docker)
- `bash gostdoc-rs/install.sh --uninstall` — удалить `gostdoc` из `PATH`

> **Шрифт Times New Roman (опционально):** по умолчанию в образе используется метрически идентичный **Liberation Serif** (+ **Liberation Mono** для кода). Если нужен оригинальный **Times New Roman / Courier New**, скопируйте файлы `times*.ttf` и `cour*.ttf` в папку `gostdoc-rs/fonts/` перед запуском `install.sh` — `gostdoc` подхватит их автоматически.

### 2. Использование (полная обратная совместимость)

```bash
# Сборка PDF рядом с .md (автоматически подхватывает корень Obsidian vault)
gostdoc path/to/report.md

# Явная сборка с указанием выходного PDF и сохранением .tex
gostdoc build path/to/report.md -o out.pdf --keep-tex

# Только сгенерировать .tex (без запуска XeLaTeX)
gostdoc tex path/to/report.md

# Структурная проверка (без придирок к тексту)
gostdoc lint path/to/report.md

# Запуск Python-скрипта расчётов на хосте без __pycache__
gostdoc run calc.py
```

## Локальная сборка без Docker (опционально)

Если на машине уже установлены `cargo` и `xelatex`:

```bash
cd gostdoc-rs
cargo test
cargo build --release
GOSTDOC_LOCAL=1 ./gostdoc path/to/report.md
```

## Поддерживаемый синтаксис (100% обратная совместимость)

- YAML frontmatter (`preset: urfu_irit_rtf`, `work`, `title`, `discipline`, `students`, `group`/`groups`, `teacher`, `city`, `year`, `data`, `toc`).
- Подстановка данных из JSON: `{{var}}`, `{{var:.2f}}`, вложенные ключи `{{section.val}}`.
- Директивы `<!-- TOC -->` / `[[TOC]]`, `<!-- PAGEBREAK -->` / `[[PAGEBREAK]]`.
- Заголовки `#`..`####` (структурные H1 по центру ПРОПИСНЫМИ, нумерованные H1 с отступом `1,25 см`, H2-root под `# ХОД РАБОТЫ`, синхронизация ручной нумерации).
- Списки `-`, `*`, `–`, `1.`, `1)`, `а)` с вложенностью по отступам.
- Нативные LaTeX-формулы `$...$` и `$$...$$ {#eq:id}` (однострочные и многострочные), блок `:::where` и строки `где ...`, длинные 1024-битные числа (RSA) с автопереносом через `seqsplit`.
- Иллюстрации `![[img/fig.png|Подпись|14cm]]{#fig:id}` и `![Подпись](img/fig.png){#fig:id width=14cm explication="..."}` с поиском по `img/`, `../img/`, `report_assets/`, `attachments/` и `.obsidian` vault.
- Таблицы `: Подпись {#tbl:id}` / `Таблица N – Подпись` через `longtable` на 100% ширины с авто-повтором шапки и `Продолжение таблицы N`.
- Кликабельные чёрные ссылки `@eq:id`, `(@eq:id)`, `@fig:id`, `@tbl:id`, `@sec:id`, `@app:id`, `[@bib, с. 20]`, текстовые (`на рисунке 1`, `в таблице 2`, `по формуле (1)`), голые URL и сноски `[^id]`.
- Блоки кода ` ```lang ` / `:::code`, альбомная ориентация `:::landscape`, приложения `:::appendix А (обязательное) Заголовок {#app:id}`, список источников `:::bib`.
