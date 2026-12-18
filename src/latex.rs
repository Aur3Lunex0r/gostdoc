use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;

use crate::frontmatter::Frontmatter;
use crate::math::{
    contains_long_number, has_alignment_env, has_top_level_linebreak, math_to_pdf_string,
    prepare_latex_math, render_breakable_math, split_gost_display_equation,
};
use crate::parser::{
    find_obsidian_image, get_image_size_cm, parse_alignments, parse_width_cm, split_md_row, Block,
    ColAlign,
};
use crate::refs::{is_structural_h1, RefRegistry};
use crate::typography::{
    normalize_quotes_across_inline, polish_gost_prose, LONG_NUM_MIN, LONG_TOKEN_MIN, MINUS, NBSP,
    RU_UNITS_ALT,
};
use crate::Result;

/// Escapes plain text for XeLaTeX while preserving ГОСТ NBSP (`~`) and Unicode minus.
pub fn escape_latex_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\textbackslash{}"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '$' => out.push_str(r"\$"),
            '&' => out.push_str(r"\&"),
            '#' => out.push_str(r"\#"),
            '%' => out.push_str(r"\%"),
            '_' => out.push_str(r"\_"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            c if c == NBSP => out.push('~'),
            c if c == MINUS => out.push_str(r"\ensuremath{-}"),
            c => out.push(c),
        }
    }
    out
}

/// Normalizes code listing text for Verbatim: unifies newlines, expands tabs to 4 spaces,
/// strips invisible BOM/zero-width chars and trailing spaces (preventing ghost wrap lines),
/// and removes all empty/whitespace-only lines regardless of whether they existed in source `.md`.
fn normalize_code_block_text(raw: &str) -> String {
    let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<String> = norm
        .split('\n')
        .filter_map(|ln| {
            let mut expanded = String::with_capacity(ln.len());
            let mut col = 0usize;
            for ch in ln.chars() {
                if matches!(ch, '\u{FEFF}' | '\u{200B}' | '\u{2060}') {
                    continue;
                }
                if ch == '\t' {
                    let spaces = 4 - (col % 4);
                    for _ in 0..spaces {
                        expanded.push(' ');
                    }
                    col += spaces;
                } else {
                    expanded.push(ch);
                    col += 1;
                }
            }
            let cleaned = expanded.trim_end_matches(' ').to_string();
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        })
        .collect();
    lines.join("\n")
}

/// Escapes plain text (without internal `\x00...\x00` placeholders) and inserts `\allowbreak{}`
/// inside ultra-long unbroken tokens (>= 40 chars) or >= 16-digit numbers.
fn escape_latex_breakable_plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut token = String::new();

    let flush_token = |tok: &str, dst: &mut String| {
        if tok.is_empty() {
            return;
        }
        let char_count = tok.chars().count();
        let all_digits = char_count >= LONG_NUM_MIN && tok.chars().all(|c| c.is_ascii_digit());
        if char_count >= LONG_TOKEN_MIN || all_digits {
            for (idx, ch) in tok.chars().enumerate() {
                if idx > 0 {
                    dst.push_str(r"\allowbreak{}");
                }
                let mut buf = [0u8; 4];
                dst.push_str(&escape_latex_text(ch.encode_utf8(&mut buf)));
            }
        } else if char_count >= 12 && tok.contains('_') {
            for ch in tok.chars() {
                let mut buf = [0u8; 4];
                dst.push_str(&escape_latex_text(ch.encode_utf8(&mut buf)));
                if ch == '_' {
                    dst.push_str(r"\allowbreak{}");
                }
            }
        } else {
            dst.push_str(&escape_latex_text(tok));
        }
    };

    for ch in s.chars() {
        if ch.is_whitespace() && ch != NBSP {
            flush_token(&token, &mut out);
            token.clear();
            out.push(ch);
        } else if ch == NBSP {
            flush_token(&token, &mut out);
            token.clear();
            out.push('~');
        } else {
            token.push(ch);
        }
    }
    flush_token(&token, &mut out);
    out
}

/// Escapes text and inserts `\allowbreak{}` inside ultra-long unbroken tokens (>= 40 chars)
/// or >= 16-digit numbers, while preserving internal `\x00...\x00` link placeholders verbatim.
fn escape_latex_breakable(s: &str) -> String {
    if !s.contains('\x00') {
        return escape_latex_breakable_plain(s);
    }
    let mut out = String::with_capacity(s.len() + 16);
    let mut rem = s;
    while let Some(start) = rem.find('\x00') {
        out.push_str(&escape_latex_breakable_plain(&rem[..start]));
        let after_start = &rem[start + 1..];
        if let Some(end_rel) = after_start.find('\x00') {
            out.push_str(&rem[start..start + 1 + end_rel + 1]);
            rem = &after_start[end_rel + 1..];
        } else {
            rem = after_start;
        }
    }
    out.push_str(&escape_latex_breakable_plain(rem));
    out
}

/// Validates that a URL uses an allowed scheme (`http`, `https`, `mailto`, `ftp`) or is relative.
fn is_safe_href_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(colon) = trimmed.find(':') {
        let before = &trimmed[..colon];
        if !before.contains('/') && !before.contains('?') && !before.contains('#') {
            let scheme = before.to_ascii_lowercase();
            return matches!(scheme.as_str(), "http" | "https" | "mailto" | "ftp");
        }
    }
    true
}

/// Escapes a URL for `\href{URL}{...}` (escapes `#`, `%`, `{`, `}` and strips control characters).
fn escape_href_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len() + 8);
    for ch in url.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '#' => out.push_str(r"\#"),
            '%' => out.push_str(r"\%"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '\\' => out.push_str(r"/"),
            c => out.push(c),
        }
    }
    out
}

fn cap_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// Capitalizes the first alphabetic character if it sits in plain prose (or inside `**`/`*`),
/// without altering identifier casing inside leading inline code `` `...` `` or math `$...$`.
fn cap_first_outside_code(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('`') || trimmed.starts_with('$') {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(trimmed.len() + 4);
    let mut done = false;
    for ch in trimmed.chars() {
        if !done && matches!(ch, '*' | '«' | '"' | '\u{201C}' | '\u{201E}' | '(' | '[') {
            out.push(ch);
            continue;
        }
        if !done && ch.is_alphabetic() {
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
            done = true;
        } else {
            out.push(ch);
            done = true;
        }
    }
    out
}

/// Normalizes a GOST caption (Figure, Table, Listing, Appendix title):
/// strips trailing dots (preserving `...`), trims whitespace, and capitalizes the first letter.
fn normalize_caption_text(raw: &str) -> String {
    let t = raw.trim();
    let stripped = if t.ends_with("...") {
        t
    } else {
        t.trim_end_matches('.')
    };
    cap_first_outside_code(stripped)
}

/// Normalizes a GOST table column header cell (p. 6.6.5):
/// starts with an uppercase letter and omits trailing dots (except standard Russian abbreviations).
fn normalize_table_header_cell(raw: &str) -> String {
    let t = raw.trim();
    let lower = t.to_lowercase();
    let keep_dot = lower.ends_with("...")
        || ["шт.", "экз.", "чел.", "руб.", "г.", "см.", "мм.", "т.д.", "д.р.", "пр."]
            .iter()
            .any(|abbr| lower.ends_with(abbr));
    let cleaned = if keep_dot { t } else { t.trim_end_matches('.') };
    cap_first_outside_code(cleaned)
}

static BARE_URL_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"https?://[^\s<>]+").unwrap());

static EQ_EXPL_PAREN_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)?\(@eq:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)\)").unwrap()
});
static EQ_EXPL_BARE_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)?@eq:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static FIG_EXPL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:рисун(?:ок|к[а-яё]*)|рис\.)\s+)?@fig:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static TBL_EXPL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:таблиц[а-яё]*|табл\.)\s+)?@tbl:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static SEC_EXPL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:раздел[а-яё]*|подраздел[а-яё]*|п\.)\s+)?@sec:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static APP_EXPL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:приложени[а-яё]*|прил\.)\s+)?@app:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static LST_EXPL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?P<pre>(?:листинг[а-яё]*)\s+)?@lst:(?P<key>[A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap()
});
static BIB_EXPL_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(@[^\]]+)\]").unwrap());
static BIB_COMMA_LIST_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^@[A-Za-z0-9_:-]+(?:\s*,\s*@[A-Za-z0-9_:-]+)+$").unwrap());
static BIB_ONE_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^@([A-Za-z0-9_:-]+)(.*)$").unwrap());

static PLAIN_FIG_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:рисун(?:ок|к[а-яё]*)|рис\.)\s+)(?P<num>[А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\b").unwrap()
});
static PLAIN_TBL_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:таблиц[а-яё]*|табл\.)\s+)(?P<num>[А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\b").unwrap()
});
static PLAIN_SEC_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:раздел[а-яё]*|подраздел[а-яё]*|п\.)\s+)(?P<num>\d+(?:\.\d+)*)\b").unwrap()
});
static PLAIN_APP_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:приложени[а-яё]*|прил\.)\s+)(?P<num>[А-ЯЁA-Z])\b").unwrap()
});
static PLAIN_LST_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:листинг[а-яё]*)\s+)(?P<num>[А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\b").unwrap()
});
static PLAIN_EQ_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?P<pre>(?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)\((?P<num1>[А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\)(?:(?P<sep>\s*[–\-]\s*)\((?P<num2>[А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\))?").unwrap()
});
static PLAIN_BIB_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(\d[^\]]*)\]").unwrap());
static PLAIN_BIB_VALID_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\d+(?:\s*[–\-]\s*\d+)?(?:\s*,\s*(?:(?:с\.|стр\.|разд\.|п\.|гл\.)[^;,\]]+|\d+(?:\s*[–\-]\s*\d+)?))*(?:\s*;\s*\d+(?:\s*[–\-]\s*\d+)?(?:\s*,\s*(?:(?:с\.|стр\.|разд\.|п\.|гл\.)[^;,\]]+|\d+(?:\s*[–\-]\s*\d+)?))*)*$").unwrap()
});
static PLAIN_BIB_LOC_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(\s*[\d,\s–\-]+)(,\s*(?:с\.|стр\.|разд\.|п\.|гл\.).*)$").unwrap()
});
static DIGITS_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\d+").unwrap());

static INLINE_TOK_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(``[^\n]+?``)|(`[^`\n]+`)|(\$[^$\n]+\$)|(\[[^\]]+\]\((?:[^()\s]|\([^()\s]*\))+\))|(\[\^[A-Za-z0-9_-]+\])|(\*\*[^*\n]+\*\*)|(\*[^*\n]+\*)",
    )
    .unwrap()
});
static MD_LINK_FULL_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\[([^\]]+)\]\(((?:[^()\s]|\([^()\s]*\))+)\)$").unwrap());
static HEADING_UPPER_TOK_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(``[^\n]+?``|`[^`\n]+`|\$[^$\n]+\$)").unwrap());

