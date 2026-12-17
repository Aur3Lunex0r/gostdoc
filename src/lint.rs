use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::frontmatter::{interpolate_data, parse_frontmatter};
use crate::parser::{find_obsidian_image, parse_blocks, Block};
use crate::refs::{collect_refs, Counters, RefRegistry};

static FORBIDDEN_APP_LETTERS: &[char] = &['Ё', 'З', 'Й', 'О', 'Ч', 'Ъ', 'Ы', 'Ь', 'I', 'O'];
static FORBIDDEN_LIST_LETTERS: &[char] = &['ё', 'з', 'й', 'о', 'ч', 'ъ', 'ы', 'ь'];

static REF_EXPLICIT_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"@(eq|fig|tbl|sec|app|lst):([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static BIB_REF_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(@[^\]]+)\]").unwrap());
static BIB_KEY_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"@([A-Za-z0-9_:-]+)").unwrap());
static FN_REF_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[\^([A-Za-z0-9_-]+)\]").unwrap());
static FN_DEF_PREFIX_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[\^[A-Za-z0-9_-]+\]:").unwrap());
static CODE_INLINE_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"``[^\n]+?``|`[^`\n]+`").unwrap());
static MATH_INLINE_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\$[^$\n]+\$").unwrap());
static DIV_OPEN_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^:::[A-Za-z0-9_-]+").unwrap());
static SINGLE_EQ_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\$\$(.+?)\$\$\s*(?:\{#eq:[^}]+\})?\s*$").unwrap());
static MULTI_EQ_END_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^.*?\$\$\s*(?:\{#eq:[A-Za-z0-9_:-]+\})?\s*$").unwrap());
static DOUBLE_EQ_PAREN_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\(\((?:[А-ЯЁA-Z]\.)?\d+(?:\.\d+)?\)\)").unwrap());
static PLACEHOLDER_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\[(?:Место для вставки[^\]]*|ВСТАВКА\s+[^\]]*|ЗАДАСТ ПОЛЬЗОВАТЕЛЬ[^\]]*|ПРОБЕЛ В ИСТОЧНИКАХ[^\]]*|Вид работы|Номер работы|НАИМЕНОВАНИЕ ТЕМЫ[^\]]*|значения фиксируются[^\]]*|со стенда выписываются[^\]]*)\]",
    )
    .unwrap()
});
static WHERE_COLON_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?:[Гг]де)\s*:").unwrap());
static WHERE_CAP_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^Где[\s\u{00A0}]").unwrap());

/// Structural / build-integrity linter ONLY.
/// Intentionally does NOT police prose content, pronouns ("я"/"мы"), abbreviations,
/// style, wording, or auto-normalized typography.
pub fn lint_markdown_file(md_path: &Path) -> Vec<String> {
    let raw = match fs::read_to_string(md_path) {
        Ok(s) => s,
        Err(e) => return vec![format!("[IO] Не удалось прочитать '{}': {e}", md_path.display())],
    };
    let base_dir = md_path.parent().unwrap_or_else(|| Path::new("."));
    lint_markdown_str(&raw, base_dir)
}

pub fn lint_markdown_str(raw: &str, base_dir: &Path) -> Vec<String> {
    let mut errors = Vec::new();

    // 1. Frontmatter validity
    let (meta, body, fm_offset) = match parse_frontmatter(raw) {
        Ok(res) => res,
        Err(e) => {
            errors.push(format!("[FRONTMATTER] {e}"));
            return errors;
        }
    };

    // 2. JSON data & {{var}} interpolation integrity
    let interpolated = match interpolate_data(&body, &meta, base_dir) {
        Ok((text, _)) => text,
        Err(e) => {
            errors.push(format!("[DATA] {e}"));
            body.clone()
        }
    };

    // 3. Unclosed fences (``` / ~~~), math blocks ($$), and containers (:::)
    check_delimiters(&interpolated, fm_offset, &mut errors);

    // 4. Parse blocks and collect all valid anchors/refs
    let mut blocks = parse_blocks(&interpolated);
    let mut registry = RefRegistry::default();
    let mut counters = Counters::default();
    collect_refs(&mut blocks, &mut registry, &mut counters, None);

    // 5. Report duplicate explicit anchor IDs
    let mut reported_dups = HashSet::new();
    for dup in &registry.duplicates {
        if reported_dups.insert(dup.clone()) {
            errors.push(format!("[DUP] Дублирующийся якорь '{dup}'."));
        }
    }

    // 6. Verify frontmatter placeholders, image paths, GOST structural rules, and cross-reference targets
    let mut reported_missing = HashSet::new();
    for field in [
        meta.work.as_deref(),
        meta.title.as_deref(),
        meta.discipline.as_deref(),
        meta.school.as_deref(),
        meta.department.as_deref(),
        meta.teacher.as_deref(),
        meta.city.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        check_placeholders(field, &mut errors, &mut reported_missing);
    }
    for st in meta.students_list() {
        check_placeholders(&st, &mut errors, &mut reported_missing);
    }
    for gr in meta.groups_list(0) {
        check_placeholders(&gr, &mut errors, &mut reported_missing);
    }
    check_blocks(&blocks, &registry, base_dir, &mut errors, &mut reported_missing);

    errors
}

