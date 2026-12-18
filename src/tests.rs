use std::path::Path;

use crate::frontmatter::{interpolate_data, parse_frontmatter};
use crate::generate_latex_from_str;
use crate::lint::lint_markdown_str;
use crate::math::{
    contains_long_number, prepare_latex_math, render_breakable_math, split_gost_display_equation,
};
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

#[test]
fn test_cve_and_hyphenated_identifiers_not_grouped() {
    assert_eq!(
        polish_gost_prose("Уязвимость CVE-2026-63030 и тикет 2026-63030", false),
        "Уязвимость CVE-2026-63030 и тикет 2026-63030"
    );
    assert_eq!(
        polish_gost_prose("Код SN:123456, путь v1/987654, ключ key_543210", false),
        "Код SN:123456, путь v1/987654, ключ key_543210"
    );
    // Standalone negative 5+ digit numbers still get Unicode minus + NBSP grouping
    assert_eq!(
        polish_gost_prose("Смещение -100000 Гц и число 123456", false),
        format!("Смещение {MINUS}100{NBSP}000{NBSP}Гц и число 123{NBSP}456")
    );
}

#[test]
fn test_parser_empty_lines_invisible_chars_and_post_table_caption() {
    let md = "\u{FEFF}\n\u{200B}   \nАбзац 1.\n\n\u{2060}\nАбзац 2.\n\n$$\na = 1\n\n+ 2\n$$ {#eq:e1}\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n: Таблица после пустой строки {#tbl:after}\n";
    let blocks = parse_blocks(md);
    assert_eq!(blocks.len(), 4, "got blocks: {blocks:?}");
    assert!(matches!(&blocks[0], Block::Para { text, .. } if text == "Абзац 1."));
    assert!(matches!(&blocks[1], Block::Para { text, .. } if text == "Абзац 2."));
    assert!(
        matches!(&blocks[2], Block::Equation { expr, id, .. } if expr == "a = 1\n+ 2" && id.as_deref() == Some("e1"))
    );
    assert!(
        matches!(&blocks[3], Block::Table { caption, id, .. } if caption.as_deref() == Some("Таблица после пустой строки") && id.as_deref() == Some("after"))
    );
}

#[test]
fn test_gost_display_equation_auto_wrap_and_breakable_spacing() {
    // GOST 7.32 p. 6.7.3: \cdot becomes \times at break point and repeats on next line
    let long_mul = r"P_{\text{прием}} = P_{\text{пер}} \cdot G_{\text{пер}} \cdot G_{\text{прием}} \cdot \frac{\lambda^2}{(4 \pi R)^2} \cdot \eta_{\text{сист}} \cdot K_{\text{пог}} \cdot K_{\text{атм}}";
    let wrapped = split_gost_display_equation(long_mul).expect("should split long equation");
    assert!(wrapped.contains(r"\begin{gathered}"), "got: {wrapped}");
    assert!(wrapped.contains(r"\times \\"), "expected \\times before break, got: {wrapped}");
    assert!(wrapped.contains("\n\\times "), "expected repeated \\times after break, got: {wrapped}");

    // Relation break repeats '=' on the next line
    let long_eq = r"S_{\text{общ}} = S_{\text{полезн}} + S_{\text{шум}} = 12{,}45 + 3{,}18";
    let wrapped_eq = split_gost_display_equation(long_eq).expect("should split at '='");
    assert!(wrapped_eq.contains("= \\\\"), "got: {wrapped_eq}");
    assert!(wrapped_eq.contains("\n= "), "got: {wrapped_eq}");

    // Cyrillic math around \begin{cases}...\end{cases} must not panic on UTF-8 boundaries
    assert!(!crate::math::has_top_level_linebreak(
        r"P_{\text{прием}} = \begin{cases} 1 \\ 2 \end{cases}"
    ));
    assert!(crate::math::has_top_level_linebreak(
        r"P_{\text{прием}} = a \\ + b"
    ));

    // Relation/script spacing in breakable RSA math
    let rsa_pow = "C = 117776232531006006064755686886924675223958031251942640095463419984^{65537}";
    let flow = render_breakable_math(rsa_pow);
    assert!(flow.contains(r"\hspace{0.28em}\seqsplit{117776232531006006064755686886924675223958031251942640095463419984}"), "got: {flow}");
    assert!(flow.contains(r"\nolinebreak${}^{65537}$"), "got: {flow}");
}

