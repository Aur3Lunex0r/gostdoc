package gostdoc

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func bodyOnly(t *testing.T, fullTex string) string {
	t.Helper()
	b, ok := BodyFromFullTex(fullTex)
	if !ok {
		t.Fatalf("BodyFromFullTex returned ok=false")
	}
	return b
}

func TestTypographyGOST(t *testing.T) {
	in := `В работе "Тест" (и т. д.) показано -- значение -15000 м и 5000000 Вт, автор И. И. Иванов.`
	out := PolishGOSTProse(in, true)

	if !strings.Contains(out, "«Тест»") {
		t.Errorf("expected guillemets «Тест», got: %q", out)
	}
	if !strings.Contains(out, "\u00A0– ") && !strings.Contains(out, " – ") {
		t.Errorf("expected en-dash for --, got: %q", out)
	}
	if !strings.Contains(out, "−15\u00A0000\u00A0м") {
		t.Errorf("expected minus + NBSP thousands + NBSP unit (−15 000 м), got: %q", out)
	}
	if !strings.Contains(out, "5\u00A0000\u00A0000\u00A0Вт") {
		t.Errorf("expected 5 000 000 Вт with NBSP, got: %q", out)
	}
	if !strings.Contains(out, "И.\u00A0И.\u00A0Иванов") {
		t.Errorf("expected initials bound with NBSP, got: %q", out)
	}
	if !strings.Contains(out, "В\u00A0работе") {
		t.Errorf("expected NBSP after preposition В, got: %q", out)
	}
}

func TestNormalizeMDDoubleDashesSkipsCodeMathAndFrontmatter(t *testing.T) {
	md := "---\ntitle: A -- B\n---\nТекст -- тире и `cmd --flag` и $a -- b$.\n\n```bash\npg_dump --clean --if-exists\n```\n"
	out := NormalizeMDDoubleDashes(md)
	if !strings.Contains(out, "title: A -- B") {
		t.Errorf("frontmatter -- should not be modified: %s", out)
	}
	if !strings.Contains(out, "Текст – тире") {
		t.Errorf("prose -- should become en-dash: %s", out)
	}
	if !strings.Contains(out, "`cmd --flag`") {
		t.Errorf("inline code -- should stay intact: %s", out)
	}
	if !strings.Contains(out, "pg_dump --clean --if-exists") {
		t.Errorf("code block -- should stay intact: %s", out)
	}
}