fn polish_and_link_plain(
    plain: &str,
    refs: Option<&RefRegistry>,
    do_polish: bool,
    auto_link: bool,
    link_urls: bool,
    bind_preps: bool,
) -> String {
    if plain.is_empty() {
        return String::new();
    }

    let mut links: Vec<String> = Vec::new();
    let stash = |code: String, links: &mut Vec<String>| -> String {
        let idx = links.len();
        links.push(code);
        format!("\x00LNK{idx}\x00")
    };

    let fmt_disp = |txt: &str| -> String {
        let t = if do_polish {
            polish_gost_prose(txt, bind_preps)
        } else {
            txt.to_string()
        };
        escape_latex_breakable(&t)
    };

    let make_link = |lbl: Option<&String>, disp: &str, links: &mut Vec<String>| -> String {
        let esc = fmt_disp(disp);
        if let Some(l) = lbl {
            stash(format!(r"\hyperref[{l}]{{{esc}}}"), links)
        } else {
            stash(esc, links)
        }
    };

    let mut cur = plain.to_string();

    // 0. Bare http(s):// URLs
    if link_urls && (cur.contains("http://") || cur.contains("https://")) {
        let mut out = String::with_capacity(cur.len());
        let mut last = 0;
        for m in BARE_URL_RX.find_iter(&cur) {
            out.push_str(&cur[last..m.start()]);
            let mut raw_url = m.as_str().to_string();
            let mut trail = String::new();
            while let Some(last_ch) = raw_url.chars().last() {
                if matches!(last_ch, '.' | ',' | ';' | ':' | '!' | '?' | '»' | '"' | '\'') {
                    raw_url.pop();
                    trail.insert(0, last_ch);
                } else {
                    break;
                }
            }
            while raw_url.ends_with(')')
                && raw_url.matches('(').count() < raw_url.matches(')').count()
            {
                raw_url.pop();
                trail.insert(0, ')');
            }
            while raw_url.ends_with(']')
                && raw_url.matches('[').count() < raw_url.matches(']').count()
            {
                raw_url.pop();
                trail.insert(0, ']');
            }
            if raw_url.is_empty() || raw_url == "http://" || raw_url == "https://" {
                out.push_str(m.as_str());
            } else {
                let href = escape_href_url(&raw_url);
                let mut url_disp = String::with_capacity(raw_url.len() + 32);
                for ch in raw_url.chars() {
                    let mut buf = [0u8; 4];
                    url_disp.push_str(&escape_latex_text(ch.encode_utf8(&mut buf)));
                    if matches!(ch, '/' | '?' | '&' | '=' | '-' | '_' | '.') {
                        url_disp.push_str(r"\allowbreak{}");
                    }
                }
                let token = stash(format!(r"\href{{{href}}}{{{url_disp}}}"), &mut links);
                out.push_str(&token);
                out.push_str(&trail);
            }
            last = m.end();
        }
        out.push_str(&cur[last..]);
        cur = out;
    }

    if let Some(r) = refs {
        // 1. Explicit GOST-MD cross-references
        for eq_rx in [&*EQ_EXPL_PAREN_RX, &*EQ_EXPL_BARE_RX] {
            let mut out = String::with_capacity(cur.len());
            let mut last = 0;
            for caps in eq_rx.captures_iter(&cur) {
                let m = caps.get(0).unwrap();
                out.push_str(&cur[last..m.start()]);
                let pre = caps.name("pre").map(|x| x.as_str()).unwrap_or("");
                let key = &caps["key"];
                if let Some(val) = r.eq.get(key) {
                    let lbl = r.lbl_eq.get(key);
                    out.push_str(&make_link(lbl, &format!("{pre}{val}"), &mut links));
                } else {
                    out.push_str(m.as_str());
                }
                last = m.end();
            }
            out.push_str(&cur[last..]);
            cur = out;
        }

        let expl_specs: [(&str, &Regex); 5] = [
            ("fig", &FIG_EXPL_RX),
            ("tbl", &TBL_EXPL_RX),
            ("sec", &SEC_EXPL_RX),
            ("app", &APP_EXPL_RX),
            ("lst", &LST_EXPL_RX),
        ];
        for (kind, rx) in expl_specs {
            let mut out = String::with_capacity(cur.len());
            let mut last = 0;
            for caps in rx.captures_iter(&cur) {
                let m = caps.get(0).unwrap();
                out.push_str(&cur[last..m.start()]);
                let pre = caps.name("pre").map(|x| x.as_str()).unwrap_or("");
                let key = &caps["key"];
                if let Some(val) = r.lookup_value(kind, key) {
                    let lbl = r.lookup_label(kind, key);
                    out.push_str(&make_link(lbl, &format!("{pre}{val}"), &mut links));
                } else {
                    out.push_str(m.as_str());
                }
                last = m.end();
            }
            out.push_str(&cur[last..]);
            cur = out;
        }

        // Explicit bibliography refs [@key], [@key, с. 20], [@k1; @k2]
        {
            let mut out = String::with_capacity(cur.len());
            let mut last = 0;
            for caps in BIB_EXPL_RX.captures_iter(&cur) {
                let m = caps.get(0).unwrap();
                out.push_str(&cur[last..m.start()]);
                let inner = &caps[1];
                let mut rendered_groups = Vec::new();
                for grp in inner.split(';') {
                    let g = grp.trim();
                    if g.is_empty() {
                        continue;
                    }
                    if BIB_COMMA_LIST_RX.is_match(g) {
                        let sub: Vec<String> = g
                            .split(',')
                            .map(|k_raw| {
                                let k = k_raw.trim().trim_start_matches('@');
                                let num = r.bib.get(k).map(|s| s.as_str()).unwrap_or(k);
                                let esc = escape_latex_text(num);
                                if let Some(lbl) = r.lbl_bib.get(k) {
                                    format!(r"\hyperref[{lbl}]{{{esc}}}")
                                } else {
                                    esc
                                }
                            })
                            .collect();
                        rendered_groups.push(sub.join(", "));
                    } else if let Some(mc) = BIB_ONE_RX.captures(g) {
                        let k = &mc[1];
                        let tail_raw = &mc[2];
                        let num = r.bib.get(k).map(|s| s.as_str()).unwrap_or(k);
                        let esc = escape_latex_text(num);
                        let head = if let Some(lbl) = r.lbl_bib.get(k) {
                            format!(r"\hyperref[{lbl}]{{{esc}}}")
                        } else {
                            esc
                        };
                        let tail = if tail_raw.is_empty() {
                            String::new()
                        } else {
                            fmt_disp(tail_raw)
                        };
                        rendered_groups.push(format!("{head}{tail}"));
                    } else {
                        rendered_groups.push(fmt_disp(g));
                    }
                }
                let joined = format!("[{}]", rendered_groups.join("; "));
                out.push_str(&stash(joined, &mut links));
                last = m.end();
            }
            out.push_str(&cur[last..]);
            cur = out;
        }

        // 2. Plain-text automatic cross-reference linking
        if auto_link {
            let plain_specs: [(&str, &Regex); 5] = [
                ("fig", &PLAIN_FIG_RX),
                ("tbl", &PLAIN_TBL_RX),
                ("sec", &PLAIN_SEC_RX),
                ("app", &PLAIN_APP_RX),
                ("lst", &PLAIN_LST_RX),
            ];
            for (kind, rx) in plain_specs {
                let mut out = String::with_capacity(cur.len());
                let mut last = 0;
                for caps in rx.captures_iter(&cur) {
                    let m = caps.get(0).unwrap();
                    out.push_str(&cur[last..m.start()]);
                    let num = &caps["num"];
                    if let Some(lbl) = r.lookup_num_label(kind, num) {
                        out.push_str(&make_link(Some(lbl), m.as_str(), &mut links));
                    } else {
                        out.push_str(m.as_str());
                    }
                    last = m.end();
                }
                out.push_str(&cur[last..]);
                cur = out;
            }

            if !r.num_lbl_eq.is_empty() {
                let mut out = String::with_capacity(cur.len());
                let mut last = 0;
                for caps in PLAIN_EQ_RX.captures_iter(&cur) {
                    let m = caps.get(0).unwrap();
                    out.push_str(&cur[last..m.start()]);
                    let pre = &caps["pre"];
                    let num1 = &caps["num1"];
                    if let Some(lbl1) = r.lookup_num_label("eq", num1) {
                        if let Some(num2_m) = caps.name("num2") {
                            let sep = caps.name("sep").map(|x| x.as_str()).unwrap_or("–");
                            let num2 = num2_m.as_str();
                            let p1 = format!(r"\hyperref[{lbl1}]{{{}}}", fmt_disp(&format!("{pre}({num1})")));
                            let p2 = if let Some(lbl2) = r.lookup_num_label("eq", num2) {
                                format!(r"\hyperref[{lbl2}]{{{}}}", fmt_disp(&format!("({num2})")))
                            } else {
                                fmt_disp(&format!("({num2})"))
                            };
                            out.push_str(&stash(format!("{p1}{}{p2}", fmt_disp(sep)), &mut links));
                        } else {
                            out.push_str(&make_link(Some(lbl1), m.as_str(), &mut links));
                        }
                    } else {
                        out.push_str(m.as_str());
                    }
                    last = m.end();
                }
                out.push_str(&cur[last..]);
                cur = out;
            }

            if !r.num_lbl_bib.is_empty() {
                let mut out = String::with_capacity(cur.len());
                let mut last = 0;
                for caps in PLAIN_BIB_RX.captures_iter(&cur) {
                    let m = caps.get(0).unwrap();
                    out.push_str(&cur[last..m.start()]);
                    let inner = &caps[1];
                    if !PLAIN_BIB_VALID_RX.is_match(inner.trim()) {
                        out.push_str(m.as_str());
                        last = m.end();
                        continue;
                    }
                    let mut found_any = false;
                    let mut out_semi = Vec::new();
                    for sp in inner.split(';') {
                        if let Some(lm) = PLAIN_BIB_LOC_RX.captures(sp) {
                            let nums_part = lm[1].trim();
                            let loc_part = &lm[2];
                            let linked_nums = DIGITS_RX
                                .replace_all(nums_part, |dc: &regex::Captures| {
                                    let ns = &dc[0];
                                    if let Some(lbl) = r.num_lbl_bib.get(ns) {
                                        found_any = true;
                                        format!(r"\hyperref[{lbl}]{{{ns}}}")
                                    } else {
                                        ns.to_string()
                                    }
                                })
                                .into_owned();
                            out_semi.push(format!("{linked_nums}{}", fmt_disp(loc_part)));
                        } else {
                            let linked_nums = DIGITS_RX
                                .replace_all(sp.trim(), |dc: &regex::Captures| {
                                    let ns = &dc[0];
                                    if let Some(lbl) = r.num_lbl_bib.get(ns) {
                                        found_any = true;
                                        format!(r"\hyperref[{lbl}]{{{ns}}}")
                                    } else {
                                        ns.to_string()
                                    }
                                })
                                .into_owned();
                            out_semi.push(linked_nums);
                        }
                    }
                    if found_any {
                        out.push_str(&stash(format!("[{}]", out_semi.join("; ")), &mut links));
                    } else {
                        out.push_str(m.as_str());
                    }
                    last = m.end();
                }
                out.push_str(&cur[last..]);
                cur = out;
            }
        }
    }

    if do_polish {
        cur = polish_gost_prose(&cur, bind_preps);
    }
    cur = escape_latex_breakable(&cur);
    for (idx, val) in links.iter().enumerate() {
        cur = cur.replace(&format!("\x00LNK{idx}\x00"), val);
    }
    cur
}

/// Converts inline Obsidian Markdown (code, LaTeX math, links, footnotes, bold, italic, refs) to XeLaTeX.
pub fn render_inline(
    raw_text: &str,
    refs: Option<&RefRegistry>,
    do_polish: bool,
    auto_link: bool,
    link_urls: bool,
    bind_preps: bool,
) -> String {
    render_inline_opts(
        raw_text,
        refs,
        do_polish,
        auto_link,
        link_urls,
        bind_preps,
        true,
        true,
        false,
    )
}