#[test]
fn test_latex_no_hypertarget_unicode_math_and_table_polish() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ВВЕДЕНИЕ\n",
        "Перед формулой (@eq:long) и (@eq:rsa) для таблицы @tbl:t1:\n\n",
        "$$ P_{out} = A_1 + A_2 + A_3 + A_4 + A_5 + A_6 + A_7 + A_8 + A_9 + A_{10} $$ {#eq:long}\n\n",
        "$$ n = 117776232531006006064755686886924675223958031251942640095463419984 $$ {#eq:rsa}\n\n",
        ": Таблица результатов {#tbl:t1}\n\n",
        "| № | Показатель |\n",
        "| --- | --- |\n",
        "| 1 | CVE-2026-63030 |\n",
        "| 2 | 12.5 дБ |\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // No \hypertarget anywhere (fixes phantom blank lines and enables \hyperref[label])
    assert!(!tex.contains(r"\hypertarget"), "found forbidden \\hypertarget in .tex");
    assert!(tex.contains(r"\label{gost-ref-eq-"), "missing \\label for equation");
    assert!(tex.contains(r"\label{gost-ref-tbl-"), "missing \\label for table");

    // Times-compatible unicode-math loaded before icomma
    let um_pos = tex.find(r"\usepackage{unicode-math}").expect("missing unicode-math");
    let ic_pos = tex.find(r"\usepackage{icomma}").expect("missing icomma");
    assert!(um_pos < ic_pos, "unicode-math must be loaded before icomma");
    assert!(tex.contains("texgyretermes-math.otf"));

    // Paragraph attached directly to equation without blank line (no phantom empty line above equation)
    assert!(tex.contains(":\\nopagebreak[4]%\n\\sbox{\\gostEqBox}"));

    // Table uses m{...} header cells, void \endfoot + \hline\endlastfoot, and \\*\n\hline row splits
    assert!(tex.contains(r">\centering\arraybackslash}m{\dimexpr") || tex.contains(r"{\centering\arraybackslash}m{\dimexpr"));
    assert!(tex.contains("\\endfoot\n\\hline\n\\endlastfoot\n"));
    assert!(!tex.contains("\\hline\n\\endfoot\n"));
    // CVE preserved intact in table
    assert!(tex.contains("CVE-2026-63030"));
}

#[test]
fn test_lint_structural_gost_rules() {
    let md = concat!(
        "---\n",
        "preset: urfu_irit_rtf\n",
        "title: \"[НАИМЕНОВАНИЕ ТЕМЫ]\"\n",
        "---\n",
        "# ТЕСТ\n",
        "Где находится сервер? Этот обычный вопрос не является экспликацией.\n\n",
        "Ссылка с двойными скобками на формулу ((1)) и заглушка [ВСТАВКА ФОРМУЛЫ].\n\n",
        "$$ x = 1 $$ {#eq:x}\n\n",
        "Где $x$ – переменная.\n\n",
        "где: $y$ – неверно с двоеточием.\n\n",
        "а) допустимый пункт;\n",
        "ё) запрещённая буква перечисления.\n",
    );
    let errs = lint_markdown_str(md, Path::new("."));
    assert!(errs.iter().any(|e| e.contains("[PLACEHOLDER]") && e.contains("[НАИМЕНОВАНИЕ ТЕМЫ]")), "errs: {errs:?}");
    assert!(errs.iter().any(|e| e.contains("[PLACEHOLDER]") && e.contains("[ВСТАВКА ФОРМУЛЫ]")), "errs: {errs:?}");
    assert!(errs.iter().any(|e| e.contains("[EQREF]") && e.contains("((1))")), "errs: {errs:?}");
    assert!(errs.iter().any(|e| e.contains("[WHERE]") && e.contains("строчного слова")), "errs: {errs:?}");
    assert!(errs.iter().any(|e| e.contains("[WHERE]") && e.contains("двоеточие")), "errs: {errs:?}");
    assert!(errs.iter().any(|e| e.contains("[LIST]") && e.contains("ё)")), "errs: {errs:?}");
}