func TestObsidianCommentsStrippedCleanly(t *testing.T) {
	md := `---
title: Test
tags:
  - lab
  - gost
---

# ВВЕДЕНИЕ

<!-- TOC -->

Текст %%скрытый инлайн-комментарий%% продолжение.

%%
Многострочный комментарий Obsidian
с кодом и таблицами
%%

<!-- Обычный HTML комментарий должен исчезнуть -->

` + "```python\n" + `x = "%%не трогать в коде%%"
` + "```\n" + `

<!-- PAGEBREAK -->
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if strings.Contains(tex, "скрытый инлайн") || strings.Contains(tex, "Многострочный комментарий") {
		t.Errorf("Obsidian %% comments leaked into LaTeX")
	}
	if strings.Contains(tex, "Обычный HTML комментарий") {
		t.Errorf("HTML comment leaked into LaTeX")
	}
	if !strings.Contains(tex, `\gostToc`) {
		t.Errorf("<!-- TOC --> directive must be preserved")
	}
	if !strings.Contains(tex, `\clearpage`) {
		t.Errorf("<!-- PAGEBREAK --> directive must be preserved")
	}
	if !strings.Contains(tex, `%%не трогать в коде%%`) {
		t.Errorf("%% inside code block must be preserved")
	}
}

func TestObsidianInlineFeaturesAndSnakeCase(t *testing.T) {
	md := `---
preset: none
---

# 1 Обзор системы

Проверка snake_case_ident, user_id_1 и **жирный**, __жирный2__, *курсив*, _курсив2_, ***жирный курсив***, ___жк2___.

Также ==выделение==, ~~зачёркнутый текст здесь~~, H<sub>2</sub>O и x<sup>2</sup>, экранирование \*звёзд\* и \_подчёркиваний\_, а ещё встроенная сноска^[Текст встроенной сноски] и обычная[^fn1].

Ссылки: [[#1 Обзор системы]], [[Внешняя заметка|псевдоним ссылки]], [документация](https://example.com).

[^fn1]: Первая строка сноски
    и продолжение на второй строке.
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	body := bodyOnly(t, tex)

	if strings.Contains(body, `\textit{case}`) || strings.Contains(body, `\textit{id}`) {
		t.Errorf("snake_case triggered italic wrongly:\n%s", body)
	}
	if !strings.Contains(body, `snake\_case\_ident`) && !strings.Contains(body, `snake\_\allowbreak{}case\_\allowbreak{}ident`) {
		t.Errorf("expected snake_case_ident preserved, got:\n%s", body)
	}
	for _, want := range []string{
		`\textbf{жирный}`,
		`\textbf{жирный2}`,
		`\textit{курсив}`,
		`\textit{курсив2}`,
		`\textbf{\textit{жирный курсив}}`,
		`\textbf{\textit{жк2}}`,
		`\textbf{выделение}`,
		`\gostStrike{зачёркнутый} \gostStrike{текст} \gostStrike{здесь}`,
		`H\textsubscript{2}O`,
		`x\textsuperscript{2}`,
		`\footnote{Текст встроенной сноски}`,
		`\footnote{Первая строка сноски и продолжение на второй строке.}`,
		`\hyperref[gost-ref-sec-1]{`,
		`псевдоним ссылки`,
		`\href{https://example.com}{документация}`,
	} {
		if !strings.Contains(body, want) {
			t.Errorf("missing expected output %q in body:\n%s", want, body)
		}
	}
}

func TestObsidianCalloutsBlockquotesTaskListsAndHR(t *testing.T) {
	md := `---
preset: none
---

# 1 Проверка блоков

> [!warning] Важное ограничение
> Первая строка предупреждения.
> Вторая строка с **выделением**.

> [!tip]-
> Совет без пользовательского заголовка.

> Обычная цитата из документа.

---

***

- [x] Выполненная задача
- [ ] Открытая задача
- Обычный пункт
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	body := bodyOnly(t, tex)

	if !strings.Contains(body, `\textbf{Важное ограничение}`) {
		t.Errorf("missing custom callout title in:\n%s", body)
	}
	if !strings.Contains(body, `\textbf{Рекомендация}`) {
		t.Errorf("missing default Russian callout label for [!tip] in:\n%s", body)
	}
	if !strings.Contains(body, `Обычная цитата из~документа.`) && !strings.Contains(body, `Обычная цитата из документа.`) {
		t.Errorf("missing plain blockquote in:\n%s", body)
	}
	if !strings.Contains(body, `\gostTaskChecked`) || !strings.Contains(body, `\gostTaskBox`) {
		t.Errorf("missing task list checkboxes in:\n%s", body)
	}
	if strings.Contains(body, "\n---\n") || strings.Contains(body, "\n***\n") {
		t.Errorf("horizontal rules should be cleanly omitted, got:\n%s", body)
	}
}

func TestObsidianImagesAndWidthHeightParsing(t *testing.T) {
	if _, hasW, _, hasH := ParseWidthHeightCM("500"); !hasW || hasH {
		t.Errorf("expected width only for 500, got hasW=%v hasH=%v", hasW, hasH)
	}
	if _, hasW, _, hasH := ParseWidthHeightCM("500x300"); !hasW || !hasH {
		t.Errorf("expected width and height for 500x300, got hasW=%v hasH=%v", hasW, hasH)
	}
	if dec := DecodeLocalImageTarget(`<images/my%20chart.png "Заголовок">`); dec != "images/my chart.png" {
		t.Errorf("unexpected decoded path: %q", dec)
	}

	blocks := ParseBlocks("![Схема сети|400](net%20map.png)\n")
	if len(blocks) != 1 || blocks[0].Kind != BlockImage {
		t.Fatalf("expected 1 BlockImage, got %+v", blocks)
	}
	if blocks[0].Caption != "Схема сети" {
		t.Errorf("expected caption 'Схема сети', got %q", blocks[0].Caption)
	}
	if blocks[0].Target != "net map.png" {
		t.Errorf("expected decoded target 'net map.png', got %q", blocks[0].Target)
	}
	if blocks[0].Width != "400" {
		t.Errorf("expected parsed Width '400', got %q", blocks[0].Width)
	}

	blocks2 := ParseBlocks("![[diagram.png|600x300]]\n")
	if len(blocks2) != 1 || blocks2[0].Kind != BlockImage {
		t.Fatalf("expected 1 BlockImage, got %+v", blocks2)
	}
	if blocks2[0].Target != "diagram.png" || blocks2[0].Width != "600x300" {
		t.Errorf("expected diagram.png with width 600x300, got target=%q width=%q", blocks2[0].Target, blocks2[0].Width)
	}
}

func TestObsidianMathEnvironmentsAndHeadingsPDFStrings(t *testing.T) {
	md := `---
preset: none
---

# 1 Криптоанализ $\varphi(n)$ и $x^2 + 1$

$$
\begin{align*}
a &= b + c \\
d &= e \cdot f
\end{align*}
$$ {#eq:sys}

$$
y = x + 1
$$ {#eq:next}
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	body := bodyOnly(t, tex)

	if !strings.Contains(body, `\texorpdfstring{`) {
		t.Errorf("heading with math must use \\texorpdfstring:\n%s", body)
	}
	if !strings.Contains(body, `φ(n)`) {
		t.Errorf("expected Unicode φ(n) in PDF bookmark string:\n%s", body)
	}
	if !strings.Contains(body, `\begin{aligned}`) || strings.Contains(body, `\begin{align*}`) {
		t.Errorf("align* inside $$ must convert to aligned:\n%s", body)
	}
	if strings.Contains(body, "\n\\nointerlineskip") {
		t.Errorf("bare \\nointerlineskip without \\ifvmode found:\n%s", body)
	}
	if !strings.Contains(body, `\ifvmode\nointerlineskip\fi`) {
		t.Errorf("expected \\ifvmode\\nointerlineskip\\fi in equation output:\n%s", body)
	}
}

func TestNegativeNumbersDoNotTriggerMathFlavor(t *testing.T) {
	md := `---
preset: none
---

# ВВЕДЕНИЕ

Температура составила -25 °С, отклонение -0,05 мм.
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if TexHasMath(tex) {
		t.Errorf("plain negative numbers should NOT trigger math flavor!\nBody:\n%s", bodyOnly(t, tex))
	}
}

func TestGOST732TablesLongtableAndFloorFirstWeights(t *testing.T) {
	headers := []string{"Роль", "Учётная запись", "Параметр", "Подробное описание прав доступа в системе"}
	rows := [][]string{
		{"`role_admin`", "`admin_1`", "`%q%u@%d`", "Полный административный доступ ко всем таблицам базы данных и резервному копированию."},
		{"`role_user`", "`user_2`", "`read_only`", "Только чтение витрин и агрегированных отчётов без изменения исходных записей."},
	}
	weights := ComputeTableColWeights(headers, rows, false)
	if len(weights) != 4 {
		t.Fatalf("expected 4 weights, got %d", len(weights))
	}
	if weights[0] < 0.16 {
		t.Errorf("column 0 too narrow for `role_admin`: %.3f (weights=%v)", weights[0], weights)
	}
	if weights[3] <= weights[0] || weights[3] <= weights[1] {
		t.Errorf("description column should be widest: %v", weights)
	}

	md := `---
preset: none
---

# 1 Результаты

Результаты приведены в @tbl:res:

: сводка параметров ` + "`users`" + `. {#tbl:res}
| параметр | значение |
| --- | --- |
| Строка 1 | Первая строка<br>Вторая строка |
| Строка 2 | Значение 2 |
`
	tex, err := GenerateLatexFromString(md, ".")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	body := bodyOnly(t, tex)

	if !strings.Contains(body, `Сводка параметров users`) {
		t.Errorf("expected normalized table caption without dot or ttfamily, got:\n%s", body)
	}
	if !strings.Contains(body, `{Параметр}`) {
		t.Errorf("expected capitalized table header, got:\n%s", body)
	}
	if !strings.Contains(body, "\\endfoot\n\\hline\n\\endlastfoot") {
		t.Errorf("expected empty \\endfoot + \\hline\\endlastfoot:\n%s", body)
	}
	if !strings.Contains(body, "\\\\*\n\\hline") {
		t.Errorf("expected \\\\*\\n\\hline between data rows:\n%s", body)
	}
	if !strings.Contains(body, `\newline `) {
		t.Errorf("expected <br> in table cell converted to \\newline:\n%s", body)
	}
	if strings.Contains(tex, `\needspace{`) {
		t.Errorf("must use \\gostNeedspace, never \\needspace")
	}
}

func TestCodeListingAndPresetLabAndJSONInterpolation(t *testing.T) {
	tmpDir := t.TempDir()
	dataPath := filepath.Join(tmpDir, "metrics.json")
	if err := os.WriteFile(dataPath, []byte(`{"latency_ms": 12.3456, "rows": 15000}`), 0o644); err != nil {
		t.Fatal(err)
	}

	md := `---
preset: lab
title: Исследование индексов PostgreSQL
subject: Базы данных
author: Иванов И. И.
group: РИ-341003
data: metrics.json
---

# ВВЕДЕНИЕ

Средняя задержка составила {{latency_ms:.2f}} мс на {{rows}} строках.

# 1 Реализация

Листинг 1 -- пример SQL-запроса {#lst:sql}
` + "```sql\n" + `

SELECT id, name
FROM users

WHERE active = true;

` + "```\n" + `

Примечание: значения усреднены по 10 прогонам.

:::appendix а (Обязательное) Исходный код {#app:code}
Дополнительный материал.
:::
`
	res, err := CompileMarkdown(md, tmpDir)
	if err != nil {
		t.Fatalf("CompileMarkdown failed: %v", err)
	}
	if !strings.Contains(res.Tex, "12.35") && !strings.Contains(res.Tex, "12,35") {
		t.Errorf("expected JSON interpolation 12.35 in output")
	}
	if !strings.Contains(res.Tex, "15~000") {
		t.Errorf("expected thousands grouping on interpolated 15000")
	}
	if !strings.Contains(res.Tex, `ОТЧЕТ`) {
		t.Errorf("expected lab titlepage with ОТЧЕТ")
	}
	if !strings.Contains(res.Tex, `fontsize=\linespread{1}\fontsize{12pt}{14pt}\selectfont`) {
		t.Errorf("expected 12pt single-spaced Verbatim without formatcom=\\setstretch{1}")
	}
	if strings.Contains(res.Tex, `formatcom=\setstretch`) || strings.Contains(res.Tex, `breakcollapsespaces`) {
		t.Errorf("forbidden Verbatim options found in output")
	}
	if !strings.Contains(res.Tex, `Иванов И. И.`) && !strings.Contains(res.Tex, `Иванов~И.~И.`) {
		t.Errorf("expected author fallback rendered as Студент on titlepage")
	}
	if !strings.Contains(res.Tex, `Листинг 1 – Пример SQL-запроса`) {
		t.Errorf("expected clean listing caption without stray dash:\n%s", bodyOnly(t, res.Tex))
	}
	body := bodyOnly(t, res.Tex)
	if !strings.Contains(body, `Примечание – Значения усреднены`) {
		t.Errorf("expected normalized GOST Примечание – ...:\n%s", body)
	}
	if !strings.Contains(body, `ПРИЛОЖЕНИЕ А`) {
		t.Errorf("expected uppercase appendix letter А:\n%s", body)
	}
	vStart := strings.Index(res.Tex, `\begin{Verbatim}`)
	vEnd := strings.Index(res.Tex, `\end{Verbatim}`)
	if vStart >= 0 && vEnd > vStart {
		vBody := res.Tex[vStart:vEnd]
		if strings.Contains(vBody, "\n\n") {
			t.Errorf("Verbatim block must not contain empty lines:\n%s", vBody)
		}
	}
}

func TestLinterCatchesGOSTViolations(t *testing.T) {
	md := `---
preset: none
---

# 1 Раздел

Ссылка на несуществующую @fig:missing и формулу @eq:missing.

$$
a = b + c
$$

где: $b$ – слагаемое.

а) пункт один;
ё) запрещённая буква.

:::appendix Ё Запрещённая буква
Текст.
:::
`
	res, err := CompileMarkdown(md, ".")
	if err != nil {
		t.Fatalf("CompileMarkdown failed: %v", err)
	}
	s := strings.Join(res.LintWarnings, "\n")
	for _, want := range []string{"@fig:missing", "[WHERE]", "[LIST]", "[APPENDIX]"} {
		if !strings.Contains(s, want) {
			t.Errorf("expected linter warning containing %q, got:\n%s", want, s)
		}
	}
}

func TestVisualAuditPass1Regressions(t *testing.T) {
	// 1. \gostStrike wraps body in braces so TeX never consumes trailing space after \box0
	if !strings.Contains(preambleGOSTCoreMacros, `\newcommand{\gostStrike}[1]{{\setbox0=\hbox{#1}\rlap{\raisebox{0.45ex}{\rule{\wd0}{0.5pt}}}\box0}}`) {
		t.Errorf("expected braced \\gostStrike definition to preserve trailing space")
	}

	// 2. GOST 7.32 footnote layout: [bottom]{footmisc} without hang, and \@makefntext with 1.25cm first-line indent
	if strings.Contains(FmtTierFast.IniSource(FmtFlavorNoMath), `[bottom,hang]{footmisc}`) {
		t.Errorf("IniSource must not use hang option on footmisc")
	}
	if !strings.Contains(preambleGOSTCoreMacros, `\renewcommand{\@makefntext}[1]`) {
		t.Errorf("expected GOST \\@makefntext override in core macros")
	}

	// 3. Manually space-grouped thousands bound with NBSP (while 4-digit year + 3-digit number is untouched)
	th := PolishGOSTProse("Таблица содержит 1 000 000 строк и 50 000 записей за 2024 100 раз.", false)
	if !strings.Contains(th, "1\u00A0000\u00A0000") || !strings.Contains(th, "50\u00A0000") {
		t.Errorf("expected NBSP-bound thousands, got: %q", th)
	}
	if strings.Contains(th, "2024\u00A0100") {
		t.Errorf("4-digit year must not glue to following 3-digit number: %q", th)
	}

	// 4. Table header preserves trailing dot on `п. п.`, `тыс.`, etc.
	if got := normalizeTableHeaderCell("Отклонение от 50 %, п. п."); got != "Отклонение от 50 %, п. п." {
		t.Errorf("expected preserved 'п. п.', got: %q", got)
	}

	// 5. Inline code allows clean breaking on long IP ranges and keeps leading `-flag` unsplit
	ipTex := RenderInline("Диапазон `192.168.10.0–192.168.10.127` и флаг `-pthread`.", nil, true, false, false, false)
	if !strings.Contains(ipTex, `–\allowbreak{}`) {
		t.Errorf("expected \\allowbreak{} inside long IP range inline code, got: %s", ipTex)
	}
	if !strings.Contains(ipTex, `\mbox{-}pthread`) {
		t.Errorf("expected unbreakable leading hyphen in `-pthread`, got: %s", ipTex)
	}

	// 6. Full integration check: NoMath with tables (`\\[5pt]`), work_type + institute, 1. @key: bib,
	//    :::code wrapping fenced block, listing caption without leading space, TOC followed by prose -> clearpage
	md := `---
preset: lab
work_type: "Лабораторная работа № 9"
institute: "Институт радиоэлектроники и информационных технологий"
title: "Проверка вёрстки без формул"
student: "Петров П. П."
group: "РИ-341003"
---

<!-- TOC -->

Текст сразу после оглавления [@pg16] и [@rfc9110].

# 1 Раздел

: Сводка, п. п. {#tbl:s}
| Показатель | Отклонение, п. п. |
| --- | ---: |
| Тест | 1,2 |

:::code
: Пример на Python {#lst:py}
` + "```python\n" + `print("ok")
` + "```\n" + `:::

# СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ

:::bib
1. @pg16: PostgreSQL 16 Documentation. 2024.
@rfc9110: RFC 9110 HTTP Semantics. 2022.
:::
`
	res, err := CompileMarkdown(md, ".")
	if err != nil {
		t.Fatalf("CompileMarkdown failed: %v", err)
	}
	if len(res.LintWarnings) > 0 {
		t.Errorf("expected 0 lint warnings, got: %v", res.LintWarnings)
	}
	if TexHasMath(res.Tex) {
		t.Errorf("document with table \\[5pt] and no math MUST NOT trigger TexHasMath!")
	}
	body := bodyOnly(t, res.Tex)
	if !strings.Contains(body, "Лабораторная работа № 9") {
		t.Errorf("work_type missing from titlepage:\n%s", body)
	}
	if !strings.Contains(body, "Институт радиоэлектроники и информационных технологий") {
		t.Errorf("institute missing from titlepage:\n%s", body)
	}
	if !strings.Contains(body, `\gostToc`+"\n\n\\clearpage") {
		t.Errorf("expected \\clearpage after \\gostToc when followed by prose:\n%s", body)
	}
	if strings.Contains(body, `\phantomsection\label{gost-ref-lst-`) && strings.Contains(body, `} Листинг`) {
		t.Errorf("listing caption must not have leading space after \\label:\n%s", body)
	}
	if strings.Contains(body, "```python") {
		t.Errorf(":::code wrapper must unwrap inner fenced code block:\n%s", body)
	}
	if !strings.Contains(body, `Листинг 1 – Пример на~Python`) {
		t.Errorf("expected unwrapped listing caption from :::code:\n%s", body)
	}
	if strings.Contains(body, "@pg16:") || strings.Contains(body, "@rfc9110:") {
		t.Errorf("bibliography key prefix was not stripped:\n%s", body)
	}
	if !strings.Contains(body, `[\hyperref[`) {
		t.Errorf("expected resolved [@pg16] / [@rfc9110] citations:\n%s", body)
	}

	// 7. Wide aligned display equation gets \resizebox overflow guard
	eqMD := "---\npreset: none\n---\n\n# 1 Формула\n\n$$\n\\begin{aligned}\nA &= B + C + D + E + F + G + H\n\\end{aligned}\n$$ {#eq:wide}\n"
	eqTex, err := GenerateLatexFromString(eqMD, ".")
	if err != nil {
		t.Fatalf("GenerateLatexFromString failed: %v", err)
	}
	if !TexHasMath(eqTex) {
		t.Errorf("expected TexHasMath=true for equation document")
	}
	if !strings.Contains(eqTex, `\resizebox{\dimexpr\linewidth-2.4cm\relax}{!}{\usebox{\gostEqBox}}`) {
		t.Errorf("expected \\resizebox overflow guard on aligned equation:\n%s", bodyOnly(t, eqTex))
	}
}

func TestTableNegativeMathAndBalancedExtraWeights(t *testing.T) {
	// Direct math vs plain minus width checks (replaces old constant "XXXX" placeholder)
	wPlain, _, _ := measureTableLinePt("−103,49", true, false)
	wMath, _, _ := measureTableLinePt("$-103{,}49$", true, false)
	wMathComma, _, _ := measureTableLinePt("$-115,04$", true, false)
	wShort, _, _ := measureTableLinePt("$R$", false, true)
	if wPlain < 39.0 || wPlain > 45.0 {
		t.Errorf("unexpected width for plain −103,49: %.2f pt", wPlain)
	}
	if wMath < 39.0 || wMath > 45.0 {
		t.Errorf("unexpected width for math $-103{,}49$: %.2f pt", wMath)
	}
	if wMathComma < 39.0 || wMathComma > 45.0 {
		t.Errorf("unexpected width for math $-115,04$: %.2f pt", wMathComma)
	}
	if wShort > 12.0 {
		t.Errorf("single-letter math $R$ overestimated: %.2f pt", wShort)
	}

	headers := []string{"Дистанция $R$, м", "$P_{rx}$, дБм", "$U$ (SMV-8,5), мкВ", "SNR, дБ", "Качество изображения"}
	cases := []struct {
		name string
		rows [][]string
	}{
		{
			name: "plain_minus",
			rows: [][]string{
				{"1,0", "−55,59", "38,27", "62,41", "Чёткое"},
				{"2,0", "−67,91", "9,65", "50,09", "Чёткое"},
				{"5,0", "−83,64", "1,60", "34,36", "Среднее"},
				{"9,9", "−95,77", "0,57", "22,23", "Плохое"},
				{"19,8", "−103,49", "0,43", "14,51", "Плохое / почти не видно"},
				{"29,7", "−107,18", "0,42", "10,82", "Не видно (при $BW = 100$ МГц)"},
				{"49,5", "−111,51", "0,42", "6,49", "Не видно"},
				{"80,2", "−115,04", "0,40", "2,96", "Не видно"},
				{"100,0", "В шуме", "0,40", "≤ 0", "Не видно"},
			},
		},
		{
			name: "math_minus",
			rows: [][]string{
				{"1,0", "$-55{,}59$", "38,27", "62,41", "Чёткое"},
				{"2,0", "$-67{,}91$", "9,65", "50,09", "Чёткое"},
				{"5,0", "$-83{,}64$", "1,60", "34,36", "Среднее"},
				{"9,9", "$-95{,}77$", "0,57", "22,23", "Плохое"},
				{"19,8", "$-103{,}49$", "0,43", "14,51", "Плохое / почти не видно"},
				{"29,7", "$-107{,}18$", "0,42", "10,82", "Не видно (при $BW = 100$ МГц)"},
				{"49,5", "$-111{,}51$", "0,42", "6,49", "Не видно"},
				{"80,2", "$-115{,}04$", "0,40", "2,96", "Не видно"},
				{"100,0", "В шуме", "0,40", "$\\le 0$", "Не видно"},
			},
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			weights := ComputeTableColWeights(headers, tc.rows, false)
			if len(weights) != 5 {
				t.Fatalf("expected 5 weights, got %d", len(weights))
			}
			sum := 0.0
			for _, w := range weights {
				sum += w
			}
			if sum < 0.995 || sum > 1.001 {
				t.Errorf("weights must sum to ~0.999, got %.4f (%v)", sum, weights)
			}
			if weights[1] < 0.13 {
				t.Errorf("col 2 ($P_{rx}$, дБм) too narrow for −115,04: %.4f (%v)", weights[1], weights)
			}
			if weights[2] > 0.25 {
				t.Errorf("col 3 ($U$ (SMV-8,5), мкВ) bloated by winner-take-all extra dump: %.4f (%v)", weights[2], weights)
			}
			if weights[4] <= weights[2] || weights[4] <= weights[1] {
				t.Errorf("col 5 (Качество изображения) should be widest: %v", weights)
			}
		})
	}
}

func TestTableSemicolonMathWrapAndBareRefAutoNoun(t *testing.T) {
	// 1. Inline math semicolon lists get \allowbreak outside brackets/parens/\left...\right/\text{}
	if got := RenderBreakableMath(`1; 2; 5; 10; 20; 30; 50; 80; 100`); !strings.Contains(got, `1;\allowbreak 2;\allowbreak 5;`) || !strings.Contains(got, `80;\allowbreak 100`) {
		t.Errorf("expected \\allowbreak after top-level semicolons in inline math, got: %s", got)
	}
	if got := RenderBreakableMath(`1;\;2;\;5`); !strings.Contains(got, `1;\allowbreak \;2;\allowbreak \;5`) {
		t.Errorf("expected \\allowbreak before \\; in math list, got: %s", got)
	}
	if got := RenderBreakableMath(`h \in [0{,}025; 0{,}4]`); strings.Contains(got, `\allowbreak`) {
		t.Errorf("must not insert \\allowbreak inside brackets [a; b], got: %s", got)
	}
	if got := RenderBreakableMath(`\left[1; 2\right]`); strings.Contains(got, `\allowbreak`) {
		t.Errorf("must not insert \\allowbreak inside \\left...\\right, got: %s", got)
	}
	if got := RenderBreakableMath(`\text{a; b}`); strings.Contains(got, `\allowbreak`) {
		t.Errorf("must not insert \\allowbreak inside \\text{...}, got: %s", got)
	}

	// 2. Width measurement counts post-semicolon math spacing and splits into wrap-friendly tokens
	totPt, maxTokPt, _ := measureTableLinePt(`$1; 2; 5; 10; 20; 30; 50; 80; 100$`, true, false)
	if totPt < 145.0 || totPt > 170.0 {
		t.Errorf("unexpected total width for math list 1; 2; ...; 100: %.2f pt", totPt)
	}
	if maxTokPt > 25.0 {
		t.Errorf("math semicolon list must tokenize per number, got maxTokPt=%.2f pt", maxTokPt)
	}

	// 3. Real Таблица 1 from screenshot: balanced columns, no overflow, bare @tbl: auto-noun
	md := `---
preset: none
---

# 1 Домашнее задание

Данные для расчётов домашнего задания приведены в @tbl:hw1. См. также @fig:f1, на @fig:f1, из @app:a1, (@tbl:hw1).
Повтор в таблице @tbl:hw1 и в таблицах @tbl:hw1 и @tbl:hw2.

: Данные для расчётов домашнего задания {#tbl:hw1}
| Обозначение | Описание | Значение |
| --- | --- | --- |
| $Res$, пиксели | Размер сетки экрана (количество пикселей по ширине и высоте) | $1920 \times 1080$ |
| $f$, МГц | Скорость прорисовки пикселей на экране (пиксельная частота) | $148,5$ |
| $f_H$, кГц | Скорость отрисовки строк экрана за секунду (строчная частота, ` + "`H-Sync`" + `) | $67,5$ |
| $f_V$, Гц | Скорость отрисовки целых кадров за секунду (кадровая частота, ` + "`V-Sync`" + `) | $60$ |
| $N_{\text{АКТ.ПКС}}$, пиксели | Длительность активной части строки | $1920$ |
| $N_{\text{ГАШ.ПКС}}$, пиксели | Длительность строчного гасящего импульса (служебная пауза вне видимого экрана) | $280$ |
| $N_{\text{ГАШ.СТР}}$, строки | Длительность кадрового гасящего импульса (служебные строки) | $45$ |
| $P_{tx}$, дБм | Мощность сигнала утечки, излучаемая монитором | $-68$ |
| $G_{\text{ВСЕНАПР}}$, дБи | Усиление простой антенны (приём со всех сторон) | $2,15$ |
| $G_{\text{НАПР}}$, дБи | Усиление направленной антенны (приём сигнала с одной стороны) | $12$ |
| $\Delta G$, дБ | На сколько $G_{\text{НАПР}}$ больше $G_{\text{ВСЕНАПР}}$ | $9,85$ |
| $BW$, кГц | Ширина окна частот приёмника на прослушивании | $100$ |
| $NF$, дБ | Сила собственного «шипения» приёмника (коэффициент шума) | $6$ |
| $R$, м | Расстояние от монитора до приёмной антенны | $1; 2; 5; 10; 20; 30; 50; 80; 100$ |
| $dF_1$, кГц | Полоса промежуточной частоты вольтметра (начальная) | $200$ |
| $dF_2$, кГц | Полоса промежуточной частоты вольтметра (суженная) | $0,2$ |

: Вторая таблица {#tbl:hw2}
| A | B |
| --- | --- |
| 1 | 2 |

![График](plot.png){#fig:f1}

:::appendix А Справочные данные {#app:a1}
Текст.
:::
`
	tmpDir := t.TempDir()
	// Minimal valid 1x1 PNG so image resolution succeeds in test
	dummyPNG := []byte{
		0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
		0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
		0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
		0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
		0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41,
		0x54, 0x08, 0xd7, 0x63, 0xf8, 0xff, 0xff, 0x3f,
		0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59,
		0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
		0x44, 0xae, 0x42, 0x60, 0x82,
	}
	if err := os.WriteFile(filepath.Join(tmpDir, "plot.png"), dummyPNG, 0o644); err != nil {
		t.Fatal(err)
	}
	tex, err := GenerateLatexFromString(md, tmpDir)
	if err != nil {
		t.Fatalf("GenerateLatexFromString failed: %v", err)
	}
	body := bodyOnly(t, tex)
	for _, want := range []string{
		`{таблице~1}`,
		`{рисунок~1}`,
		`{рисунке~1}`,
		`{приложения~А}`,
		`\hyperref[`,
		`{таблица~1}`,
		`{таблице 1}`,
		`{таблицах 1}`,
		`1;\allowbreak 2;\allowbreak 5;`,
	} {
		if !strings.Contains(body, want) {
			t.Errorf("missing expected output %q in:\n%s", want, body)
		}
	}
	if strings.Contains(body, `таблице~таблице`) || strings.Contains(body, `и \hyperref[gost-ref-tbl-`) && strings.Contains(body, `{таблиц`) {
		// Check specifically that the second ref after "и " did not get auto-nouned
		if strings.Contains(body, `и \hyperref[gost-ref-tbl-2]{таблиц`) || strings.Contains(body, `и \hyperref[gost-ref-tbl-3]{таблиц`) {
			t.Errorf("double or wrong noun inserted in:\n%s", body)
		}
	}
	if idx := strings.Index(body, `\begin{longtable}{`); idx >= 0 {
		end := strings.IndexByte(body[idx:], '\n')
		if end > 0 {
			t.Logf("Таблица 1 longtable: %s", body[idx:idx+end])
		}
	}
	// Verify Таблица 1 column weights explicitly
	t1Headers := []string{"Обозначение", "Описание", "Значение"}
	t1Rows := [][]string{
		{"$Res$, пиксели", "Размер сетки экрана (количество пикселей по ширине и высоте)", `$1920 \times 1080$`},
		{"$f$, МГц", "Скорость прорисовки пикселей на экране (пиксельная частота)", "$148,5$"},
		{"$f_H$, кГц", "Скорость отрисовки строк экрана за секунду (строчная частота, `H-Sync`)", "$67,5$"},
		{"$f_V$, Гц", "Скорость отрисовки целых кадров за секунду (кадровая частота, `V-Sync`)", "$60$"},
		{`$N_{\text{АКТ.ПКС}}$, пиксели`, "Длительность активной части строки", "$1920$"},
		{`$N_{\text{ГАШ.ПКС}}$, пиксели`, "Длительность строчного гасящего импульса (служебная пауза вне видимого экрана)", "$280$"},
		{`$N_{\text{ГАШ.СТР}}$, строки`, "Длительность кадрового гасящего импульса (служебные строки)", "$45$"},
		{"$P_{tx}$, дБм", "Мощность сигнала утечки, излучаемая монитором", "$-68$"},
		{`$G_{\text{ВСЕНАПР}}$, дБи`, "Усиление простой антенны (приём со всех сторон)", "$2,15$"},
		{`$G_{\text{НАПР}}$, дБи`, "Усиление направленной антенны (приём сигнала с одной стороны)", "$12$"},
		{`$\Delta G$, дБ`, `На сколько $G_{\text{НАПР}}$ больше $G_{\text{ВСЕНАПР}}$`, "$9,85$"},
		{"$BW$, кГц", "Ширина окна частот приёмника на прослушивании", "$100$"},
		{"$NF$, дБ", "Сила собственного «шипения» приёмника (коэффициент шума)", "$6$"},
		{"$R$, м", "Расстояние от монитора до приёмной антенны", "$1; 2; 5; 10; 20; 30; 50; 80; 100$"},
		{"$dF_1$, кГц", "Полоса промежуточной частоты вольтметра (начальная)", "$200$"},
		{"$dF_2$, кГц", "Полоса промежуточной частоты вольтметра (суженная)", "$0,2$"},
	}
	w1 := ComputeTableColWeights(t1Headers, t1Rows, false)
	t.Logf("Таблица 1 weights: %.4f (%.1fpt) | %.4f (%.1fpt) | %.4f (%.1fpt)",
		w1[0], w1[0]*467.7-10.67, w1[1], w1[1]*467.7-10.67, w1[2], w1[2]*467.7-10.67)
	if w1[0]*467.7-10.67 < 72.0 {
		t.Errorf("col 1 too tight for $G_{\\text{ВСЕНАПР}}$, дБи: %.1fpt text", w1[0]*467.7-10.67)
	}
	if w1[2]*467.7-10.67 < 95.0 {
		t.Errorf("col 3 too narrow for wrapped $1; 2; ...; 100$: %.1fpt text", w1[2]*467.7-10.67)
	}
}

func TestGostNeedspacePreventsOneLineBlankPage(t *testing.T) {
	// \gostNeedspace must:
	// 1. skip empty pages (\pagetotal>\z@)
	// 2. account for descender depth (\advance\dimen@ii-\pagedepth)
	// 3. guard \break inside \ifdim\dimen@ii>2pt so an overflowing line pushed to the next page
	//    never gets followed by an unconditional \break (causing a 1-line almost-blank page).
	for _, must := range []string{
		`\ifdim\pagetotal>\z@`,
		`\advance\dimen@ii-\pagedepth`,
		`\ifdim\dimen@ii>2pt`,
		`\vfil\break`,
	} {
		if !strings.Contains(preambleGOSTCoreMacros, must) {
			t.Errorf("expected %q in \\gostNeedspace definition:\n%s", must, preambleGOSTCoreMacros)
		}
	}
	if strings.Contains(preambleGOSTCoreMacros, `\ifdim\dimen@ii>\z@ \vfil \fi`) {
		t.Errorf("old broken \\gostNeedspace (unconditional \\break on overflow) must be removed")
	}
}

func TestInlineMathVectorsBarePluralRefsAndDisplaySkips(t *testing.T) {
	// 1. Multi-element inline math vectors from screenshot page 7 (1.2) must wrap after `;`
	vectors := []struct {
		in   string
		want string
	}{
		{`L_{\text{с}} = [72; 72; 67; 62; 59]`, `72;\allowbreak 72;\allowbreak 67;\allowbreak 62;\allowbreak 59`},
		{`L_{\text{ш}} = [15,4; 14,1; 12,3; 10,0; 8,0]`, `15,4;\allowbreak 14,1;\allowbreak 12,3;`},
		{`q_i = [42,4; 39,4; 31,6; 24,6; 19,3]`, `42,4;\allowbreak 39,4;\allowbreak 31,6;`},
		{`Q_i = [24,15; 25,95; 21,71; 17,95; 14,60]`, `24,15;\allowbreak 25,95;\allowbreak 21,71;`},
		{`a_{\text{огр}} = [22,1; 26,4; 32,8; 35,0; 38,0]`, `22,1;\allowbreak 26,4;\allowbreak 32,8;`},
		{`Q_i = [6,45; 9,05; 2,91; -1,55; -5,34]`, `6,45;\allowbreak 9,05;\allowbreak 2,91;\allowbreak -1,55;\allowbreak -5,34`},
		{`\left[15,4; 14,1; 12,3; 10,0; 8,0\right]`, `[15,4;\allowbreak 14,1;\allowbreak 12,3;\allowbreak 10,0;\allowbreak 8,0]`},
	}
	for _, tc := range vectors {
		got := RenderBreakableMath(tc.in)
		if !strings.Contains(got, tc.want) {
			t.Errorf("RenderBreakableMath(%q) = %q, want substring %q", tc.in, got, tc.want)
		}
	}
	// Short 2-element intervals, \text{...}, and tall \left...\right must stay untouched
	for _, keep := range []string{
		`h \in [0{,}025; 0{,}4]`,
		`\left[1; 2\right]`,
		`\text{a; b}`,
		`f(x_1, x_2)`,
	} {
		if got := RenderBreakableMath(keep); strings.Contains(got, `\allowbreak`) {
			t.Errorf("must not break short/protected inline math %q, got: %s", keep, got)
		}
	}
	tall := `W = \left[1 - \exp\left(-\frac{11 \cdot 0,7213}{1 + 0,7 \cdot 0,7213}\right)\right]`
	if got := RenderBreakableMath(tall); !strings.Contains(got, `\left[`) || !strings.Contains(got, `\right]`) {
		t.Errorf("must preserve \\left[...\\right] around tall fraction/exp, got: %s", got)
	}

	// 2. Multi-word & plural bare cross-ref auto-nouns (по данным таблиц 1 и 2, по формулам (2) и (1))
	md := `---
preset: none
---

# 1 Расчёт

По данным @tbl:t1 и @tbl:t2, а также по данным @tbl:t1 и согласно @tbl:t2.
Повтор: по данным таблиц @tbl:t1 и @tbl:t2.
Расчёт по @eq:e1, по (@eq:e2) и (@eq:e1), а также по формуле (@eq:e1).
В скобках (@eq:e2).

$$x = 1$$ {#eq:e1}

$$y = 2$$ {#eq:e2}

: Первая {#tbl:t1}
| A | B |
| --- | --- |
| 1 | 2 |

: Вторая {#tbl:t2}
| C | D |
| --- | --- |
| 3 | 4 |
`
	tex, err := GenerateLatexFromString(md, t.TempDir())
	if err != nil {
		t.Fatalf("GenerateLatexFromString failed: %v", err)
	}
	body := bodyOnly(t, tex)
	for _, want := range []string{
		`{таблиц~1}`,
		`{таблицы~1}`,
		`{таблице~2}`,
		`{таблиц 1}`,
		`{формуле~(1)}`,
		`{формулам~(2)}`,
		`{формуле (1)}`,
		`В скобках \hyperref[gost-ref-eq-3]{(2)}`,
	} {
		if !strings.Contains(body, want) {
			t.Errorf("expected %q in rendered body:\n%s", want, body)
		}
	}
	for _, bad := range []string{
		`{таблиц~таблиц`,
		`{формуле~формуле`,
		`{формула~(2)}`,
		`и \hyperref[gost-ref-tbl-5]{таблиц`,
		`и \hyperref[gost-ref-eq-2]{формул`,
	} {
		if strings.Contains(body, bad) {
			t.Errorf("unexpected duplicate/wrong auto-noun %q in:\n%s", bad, body)
		}
	}

	// 3. Display equation skips must be hooked into \normalsize so extarticle doesn't reset them to 12pt/7pt
	for _, must := range []string{
		`\g@addto@macro\normalsize`,
		`\setlength{\abovedisplayskip}{0.85\baselineskip`,
		`\setlength{\belowdisplayskip}{0.85\baselineskip`,
		`\setlength{\belowdisplayshortskip}{0.65\baselineskip`,
	} {
		if !strings.Contains(preambleSpacing, must) {
			t.Errorf("expected %q in preambleSpacing:\n%s", must, preambleSpacing)
		}
	}
}
