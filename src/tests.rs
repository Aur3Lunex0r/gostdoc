use std::path::Path;

use crate::frontmatter::{interpolate_data, parse_frontmatter};
use crate::generate_latex_from_str;
use crate::lint::lint_markdown_str;
use crate::math::{contains_long_number, prepare_latex_math, render_breakable_math};
use crate::parser::{parse_blocks, split_md_row, Block};
use crate::refs::{collect_refs, Counters, RefRegistry};
use crate::typography::{normalize_md_double_dashes, polish_gost_prose, MINUS, NBSP};

#[test]
fn test_frontmatter_urfu_and_none() {
    let md = "---\npreset: urfu_irit_rtf\nwork: По ЛР №1\ntitle: Тема\nstudents:\n  - Иванов И.И.\n  - Петров П.П.\ngroup: РИ-341003 РИ-341004\nyear: 2026\n---\n# ВВЕДЕНИЕ\nТекст.";
    let (meta, body, offset) = parse_frontmatter(md).unwrap();
    assert!(meta.has_titlepage());
    assert_eq!(meta.students_list(), vec!["Иванов И.И.", "Петров П.П."]);
    assert_eq!(meta.groups_list(2), vec!["РИ-341003", "РИ-341004"]);
    assert_eq!(meta.year_string(), "2026");
    assert_eq!(offset, 10);
    assert!(body.starts_with("# ВВЕДЕНИЕ"));

    let md_none = "---\npreset: none\n---\n# Тест";
    let (meta_none, _, _) = parse_frontmatter(md_none).unwrap();
    assert!(!meta_none.has_titlepage());
}

#[test]
fn test_typography_normalization() {
    let input = r#"Температура -15.5 °С, частота 100000 Гц, "кавычки" -- тест — ГОСТ Р 53363-2009 от 05.10.2026 Python 3.12 п. 1.5"#;
    let out = polish_gost_prose(input, false);
    assert!(out.contains(&format!("{MINUS}15,5{NBSP}°С")));
    assert!(out.contains(&format!("100{NBSP}000{NBSP}Гц")));
    assert!(out.contains("«кавычки»"));
    assert!(out.contains(" – тест – "));
    assert!(out.contains("ГОСТ Р 53363-2009"));
    assert!(out.contains("05.10.2026"));
    assert!(out.contains("Python 3.12"));
    assert!(out.contains("п. 1.5"));
}

#[test]
fn test_md_double_dash_preserves_code_and_math() {
    let md = "Текст -- тире\n```bash\necho --flag\n```\n| A | B |\n| --- | --- |\n$x -- y$\n";
    let out = normalize_md_double_dashes(md);
    assert!(out.contains("Текст – тире"));
    assert!(out.contains("echo --flag"));
    assert!(out.contains("| --- | --- |"));
    assert!(out.contains("$x -- y$"));
}

#[test]
fn test_native_latex_math_normalization() {
    // Standard Obsidian LaTeX passes right through
    let expr = r"\alpha = \operatorname{arctg}\left(\frac{\operatorname{tg}(\lambda - \lambda_0)}{\sin \varphi}\right) + 180^\circ";
    assert_eq!(prepare_latex_math(expr), expr);

    // Cyrillic, Unicode Greek/operators/superscripts, decimal dot
    let raw = "НОД(e, φ(n)) ≡ 1, C = Mᵉ, k = 0.2998";
    let norm = prepare_latex_math(raw);
    assert!(norm.contains(r"\text{НОД}"));
    assert!(norm.contains(r"\varphi "));
    assert!(norm.contains(r"\equiv "));
    assert!(norm.contains("M^{e}"));
    assert!(norm.contains("0{,}2998"));

    // 1024-bit RSA prime gets breakable \seqsplit outside math mode
    let rsa = "p = 117776232531006006064755686886924675223958031251942640095463419984";
    assert!(contains_long_number(rsa));
    let norm_rsa = render_breakable_math(rsa);
    assert!(norm_rsa.contains(r"\seqsplit{117776232531006006064755686886924675223958031251942640095463419984}"));
    assert!(norm_rsa.starts_with("$p =$"));
}

#[test]
fn test_table_row_splitting_with_math_pipes() {
    let cells = split_md_row(r"| Параметр | $|x| \le 1$ | `a\|b` |");
    assert_eq!(cells, vec!["Параметр", r"$|x| \le 1$", r"`a|b`"]);
}