#[test]
fn test_heading_no_singlespacing_skip_and_inline_code_size() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ОСНОВНАЯ ЧАСТЬ\n",
        "Обычный абзац перед подразделом.\n\n",
        "## Приоритеты устранения\n",
        "- В первую очередь: закрыть IDOR на `/files/12345.pdf`.\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();
    assert!(!tex.contains(r"\singlespacing"), "found \\singlespacing which injects \\vskip\\baselineskip");
    assert!(tex.contains(r"\setstretch{1}"));
    assert!(tex.contains(r"\setmonofont{Courier New}%"));
    assert!(tex.contains(r"{\ttfamily /files/12345.pdf}"), "got: {tex}");
}

#[test]
fn test_code_listing_single_spacing_no_ghost_lines_and_gost_captions() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ХОД РАБОТЫ\n",
        "Реализация шифрования представлена в листинге @lst:enc (см. также листинг 1) и в приложении (листинг А.1).\n\n",
        ": Алгоритм RSA {#lst:enc}\n\n",
        "```python\n\n",
        "\tdef encrypt(m, e, n):   \n\n   \t  \n",
        "    return pow(m, e, n)   \n\n",
        "```\n\n",
        ":::appendix А (обязательное) Листинги программы {#app:code}\n\n",
        "Листинг А.1 – Скрипт проверки {#lst:chk}\n\n",
        "```bash\n",
        "echo ok\n",
        "```\n\n",
        ":::\n",
    );
    let errs = lint_markdown_str(md, Path::new("."));
    assert!(errs.is_empty(), "Unexpected lint errors: {errs:?}");

    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // Must use single spacing (\setstretch{1} + \linespread{1}) and 12pt/14pt (never 12pt/18pt, \singlespacing, formatcom=\setstretch, or fvextra >=1.6-only keys)
    assert!(!tex.contains(r"\singlespacing"));
    assert!(!tex.contains("breakcollapsespaces"));
    assert!(!tex.contains(r"formatcom=\setstretch"));
    assert!(!tex.contains(r"\fontsize{12pt}{18pt}"));
    assert!(tex.contains(r"fontsize=\linespread{1}\fontsize{12pt}{14pt}\selectfont"));
    assert!(tex.contains(r"listparameters={\setlength{\topsep}{0pt}\setlength{\partopsep}{0pt}\setlength{\parsep}{0pt}\setlength{\itemsep}{0pt}\setlength{\parskip}{0pt}}"));
    assert!(tex.contains("\\setstretch{1}%\n\\setlength{\\parindent}{0pt}%"));
    assert!(tex.contains("\\end{Verbatim}\n\\endgroup\n\\vspace{0.3\\baselineskip}"));

    // ALL empty/whitespace-only lines (leading, interior, trailing), tabs, and trailing spaces inside code block must be removed
    assert!(
        tex.contains("]\n    def encrypt(m, e, n):\n    return pow(m, e, n)\n\\end{Verbatim}"),
        "got: {tex}"
    );
    assert!(!tex.contains("\tdef encrypt"));

    // GOST captions above listings + clickable @lst and plain "листинг" links
    assert!(tex.contains("Листинг 1 – Алгоритм RSA"));
    assert!(tex.contains("Листинг А.1 – Скрипт проверки"));
    assert!(tex.contains(r"\hyperref[gost-ref-lst-"));

    // Broken @lst reference must be caught by linter
    let bad_md = "---\npreset: none\n---\n# ТЕСТ\nСмотри @lst:missing.\n";
    let bad_errs = lint_markdown_str(bad_md, Path::new("."));
    assert!(bad_errs.iter().any(|e| e.contains("@lst:missing")), "errs: {bad_errs:?}");
}