fn render_inline_opts(
    raw_text: &str,
    refs: Option<&RefRegistry>,
    do_polish: bool,
    auto_link: bool,
    link_urls: bool,
    bind_preps: bool,
    allow_mono: bool,
    allow_emphasis: bool,
    pdf_bookmark_safe: bool,
) -> String {
    let text = if do_polish {
        normalize_quotes_across_inline(raw_text)
    } else {
        raw_text.to_string()
    };

    let mut parts = String::with_capacity(text.len() + 16);
    let mut pos = 0;

    for m in INLINE_TOK_RX.find_iter(&text) {
        if m.start() > pos {
            parts.push_str(&polish_and_link_plain(
                &text[pos..m.start()],
                refs,
                do_polish,
                auto_link,
                link_urls,
                bind_preps,
            ));
        }
        let tok = m.as_str();
        if tok.starts_with("``") && tok.ends_with("``") && tok.len() >= 4 {
            let inner = escape_latex_breakable(tok[2..tok.len() - 2].trim());
            if allow_mono {
                parts.push_str(&format!(r"{{\ttfamily {inner}}}"));
            } else {
                parts.push_str(&inner);
            }
        } else if tok.starts_with('`') && tok.ends_with('`') && tok.len() >= 2 {
            let inner = escape_latex_breakable(&tok[1..tok.len() - 1]);
            if allow_mono {
                parts.push_str(&format!(r"{{\ttfamily {inner}}}"));
            } else {
                parts.push_str(&inner);
            }
        } else if tok.starts_with('$') && tok.ends_with('$') && tok.len() >= 2 {
            let raw_math = &tok[1..tok.len() - 1];
            let tex_math = render_breakable_math(raw_math);
            if pdf_bookmark_safe {
                let pdf_math = math_to_pdf_string(raw_math);
                parts.push_str(&format!(r"\texorpdfstring{{{tex_math}}}{{{pdf_math}}}"));
            } else {
                parts.push_str(&tex_math);
            }
        } else if tok.starts_with("[^") && tok.ends_with(']') {
            let fn_id = &tok[2..tok.len() - 1];
            if let Some(fn_text) = refs.and_then(|r| r.footnotes.get(fn_id)) {
                let body = render_inline_opts(fn_text, refs, do_polish, false, true, false, true, true, false);
                parts.push_str(&format!(r"\footnote{{{body}}}"));
            } else {
                parts.push_str(&escape_latex_text(tok));
            }
        } else if tok.starts_with('[') {
            if let Some(caps) = MD_LINK_FULL_RX.captures(tok) {
                let lbl = render_inline_opts(
                    &caps[1],
                    None,
                    do_polish,
                    false,
                    false,
                    bind_preps,
                    allow_mono,
                    allow_emphasis,
                    pdf_bookmark_safe,
                );
                let raw_url = &caps[2];
                if is_safe_href_url(raw_url) {
                    let url = escape_href_url(raw_url);
                    parts.push_str(&format!(r"\href{{{url}}}{{{lbl}}}"));
                } else {
                    parts.push_str(&lbl);
                }
            } else {
                parts.push_str(&escape_latex_text(tok));
            }
        } else if tok.starts_with("**") && tok.ends_with("**") && tok.len() >= 4 {
            let inner = render_inline_opts(
                &tok[2..tok.len() - 2],
                refs,
                do_polish,
                auto_link,
                link_urls,
                bind_preps,
                allow_mono,
                allow_emphasis,
                pdf_bookmark_safe,
            );
            if allow_emphasis {
                parts.push_str(&format!(r"\textbf{{{inner}}}"));
            } else {
                parts.push_str(&inner);
            }
        } else if tok.starts_with('*') && tok.ends_with('*') && tok.len() >= 2 {
            let inner = render_inline_opts(
                &tok[1..tok.len() - 1],
                refs,
                do_polish,
                auto_link,
                link_urls,
                bind_preps,
                allow_mono,
                allow_emphasis,
                pdf_bookmark_safe,
            );
            if allow_emphasis {
                parts.push_str(&format!(r"\textit{{{inner}}}"));
            } else {
                parts.push_str(&inner);
            }
        } else {
            parts.push_str(&escape_latex_text(tok));
        }
        pos = m.end();
    }

    if pos < text.len() {
        parts.push_str(&polish_and_link_plain(
            &text[pos..],
            refs,
            do_polish,
            auto_link,
            link_urls,
            bind_preps,
        ));
    }
    parts
}

fn render_heading_upper(title: &str, refs: &RefRegistry) -> String {
    let mut uppered = String::with_capacity(title.len());
    let mut pos = 0;
    for m in HEADING_UPPER_TOK_RX.find_iter(title) {
        if m.start() > pos {
            uppered.push_str(&title[pos..m.start()].to_uppercase());
        }
        uppered.push_str(m.as_str());
        pos = m.end();
    }
    if pos < title.len() {
        uppered.push_str(&title[pos..].to_uppercase());
    }
    render_inline_opts(&uppered, Some(refs), true, false, false, true, false, false, true)
}

static LEADING_H_NUM_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^((?:[А-ЯЁA-Z]\.)?\d+(?:\.\d+)*\s+)(.+)$").unwrap());

/// Renders a numbered section/subsection heading (GOST 7.32-2017 p. 6.2.3):
/// sentence case (first letter after leading number capitalized) in uniform Times New Roman bold.
fn render_heading_sentence(title: &str, refs: &RefRegistry) -> String {
    let trimmed = title.trim();
    let normalized = if let Some(caps) = LEADING_H_NUM_RX.captures(trimmed) {
        format!("{}{}", &caps[1], cap_first_outside_code(&caps[2]))
    } else {
        cap_first_outside_code(trimmed)
    };
    render_inline_opts(&normalized, Some(refs), true, false, false, true, false, false, true)
}

static VIS_MATH_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\$[^$\n]+\$").unwrap());
static VIS_LINK_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static VIS_CODE_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"``[^`]+``|`[^`]+`").unwrap());
static VIS_EMPH_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*\*|\*|~~").unwrap());
static VIS_UNIT_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(&format!(r"(\d)\s+({RU_UNITS_ALT})")).unwrap());

/// Approximate rendered glyph width in `pt` at 12 pt table font size
/// (Times New Roman 12 pt for prose, Courier New 12 pt = 7.2 pt/char + safety margin for mono).
fn table_char_width_pt(ch: char, is_mono: bool) -> f64 {
    if is_mono {
        return 7.4;
    }
    match ch {
        ' ' | '\u{00A0}' | '.' | ',' | ':' | ';' | '!' | '\'' | '"' | 'i' | 'l' | 'I' | 'j'
        | 't' | 'f' | 'r' | '(' | ')' | '[' | ']' | '|' | '/' => 3.8,
        'Ж' | 'Ш' | 'Щ' | 'Ю' | 'Ы' | 'Ф' | 'М' | 'Д' | 'W' | 'M' | 'ж' | 'ш' | 'щ' | 'ю'
        | 'ы' | 'ф' | 'м' | 'w' | 'm' | '%' | '@' => 8.0,
        c if c.is_uppercase() => 7.2,
        _ => 6.0,
    }
}

/// Measures a raw Markdown table cell at 12 pt, returning `(total_pt, min_unbreakable_pt, vis_chars)`.
/// Preserves `_` and accurately weights inline `` `code` `` spans in Courier New when `allow_mono` is true.
fn measure_table_cell_pt(raw: &str, allow_mono: bool, is_header: bool) -> (f64, f64, usize) {
    let s1 = VIS_MATH_RX.replace_all(raw, "XXXX");
    let s2 = VIS_LINK_RX.replace_all(&s1, "$1");

    // Tokenize into (char, is_mono) keeping underscores intact and stripping only markdown delimiters
    let mut styled: Vec<(char, bool)> = Vec::with_capacity(s2.len());
    let mut pos = 0usize;
    for m in VIS_CODE_RX.find_iter(&s2) {
        if m.start() > pos {
            let plain = VIS_EMPH_RX.replace_all(&s2[pos..m.start()], "");
            let plain = VIS_UNIT_RX.replace_all(&plain, |c: &regex::Captures| {
                format!("{}{NBSP}{}", &c[1], &c[2])
            });
            for ch in plain.chars() {
                styled.push((ch, false));
            }
        }
        let tok = m.as_str();
        let inner = if tok.starts_with("``") && tok.ends_with("``") && tok.len() >= 4 {
            tok[2..tok.len() - 2].trim()
        } else if tok.len() >= 2 {
            &tok[1..tok.len() - 1]
        } else {
            tok
        };
        for ch in inner.chars() {
            styled.push((ch, allow_mono));
        }
        pos = m.end();
    }
    if pos < s2.len() {
        let plain = VIS_EMPH_RX.replace_all(&s2[pos..], "");
        let plain = VIS_UNIT_RX.replace_all(&plain, |c: &regex::Captures| {
            format!("{}{NBSP}{}", &c[1], &c[2])
        });
        for ch in plain.chars() {
            styled.push((ch, false));
        }
    }

    // Trim leading/trailing regular whitespace
    let start = styled
        .iter()
        .position(|&(c, _)| !(c.is_whitespace() && c != NBSP))
        .unwrap_or(styled.len());
    let end = styled
        .iter()
        .rposition(|&(c, _)| !(c.is_whitespace() && c != NBSP))
        .map(|i| i + 1)
        .unwrap_or(start);
    let trimmed = &styled[start..end];

    let total_pt: f64 = trimmed
        .iter()
        .map(|&(ch, m)| table_char_width_pt(ch, m))
        .sum();
    let vis_chars = trimmed.len();

    // Split into whitespace-delimited tokens (preserving NBSP) to find widest unbreakable unit
    let mut max_tok_pt = 0.0_f64;
    let mut i = 0usize;
    while i < trimmed.len() {
        while i < trimmed.len() && trimmed[i].0.is_whitespace() && trimmed[i].0 != NBSP {
            i += 1;
        }
        let tok_start = i;
        while i < trimmed.len() && !(trimmed[i].0.is_whitespace() && trimmed[i].0 != NBSP) {
            i += 1;
        }
        let tok = &trimmed[tok_start..i];
        if tok.is_empty() {
            continue;
        }

        let tok_len = tok.len();
        let all_digits = tok_len >= LONG_NUM_MIN && tok.iter().all(|&(c, _)| c.is_ascii_digit());
        let has_mono = tok.iter().any(|&(_, m)| m);
        let has_underscore = tok.iter().any(|&(c, _)| c == '_');

        let eff_tok_pt = if tok_len >= LONG_TOKEN_MIN || all_digits {
            // escape_latex_breakable_plain inserts \allowbreak{} between every character
            65.0
        } else if tok_len >= 12 && has_underscore {
            // escape_latex_breakable_plain inserts \allowbreak{} after every `_`
            let mut best_seg = 0.0_f64;
            let mut cur_seg = 0.0_f64;
            for &(ch, m) in tok {
                cur_seg += table_char_width_pt(ch, m);
                if ch == '_' {
                    best_seg = best_seg.max(cur_seg);
                    cur_seg = 0.0;
                }
            }
            best_seg.max(cur_seg).min(115.0)
        } else {
            let full_pt: f64 = tok.iter().map(|&(ch, m)| table_char_width_pt(ch, m)).sum();
            if has_mono {
                // Monospace tokens cannot be hyphenated by TeX; reserve their full width
                full_pt.min(130.0)
            } else if is_header {
                // Avoid awkward overflow/wrapping inside centered column headers
                full_pt.min(108.0)
            } else {
                // Regular prose words can hyphenate if very long
                full_pt.min(82.0)
            }
        };

        if eff_tok_pt > max_tok_pt {
            max_tok_pt = eff_tok_pt;
        }
    }

    (total_pt, max_tok_pt, vis_chars)
}