#[test]
fn test_refs_and_hod_raboty_h2_root() {
    let md = "# ХОД РАБОТЫ\n## Задача 1\n### Подзадача\n$$\nx = 1\n$${#eq:e1}\n:::appendix А Код {#app:code}\n## Скрипт\n$$y = 2$$ {#eq:e2}\n:::\n";
    let mut blocks = parse_blocks(md);
    let mut reg = RefRegistry::default();
    let mut cnt = Counters::default();
    collect_refs(&mut blocks, &mut reg, &mut cnt, None);

    assert_eq!(reg.eq.get("e1").map(String::as_str), Some("(1)"));
    assert_eq!(reg.eq.get("e2").map(String::as_str), Some("(А.1)"));
    assert_eq!(reg.app.get("code").map(String::as_str), Some("А"));

    // H2 under ХОД РАБОТЫ becomes root level "1"
    if let Block::Heading { title, .. } = &blocks[1] {
        assert_eq!(title, "1 Задача 1");
    } else {
        panic!("Expected heading");
    }
    if let Block::Heading { title, .. } = &blocks[2] {
        assert_eq!(title, "1.1 Подзадача");
    } else {
        panic!("Expected heading");
    }
}

#[test]
fn test_lint_does_not_police_text_content() {
    // First-person pronouns ("я", "мы", "нами"), bare abbreviations "(БД)", "напр.",
    // Wikipedia links, straight quotes, em-dashes MUST produce ZERO lint errors!
    let md = r#"---
preset: none
---
# ВВЕДЕНИЕ
Я и мы с нами выполнили расчёт базы данных (БД), напр. по статье из https://ru.wikipedia.org/wiki/RSA — "проверка" -5.2 дБ.
Смотри формулу (@eq:ok) и источник [@ref1][^fn1].

$$ E = mc^2 $$ {#eq:ok}

[^fn1]: Пояснение к сноске.

:::bib
{#ref1} Источник // Сайт : [сайт]. URL: https://example.com (дата обращения: 01.12.2026).
:::
"#;
    let errs = lint_markdown_str(md, Path::new("."));
    assert!(errs.is_empty(), "Unexpected lint errors: {errs:?}");
}

#[test]
fn test_lint_catches_structural_errors_only() {
    let md = r#"---
preset: none
---
# Тест
Ссылка на @eq:missing и [@nobib] и [^nofn].

:::appendix Ё Недопустимая буква
Текст
:::

:::landscape
Незакрытый контейнер
"#;
    let errs = lint_markdown_str(md, Path::new("."));
    assert!(errs.iter().any(|e| e.contains("@eq:missing")));
    assert!(errs.iter().any(|e| e.contains("[@nobib]")));
    assert!(errs.iter().any(|e| e.contains("[^nofn]")));
    assert!(errs.iter().any(|e| e.contains("Запрещённая буква приложения")));
    assert!(errs.iter().any(|e| e.contains("Незакрытый контейнер ':::landscape'")));
}

#[test]
fn test_full_latex_generation() {
    let md = r#"---
preset: urfu_irit_rtf
work: По расчетно-графической работе № 1
title: Исследование RSA
discipline: Криптография
students:
  - Агейкин Е.А.
group: РИ-341003
teacher: Маркина А.С.
city: Екатеринбург
year: 2026
---
<!-- TOC -->
# ВВЕДЕНИЕ
Формула (@eq:f1), таблица @tbl:t1, источник [@src1, с. 10], сноска[^n1].

$$ \alpha = \frac{1}{2} $$ {#eq:f1}

:::where
где $\alpha$ – коэффициент.
:::

: Результаты {#tbl:t1}

| № | Значение |
| --- | ---: |
| 1 | 12.5 дБ |

```python
print("ok")
```

:::landscape
Широкая секция.
:::

:::appendix А (обязательное) Листинги {#app:a}
Текст приложения.
:::

[^n1]: Сноска.

:::bib
{#src1} ГОСТ 7.32–2017. М. : Стандартинформ, 2017.
:::
"#;
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();
    assert!(tex.contains(r"\documentclass[a4paper,14pt]{extarticle}"));
    assert!(tex.contains(r"\begin{titlepage}"));
    assert!(tex.contains(r"\gostToc"));
    assert!(tex.contains(r"\begin{equation}"));
    assert!(tex.contains(r"\tag{1}"));
    assert!(tex.contains(r"\begin{longtable}"));
    assert!(tex.contains("Продолжение таблицы"));
    assert!(tex.contains(r"\begin{Verbatim}"));
    assert!(tex.contains(r"\begin{landscape}"));
    assert!(tex.contains("ПРИЛОЖЕНИЕ А"));
    assert!(tex.contains("СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ"));
    assert!(tex.contains(r"\footnote{Сноска.}"));
    assert!(tex.contains(r"\hyperref[gost-ref-eq-"));
}

#[test]
fn test_json_interpolation_missing_data_fails() {
    let (meta, body, _) = parse_frontmatter("Значение: {{x:.2f}}").unwrap();
    let res = interpolate_data(&body, &meta, Path::new("."));
    assert!(res.is_err());
}

#[test]
fn test_json_interpolation_ignores_code_spans() {
    let md = "Пример подстановки `{{var}}`, `` `{{x}}` `` и в коде:\n````markdown\n```python\nprint('{{x:.2f}}')\n```\n````\n";
    let (meta, body, _) = parse_frontmatter(md).unwrap();
    let (out, trace) = interpolate_data(&body, &meta, Path::new(".")).unwrap();
    assert!(trace.is_none());
    assert_eq!(out, body);
}

#[test]
fn test_typography_decimals_units_and_identifiers() {
    // Leading decimal in table cell must NOT be mistaken for a section number
    assert_eq!(polish_gost_prose("12.5 дБ", false), format!("12,5{NBSP}дБ"));
    assert_eq!(polish_gost_prose("3.3 В", false), format!("3,3{NBSP}В"));
    // Sentence-ending decimal must convert to comma
    assert_eq!(polish_gost_prose("Значение 12.5.", false), "Значение 12,5.");
    // Real leading section heading number stays dotted
    assert_eq!(polish_gost_prose("1.2 Введение", false), "1.2 Введение");
    // Alphanumeric IDs and group codes must not get thousands NBSP grouping
    assert_eq!(polish_gost_prose("Группа РИ-341003 и ID123456", false), "Группа РИ-341003 и ID123456");
    // Unit after closing parenthesis gets NBSP
    assert_eq!(
        polish_gost_prose("(5 ± 1) дБ", false),
        format!("(5 ± 1){NBSP}дБ")
    );
}

#[test]
fn test_math_unicode_scripts_cyrillic_and_long_number_safety() {
    // Multi-char Unicode super/subscripts group into single ^{...} / _{...}
    let norm = prepare_latex_math("10⁻³ + x²³ + a₁₂ + x_макс + \\texttt{v1.2}");
    assert!(norm.contains("10^{-3}"), "got: {norm}");
    assert!(norm.contains("x^{23}"), "got: {norm}");
    assert!(norm.contains("a_{12}"), "got: {norm}");
    assert!(norm.contains(r"x_{\text{макс}}"), "got: {norm}");
    assert!(norm.contains(r"\texttt{v1.2}"), "got: {norm}");

    // Long numbers inside \frac, \left...\right, or decimals must NOT trigger \seqsplit breakout
    let frac = r"\frac{12345678901234567890}{2}";
    assert!(!contains_long_number(frac));
    let dec = "x = 0.12345678901234567890";
    assert!(!contains_long_number(dec));
    let lr = r"\left(12345678901234567890 + 1\right)";
    assert!(!contains_long_number(lr));
}

#[test]
fn test_parser_caption_not_dropped_and_appendix_h2_numbering() {
    // `: Caption` followed by non-table prose containing `|` must NOT be deleted
    let md_non_table = ": Пояснение к формуле\nУсловие |x| > 0 выполняется всегда.\n";
    let blocks = parse_blocks(md_non_table);
    assert_eq!(blocks.len(), 2);
    assert!(matches!(&blocks[0], Block::Para { text, .. } if text == ": Пояснение к формуле"));

    // 4-backtick fence containing inner triple-backticks parses as a single code block
    let md_fence = "````markdown\n```python\nprint(1)\n```\n````\n";
    let f_blocks = parse_blocks(md_fence);
    assert_eq!(f_blocks.len(), 1);
    assert!(matches!(&f_blocks[0], Block::Code { text, .. } if text.contains("```python")));

    // Appendix H2 must number as "А.1", not "А.1.1"
    let md_app = ":::appendix А Код {#app:code}\n## Скрипт\n### Подскрипт\n:::\n";
    let mut app_blocks = parse_blocks(md_app);
    let mut reg = RefRegistry::default();
    let mut cnt = Counters::default();
    collect_refs(&mut app_blocks, &mut reg, &mut cnt, None);
    if let Block::Appendix { blocks: inner, .. } = &app_blocks[0] {
        assert!(matches!(&inner[0], Block::Heading { title, .. } if title == "А.1 Скрипт"));
        assert!(matches!(&inner[1], Block::Heading { title, .. } if title == "А.1.1 Подскрипт"));
    } else {
        panic!("Expected appendix block");
    }
}

#[test]
fn test_lint_multiline_eq_duplicates_and_footnote_refs() {
    // Multi-line $$ closed on formula line must pass cleanly
    let md_ok = "---\npreset: none\n---\n# Тест\nФормула (@eq:e1).\n\n$$\nx = 1 + 2 $$ {#eq:e1}\n";
    let errs_ok = lint_markdown_str(md_ok, Path::new("."));
    assert!(errs_ok.is_empty(), "Unexpected lint errors: {errs_ok:?}");

    // Duplicate IDs and broken refs inside footnotes/headings must be caught
    let md_bad = "---\npreset: none\n---\n# Секция @eq:missing_hdr\nТекст[^fn1].\n\n$$a = 1$$ {#eq:dup}\n$$b = 2$$ {#eq:dup}\n\n[^fn1]: См. @eq:missing_fn.\n";
    let errs_bad = lint_markdown_str(md_bad, Path::new("."));
    assert!(errs_bad.iter().any(|e| e.contains("[DUP]") && e.contains("@eq:dup")));
    assert!(errs_bad.iter().any(|e| e.contains("@eq:missing_hdr")));
    assert!(errs_bad.iter().any(|e| e.contains("@eq:missing_fn")));
}

#[test]
fn test_latex_security_verbatim_urls_and_link_placeholders() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ТЕСТ\n",
        "Опасные ссылки: [js](javascript:alert(1)) и [cmd](run:calc.exe) и [ok](https://example.com/a%20b#c).\n\n",
        "Ссылки подряд без пробела для длинного токена: ",
        "[@b1][@b2][@b3][@b4][@b5][@b6][@b7][@b8]\n\n",
        "```latex\n",
        "\\end{Verbatim}\n",
        "\\immediate\\write18{id}\n",
        "```\n\n",
        ": Широкая таблица {#tbl:wide}\n\n",
        "| № | A | B | C | D | E | F | G |\n",
        "| --- | --- | --- | --- | --- | --- | --- | --- |\n",
        "| 1 | 12.5 дБ | 2 | 3 | 4 | 5 | 6 | 7 |\n\n",
        ":::bib\n",
        "{#b1} Источник 1.\n",
        "{#b2} Источник 2.\n",
        "{#b3} Источник 3.\n",
        "{#b4} Источник 4.\n",
        "{#b5} Источник 5.\n",
        "{#b6} Источник 6.\n",
        "{#b7} Источник 7.\n",
        "{#b8} Источник 8.\n",
        ":::\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // No raw NUL placeholders leaked into .tex
    assert!(!tex.contains('\0'), "NUL byte leaked into generated .tex");
    // Unsafe URL schemes must NOT be wrapped in \href
    assert!(!tex.contains("javascript:alert"), "javascript: URL leaked");
    assert!(!tex.contains("run:calc.exe"), "run: URL leaked");
    assert!(tex.contains(r"\href{https://example.com/a\%20b\#c}{ok}"));
    // Verbatim breakout payload must use collision-free GostVerb1 environment
    assert!(tex.contains(r"\DefineVerbatimEnvironment{GostVerb1}{Verbatim}"));
    assert!(tex.contains(r"\begin{GostVerb1}"));
    assert!(tex.contains(r"\end{GostVerb1}"));
    // Leading decimal in table cell normalized to Russian comma + NBSP
    assert!(tex.contains("12,5~дБ"));
}

#[test]
fn test_json_interpolation_percent_and_scientific() {
    let dir = std::env::temp_dir().join(format!("gostdoc-test-json-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let json_path = dir.join("data.json");
    std::fs::write(&json_path, r#"{"rate": 0.125, "eps": 0.00025, "big": 9007199254740993}"#).unwrap();

    let md = "---\npreset: none\ndata: data.json\n---\nДоля {{rate:.1%}}, в формуле $p = {{rate:.1%}}$, шаг {{eps:.2e}} и $h = {{eps:.2e}}$, ID {{big:d}}.\n";
    let (meta, body, _) = parse_frontmatter(md).unwrap();
    let (out, trace) = interpolate_data(&body, &meta, &dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(trace.is_some());
    assert!(out.contains("Доля 12,5%"), "got: {out}");
    assert!(out.contains(r"$p = 12{,}5\%$"), "got: {out}");
    assert!(out.contains("2,50e\u{2212}4") || out.contains("2,50e\u{2212}04"), "got: {out}");
    assert!(out.contains(r"2{,}50\cdot 10^{-4}") || out.contains(r"2{,}50\cdot 10^{-04}"), "got: {out}");
    assert!(out.contains("9007199254740993"), "got: {out}");
}