#[test]
fn test_gost_prose_hyphenation_headings_spacing_and_identifiers() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ОСНОВНОЙ РАЗДЕЛ\n",
        "Таблицы `Orders_books` и `db_admin`:\n\n",
        "```sql\nSELECT 1;\n```\n\n",
        ": Сводка {#tbl:sum}\n\n",
        "| Таблица | Строк |\n",
        "| --- | --- |\n",
        "| authors | 10 |\n\n",
        "### Подраздел третьего уровня\n",
        "Текст после подзаголовка.\n\n",
        "#### Заголовок четвертого уровня\n",
        "Текст четвертого уровня.\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // Prose enables automatic hyphenation while headings keep hyphenpenalty=10000
    assert!(tex.contains("\\hyphenpenalty=50\n\\exhyphenpenalty=50"));
    assert!(tex.contains(r"\newcommand{\gostHThree}[2]"));
    assert!(!tex.contains(r"\textit{#2}"), "H3 must be bold upright, not italic");
    assert!(tex.contains(r"\hspace*{1.25cm}\textbf{#2}\par"));

    // Long snake_case identifiers (>=12 chars) break cleanly after '_', short ones stay intact
    assert!(tex.contains(r"Orders\_\allowbreak{}books"), "got: {tex}");
    assert!(tex.contains(r"db\_admin"), "got: {tex}");
    assert!(!tex.contains(r"db\_\allowbreak{}admin"), "got: {tex}");

    // Uncaptioned code block gets clean vertical breathing space before and after without internal blank lines
    assert!(tex.contains("\\par\\nopagebreak[4]\\vspace{0.35\\baselineskip}\\nopagebreak[4]"));
    assert!(tex.contains("\\end{Verbatim}\n\\endgroup\n\\vspace{0.3\\baselineskip}"));

    // Table spacing uses flexible 12pt LTpre/LTpost, \gostNeedspace guard, and uniform \normalsize caption
    assert!(tex.contains(r"\setlength{\LTpre}{12pt plus 2pt minus 2pt}"));
    assert!(tex.contains(r"\setlength{\LTpost}{12pt plus 2pt minus 2pt}"));
    assert!(tex.contains(r"\gostNeedspace{3.5cm}"));
    assert!(tex.contains(r"\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000 Таблица 1 – Сводка"));
}