/// Computes physically accurate fractional column weights summing to `0.999` so `longtable`
/// fills 100% of `\linewidth` while guaranteeing every narrow/monospace column has enough
/// width in `pt` to fit its headers and unbreakable identifiers without colliding into neighbors.
pub(crate) fn compute_table_col_weights(
    hdr_cells: &[String],
    parsed_rows: &[Vec<String>],
    in_landscape: bool,
) -> Vec<f64> {
    let ncols = hdr_cells.len();
    if ncols == 0 {
        return vec![0.999];
    }

    let avail_pt = if in_landscape { 728.0 } else { 467.7 };
    let tabcolsep_pt = if ncols >= 6 { 3.5 } else { 5.0 };
    let pad_pt = 2.0 * tabcolsep_pt + 0.5 * ((ncols + 1) as f64) / (ncols as f64);
    let total_text_pt = (avail_pt - pad_pt * (ncols as f64)).max(40.0 * (ncols as f64));

    let mut min_pts = Vec::with_capacity(ncols);
    let mut pref_pts = Vec::with_capacity(ncols);

    for j in 0..ncols {
        let norm_hdr = normalize_table_header_cell(&hdr_cells[j]);
        let (h_total_pt, h_min_pt, h_chars) = measure_table_cell_pt(&norm_hdr, false, true);
        let h_words = norm_hdr.split_whitespace().count();
        let hdr_pref = if h_words > 1 {
            (h_min_pt + 4.0).max(h_total_pt / 1.8)
        } else {
            h_total_pt + 4.0
        };

        let mut b_totals: Vec<f64> = Vec::with_capacity(parsed_rows.len());
        let mut b_min_pt = 0.0_f64;
        let mut max_chars = h_chars;

        for row in parsed_rows {
            if let Some(cell) = row.get(j) {
                let (c_total, c_min, c_chars) = measure_table_cell_pt(cell, true, false);
                b_totals.push(c_total);
                b_min_pt = b_min_pt.max(c_min);
                max_chars = max_chars.max(c_chars);
            }
        }
        b_totals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let b_p85 = if b_totals.is_empty() {
            0.0
        } else {
            let idx = ((b_totals.len() - 1) as f64 * 0.85) as usize;
            b_totals[idx]
        };

        let floor_pt = if max_chars <= 4 {
            // Compact index columns like "№"
            (h_min_pt + 4.0).max(b_min_pt + 4.0).max(18.0)
        } else {
            (h_min_pt + 4.0).max(b_min_pt + 4.0).max(28.0)
        };
        let pref_pt = floor_pt.max(hdr_pref).max(b_p85 + 6.0);

        min_pts.push(floor_pt);
        pref_pts.push(pref_pt);
    }

    let sum_min: f64 = min_pts.iter().sum();
    let alloc_text_pts: Vec<f64> = if sum_min <= total_text_pt {
        let extra = total_text_pt - sum_min;
        let surplus: Vec<f64> = (0..ncols)
            .map(|j| (pref_pts[j] - min_pts[j]).max(0.0).powf(0.85))
            .collect();
        let sum_surplus: f64 = surplus.iter().sum();
        if sum_surplus > 1e-6 {
            (0..ncols)
                .map(|j| min_pts[j] + extra * (surplus[j] / sum_surplus))
                .collect()
        } else {
            (0..ncols)
                .map(|j| min_pts[j] + extra / (ncols as f64))
                .collect()
        }
    } else {
        // Super-dense table: scale minimum floors proportionally to fit the page width
        let scale = total_text_pt / sum_min.max(1.0);
        min_pts.iter().map(|&m| (m * scale).max(16.0)).collect()
    };

    let mut weights: Vec<f64> = alloc_text_pts.iter().map(|&t| t + pad_pt).collect();
    // Normalize to 0.9990 so 4-decimal rounding never exceeds 1.0000\linewidth
    let w_sum: f64 = weights.iter().sum::<f64>().max(1e-9);
    for w in &mut weights {
        *w = (*w / w_sum) * 0.999;
    }
    weights
}