fn check_delimiters(body: &str, fm_offset: usize, errors: &mut Vec<String>) {
    let mut code_fence: Option<(char, usize, usize)> = None;
    let mut div_code_start: Option<usize> = None;
    let mut in_math_blk: Option<usize> = None;
    let mut div_stack: Vec<(String, usize)> = Vec::new();

    for (idx0, line) in body.lines().enumerate() {
        let line_no = fm_offset + idx0 + 1;
        let st = line.trim();

        if let Some((fch, flen, _)) = code_fence {
            let run = st.chars().take_while(|&c| c == fch).count();
            if run >= flen && st[run..].trim().is_empty() {
                code_fence = None;
            }
            continue;
        }
        if div_code_start.is_some() {
            if st == ":::" {
                div_code_start = None;
            }
            continue;
        }

        if st.starts_with("```") {
            let flen = st.chars().take_while(|&c| c == '`').count();
            code_fence = Some(('`', flen, line_no));
            continue;
        }
        if st.starts_with("~~~") {
            let flen = st.chars().take_while(|&c| c == '~').count();
            code_fence = Some(('~', flen, line_no));
            continue;
        }
        if st.starts_with(":::code") {
            div_code_start = Some(line_no);
            continue;
        }

        if in_math_blk.is_some() {
            if st.starts_with("$$") || MULTI_EQ_END_RX.is_match(st) {
                in_math_blk = None;
            }
            continue;
        }
        if st.starts_with("$$") {
            let is_single = SINGLE_EQ_RX
                .captures(st)
                .is_some_and(|c| !c[1].contains("$$"));
            if !is_single {
                in_math_blk = Some(line_no);
            }
            continue;
        }

        if DIV_OPEN_RX.is_match(st) {
            let tag = st.split_whitespace().next().unwrap_or(":::").to_string();
            div_stack.push((tag, line_no));
        } else if st == ":::" {
            if div_stack.pop().is_none() {
                errors.push(format!("[Line {line_no}] Лишнее закрывающее ':::' без открывающего контейнера."));
            }
        }
    }

    if let Some((fch, flen, start_ln)) = code_fence {
        let delim: String = std::iter::repeat(fch).take(flen).collect();
        errors.push(format!("[Line {start_ln}] Незакрытый блок кода '{delim}'."));
    }
    if let Some(start_ln) = div_code_start {
        errors.push(format!("[Line {start_ln}] Незакрытый блок кода ':::code'."));
    }
    if let Some(start_ln) = in_math_blk {
        errors.push(format!("[Line {start_ln}] Незакрытый блок формулы '$$'."));
    }
    for (tag, start_ln) in div_stack {
        errors.push(format!("[Line {start_ln}] Незакрытый контейнер '{tag}' (отсутствует ':::')."));
    }
}

fn check_placeholders(text: &str, errors: &mut Vec<String>, reported: &mut HashSet<String>) {
    for m in PLACEHOLDER_RX.find_iter(text) {
        let stub = m.as_str().to_string();
        let key = format!("ph:{stub}");
        if reported.insert(key) {
            errors.push(format!(
                "[PLACEHOLDER] Обнаружена незаполненная заглушка шаблона: '{stub}'."
            ));
        }
    }
}

fn check_inline_refs(
    text: &str,
    refs: &RefRegistry,
    errors: &mut Vec<String>,
    reported: &mut HashSet<String>,
) {
    // Strip inline code and inline math so we don't flag @decorators, regexes, or code examples
    let no_code = CODE_INLINE_RX.replace_all(text, " ");
    let cleaned = MATH_INLINE_RX.replace_all(&no_code, " ");

    // Strip footnote definitions `[^id]:`
    let cleaned_no_fndef = FN_DEF_PREFIX_RX.replace(&cleaned, " ");

    check_placeholders(&cleaned_no_fndef, errors, reported);

    for m in DOUBLE_EQ_PAREN_RX.find_iter(&cleaned_no_fndef) {
        let tok = m.as_str().to_string();
        let key = format!("eqp:{tok}");
        if reported.insert(key) {
            errors.push(format!(
                "[EQREF] Двойные скобки в ссылке на формулу '{tok}' (используйте одиночные скобки, например '(1)')."
            ));
        }
    }

    for caps in REF_EXPLICIT_RX.captures_iter(&cleaned_no_fndef) {
        let kind = &caps[1];
        let key = &caps[2];
        if refs.lookup_value(kind, key).is_none() {
            let tag = format!("@{kind}:{key}");
            if reported.insert(tag.clone()) {
                errors.push(format!("[REF] Не найден якорь '{tag}'."));
            }
        }
    }

    for caps in BIB_REF_RX.captures_iter(&cleaned_no_fndef) {
        let inner = &caps[1];
        for kc in BIB_KEY_RX.captures_iter(inner) {
            let key = &kc[1];
            if refs.bib.get(key).is_none() {
                let tag = format!("[@{key}]");
                if reported.insert(tag.clone()) {
                    errors.push(format!("[BIB] Источник '{tag}' не найден в блоке ':::bib'."));
                }
            }
        }
    }

    for caps in FN_REF_RX.captures_iter(&cleaned_no_fndef) {
        let fn_id = &caps[1];
        if !refs.footnotes.contains_key(fn_id) {
            let tag = format!("[^{fn_id}]");
            if reported.insert(tag.clone()) {
                errors.push(format!("[FOOTNOTE] Не найдено определение сноски '{tag}: ...'."));
            }
        }
    }
}

