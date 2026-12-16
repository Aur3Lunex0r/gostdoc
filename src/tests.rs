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
    let md = "Пример подстановки `{{var}}` и в коде:\n```python\nprint('{{x:.2f}}')\n```\n";
    let (meta, body, _) = parse_frontmatter(md).unwrap();
    let (out, trace) = interpolate_data(&body, &meta, Path::new(".")).unwrap();
    assert!(trace.is_none());
    assert_eq!(out, body);
}