static NUMBERED_H1_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+(?:\.\d+)*\s+").unwrap());
static BIB_STRIP_1_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[@?[A-Za-z0-9_:-]+\]\s*:?\s*").unwrap());
static BIB_STRIP_2_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+\.\s+").unwrap());
static BIB_STRIP_3_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\{#[A-Za-z0-9_:-]+\}\s*").unwrap());
static BIB_STRIP_4_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\{#[A-Za-z0-9_:-]+\}\s*$").unwrap());

fn render_blocks(
    blocks: &[Block],
    refs: &RefRegistry,
    md_dir: &Path,
    in_landscape: bool,
    bib_emitted: &mut bool,
) -> Result<String> {
    let mut out = String::new();
    let n = blocks.len();
    let mut idx = 0;
    let mut prev_was_bib_heading = false;

    while idx < n {
        let blk = &blocks[idx];
        match blk {
            Block::Toc => {
                out.push_str(
                    "\\clearpage\n\
                     \\gostToc\n\n",
                );
                prev_was_bib_heading = false;
            }

            Block::PageBreak => {
                out.push_str("\\clearpage\n\n");
                prev_was_bib_heading = false;
            }

            Block::FootnoteDef { .. } => {}

            Block::Heading {
                level,
                title,
                label,
                ..
            } => {
                let lbl_cmd = label
                    .as_ref()
                    .map(|l| format!("\\label{{{l}}}"))
                    .unwrap_or_default();
                let next_is_table =
                    idx + 1 < n && matches!(blocks[idx + 1], Block::Table { .. });
                if *level >= 2 && next_is_table {
                    out.push_str("\\gostNeedspace{5.5cm}\n");
                }
                match level {
                    1 => {
                        let is_num = NUMBERED_H1_RX.is_match(title.trim()) && !is_structural_h1(title);
                        prev_was_bib_heading =
                            title.to_uppercase().contains("СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ");
                        if is_num {
                            let body = render_heading_sentence(title, refs);
                            out.push_str(&format!("\\gostHOneNum{{{lbl_cmd}}}{{{body}}}\n\n"));
                        } else {
                            let body = render_heading_upper(title, refs);
                            out.push_str(&format!("\\gostHOneStruct{{{lbl_cmd}}}{{{body}}}\n\n"));
                        }
                    }
                    2 => {
                        let body = render_heading_sentence(title, refs);
                        out.push_str(&format!("\\gostHTwo{{{lbl_cmd}}}{{{body}}}\n\n"));
                        prev_was_bib_heading = false;
                    }
                    3 => {
                        let body = render_heading_sentence(title, refs);
                        out.push_str(&format!("\\gostHThree{{{lbl_cmd}}}{{{body}}}\n\n"));
                        prev_was_bib_heading = false;
                    }
                    _ => {
                        let body = render_heading_sentence(title, refs);
                        out.push_str(&format!("\\gostHFour{{{lbl_cmd}}}{{{body}}}\n\n"));
                        prev_was_bib_heading = false;
                    }
                }
            }

            Block::Para { text, is_where } => {
                let rendered = render_inline(text, Some(refs), true, true, true, false);
                if *is_where {
                    out.push_str(&format!("{{\\noindent {rendered}\\par}}\n\n"));
                } else {
                    let next_is_equation =
                        idx + 1 < n && matches!(blocks[idx + 1], Block::Equation { .. });
                    let next_is_table =
                        idx + 1 < n && matches!(blocks[idx + 1], Block::Table { .. });
                    let keep_next = text.trim_end().ends_with(':')
                        && idx + 1 < n
                        && !matches!(blocks[idx + 1], Block::Toc | Block::PageBreak | Block::Heading { .. });
                    if next_is_equation {
                        // Stay in horizontal mode so \begin{equation} does not emit a phantom blank line
                        if keep_next {
                            out.push_str(&format!("{rendered}\\nopagebreak[4]%\n"));
                        } else {
                            out.push_str(&format!("{rendered}%\n"));
                        }
                    } else if keep_next && next_is_table {
                        // Reserve room for this intro paragraph + table caption/header/first row
                        // instead of emitting \nopagebreak[4] before longtable (which collides with \LT@start).
                        out.push_str(&format!("\\gostNeedspace{{6cm}}\n{rendered}\n\n"));
                    } else if keep_next {
                        out.push_str(&format!("{rendered}\\nopagebreak[4]\n\n"));
                    } else {
                        out.push_str(&format!("{rendered}\n\n"));
                    }
                }
                prev_was_bib_heading = false;
            }

            Block::Where { lines } => {
                for ln in lines {
                    let rendered = render_inline(ln, Some(refs), true, true, true, false);
                    out.push_str(&format!("{{\\noindent {rendered}\\par}}\n\n"));
                }
                prev_was_bib_heading = false;
            }

            Block::List { items } => {
                for item in items {
                    let rendered = render_inline(&item.text, Some(refs), true, true, true, false);
                    let m_esc = escape_latex_text(&item.marker);
                    let keep = if item.text.trim_end().ends_with(':') {
                        "\\nopagebreak[4]"
                    } else {
                        ""
                    };
                    if item.level > 0 {
                        let pad_cm = 1.25 + (item.level as f64) * 0.75;
                        out.push_str(&format!(
                            "{{\\leftskip={pad_cm:.2}cm\\noindent {m_esc}\\hspace{{0.25em}}{rendered}{keep}\\par}}\n\n"
                        ));
                    } else {
                        out.push_str(&format!("{m_esc}\\hspace{{0.25em}}{rendered}{keep}\n\n"));
                    }
                }
                prev_was_bib_heading = false;
            }

            Block::Code {
                text,
                caption,
                num,
                label,
                ..
            } => {
                let clean_text = normalize_code_block_text(text);
                if caption.is_some() || num.is_some() {
                    let l_num = num.as_deref().unwrap_or("1");
                    let clean_cap = caption
                        .as_deref()
                        .map(normalize_caption_text)
                        .filter(|s| !s.is_empty());
                    let full_cap = match clean_cap {
                        Some(c) => format!("Листинг {l_num} – {c}"),
                        None => format!("Листинг {l_num}"),
                    };
                    let cap_tex =
                        render_inline_opts(&full_cap, Some(refs), true, false, false, true, false, false, false);
                    let lbl_anchor = label
                        .as_ref()
                        .map(|l| format!("\\phantomsection\\label{{{l}}}"))
                        .unwrap_or_default();
                    out.push_str(&format!(
                        "\\gostNeedspace{{4\\baselineskip}}\n\
                         \\vspace{{0.45\\baselineskip}}\n\
                         {{\\noindent\\normalsize\\setstretch{{1}}\\hyphenpenalty=10000\\exhyphenpenalty=10000{lbl_anchor} {cap_tex}\\par}}\n\
                         \\nopagebreak[4]\\vspace{{0.15\\baselineskip}}\\nopagebreak[4]%\n"
                    ));
                } else {
                    let prev_keep_next = idx > 0
                        && matches!(&blocks[idx - 1], Block::Para { text, .. } if text.trim_end().ends_with(':'));
                    if prev_keep_next {
                        out.push_str("\\par\\nopagebreak[4]\\vspace{0.35\\baselineskip}\\nopagebreak[4]\n");
                    } else {
                        out.push_str("\\par\\vspace{0.35\\baselineskip}\n");
                    }
                }

                let verb_opts = "fontsize=\\linespread{1}\\fontsize{12pt}{14pt}\\selectfont,tabsize=4,breaklines=true,breakanywhere=true,breaksymbolleft={},breaksymbolright={},listparameters={\\setlength{\\topsep}{0pt}\\setlength{\\partopsep}{0pt}\\setlength{\\parsep}{0pt}\\setlength{\\itemsep}{0pt}\\setlength{\\parskip}{0pt}}";
                if !clean_text.contains(r"\end{Verbatim}") {
                    out.push_str(&format!(
                        "\\begingroup\n\
                         \\setstretch{{1}}%\n\
                         \\setlength{{\\parindent}}{{0pt}}%\n\
                         \\setlength{{\\parskip}}{{0pt}}%\n\
                         \\finalhyphendemerits=0%\n\
                         \\linepenalty=10000%\n\
                         \\begin{{Verbatim}}[{verb_opts}]\n"
                    ));
                    if !clean_text.is_empty() {
                        out.push_str(&clean_text);
                        if !clean_text.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    out.push_str(
                        "\\end{Verbatim}\n\
                         \\endgroup\n\
                         \\vspace{0.3\\baselineskip}\n\n",
                    );
                } else {
                    // Choose a collision-free Verbatim environment name via fvextra/fancyvrb
                    let mut env_idx = 1usize;
                    let env_name = loop {
                        let cand = format!("GostVerb{env_idx}");
                        if !clean_text.contains(&format!(r"\end{{{cand}}}")) {
                            break cand;
                        }
                        env_idx += 1;
                    };
                    out.push_str(&format!(
                        "\\begingroup\n\
                         \\setstretch{{1}}%\n\
                         \\setlength{{\\parindent}}{{0pt}}%\n\
                         \\setlength{{\\parskip}}{{0pt}}%\n\
                         \\finalhyphendemerits=0%\n\
                         \\linepenalty=10000%\n\
                         \\DefineVerbatimEnvironment{{{env_name}}}{{Verbatim}}{{{verb_opts}}}\n\
                         \\begin{{{env_name}}}\n"
                    ));
                    if !clean_text.is_empty() {
                        out.push_str(&clean_text);
                        if !clean_text.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    out.push_str(&format!(
                        "\\end{{{env_name}}}\n\
                         \\endgroup\n\
                         \\vspace{{0.3\\baselineskip}}\n\n"
                    ));
                }
                prev_was_bib_heading = false;
            }

            Block::Equation { .. } => {
                let start_idx = idx;
                while idx + 1 < n && matches!(blocks[idx + 1], Block::Equation { .. }) {
                    idx += 1;
                }
                let prev_was_attached_para = start_idx > 0
                    && matches!(blocks[start_idx - 1], Block::Para { is_where: false, .. });

                let emit_std_eq = |dst: &mut String,
                                   inner: &str,
                                   num: Option<&String>,
                                   label: Option<&String>,
                                   in_hmode: bool| {
                    if !in_hmode {
                        // A preceding \end{equation} / \] leaves TeX in horizontal mode; guard \nointerlineskip
                        // because \prevdepth is only valid in vertical mode.
                        dst.push_str("\\ifvmode\\nointerlineskip\\fi\n");
                    }
                    let lbl_inner = label
                        .map(|l| format!("\\label{{{l}}}\n"))
                        .unwrap_or_default();
                    if let Some(num_str) = num {
                        dst.push_str(&format!(
                            "\\begin{{equation}}\n{inner}\n{lbl_inner}\\tag{{{num_str}}}\n\\end{{equation}}\n"
                        ));
                    } else {
                        dst.push_str(&format!("\\[\n{inner}\n\\]\n"));
                    }
                };

                let eq_count = idx - start_idx + 1;
                for (eq_i, eq_blk) in blocks[start_idx..=idx].iter().enumerate() {
                    if let Block::Equation {
                        expr, num, label, ..
                    } = eq_blk
                    {
                        let in_hmode = eq_i == 0 && prev_was_attached_para;
                        let fi_end = if eq_i + 1 < eq_count { "\\fi%\n" } else { "\\fi\n" };
                        let math_body = prepare_latex_math(expr);
                        let lbl_phantom = label
                            .as_ref()
                            .map(|l| format!("\\phantomsection\\label{{{l}}}"))
                            .unwrap_or_default();

                        if contains_long_number(expr) && !has_alignment_env(&math_body) {
                            // Measure width at XeLaTeX compile time: center if it fits, else wrap via \seqsplit
                            let flow = render_breakable_math(expr);
                            let wrap_box = if let Some(num_str) = num {
                                format!(
                                    "\\par\\vspace{{0.85\\baselineskip}}\n\
                                     {{\\noindent{lbl_phantom}\\begin{{minipage}}[b]{{\\dimexpr\\linewidth-2.4cm\\relax}}\\raggedright {flow}\\end{{minipage}}\\hfill({num_str})\\par}}\n\
                                     \\vspace{{0.85\\baselineskip}}\n"
                                )
                            } else {
                                format!(
                                    "\\par\\vspace{{0.85\\baselineskip}}\n\
                                     {{\\noindent\\raggedright {flow}\\par}}\n\
                                     \\vspace{{0.85\\baselineskip}}\n"
                                )
                            };
                            let mut fit_eq = String::new();
                            emit_std_eq(&mut fit_eq, &math_body, num.as_ref(), label.as_ref(), in_hmode);
                            out.push_str(&format!(
                                "\\sbox{{\\gostEqBox}}{{$\\displaystyle {math_body}$}}%\n\
                                 \\ifdim\\wd\\gostEqBox>\\dimexpr\\linewidth-2.4cm\\relax%\n\
                                 {wrap_box}\
                                 \\else%\n\
                                 {fit_eq}\
                                 {fi_end}"
                            ));
                        } else if !has_top_level_linebreak(&math_body)
                            && !has_alignment_env(&math_body)
                        {
                            if let Some(wrapped) = split_gost_display_equation(&math_body) {
                                // GOST 7.32 p. 6.7.3: auto-wrap overflowing display equations with repeated operator
                                let mut wrapped_eq = String::new();
                                emit_std_eq(
                                    &mut wrapped_eq,
                                    &wrapped,
                                    num.as_ref(),
                                    label.as_ref(),
                                    in_hmode,
                                );
                                let mut single_eq = String::new();
                                emit_std_eq(
                                    &mut single_eq,
                                    &math_body,
                                    num.as_ref(),
                                    label.as_ref(),
                                    in_hmode,
                                );
                                out.push_str(&format!(
                                    "\\sbox{{\\gostEqBox}}{{$\\displaystyle {math_body}$}}%\n\
                                     \\ifdim\\wd\\gostEqBox>\\dimexpr\\linewidth-2.4cm\\relax%\n\
                                     {wrapped_eq}\
                                     \\else%\n\
                                     {single_eq}\
                                     {fi_end}"
                                ));
                            } else {
                                emit_std_eq(
                                    &mut out,
                                    &math_body,
                                    num.as_ref(),
                                    label.as_ref(),
                                    in_hmode,
                                );
                            }
                        } else {
                            let inner = if has_top_level_linebreak(&math_body)
                                && !has_alignment_env(&math_body)
                            {
                                format!("\\begin{{gathered}}\n{math_body}\n\\end{{gathered}}")
                            } else {
                                math_body
                            };
                            emit_std_eq(&mut out, &inner, num.as_ref(), label.as_ref(), in_hmode);
                        }
                    }
                }
                out.push('\n');
                prev_was_bib_heading = false;
            }

            Block::Image {
                target,
                caption,
                width,
                explication,
                num,
                label,
                ..
            } => {
                let img_path = find_obsidian_image(target, md_dir)?;
                let max_w = if in_landscape { 25.2 } else { 16.5 };
                let max_h = if in_landscape { 12.0 } else { 19.0 };
                let req_w = parse_width_cm(width.as_deref());
                let nat_sz = get_image_size_cm(&img_path);

                let img_opt = if let Some(rw) = req_w {
                    let w_cm = rw.min(max_w);
                    if let Some((nw, nh)) = nat_sz {
                        if nw > 0.0 && w_cm * (nh / nw) > max_h {
                            format!("height={max_h:.2}cm,keepaspectratio")
                        } else {
                            format!("width={w_cm:.2}cm,keepaspectratio")
                        }
                    } else {
                        format!("width={w_cm:.2}cm,keepaspectratio")
                    }
                } else if let Some((nw, nh)) = nat_sz {
                    if nw > 0.0 && nh > 0.0 {
                        let scale = (max_w / nw).min(max_h / nh);
                        let w_cm = nw * scale;
                        format!("width={w_cm:.2}cm,keepaspectratio")
                    } else {
                        format!("width={max_w:.2}cm,height={max_h:.2}cm,keepaspectratio")
                    }
                } else {
                    format!("width={max_w:.2}cm,height={max_h:.2}cm,keepaspectratio")
                };

                let fig_num = num.as_deref().unwrap_or("1");
                let clean_cap = normalize_caption_text(caption);
                let cap_text = if clean_cap.is_empty() {
                    format!("Рисунок {fig_num}")
                } else {
                    format!("Рисунок {fig_num} – {clean_cap}")
                };
                let cap_tex =
                    render_inline_opts(&cap_text, Some(refs), true, false, false, true, false, false, false);
                let expl_tex = explication.as_ref().map(|e| {
                    let rendered =
                        render_inline_opts(e.trim(), Some(refs), true, false, false, true, false, false, false);
                    format!("\\vspace{{0.25em}}\n{{\\normalsize\\setstretch{{1}} {rendered}\\par}}\n")
                }).unwrap_or_default();

                let path_str = img_path.to_string_lossy().replace('\\', "/");
                if path_str
                    .chars()
                    .any(|c| matches!(c, '{' | '}' | '%' | '#') || c.is_control())
                {
                    return Err(crate::GostError::LatexExec(format!(
                        "Путь к изображению содержит недопустимые спецсимволы TeX: '{path_str}'"
                    )));
                }
                let lbl_anchor = label
                    .as_ref()
                    .map(|l| format!("\\phantomsection\\label{{{l}}}"))
                    .unwrap_or_default();

                let prev_keep_next = idx > 0
                    && matches!(&blocks[idx - 1], Block::Para { text, .. } if text.trim_end().ends_with(':'));
                let pre_img_space = if prev_keep_next {
                    "\\nopagebreak[4]\\vspace{0.55\\baselineskip}\\nopagebreak[4]"
                } else {
                    "\\par\\vspace{0.55\\baselineskip}"
                };
                out.push_str(&format!(
                    "{pre_img_space}\n\
                     \\noindent\\begin{{minipage}}{{\\linewidth}}\n\
                     \\centering\\setstretch{{1}}{lbl_anchor}\n\
                     \\includegraphics[{img_opt}]{{\\detokenize{{{path_str}}}}}\\par\n\
                     {expl_tex}\
                     \\vspace{{0.35em}}\n\
                     {{\\normalsize\\setstretch{{1}}\\hyphenpenalty=10000\\exhyphenpenalty=10000 {cap_tex}\\par}}\n\
                     \\end{{minipage}}\\par\n\
                     \\vspace{{0.55\\baselineskip}}\n\n"
                ));
                prev_was_bib_heading = false;
            }

            Block::Table {
                header,
                sep,
                rows,
                caption,
                num,
                label,
                ..
            } => {
                let hdr_cells = split_md_row(header);
                let ncols = hdr_cells.len().max(1);
                let aligns = parse_alignments(sep, ncols);
                let mut parsed_rows: Vec<Vec<String>> = Vec::with_capacity(rows.len());
                for r_line in rows {
                    let mut rc = split_md_row(r_line);
                    rc.resize(ncols, String::new());
                    parsed_rows.push(rc);
                }

                let weights = compute_table_col_weights(&hdr_cells, &parsed_rows, in_landscape);
                let tabcolsep_pt = if ncols >= 6 { 3.5 } else { 5.0 };

                // Build exact full-width column specification for longtable
                let mut col_specs = String::from("|");
                for j in 0..ncols {
                    let align_cmd = match aligns[j] {
                        ColAlign::Left => r"\raggedright\arraybackslash",
                        ColAlign::Center => r"\centering\arraybackslash",
                        ColAlign::Right => r"\raggedleft\arraybackslash",
                    };
                    let w = weights[j];
                    col_specs.push_str(&format!(
                        ">{{{align_cmd}}}p{{\\dimexpr {w:.4}\\linewidth - {:.1}pt - {:.2}pt\\relax}}|",
                        2.0 * tabcolsep_pt,
                        0.5 * ((ncols + 1) as f64) / (ncols as f64)
                    ));
                }

                let hdr_row = hdr_cells
                    .iter()
                    .enumerate()
                    .map(|(j, c)| {
                        let norm_hdr = normalize_table_header_cell(c);
                        let rendered = render_inline_opts(
                            &norm_hdr,
                            Some(refs),
                            true,
                            true,
                            true,
                            false,
                            false,
                            false,
                            false,
                        );
                        let left_bar = if j == 0 { "|" } else { "" };
                        let w = weights[j];
                        format!(
                            "\\multicolumn{{1}}{{{left_bar}>{{\\centering\\arraybackslash}}m{{\\dimexpr {w:.4}\\linewidth - {:.1}pt - {:.2}pt\\relax}}|}}{{{rendered}}}",
                            2.0 * tabcolsep_pt,
                            0.5 * ((ncols + 1) as f64) / (ncols as f64)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" & ");

                let lbl_anchor = label
                    .as_ref()
                    .map(|l| format!("\\phantomsection\\label{{{l}}}"))
                    .unwrap_or_default();

                let (pre_table_anchor, first_cap_row, cont_cap_row) = if let Some(cap) = caption {
                    let t_num = num.as_deref().unwrap_or("1");
                    let clean_cap = normalize_caption_text(cap);
                    let full_cap = if clean_cap.is_empty() {
                        format!("Таблица {t_num}")
                    } else {
                        format!("Таблица {t_num} – {clean_cap}")
                    };
                    let cap_tex = render_inline_opts(
                        &full_cap,
                        Some(refs),
                        true,
                        false,
                        false,
                        true,
                        false,
                        false,
                        false,
                    );
                    let cont_tex = render_inline_opts(
                        &format!("Продолжение таблицы {t_num}"),
                        Some(refs),
                        true,
                        false,
                        false,
                        false,
                        false,
                        false,
                        false,
                    );
                    (
                        String::new(),
                        format!(
                            "\\multicolumn{{{ncols}}}{{@{{}}>{{\\raggedright\\arraybackslash}}p{{\\linewidth}}@{{}}}}{{{lbl_anchor}\\normalsize\\setstretch{{1}}\\hyphenpenalty=10000\\exhyphenpenalty=10000 {cap_tex}}}\\\\[5pt]\n\\hline\n"
                        ),
                        format!(
                            "\\multicolumn{{{ncols}}}{{@{{}}>{{\\raggedright\\arraybackslash}}p{{\\linewidth}}@{{}}}}{{\\normalsize\\setstretch{{1}}\\hyphenpenalty=10000\\exhyphenpenalty=10000 {cont_tex}}}\\\\[5pt]\n\\hline\n"
                        ),
                    )
                } else {
                    (lbl_anchor, "\\hline\n".to_string(), "\\hline\n".to_string())
                };

                // Keep \endfoot empty so \LT@foot stays void (prevents longtable from stamping
                // an orphan \hline onto prose before the table starts). Split pages still receive
                // a closed bottom horizontal border via longtable's \LT@@hline (`\\*\n\hline`).
                let last_foot = if parsed_rows.is_empty() {
                    "\\endfoot\n\\endlastfoot\n"
                } else {
                    "\\endfoot\n\\hline\n\\endlastfoot\n"
                };

                out.push_str(&format!(
                    "\\gostNeedspace{{3.5cm}}\n\
                     \\begingroup\n\
                     \\setstretch{{1}}\n\
                     \\fontsize{{12pt}}{{14pt}}\\selectfont\n\
                     \\hyphenpenalty=50\\exhyphenpenalty=50\n\
                     \\setlength{{\\tabcolsep}}{{{tabcolsep_pt:.1}pt}}\n\
                     \\renewcommand{{\\arraystretch}}{{1.2}}\n\
                     \\setlength{{\\LTpre}}{{12pt plus 2pt minus 2pt}}\n\
                     \\setlength{{\\LTpost}}{{12pt plus 2pt minus 2pt}}\n\
                     {pre_table_anchor}\
                     \\begin{{longtable}}{{{col_specs}}}\n\
                     {first_cap_row}\
                     {hdr_row} \\\\\n\
                     \\hline\n\
                     \\endfirsthead\n\
                     {cont_cap_row}\
                     {hdr_row} \\\\\n\
                     \\hline\n\
                     \\endhead\n\
                     {last_foot}"
                ));

                for (r_idx, row) in parsed_rows.iter().enumerate() {
                    if r_idx > 0 {
                        out.push_str("\\hline\n");
                    }
                    let cells_tex: Vec<String> = row
                        .iter()
                        .map(|c| render_inline(c, Some(refs), true, true, true, false))
                        .collect();
                    out.push_str(&cells_tex.join(" & "));
                    if r_idx + 1 < parsed_rows.len() {
                        // `\\*` forbids breaking before the following `\hline`, so any split between
                        // rows breaks inside longtable's `\LT@@hline` (\penalty -51), guaranteeing a
                        // closed bottom rule on the outgoing page (GOST 7.32-2017 p. 6.6.6).
                        out.push_str(" \\\\*\n");
                    } else {
                        out.push_str(" \\\\\n");
                    }
                }

                out.push_str("\\end{longtable}\n\\endgroup\n\n");
                prev_was_bib_heading = false;
            }

            Block::Landscape { blocks: inner } => {
                let inner_tex = render_blocks(inner, refs, md_dir, true, bib_emitted)?;
                out.push_str(&format!(
                    "\\begin{{landscape}}\n{inner_tex}\\end{{landscape}}\n\n"
                ));
                prev_was_bib_heading = false;
            }

            Block::Appendix {
                letter,
                status,
                title,
                label,
                blocks: inner,
                ..
            } => {
                let app_letter = escape_latex_text(&letter.to_uppercase());
                let app_status = escape_latex_text(&status.trim().to_lowercase());
                let app_title = if title.trim().is_empty() {
                    String::new()
                } else {
                    let norm_t = normalize_caption_text(title.trim());
                    render_inline_opts(&norm_t, Some(refs), true, false, false, true, false, false, true)
                };
                let lbl_cmd = label
                    .as_ref()
                    .map(|l| format!("\\label{{{l}}}"))
                    .unwrap_or_default();

                let mut toc_text = format!("ПРИЛОЖЕНИЕ {app_letter}");
                if !app_status.is_empty() {
                    toc_text.push_str(&format!(" ({app_status})"));
                }
                if !app_title.is_empty() {
                    toc_text.push_str(&format!(" {app_title}"));
                }

                let mut vis_lines = vec![format!("\\textbf{{ПРИЛОЖЕНИЕ {app_letter}}}")];
                if !app_status.is_empty() {
                    vis_lines.push(format!("({app_status})"));
                }
                if !app_title.is_empty() {
                    vis_lines.push(format!("\\textbf{{{app_title}}}"));
                }

                out.push_str(&format!(
                    "\\clearpage\n\
                     \\phantomsection{lbl_cmd}\n\
                     \\addcontentsline{{toc}}{{section}}{{{toc_text}}}\n\
                     {{\\centering\\normalsize\\setstretch{{1}}\\hyphenpenalty=10000\\exhyphenpenalty=10000 {}\\par}}\n\
                     \\nopagebreak[4]\\vspace{{0.6\\baselineskip}}\\nopagebreak[4]\n\n",
                    vis_lines.join("\\\\\n")
                ));

                let inner_tex = render_blocks(inner, refs, md_dir, in_landscape, bib_emitted)?;
                out.push_str(&inner_tex);
                out.push('\n');
                prev_was_bib_heading = false;
            }

            Block::Bib { lines, labels } => {
                if !prev_was_bib_heading && !*bib_emitted {
                    out.push_str("\\gostHOneStruct{}{СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ}\n\n");
                    *bib_emitted = true;
                }
                for (b_idx0, ln) in lines.iter().enumerate() {
                    let b_num = b_idx0 + 1;
                    let s1 = BIB_STRIP_1_RX.replace(ln, "");
                    let s2 = BIB_STRIP_2_RX.replace(&s1, "");
                    let s3 = BIB_STRIP_3_RX.replace(&s2, "");
                    let clean = BIB_STRIP_4_RX.replace(&s3, "");
                    let rendered = render_inline(&clean, Some(refs), true, false, true, false);
                    let anchor = labels
                        .get(b_idx0)
                        .map(|l| format!("\\phantomsection\\label{{{l}}}"))
                        .unwrap_or_default();
                    out.push_str(&format!("{anchor}{b_num}.\\hspace{{0.25em}}{rendered}\n\n"));
                }
                prev_was_bib_heading = false;
            }
        }
        idx += 1;
    }

    Ok(out)
}

fn build_titlepage_latex(meta: &Frontmatter) -> String {
    let school = meta
        .school
        .as_deref()
        .or(meta.department.as_deref())
        .unwrap_or("Школа бакалавриата ИРИТ-РтФ")
        .trim();
    let work = meta.work.as_deref().unwrap_or("").trim();
    let title = meta.title.as_deref().unwrap_or("").trim();
    let discipline = meta.discipline.as_deref().unwrap_or("").trim();
    let students = meta.students_list();
    let groups = meta.groups_list(students.len());
    let teacher = meta
        .teacher
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("________________");
    let city = meta
        .city
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Екатеринбург");
    let year = meta.year_string();

    let mut student_lines = Vec::new();
    if !students.is_empty() {
        for (idx, st_name) in students.iter().enumerate() {
            let grp = groups
                .get(idx)
                .or_else(|| groups.last())
                .map(String::as_str)
                .unwrap_or("");
            student_lines.push(format!("Студент: {}", escape_latex_text(st_name)));
            student_lines.push(format!("Группа: {}", escape_latex_text(grp)));
        }
    } else {
        let grp = groups.first().map(String::as_str).unwrap_or("");
        student_lines.push("Студент:".to_string());
        student_lines.push(format!("Группа: {}", escape_latex_text(grp)));
    }
    let student_block = student_lines.join(" \\\\\n");

    let mut center_lines = vec!["ОТЧЕТ".to_string()];
    if !work.is_empty() {
        center_lines.push(escape_latex_text(&cap_first(work)));
    }
    if !title.is_empty() {
        center_lines.push(format!("«{}»", escape_latex_text(&cap_first(title))));
    }
    if !discipline.is_empty() {
        center_lines.push("По дисциплине".to_string());
        center_lines.push(format!("«{}»", escape_latex_text(&cap_first(discipline))));
    }
    let center_block = center_lines.join(" \\\\\n");

    format!(
        "\\begin{{titlepage}}\n\
         \\thispagestyle{{empty}}\n\
         \\setstretch{{1}}\n\
         \\fontsize{{14pt}}{{17pt}}\\selectfont\n\
         \\setlength{{\\parindent}}{{0pt}}\n\
         \\begin{{center}}\n\
         Министерство науки и высшего образования Российской Федерации \\\\\n\
         ФГАОУ ВО «Уральский федеральный университет имени первого Президента России Б.Н. Ельцина» \\\\\n\
         {}\n\
         \\end{{center}}\n\
         \\vspace{{1.8cm}}\n\
         \\begin{{flushright}}\n\
         \\begin{{minipage}}{{8.5cm}}\n\
         \\raggedright\n\
         Оценка работы: \\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_ \\\\\n\
         Преподаватель: {}\n\
         \\end{{minipage}}\n\
         \\end{{flushright}}\n\
         \\vfill\n\
         \\begin{{center}}\n\
         {center_block}\n\
         \\end{{center}}\n\
         \\vfill\n\
         \\begin{{flushleft}}\n\
         {student_block}\n\
         \\end{{flushleft}}\n\
         \\vfill\n\
         \\begin{{center}}\n\
         {{\\fontsize{{12pt}}{{14pt}}\\selectfont {} {}}}\n\
         \\end{{center}}\n\
         \\end{{titlepage}}\n\
         \\setcounter{{page}}{{2}}\n\n",
        escape_latex_text(school),
        escape_latex_text(teacher),
        escape_latex_text(city),
        escape_latex_text(&year),
    )
}

const PREAMBLE_FONTS_TEXT_BY_NAME: &str = r#"\IfFontExistsTF{Times New Roman}{%
  \setmainfont{Times New Roman}%
}{%
  \setmainfont{Liberation Serif}%
}
\IfFontExistsTF{Courier New}{%
  \setmonofont{Courier New}%
}{%
  \setmonofont{Liberation Mono}[Scale=0.86]%
}"#;

const PREAMBLE_FONTS_MATH_BY_NAME: &str = r#"\IfFontExistsTF{texgyretermes-math.otf}{%
  \setmathfont{texgyretermes-math.otf}%
}{%
  \IfFontExistsTF{TeX Gyre Termes Math}{%
    \setmathfont{TeX Gyre Termes Math}%
  }{}%
}"#;

const PREAMBLE_FONTS: &str = r#"\IfFontExistsTF{Times New Roman}{%
  \setmainfont{Times New Roman}%
}{%
  \setmainfont{Liberation Serif}%
}
\IfFontExistsTF{Courier New}{%
  \setmonofont{Courier New}%
}{%
  \setmonofont{Liberation Mono}[Scale=0.86]%
}
\let\cyrillicfont\rmfamily
\let\cyrillicfontsf\rmfamily
\let\cyrillicfonttt\ttfamily
\IfFontExistsTF{texgyretermes-math.otf}{%
  \setmathfont{texgyretermes-math.otf}%
}{%
  \IfFontExistsTF{TeX Gyre Termes Math}{%
    \setmathfont{TeX Gyre Termes Math}%
  }{}%
}"#;

const PREAMBLE_RUSSIAN_HYPHEN: &str = r#"\makeatletter
\AtBeginDocument{%
  \@ifundefined{l@russian}{}{\language=\l@russian\lefthyphenmin=2\righthyphenmin=2}%
}
\makeatother"#;

const PREAMBLE_MATH_OPERATORS: &str = r#"% Russian GOST math operators (compatible with both Obsidian \operatorname{...} and Russian TeX macros)
\DeclareMathOperator{\tg}{tg}
\DeclareMathOperator{\ctg}{ctg}
\DeclareMathOperator{\arctg}{arctg}
\DeclareMathOperator{\arcctg}{arcctg}
\DeclareMathOperator{\sh}{sh}
\DeclareMathOperator{\ch}{ch}
\DeclareMathOperator{\cth}{cth}
\DeclareMathOperator{\arsh}{arsh}
\DeclareMathOperator{\arch}{arch}
\DeclareMathOperator{\arth}{arth}
\DeclareMathOperator{\const}{const}
\DeclareMathOperator{\opt}{opt}
\AtBeginDocument{%
  \def\th{\operatorname{th}}%
  \def\lg{\operatorname{lg}}%
}"#;

const PREAMBLE_GOST_CORE_MACROS: &str = r#"% Reusable measurement box for GOST 7.32 auto-wrapping equations & RSA numbers
\newsavebox{\gostEqBox}

% GOST 7.32 indentation, hyphenation & widow/orphan control
\setlength{\parindent}{1.25cm}
\setlength{\parskip}{0pt}
\hyphenpenalty=50
\exhyphenpenalty=50
\emergencystretch=1.5em
\clubpenalty=10000
\widowpenalty=10000
\displaywidowpenalty=10000
\brokenpenalty=500

% Pagination: Arabic bottom-center, no dots
\pagestyle{fancy}
\fancyhf{}
\renewcommand{\headrulewidth}{0pt}
\renewcommand{\footrulewidth}{0pt}
\fancyfoot[C]{\normalsize\thepage}
\setlength{\footskip}{12mm}

% Footnotes: 5cm left separator, 1.25cm indent, 10pt
\setlength{\footnotemargin}{1.25cm}
\renewcommand{\footnoterule}{\kern-3pt\hrule width 5cm height 0.5pt\kern 2.5pt}
\renewcommand{\footnotesize}{\fontsize{10pt}{12pt}\selectfont}

% Table of contents styling (GOST: centered bold СОДЕРЖАНИЕ, dotted leaders, uniform body size)
\setcounter{tocdepth}{3}
\renewcommand{\cftsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftsubsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftsubsubsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftdotsep}{1.5}
\renewcommand{\cftsecfont}{\normalfont\normalsize}
\renewcommand{\cftsecpagefont}{\normalfont\normalsize}
\renewcommand{\cftsubsecfont}{\normalfont\normalsize}
\renewcommand{\cftsubsecpagefont}{\normalfont\normalsize}
\renewcommand{\cftsubsubsecfont}{\normalfont\normalsize}
\renewcommand{\cftsubsubsecpagefont}{\normalfont\normalsize}
\setlength{\cftbeforesecskip}{3pt}
\setlength{\cftbeforesubsecskip}{2pt}
\setlength{\cftbeforesubsubsecskip}{2pt}
\setlength{\cftsecindent}{0pt}
\setlength{\cftsubsecindent}{1.2em}
\setlength{\cftsubsubsecindent}{2.4em}

\makeatletter
% Exact space guard without leaving stretchable glue / negative penalties on the MVL
% (unlike lowercase \needspace, which poisons later longtable page breaks when \parskip=0pt).
\newcommand{\gostNeedspace}[1]{%
  \par
  \ifdim\pagegoal<\maxdimen
    \begingroup
      \setlength{\dimen@}{#1}%
      \dimen@ii\pagegoal \advance\dimen@ii-\pagetotal
      \ifdim\dimen@ii<\dimen@
        \ifdim\dimen@ii>\z@ \vfil \fi
        \break
      \fi
    \endgroup
  \fi
}
\newcommand{\gostToc}{%
  {\centering\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\textbf{СОДЕРЖАНИЕ}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
  {\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\@starttoc{toc}}%
}
\makeatother

% GOST Headings 1-4 (GOST 7.32-2017 p. 6.2: bold, no hyphenation, no trailing dot)
\newcommand{\gostHOneStruct}[2]{%
  \clearpage
  \phantomsection#1%
  \addcontentsline{toc}{section}{#2}%
  {\centering\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHOneNum}[2]{%
  \clearpage
  \phantomsection#1%
  \addcontentsline{toc}{section}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHTwo}[2]{%
  \gostNeedspace{4\baselineskip}%
  \vspace{0.8\baselineskip}%
  \phantomsection#1%
  \addcontentsline{toc}{subsection}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.4\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHThree}[2]{%
  \gostNeedspace{4\baselineskip}%
  \vspace{0.6\baselineskip}%
  \phantomsection#1%
  \addcontentsline{toc}{subsubsection}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.3\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHFour}[2]{%
  \gostNeedspace{3\baselineskip}%
  \vspace{0.5\baselineskip}%
  \phantomsection#1%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.25\baselineskip}\nopagebreak[4]%
}"#;

const PREAMBLE_SPACING: &str = r#"\onehalfspacing

% Equation spacing (GOST 7.32-2017 p. 6.8.1: at least one free line above and below display formulas)
\setlength{\abovedisplayskip}{1\baselineskip}
\setlength{\belowdisplayskip}{1\baselineskip}
\setlength{\abovedisplayshortskip}{0.75\baselineskip}
\setlength{\belowdisplayshortskip}{0.75\baselineskip}"#;

const PREAMBLE_FAST_PDF: &str = r#"\AtBeginDocument{\special{dvipdfmx:config z 1}}"#;

/// Precompiled `.fmt` flavor:
/// - `NoMath`: skips `amsmath`, `unicode-math`, `icomma`, and `TeX Gyre Termes Math` (~500-600 ms faster/pass).
/// - `Math`: includes full `amsmath` + `unicode-math` + `icomma` + `TeX Gyre Termes Math`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FmtFlavor {
    NoMath,
    Math,
}

impl FmtFlavor {
    pub fn id(self) -> &'static str {
        match self {
            FmtFlavor::NoMath => "nomath",
            FmtFlavor::Math => "math",
        }
    }
}

/// Precompiled XeLaTeX format tiers (tried from fastest to most conservative):
/// - `Fast`: precompiles `expl3`, `xparse`, `geometry[xetex]`, `hyperref[pdfpagelabels=false]`,
///   `bookmark`, `\l@russian`, and all GOST macros (deferring only `fontspec`/`unicode-math` + fonts,
///   since XeTeX forbids `\dump` with native OpenType fonts).
/// - `Safe`: conservative fallback deferring `expl3`/`xparse`/`hyperref`/`bookmark` to runtime.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FmtTier {
    Fast,
    Safe,
}

impl FmtTier {
    pub fn id(self) -> &'static str {
        match self {
            FmtTier::Fast => "fast",
            FmtTier::Safe => "safe",
        }
    }

    pub fn all_in_priority_order() -> [FmtTier; 2] {
        [FmtTier::Fast, FmtTier::Safe]
    }
}

/// Builds a zero-Fontconfig direct-path fontspec block when canonical bundled font files exist
/// in `<runtime>/fonts/direct/`. Returns `None` if files are missing or path contains unsafe TeX chars.
pub fn direct_fonts_latex(direct_dir: &Path, with_math: bool) -> Option<String> {
    let main_reg = direct_dir.join("gost-main-regular.ttf");
    let mono_reg = direct_dir.join("gost-mono-regular.ttf");
    if !main_reg.is_file() || !mono_reg.is_file() {
        return None;
    }
    if with_math && !direct_dir.join("gost-math.otf").is_file() {
        return None;
    }

    let dir_str = direct_dir.to_str()?;
    if dir_str.is_empty()
        || !dir_str.is_ascii()
        || dir_str
            .chars()
            .any(|c| matches!(c, '%' | '{' | '}' | '#' | '~' | '\\' | '"' | ',' | '[' | ']'))
    {
        return None;
    }
    let path_opt = if dir_str.ends_with('/') {
        dir_str.to_string()
    } else {
        format!("{dir_str}/")
    };

    let build_family = |cmd: &str, prefix: &str| -> String {
        let mut opts = vec![format!("Path={path_opt}")];
        if direct_dir.join(format!("{prefix}-bold.ttf")).is_file() {
            opts.push(format!("BoldFont={prefix}-bold.ttf"));
        }
        if direct_dir.join(format!("{prefix}-italic.ttf")).is_file() {
            opts.push(format!("ItalicFont={prefix}-italic.ttf"));
        }
        if direct_dir
            .join(format!("{prefix}-bolditalic.ttf"))
            .is_file()
        {
            opts.push(format!("BoldItalicFont={prefix}-bolditalic.ttf"));
        }
        format!(
            "\\{cmd}{{{prefix}-regular.ttf}}[{}]\n",
            opts.join(",")
        )
    };

    let mut out = String::new();
    out.push_str(&build_family("setmainfont", "gost-main"));
    out.push_str(&build_family("setmonofont", "gost-mono"));
    if with_math {
        out.push_str(&format!(
            "\\setmathfont{{gost-math.otf}}[Path={path_opt}]\n"
        ));
    }
    Some(out)
}

impl FmtTier {
    /// Returns the `xelatex -ini` initialization source ending with `\dump`.
    pub fn ini_source(self, flavor: FmtFlavor) -> String {
        let mut s = String::new();
        s.push_str("\\def\\encodingdefault{OT1}\\normalfont\n");
        // Restore TU encoding at runtime without calling \normalfont (avoids loading Latin Modern before \setmainfont)
        s.push_str("\\everyjob\\expandafter{\\the\\everyjob\\def\\encodingdefault{TU}}\n");
        s.push_str("\\documentclass[a4paper,14pt]{extarticle}\n");
        s.push_str("\\usepackage[xetex,left=30mm,right=15mm,top=20mm,bottom=20mm]{geometry}\n");

        if self == FmtTier::Fast {
            s.push_str("\\usepackage{expl3}\n");
            s.push_str("\\usepackage{xparse}\n");
        }
        if flavor == FmtFlavor::Math {
            s.push_str("\\usepackage{amsmath}\n");
        }

        s.push_str("\\usepackage{seqsplit}\n");
        s.push_str("\\usepackage{setspace}\n");
        s.push_str("\\usepackage{indentfirst}\n");
        s.push_str("\\usepackage{fancyhdr}\n");
        s.push_str("\\usepackage{graphicx}\n");
        s.push_str("\\usepackage{longtable}\n");
        s.push_str("\\usepackage{array}\n");
        s.push_str("\\usepackage{calc}\n");
        s.push_str("\\usepackage{pdflscape}\n");
        s.push_str("\\usepackage{fvextra}\n");
        s.push_str("\\usepackage{needspace}\n");
        s.push_str("\\usepackage{tocloft}\n");
        s.push_str("\\usepackage[bottom,hang]{footmisc}\n");

        if self == FmtTier::Fast {
            s.push_str("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}\n");
            s.push_str("\\IfFileExists{bookmark.sty}{\\usepackage{bookmark}}{}\n");
        }

        s.push('\n');
        s.push_str(PREAMBLE_RUSSIAN_HYPHEN);
        s.push('\n');
        if flavor == FmtFlavor::Math {
            s.push_str(PREAMBLE_MATH_OPERATORS);
            s.push('\n');
        }
        s.push_str(PREAMBLE_GOST_CORE_MACROS);
        s.push('\n');
        s.push_str(PREAMBLE_FAST_PDF);
        s.push('\n');
        s.push_str("\\dump\n");
        s
    }

    /// Returns the lightweight runtime header prepended right before `\begin{document}` when using this `.fmt`.
    /// When `direct_fonts_dir` contains canonical bundled font files, emits zero-Fontconfig direct paths.
    pub fn runtime_header(self, flavor: FmtFlavor, direct_fonts_dir: Option<&Path>) -> String {
        let with_math = flavor == FmtFlavor::Math;
        let mut s = String::new();

        if with_math {
            s.push_str("\\usepackage{unicode-math}\n");
        } else {
            s.push_str("\\usepackage[no-config]{fontspec}\n");
        }

        if let Some(direct) = direct_fonts_dir.and_then(|d| direct_fonts_latex(d, with_math)) {
            s.push_str(&direct);
        } else {
            s.push_str(PREAMBLE_FONTS_TEXT_BY_NAME);
            s.push('\n');
            if with_math {
                s.push_str(PREAMBLE_FONTS_MATH_BY_NAME);
                s.push('\n');
            }
        }

        if with_math {
            s.push_str("\\usepackage{icomma}\n");
        }
        if self == FmtTier::Safe {
            s.push_str("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}\n");
            s.push_str("\\IfFileExists{bookmark.sty}{\\usepackage{bookmark}}{}\n");
        }

        s.push_str(PREAMBLE_SPACING);
        s.push('\n');
        s
    }

    /// Minimal self-contained smoke test verifying Cyrillic, headings, tables, verbatim, hyperref, and (when Math) formulas.
    pub fn smoke_test_tex(self, flavor: FmtFlavor, direct_fonts_dir: Option<&Path>) -> String {
        let math_line = if flavor == FmtFlavor::Math {
            "Кириллица и формула $E = mc^2$ со ссылкой на \\hyperref[gost-smoke-1]{раздел 1}.\n"
        } else {
            "Кириллица и программирование со ссылкой на \\hyperref[gost-smoke-1]{раздел 1}.\n"
        };
        format!(
            "{}\n\
             \\begin{{document}}\n\
             \\gostHOneNum{{\\label{{gost-smoke-1}}}}{{1 Проверка формата}}\n\
             {math_line}\
             \\begin{{longtable}}{{|p{{4cm}}|p{{4cm}}|}}\n\
             \\hline\n\
             Ключ & Значение \\\\\n\
             \\hline\n\
             \\endfirsthead\n\
             \\endfoot\n\
             \\hline\n\
             \\endlastfoot\n\
             a & 1 \\\\\n\
             \\end{{longtable}}\n\
             \\begin{{Verbatim}}[fontsize=\\linespread{{1}}\\fontsize{{12pt}}{{14pt}}\\selectfont]\n\
             echo $HOME\n\
             \\end{{Verbatim}}\n\
             \\end{{document}}\n",
            self.runtime_header(flavor, direct_fonts_dir)
        )
    }
}

/// Extracts `\begin{document}...\end{document}` from a full rendered `.tex` string for `.fmt` execution.
pub fn body_from_full_tex(full_tex: &str) -> Option<&str> {
    let marker = "\n\\begin{document}\n";
    let idx = full_tex.find(marker)?;
    Some(&full_tex[idx + 1..])
}

/// Returns true if the document body contains any LaTeX math (ignoring `\begin{Verbatim}...\end{Verbatim}`
/// and escaped `\$`), so math-free reports can skip loading `unicode-math` and `TeX Gyre Termes Math`.
pub fn tex_has_math(full_tex: &str) -> bool {
    let body = body_from_full_tex(full_tex).unwrap_or(full_tex);
    let mut rest = body;
    while !rest.is_empty() {
        let chunk = if let Some(v_start) = rest.find("\\begin{Verbatim}") {
            let before = &rest[..v_start];
            let after_start = &rest[v_start + "\\begin{Verbatim}".len()..];
            if let Some(v_end) = after_start.find("\\end{Verbatim}") {
                rest = &after_start[v_end + "\\end{Verbatim}".len()..];
            } else {
                rest = "";
            }
            before
        } else {
            let all = rest;
            rest = "";
            all
        };

        if chunk.contains("\\[")
            || chunk.contains("\\(")
            || chunk.contains("\\begin{equation")
            || chunk.contains("\\begin{align")
            || chunk.contains("\\begin{gather")
            || chunk.contains("\\begin{multline")
            || chunk.contains("\\ensuremath{")
        {
            return true;
        }

        let bytes = chunk.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'$' {
                return true;
            }
            i += 1;
        }
    }
    false
}

/// Returns true when a cold build (no cached `.aux`/`.toc`) definitely requires at least 2 LaTeX passes.
pub fn tex_needs_multipass(full_tex: &str) -> bool {
    let body = body_from_full_tex(full_tex).unwrap_or(full_tex);
    body.contains("\\gostToc")
        || body.contains("\\begin{longtable}")
        || body.contains("\\hyperref[")
        || body.contains("\\ref{")
        || body.contains("\\pageref{")
}

/// Inspects LaTeX stdout/log for standard warnings indicating another pass is required.
pub fn log_requests_rerun(log_text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "Rerun to get",
        "Label(s) may have changed",
        "Table widths have changed",
        "Rerun LaTeX",
        "Rerun to make",
        "Please rerun",
        "has changed.\n",
    ];
    MARKERS.iter().any(|m| log_text.contains(m))
}

/// Renders the full standalone XeLaTeX document compliant with GOST 7.32–2017.
pub fn render_document(
    meta: &Frontmatter,
    blocks: &[Block],
    refs: &RefRegistry,
    md_dir: &Path,
    has_tp: bool,
) -> Result<String> {
    let mut bib_emitted = refs.has_bib_heading;
    let body_tex = render_blocks(blocks, refs, md_dir, false, &mut bib_emitted)?;
    let tp_tex = if has_tp {
        build_titlepage_latex(meta)
    } else {
        String::new()
    };

    let preamble = format!(
        "\\documentclass[a4paper,14pt]{{extarticle}}\n\
         \\usepackage[left=30mm,right=15mm,top=20mm,bottom=20mm]{{geometry}}\n\
         \\usepackage{{amsmath}}\n\
         \\usepackage{{unicode-math}}\n\
         \\usepackage{{polyglossia}}\n\
         \\setdefaultlanguage{{russian}}\n\
         \\setotherlanguage{{english}}\n\
         \n\
         {PREAMBLE_FONTS}\n\
         \n\
         \\usepackage{{icomma}}\n\
         \\usepackage{{seqsplit}}\n\
         \\usepackage{{setspace}}\n\
         \\usepackage{{indentfirst}}\n\
         \\usepackage{{fancyhdr}}\n\
         \\usepackage{{graphicx}}\n\
         \\usepackage{{longtable}}\n\
         \\usepackage{{array}}\n\
         \\usepackage{{calc}}\n\
         \\usepackage{{pdflscape}}\n\
         \\usepackage{{fvextra}}\n\
         \\usepackage{{needspace}}\n\
         \\usepackage{{tocloft}}\n\
         \\usepackage[bottom,hang]{{footmisc}}\n\
         \\usepackage[hidelinks,unicode]{{hyperref}}\n\
         \n\
         {PREAMBLE_MATH_OPERATORS}\n\
         \n\
         {PREAMBLE_GOST_CORE_MACROS}\n\
         \n\
         {PREAMBLE_SPACING}\n\
         \n\
         \\begin{{document}}\n"
    );

    Ok(format!("{preamble}\n{tp_tex}{body_tex}\\end{{document}}\n"))
}