#[test]
fn test_gost_732_2017_automated_compliance() {
    let dir = std::env::temp_dir().join(format!("gostdoc-test-gost-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let img_path = dir.join("authors.png");
    // Minimal 1x1 PNG header so get_image_size_cm & find_obsidian_image succeed
    let png_bytes: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x64\x00\x00\x00\x32\x08\x02\x00\x00\x00";
    std::fs::write(&img_path, png_bytes).unwrap();

    let md = concat!(
        "---\npreset: none\n---\n",
        "# Определения, обозначения и сокращения\n",
        "Термины.\n\n",
        "# Проектирование базы `PostgreSQL`\n",
        "Примечание: таблица `authors` описана далее.\n\n",
        "Этапы:\n",
        "1. первый шаг;\n",
        "2. второй шаг.\n\n",
        ": сводная таблица по `authors`. {#tbl:t1}\n\n",
        "| имя поля. | Кол-во, шт. |\n",
        "| --- | --- |\n",
        "| `author_id` | 5 |\n\n",
        "![наполнение таблицы `authors`.](authors.png){#fig:f1 explication=\"1 – идентификатор `id`; 2 – имя\"}\n\n",
        ":::appendix а (Обязательное) листинг модуля `seed.sql`. {#app:sql}\n",
        "```sql\nSELECT 1;\n```\n",
        ":::\n",
    );

    let tex = generate_latex_from_str(md, &dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // p. 5.6.2 & 6.2.1: combined structural element -> centered ALL CAPS (with NBSP before short preposition/conjunction)
    assert!(tex.contains(r"\gostHOneStruct{}{ОПРЕДЕЛЕНИЯ, ОБОЗНАЧЕНИЯ И~СОКРАЩЕНИЯ}"), "got: {tex}");

    // p. 6.2.3 & 6.1.1: numbered H1 -> sentence case with uniform bold Times New Roman (no ALL CAPS, no \ttfamily)
    assert!(tex.contains(r"\gostHOneNum{\label{gost-ref-sec-1}}{1 Проектирование базы PostgreSQL}"), "got: {tex}");

    // p. 6.7.3: single Note normalized to "Примечание – Текст" (prose keeps \ttfamily for `authors`)
    assert!(tex.contains(r"Примечание – Таблица {\ttfamily authors} описана далее."));

    // p. 6.4.6: Markdown `1.` list items converted to GOST `1)`
    assert!(tex.contains(r"1)\hspace{0.25em}первый шаг;"), "got: {tex}");
    assert!(tex.contains(r"2)\hspace{0.25em}второй шаг."), "got: {tex}");

    // p. 6.1.1, 6.6.3, 6.6.5: table caption capitalized, dot stripped, no \ttfamily; headers capitalized & dot stripped except шт.; void \endfoot + \hline\endlastfoot
    assert!(tex.contains("Таблица 1 – Сводная таблица по authors"), "got: {tex}");
    assert!(tex.contains("{Имя поля}"));
    assert!(tex.contains("{Кол-во, шт.}"));
    assert!(tex.contains("\\endfoot\n\\hline\n\\endlastfoot\n"));
    assert!(!tex.contains("\\hline\n\\endfoot\n"));

    // p. 6.1.1, 6.5.7, 6.5.8: figure caption & explication uniform \normalsize Times New Roman without \ttfamily or trailing dot
    assert!(tex.contains("Рисунок 1 – Наполнение таблицы authors"), "got: {tex}");
    assert!(tex.contains(r"{\normalsize\setstretch{1} 1 – идентификатор id; 2 – имя\par}"));

    // p. 6.8.1: 1 free line spacing around display formulas
    assert!(tex.contains(r"\setlength{\abovedisplayskip}{1\baselineskip}"));
    assert!(tex.contains(r"\setlength{\belowdisplayskip}{1\baselineskip}"));

    // p. 6.17.3: appendix letter uppercase, status lowercase, title sentence case without dot or \ttfamily
    assert!(tex.contains(r"\textbf{ПРИЛОЖЕНИЕ А}"));
    assert!(tex.contains("(обязательное)"));
    assert!(tex.contains(r"\textbf{Листинг модуля seed.sql}"));

    // p. 6.17.4: Latin forbidden letters I and O must be caught by linter
    let bad_app = "---\npreset: none\n---\n# ВВЕДЕНИЕ\nТекст.\n\n:::appendix I Запрещенная латинская буква\nТекст\n:::\n";
    let errs = lint_markdown_str(bad_app, Path::new("."));
    assert!(errs.iter().any(|e| e.contains("латинские I, O")), "errs: {errs:?}");
}

#[test]
fn test_longtable_no_orphan_endfoot_or_stretch_needspace() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# ХОД РАБОТЫ\n",
        "## Экспорт базы данных\n",
        "Для выполнения задачи выбирается утилита `pg_dump` и выгружает базу в SQL-файл.\n\n",
        "```shell\n",
        "pg_dump -h 127.0.0.1 -p 5432 -U db_admin publishing_db\n",
        "```\n\n",
        "Назначение ключей приведено в таблице @tbl:flags:\n\n",
        ": Ключи и флаги утилиты pg_dump {#tbl:flags}\n\n",
        "| Ключ | Назначение |\n",
        "| --- | --- |\n",
        "| `-h` | Адрес сервера |\n",
        "| `-p` | Порт сервера |\n",
        "| `-U` | Имя пользователя |\n",
        "| `-f` | Выходной файл |\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // Never emit lowercase \needspace{...} (which leaves stretchable glue + penalty -100 on MVL and breaks later longtables)
    assert!(!tex.contains(r"\needspace{"), "lowercase \\needspace must be replaced by \\gostNeedspace");
    assert!(tex.contains(r"\newcommand{\gostNeedspace}[1]"));

    // Widow and orphan lines ("висячие строки") are strictly forbidden across page breaks
    assert!(tex.contains(r"\clubpenalty=10000"));
    assert!(tex.contains(r"\widowpenalty=10000"));
    assert!(tex.contains(r"\displaywidowpenalty=10000"));

    // Paragraph ending with '.' before uncaptioned code must NOT glue via \nopagebreak[4]
    assert!(tex.contains("SQL-файл.\n\n\\par\\vspace{0.35\\baselineskip}\n"), "got: {tex}");

    // Intro paragraph ending with ':' before table uses \gostNeedspace{6cm} instead of \nopagebreak[4]
    assert!(tex.contains("\\gostNeedspace{6cm}\nНазначение ключей"), "got: {tex}");
    assert!(!tex.contains("1}:\\nopagebreak[4]"), "must not emit \\nopagebreak[4] directly before longtable");

    // Longtable uses \gostNeedspace{3.5cm}, empty \endfoot, \hline\endlastfoot, and \\*\n\hline between all non-final rows
    assert!(tex.contains("\\gostNeedspace{3.5cm}\n\\begingroup"));
    assert!(tex.contains("\\endfoot\n\\hline\n\\endlastfoot\n"));
    assert!(!tex.contains("\\hline\n\\endfoot\n"));
    assert!(tex.contains("Адрес сервера \\\\*\n\\hline\n"), "got: {tex}");
    assert!(tex.contains("Имя пользователя \\\\*\n\\hline\n"), "got: {tex}");
    assert!(tex.contains("Выходной файл \\\\\n\\end{longtable}"), "got: {tex}");
}

#[test]
fn test_xelatex_fmt_tiers_and_multipass_helpers() {
    use crate::latex::{
        body_from_full_tex, direct_fonts_latex, log_requests_rerun, tex_has_math,
        tex_needs_multipass, FmtFlavor, FmtTier,
    };

    for flavor in [FmtFlavor::NoMath, FmtFlavor::Math] {
        for tier in FmtTier::all_in_priority_order() {
            let ini = tier.ini_source(flavor);
            // Must switch to OT1 during initex and restore TU in \everyjob (without triggering Latin Modern), and never load native fonts inside .ini
            assert!(ini.starts_with("\\def\\encodingdefault{OT1}\\normalfont\n"));
            assert!(ini.contains("\\everyjob\\expandafter{\\the\\everyjob\\def\\encodingdefault{TU}}"));
            assert!(ini.ends_with("\\dump\n"));
            assert!(!ini.contains("\\setmainfont"), "native font selection must not be dumped into .fmt");
            assert!(!ini.contains("\\setmonofont"), "native mono font must not be dumped into .fmt");
            assert!(!ini.contains("\\setmathfont"), "native math font must not be dumped into .fmt");
            assert!(!ini.contains("\\usepackage{polyglossia}"), "slow polyglossia must not be used in .fmt");
            assert!(ini.contains("\\l@russian"), "fast native Russian hyphenation must be in .fmt");
            assert!(ini.contains("\\special{dvipdfmx:config z 1}"), "fast zlib level 1 must be in .fmt");
            assert!(!ini.contains("\\onehalfspacing"), "baselineskip-dependent spacing must stay at runtime");

            let rt = tier.runtime_header(flavor, None);
            assert!(rt.contains("\\setmainfont{Times New Roman}"));
            assert!(!rt.contains("\\newfontfamily\\cyrillicfont"), "no redundant OpenType cyrillicfont reloads");
            assert!(rt.contains("\\onehalfspacing"));
            assert!(rt.contains("\\setlength{\\abovedisplayskip}{1\\baselineskip}"));

            let smoke = tier.smoke_test_tex(flavor, None);
            assert!(smoke.contains("\\begin{document}"));
            assert!(smoke.contains("\\end{document}"));
            assert!(smoke.contains("\\begin{longtable}"));
            assert!(smoke.contains("\\begin{Verbatim}"));
        }
    }

    // Fast dumps expl3/xparse/hyperref(pdfpagelabels=false)/bookmark; Safe defers them to runtime
    let fast_nomath_ini = FmtTier::Fast.ini_source(FmtFlavor::NoMath);
    assert!(fast_nomath_ini.contains("\\usepackage{expl3}"));
    assert!(fast_nomath_ini.contains("\\usepackage{xparse}"));
    assert!(fast_nomath_ini.contains("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}"));
    assert!(fast_nomath_ini.contains("bookmark.sty"));
    assert!(!fast_nomath_ini.contains("\\usepackage{fontspec}"));
    assert!(!fast_nomath_ini.contains("\\usepackage{amsmath}"));
    assert!(FmtTier::Fast.ini_source(FmtFlavor::Math).contains("\\usepackage{amsmath}"));
    assert!(FmtTier::Fast.runtime_header(FmtFlavor::NoMath, None).contains("\\usepackage[no-config]{fontspec}"));
    assert!(!FmtTier::Fast.runtime_header(FmtFlavor::NoMath, None).contains("\\usepackage{unicode-math}"));
    assert!(FmtTier::Safe.runtime_header(FmtFlavor::Math, None).contains("\\usepackage{unicode-math}"));
    assert!(FmtTier::Safe.runtime_header(FmtFlavor::Math, None).contains("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}"));

    // Direct font path helper rejects missing dirs cleanly
    assert!(direct_fonts_latex(Path::new("/nonexistent/gostdoc/direct"), false).is_none());

    // Body extraction, multipass detection, and math detection (ignoring Verbatim $HOME and escaped \$)
    let md_simple = concat!(
        "---\npreset: none\n---\n",
        "# ВВЕДЕНИЕ\n",
        "Простой абзац со стоимостью 100 \\$ и командой:\n\n",
        "```bash\n",
        "echo $HOME $USER\n",
        "```\n",
    );
    let tex_simple = generate_latex_from_str(md_simple, Path::new(".")).unwrap();
    let body = body_from_full_tex(&tex_simple).expect("must find \\begin{document}");
    assert!(body.starts_with("\\begin{document}\n"));
    assert!(body.contains("Простой абзац"));
    assert!(!tex_needs_multipass(&tex_simple));
    assert!(!tex_has_math(&tex_simple), "Verbatim $HOME and escaped \\$ must not trigger math mode");

    let md_math = "---\npreset: none\ntoc: true\n---\n# ВВЕДЕНИЕ\nФормула $E = mc^2$.\n";
    let tex_math = generate_latex_from_str(md_math, Path::new(".")).unwrap();
    assert!(tex_needs_multipass(&tex_math));
    assert!(tex_has_math(&tex_math));

    assert!(log_requests_rerun("LaTeX Warning: Label(s) may have changed. Rerun to get cross-references right."));
    assert!(log_requests_rerun("Package longtable Warning: Table widths have changed. Rerun LaTeX."));
    assert!(!log_requests_rerun("Package hyperref Info: Bookmarks ON."));
    assert!(!log_requests_rerun("Output written on document.pdf (3 pages)."));
}

#[test]
fn test_table_col_weights_prevent_narrow_mono_and_header_overflow() {
    use crate::latex::compute_table_col_weights;

    // Real-world Table 1: narrow mono identifier columns next to dense prose columns
    let hdr1: Vec<String> = [
        "Групповая роль",
        "Учетные записи",
        "Доступные объекты и операции",
        "Запрещенные операции",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let rows1: Vec<Vec<String>> = vec![
        vec![
            "`role_admin`".into(),
            "`admin_1`, `admin_2`".into(),
            "`CONNECT`, `TEMP` на БД; `USAGE`, `CREATE` на `public`; `SELECT`, `INSERT`, `UPDATE`, `DELETE` на все таблицы; `EXECUTE` на `register_user`".into(),
            "Права суперпользователя кластера (`SUPERUSER`), доступ к сторонним базам".into(),
        ],
        vec![
            "`role_user`".into(),
            "`user_1`, `user_2`".into(),
            "`CONNECT` на БД; `SELECT` на `Books`, `Genres`, `Authors`, `Books_authors`, `Books_genres`, `Statuses`; `SELECT`, `INSERT` на `Orders`, `Orders_books`".into(),
            "Доступ к `Employees`, `Contracts`, `Clients`, `Positions`; `UPDATE/DELETE` каталога; `DDL`; вызов `register_user`".into(),
        ],
    ];
    let w1 = compute_table_col_weights(&hdr1, &rows1, false);
    assert_eq!(w1.len(), 4);
    let sum1: f64 = w1.iter().sum();
    assert!((sum1 - 0.999).abs() < 1e-6);
    // Usable text width in pt = w * 467.7 - 10.625; `role_admin` is ~72 pt, `admin_1,` is ~55 pt
    let col1_text_pt = w1[0] * 467.7 - 10.625;
    let col2_text_pt = w1[1] * 467.7 - 10.625;
    assert!(col1_text_pt >= 74.0, "col1 too narrow for role_admin: {col1_text_pt:.1}pt");
    assert!(col2_text_pt >= 56.0, "col2 too narrow for admin_1,: {col2_text_pt:.1}pt");

    // Real-world Table 4: "Значение" + `%q%u@%d` must not collide with "Назначение"
    let hdr4: Vec<String> = ["Параметр", "Значение", "Назначение"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let rows4: Vec<Vec<String>> = vec![
        vec![
            "`log_connections`".into(),
            "`on`".into(),
            "Регистрация всех попыток подключения (успешных и неуспешных)".into(),
        ],
        vec![
            "`log_disconnections`".into(),
            "`on`".into(),
            "Регистрация завершения сеансов и их длительности".into(),
        ],
        vec![
            "`log_line_prefix`".into(),
            "`%m [%p] %q%u@%d`".into(),
            "Добавление метки времени, PID, имени пользователя и базы в каждую строку журнала".into(),
        ],
    ];
    let w4 = compute_table_col_weights(&hdr4, &rows4, false);
    let col2_t4_pt = w4[1] * 467.7 - 10.667;
    assert!(col2_t4_pt >= 54.0, "Table 4 Значение col too narrow for %q%u@%d / Значение: {col2_t4_pt:.1}pt");
}

#[test]
fn test_consecutive_equations_guard_nointerlineskip() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# Ход работы\n",
        "1. Проверить условие.\n",
        "2. Применить формулы @eq:euler_thm и @eq:euler_red:\n\n",
        "$$a^{φ(m)} \\equiv 1\\ (\\text{mod}(m))$$ {#eq:euler_thm}\n\n",
        "$$a^k = (a^{φ(m)})^q \\cdot a^r \\equiv 1^q \\cdot a^r \\equiv a^r\\ (\\text{mod}(m))$$ {#eq:euler_red}\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();
    // Never emit bare \nointerlineskip (crashes with "You can't use `\prevdepth' in horizontal mode" after \end{equation})
    let stripped = tex.replace("\\ifvmode\\nointerlineskip\\fi", "");
    assert!(!stripped.contains("\\nointerlineskip"), "bare \\nointerlineskip found in: {tex}");
    assert!(tex.contains("\\ifvmode\\nointerlineskip\\fi"));
    assert!(tex.contains("\\fi%\n\\sbox{\\gostEqBox}"), "expected % after \\fi between consecutive equations: {tex}");
}

#[test]
fn test_heading_math_uses_texorpdfstring_for_pdf_bookmarks() {
    let md = concat!(
        "---\npreset: none\n---\n",
        "# Ход работы\n",
        "## Задача 7. Утечка $φ(n)$\n",
        "## Задача 8. Близкие $p$ и $q$ – метод Ферма\n",
        "### Тест $\\alpha + \\text{НОД}(a, b) = x^2 + y_1 + \\frac{1}{n}$\n",
        "В тексте формула $φ(n)$ остаётся без texorpdfstring.\n\n",
        ":::appendix А Проверка $\\varphi(n)$ {#app:phi}\n",
        "Текст приложения.\n",
        ":::\n",
    );
    let tex = generate_latex_from_str(md, Path::new(".")).unwrap();

    // Headings pass safe Unicode text to hyperref PDF bookmarks instead of \varphi (\mitvarphi crash)
    assert!(
        tex.contains(r"\texorpdfstring{$\varphi (n)$}{φ(n)}"),
        "expected texorpdfstring for φ(n) in heading: {tex}"
    );
    assert!(
        tex.contains(r"\texorpdfstring{$p$}{p}"),
        "expected texorpdfstring for $p$ in heading: {tex}"
    );
    assert!(
        tex.contains(r"\texorpdfstring{$q$}{q}"),
        "expected texorpdfstring for $q$ in heading: {tex}"
    );
    assert!(
        tex.contains(r"}{α + НОД(a, b) = x² + y₁ + 1/n}"),
        "expected clean Unicode PDF string for complex heading math: {tex}"
    );
    // Appendix title also goes into \addcontentsline
    assert!(
        tex.contains(r"\addcontentsline{toc}{section}{ПРИЛОЖЕНИЕ А Проверка \texorpdfstring{$\varphi(n)$}{φ(n)}}"),
        "expected texorpdfstring in appendix TOC line: {tex}"
    );
    // Body prose math must NOT be wrapped in \texorpdfstring
    assert!(
        tex.contains("формула $\\varphi (n)$ остаётся без texorpdfstring."),
        "body prose math should stay bare: {tex}"
    );
}