fn check_where_line(line: &str, errors: &mut Vec<String>, reported: &mut HashSet<String>) {
    let st = line.trim();
    if WHERE_COLON_RX.is_match(st) {
        if reported.insert("where:colon".to_string()) {
            errors.push(
                "[WHERE] По ГОСТ 7.32–2017 (п. 6.8.2) после слова «где» в экспликации формулы двоеточие не ставится."
                    .to_string(),
            );
        }
    } else if WHERE_CAP_RX.is_match(st) {
        if reported.insert("where:cap".to_string()) {
            errors.push(
                "[WHERE] По ГОСТ 7.32–2017 (п. 6.8.2) экспликация формулы начинается со строчного слова «где» без абзацного отступа."
                    .to_string(),
            );
        }
    }
}

fn check_blocks(
    blocks: &[Block],
    refs: &RefRegistry,
    base_dir: &Path,
    errors: &mut Vec<String>,
    reported: &mut HashSet<String>,
) {
    let mut prev_was_eq = false;
    for blk in blocks {
        match blk {
            Block::Heading { title, .. } => {
                check_inline_refs(title, refs, errors, reported);
                prev_was_eq = false;
            }
            Block::FootnoteDef { text, .. } => {
                check_inline_refs(text, refs, errors, reported);
            }
            Block::Equation { .. } => {
                prev_was_eq = true;
            }
            Block::Para { text, .. } => {
                if prev_was_eq {
                    check_where_line(text, errors, reported);
                } else if WHERE_COLON_RX.is_match(text.trim()) {
                    check_where_line(text, errors, reported);
                }
                check_inline_refs(text, refs, errors, reported);
                prev_was_eq = false;
            }
            Block::Where { lines } => {
                if let Some(first) = lines.first() {
                    check_where_line(first, errors, reported);
                }
                for ln in lines {
                    check_inline_refs(ln, refs, errors, reported);
                }
                prev_was_eq = false;
            }
            Block::List { items } => {
                for item in items {
                    if let Some(letter_str) = item.marker.strip_suffix(')') {
                        let mut chars = letter_str.chars();
                        if let (Some(ch), None) = (chars.next(), chars.next()) {
                            let lower = ch.to_lowercase().next().unwrap_or(ch);
                            if FORBIDDEN_LIST_LETTERS.contains(&lower) {
                                let key = format!("list:{lower}");
                                if reported.insert(key) {
                                    errors.push(format!(
                                        "[LIST] Запрещённая буква перечисления '{})' по ГОСТ 7.32–2017 п. 6.4.6 (исключены ё, з, й, о, ч, ъ, ы, ь).",
                                        letter_str
                                    ));
                                }
                            }
                        }
                    }
                    check_inline_refs(&item.text, refs, errors, reported);
                }
                prev_was_eq = false;
            }
            Block::Table {
                header,
                rows,
                caption,
                ..
            } => {
                if let Some(cap) = caption {
                    check_inline_refs(cap, refs, errors, reported);
                }
                check_inline_refs(header, refs, errors, reported);
                for r in rows {
                    check_inline_refs(r, refs, errors, reported);
                }
                prev_was_eq = false;
            }
            Block::Code { caption, .. } => {
                if let Some(cap) = caption {
                    check_inline_refs(cap, refs, errors, reported);
                }
                prev_was_eq = false;
            }
            Block::Image {
                target,
                caption,
                explication,
                ..
            } => {
                if let Err(e) = find_obsidian_image(target, base_dir) {
                    errors.push(format!("[IMAGE] {e}"));
                }
                check_inline_refs(caption, refs, errors, reported);
                if let Some(exp) = explication {
                    check_inline_refs(exp, refs, errors, reported);
                }
                prev_was_eq = false;
            }
            Block::Landscape { blocks: inner } => {
                check_blocks(inner, refs, base_dir, errors, reported);
                prev_was_eq = false;
            }
            Block::Appendix {
                letter,
                blocks: inner,
                ..
            } => {
                if let Some(ch) = letter.chars().next() {
                    let upper = ch.to_uppercase().next().unwrap_or(ch);
                    if letter.chars().count() == 1 && FORBIDDEN_APP_LETTERS.contains(&upper) {
                        errors.push(format!(
                            "[APPENDIX] Запрещённая буква приложения '{letter}' по ГОСТ 7.32–2017 п. 6.17.4 (исключены Ё, З, Й, О, Ч, Ъ, Ы, Ь и латинские I, O)."
                        ));
                    }
                }
                check_blocks(inner, refs, base_dir, errors, reported);
                prev_was_eq = false;
            }
            _ => {
                prev_was_eq = false;
            }
        }
    }
}
