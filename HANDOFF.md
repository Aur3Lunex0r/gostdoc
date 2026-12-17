# HANDOFF

## 2026-12-16
- Проверена структура корня проекта (`Cargo.toml`, `Dockerfile`, `README.md`, `fonts/`, `gostdoc`, `install.sh`, `src/`).
- По запросу пользователя прочитано и выведено содержимое `skills/system_skills/ultra_mode/SKILL.md`.
- Создан `HANDOFF.md` для дальнейшего ведения контекста между сессиями.
- Пользователю дано краткое пояснение о содержании и назначении `ultra_mode/SKILL.md`.
- Получено полное дерево каталога `skills/system_skills/` (25 скиллов и их подкаталоги `references/`) и подготовлено описание каждого скилла.

## 2026-12-17
- По скриншоту пользователя диагностированы две проблемы в генераторе XeLaTeX (`src/latex.rs`):
  1. Лишняя пустая строка перед подразделами (`\gostHTwo` и др.): команда `\singlespacing` из пакета `setspace` внутри себя выполняет `\vskip\baselineskip`, добавляя лишнюю строку перед заголовком, таблицами, рисунками, оглавлением и приложениями. Заменено на `\setstretch{1}` (одинарный интервал без `\vskip\baselineskip`).
  2. Мелкий шрифт инлайн-кода/путей (`` `/files/12345.pdf` ``): двойное уменьшение из-за `\setmonofont{Courier New}[Scale=0.86]` плюс `\fontsize{12pt}{14pt}` в `render_inline` (итог ~10,32 pt в тексте 14 pt). Убран `Scale=0.86` у `Courier New` (оставлен только для `Liberation Mono`), а инлайн-код переведён на `{\ttfamily ...}` в текущем кегле текста (блоки кода сохраняют 12 pt).
- В `src/tests.rs` добавлен регрессионный тест `test_heading_no_singlespacing_skip_and_inline_code_size`.
- Локальная проверка `cargo test` невозможна в текущем контейнере (отсутствуют `cargo` и `xelatex`).
- Восстановлена исходная Rust-кодовая база (`Cargo.toml`, `gostdoc`, `install.sh`, `src/*.rs`) после временной миграции в TypeScript/Express; все `.ts`-файлы, `server.ts`, `tsconfig.json`, `dist/`, `node_modules/`, `bun.lock` удалены.
- Веб-часть заменена на минимальную zero-dependency заглушку (`.dev-server.mjs` на порту `3000` с `/api/health` и статическим `public/index.html`, минимальный `package.json`).
- В `.gitignore` под секцией `# AI Studio dev server shim` добавлены все файлы окружения AI Studio (`/package.json`, `/package-lock.json`, `/bun.lock`, `/node_modules/`, `/dist/`, `/.dev-server.mjs`, `/public/`, `/metadata.json`, `/.env.example`).
- Исправлено оформление листингов кода (`Block::Code` в `src/latex.rs`) и проверено соответствие ГОСТ 7.32–2017 (п. 6.1.1, п. 6.1.2) и методическим требованиям (УрФУ ИРИТ-РтФ / ГОСТ 19.401–78):
  1. Устранены лишние пустые строки/разрежение в листингах: в `Block::Code` глобальный `\onehalfspacing` (`\baselinestretch = 1.25`) умножал `\fontsize{12pt}{18pt}` до `22.5pt` (почти двойной интервал), а у `Verbatim` не были обнулены `listparameters` (`\parsep`, `\itemsep`, `\parskip`) и `\parindent`. Переведено на одинарный интервал `\setstretch{1}` + `fontsize=\fontsize{12pt}{14pt}\selectfont` + `formatcom=\setstretch{1}` + `listparameters={...=0pt}` + `\finalhyphendemerits=0\linepenalty=10000` + `breakcollapsespaces=true`.
  2. Добавлена функция `normalize_code_block_text`: нормализация `\r\n`/`\r`, удаление невидимых BOM/ZW chars, разворачивание `\t` в 4 пробела (`tabsize=4`), удаление хвостовых пробелов (предотвращает перенос пробелов `fvextra` на пустую строку) и обрезка ведущих/завершающих пустых строк блока.
  3. Добавлена опциональная ГОСТ-подпись и нумерация листингов над кодом (`Листинг N – Подпись` / `Листинг А.N – Подпись` без точки в конце через `: Подпись {#lst:id}`, `Листинг N – Подпись {#lst:id}` или атрибуты `{#lst:id caption="..."}`), перекрёстные ссылки `@lst:id` / `листинг N` в `src/parser.rs`, `src/refs.rs`, `src/latex.rs` и проверка в `src/lint.rs`.
  4. Добавлен регрессионный тест `test_code_listing_single_spacing_no_ghost_lines_and_gost_captions` в `src/tests.rs` и обновлена секция 11 в `README.md`.
- По вопросу о таблицах проверено (`src/latex.rs`): содержимое таблиц (`longtable`) набирается в **12 pt** (`\fontsize{12pt}{14pt}` при `\setstretch{1}`), а подпись `Таблица N – ...` и `Продолжение таблицы N` — в **14 pt**; это соответствует ГОСТ 7.32–2017 (п. 6.6.7: «В таблице допускается применять размер шрифта меньше, чем в тексте отчёта»).
- Пользователю дано уточнение по текущим параметрам листинга кода (`src/latex.rs`): сам код — **12 pt**, одинарный межстрочный интервал (`\setstretch{1}`, базовый интерлиньяж **14 pt**, т. е. `1,0` вместо прежних `18pt * 1.25 = 22.5pt`), подпись `Листинг N – ...` над блоком — **14 pt**.
- По логу XeLaTeX от пользователя (`! Package xkeyval Error: breakcollapsespaces undefined`) удалён ключ `breakcollapsespaces=true` из `verb_opts` в `src/latex.rs` (отсутствует в `fvextra` из TeX Live 2022 / Debian Bookworm; хвостовые пробелы уже обрезаются на уровне `normalize_code_block_text`), добавлена регрессионная проверка в `src/tests.rs`.
- По скриншоту пользователя (`public/assets/aistudio/2026-12-18_04-13-05_0ab70575.png`) выявлена причина, почему блок кода всё ещё рендерился в `14.4pt` (и переносил строки `psql ... lab2.sql` на новую строку): `formatcom=\setstretch{1}` в `fancyvrb` выполнялся ПОСЛЕ `fontsize=...` и через внутренний `\@currsize` в `setspace` сбрасывал шрифт обратно в `\normalsize` (`14.4pt / 17.3pt`). Удалён `formatcom=\setstretch{1}` и заменено на `fontsize=\linespread{1}\fontsize{12pt}{14pt}\selectfont` (не вызывает `\@currsize`).
