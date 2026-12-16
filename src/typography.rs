use once_cell::sync::Lazy;
use regex::Regex;

pub const NBSP: char = '\u{00A0}';
pub const MINUS: char = '\u{2212}';
pub const EN_DASH: char = '\u{2013}';
pub const EM_DASH: char = '\u{2014}';
pub const LONG_NUM_MIN: usize = 16;
pub const LONG_TOKEN_MIN: usize = 40;

pub const RU_UNITS_ALT: &str = concat!(
    r"дБ/км|мм/ч|дБм|дБВт|дБи|дБ|МГц|ГГц|кГц|Гц|км|см|мм|мкм|нм|м|",
    r"мрад|рад|мкс|мс|нс|с|мин|ч|сут|кВт|мВт|мкВт|Вт|кВ|мВ|В|мА|мкА|А|",
    r"МОм|кОм|Ом|ТБ|ГБ|МБ|КБ|Б|Гбит/с|Мбит/с|кбит/с|бит/с|",
    r"°С|°C|%|шт\.|экз\.|чел\.|руб\.|мг|кг|г|т|л|мл|Па|кПа|МПа|Н|кН|Дж|кДж|К"
);

/// Groups integers of 5..15 digits with NBSP every 3 digits.
/// Leaves integers of >=16 digits ungrouped (handled as breakable long numbers in LaTeX).
pub fn group_thousands_int_str(raw: &str) -> String {
    let (sign, digits) = if let Some(rest) = raw.strip_prefix('-') {
        ("-", rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        ("+", rest)
    } else {
        ("", raw)
    };

    if digits.len() < 5 || digits.len() >= LONG_NUM_MIN {
        return format!("{sign}{digits}");
    }

    let mut chunks = Vec::new();
    let mut rem = digits;
    while rem.len() > 3 {
        let split = rem.len() - 3;
        chunks.push(&rem[split..]);
        rem = &rem[..split];
    }
    chunks.push(rem);
    chunks.reverse();

    let mut out = String::with_capacity(raw.len() + chunks.len() * 2);
    out.push_str(sign);
    for (idx, chunk) in chunks.iter().enumerate() {
        if idx > 0 {
            out.push(NBSP);
        }
        out.push_str(chunk);
    }
    out
}

/// Replaces `--` (exact double dash, not `---`) with `–` (U+2013) outside protected tokens.
pub fn replace_double_dashes(s: &str) -> String {
    if !s.contains("--") {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if bytes[i] == b'-' {
            let start = i;
            while i < n && bytes[i] == b'-' {
                i += 1;
            }
            let run_len = i - start;
            if run_len == 2 {
                out.push(EN_DASH);
            } else {
                out.push_str(&s[start..i]);
            }
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

static INLINE_PROT_MD_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<!--.*?-->|``[^\n]+?``|`[^`\n]+`|\$[^$\n]+\$|https?://\S+").unwrap());

static TABLE_SEP_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\s*\|?[\s:\-|]+\|[\s:\-|]*$").unwrap());

static SINGLE_LINE_EQ_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\$\$.+?\$\$\s*(?:\{#eq:[^}]+\})?\s*$").unwrap());

/// Silently normalizes `--` to `–` in source Markdown, skipping YAML frontmatter,
/// code blocks, math blocks, inline code/math, URLs, HTML comments, and Markdown table separators.
pub fn normalize_md_double_dashes(raw: &str) -> String {
    if !raw.contains("--") {
        return raw.to_string();
    }
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let mut start_idx = 0;
    if !lines.is_empty() && lines[0].trim() == "---" {
        for (i, ln) in lines.iter().enumerate().skip(1) {
            let st = ln.trim();
            if st == "---" || st == "..." {
                start_idx = i + 1;
                break;
            }
        }
    }

    let mut out = String::with_capacity(raw.len());
    for ln in &lines[..start_idx] {
        out.push_str(ln);
    }

    let mut code_fence: Option<(char, usize)> = None;
    let mut in_div_code = false;
    let mut in_math_blk = false;

    for ln in &lines[start_idx..] {
        let st = ln.trim();
        if let Some((fch, flen)) = code_fence {
            out.push_str(ln);
            let run = st.chars().take_while(|&c| c == fch).count();
            if run >= flen && st[run..].trim().is_empty() {
                code_fence = None;
            }
            continue;
        }
        if in_div_code {
            out.push_str(ln);
            if st == ":::" {
                in_div_code = false;
            }
            continue;
        }
        if st.starts_with("```") {
            let flen = st.chars().take_while(|&c| c == '`').count();
            code_fence = Some(('`', flen));
            out.push_str(ln);
            continue;
        }
        if st.starts_with("~~~") {
            let flen = st.chars().take_while(|&c| c == '~').count();
            code_fence = Some(('~', flen));
            out.push_str(ln);
            continue;
        }
        if st.starts_with(":::code") {
            in_div_code = true;
            out.push_str(ln);
            continue;
        }
        if st.starts_with("$$") {
            if !SINGLE_LINE_EQ_RX.is_match(st) {
                in_math_blk = !in_math_blk;
            }
            out.push_str(ln);
            continue;
        }
        if in_math_blk {
            out.push_str(ln);
            continue;
        }
        if TABLE_SEP_RX.is_match(st) && st.contains('-') {
            out.push_str(ln);
            continue;
        }
        if !ln.contains("--") {
            out.push_str(ln);
            continue;
        }

        let mut last = 0;
        for m in INLINE_PROT_MD_RX.find_iter(ln) {
            out.push_str(&replace_double_dashes(&ln[last..m.start()]));
            out.push_str(m.as_str());
            last = m.end();
        }
        out.push_str(&replace_double_dashes(&ln[last..]));
    }

    out
}

static URL_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)https?://\S+").unwrap());

static PROTECT_PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    vec![
        // IPv4 addresses
        Regex::new(r"\b\d{1,3}(?:\.\d{1,3}){3}\b").unwrap(),
        // Dates DD.MM.YYYY
        Regex::new(r"\b\d{2}\.\d{2}\.\d{4}\b").unwrap(),
        // Standards: ГОСТ, ИСО, МЭК, IEEE, СП, СНиП, МСЭ, ITU
        Regex::new(r"(?i)\b(?:ГОСТ(?:\s+Р)?|ИСО|МЭК|IEEE|СП|СНиП|МСЭ(?:-R|-T)?|ITU(?:-R|-T)?)\s+[А-ЯЁA-Z0-9.\u{2013}\-]+").unwrap(),
        // Software/protocol versions
        Regex::new(r"(?i)\b(?:Python|HTTP/|USB|TLS|SSL|MATLAB|Windows|Linux|DRRL|Wi-Fi|Bluetooth|LTE|NR|Flask|Debian|Ubuntu|v)\s*\d+\.\d+(?:\.\d+)*\b").unwrap(),
        // Filenames like app.py, calc_results.json
        Regex::new(r"\b[A-Za-zА-Яа-яЁё0-9_-]+\.[A-Za-z][A-Za-z0-9]{0,4}\b").unwrap(),
        // Multi-part semver 1.2.3
        Regex::new(r"\bv?\d+\.\d+\.\d+(?:\.\d+)*\b").unwrap(),
        // References like п. 1.5, ф. 16.2–16.8, табл. 1.10
        Regex::new(r"(?i)(?:п\.|пп\.|рис\.|рисун(?:ок|к[а-яё]*)|табл\.|таблиц[а-яё]*|прил\.|ф\.|форм\.|раздел[а-яё]*|подраздел[а-яё]*)\s*\d+\.\d+(?:\.\d+)*(?:\s*[–\-—]\s*\d+\.\d+(?:\.\d+)*)*").unwrap(),
        // Parenthesized composite numbers (1.4), (А.1)
        Regex::new(r"\([А-ЯЁA-Z0-9]+\.\d+(?:\.\d+)*\)").unwrap(),
    ]
});

static LEADING_SEC_NUM_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(\s*\d+(?:\.\d+)+\.?)([ \t\u{00A0}]+)(.+)$").unwrap());

static UNIT_PREFIX_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(&format!(r"^(?:{RU_UNITS_ALT})")).unwrap());

static QUOTES_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new("[\"\u{201C}\u{201E}]([^\"\u{201C}\u{201D}\u{201E}]+)[\"\u{201D}]").unwrap());

static EQ_SPACE_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"([=≈])[ \t]+").unwrap());

static UNIT_SPACE_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(r"([\d\)])[ \t]+({RU_UNITS_ALT})")).unwrap()
});

static HANGING_PREP_WORDS: &[&str] = &[
    "в", "и", "к", "о", "с", "у", "а", "на", "по", "из", "от", "до", "за",
    "не", "ни", "но", "во", "со", "ко", "об", "для", "при", "под", "над", "без", "или",
];

fn stash_leading_section_number(s: &str, prot: &mut Vec<String>) -> String {
    let Some(caps) = LEADING_SEC_NUM_RX.captures(s) else {
        return s.to_string();
    };
    let rest = &caps[3];
    // Do not protect if followed by a measurement unit (e.g. "12.5 дБ", "3.3 В", "2.4 ГГц")
    if let Some(um) = UNIT_PREFIX_RX.find(rest) {
        let after_unit = &rest[um.end()..];
        let next_is_word = after_unit
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric());
        if !next_is_word {
            return s.to_string();
        }
    }
    let starts_title = rest
        .chars()
        .next()
        .is_some_and(|c| c.is_uppercase() || matches!(c, '«' | '"' | '\u{201C}' | '\u{201E}'));
    if !starts_title {
        return s.to_string();
    }
    let num_m = caps.get(1).unwrap();
    let idx = prot.len();
    prot.push(num_m.as_str().to_string());
    format!("\x00PROT{idx}\x00{}", &s[num_m.end()..])
}

fn replace_decimal_dots(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < n {
        if chars[i] == '.'
            && i > 0
            && i + 1 < n
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit()
        {
            // Ensure not part of a longer dotted numeric chain like 1.2.3
            // (but DO convert decimal numbers at the end of a sentence like "12.5.")
            let prev_is_dot = {
                let mut j = i;
                while j > 0 && chars[j - 1].is_ascii_digit() {
                    j -= 1;
                }
                j > 0 && chars[j - 1] == '.'
            };
            let next_is_dot = {
                let mut j = i + 1;
                while j < n && chars[j].is_ascii_digit() {
                    j += 1;
                }
                j + 1 < n && chars[j] == '.' && chars[j + 1].is_ascii_digit()
            };
            if !prev_is_dot && !next_is_dot {
                out.push(',');
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn replace_unary_minus(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len() + 8);
    for i in 0..n {
        if chars[i] == '-' && i + 1 < n && chars[i + 1].is_ascii_digit() {
            let prev_alnum = i > 0 && chars[i - 1].is_alphanumeric();
            if !prev_alnum {
                out.push(MINUS);
                continue;
            }
        }
        out.push(chars[i]);
    }
    out
}

fn group_large_numbers_in_prose(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < n {
        if chars[i].is_ascii_digit() {
            // Note: unary negative numbers have already been converted from ASCII '-' to MINUS (U+2212),
            // so any remaining ASCII '-' before a digit belongs to an identifier/code (e.g. CVE-2026-63030, РИ-341003).
            let prev_is_sep = i > 0
                && (matches!(chars[i - 1], ',' | '.' | '_' | '-' | '/' | ':')
                    || chars[i - 1].is_alphabetic());
            let start = i;
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            let next_is_ident = i < n
                && (chars[i].is_alphabetic()
                    || chars[i] == '_'
                    || (chars[i] == '-' && i + 1 < n && chars[i + 1].is_alphanumeric()));
            let run: String = chars[start..i].iter().collect();
            if !prev_is_sep
                && !next_is_ident
                && run.len() >= 5
                && run.len() < LONG_NUM_MIN
            {
                out.push_str(&group_thousands_int_str(&run));
            } else {
                out.push_str(&run);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn bind_units_nbsp(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut last = 0;
    for caps in UNIT_SPACE_RX.captures_iter(s) {
        let m = caps.get(0).unwrap();
        let after = &s[m.end()..];
        let next_is_word = after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric());
        if next_is_word {
            continue;
        }
        out.push_str(&s[last..m.start()]);
        out.push_str(&caps[1]);
        out.push(NBSP);
        out.push_str(&caps[2]);
        last = m.end();
    }
    out.push_str(&s[last..]);
    out
}

fn bind_hanging_prepositions(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < n {
        if chars[i].is_alphabetic() {
            let prev_word = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
            let start = i;
            while i < n && chars[i].is_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push_str(&word);
            if !prev_word && i < n && chars[i] == ' ' {
                let low = word.to_lowercase();
                if HANGING_PREP_WORDS.contains(&low.as_str()) {
                    // Skip all spaces and bind with NBSP if followed by non-whitespace
                    let mut j = i;
                    while j < n && chars[j] == ' ' {
                        j += 1;
                    }
                    if j < n && !chars[j].is_whitespace() {
                        out.push(NBSP);
                        i = j;
                    }
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Applies automatic GOST typography normalization to plain prose text (outside code & math):
/// - `—` and `--` -> `–`
/// - `"..."` -> `«...»`
/// - decimal `.` -> `,` (preserving dates, URLs, filenames, versions, standards, section refs)
/// - `-68` -> `−68`
/// - 5..15-digit numbers grouped with NBSP
/// - NBSP after `=`/`≈` and before Russian units / `%`
/// - optional NBSP after short hanging prepositions (used in headings & captions)
pub fn polish_gost_prose(text: &str, bind_preps: bool) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut protected: Vec<String> = Vec::new();
    let stash = |s: &str, rx: &Regex, prot: &mut Vec<String>| -> String {
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for m in rx.find_iter(s) {
            out.push_str(&s[last..m.start()]);
            let idx = prot.len();
            prot.push(m.as_str().to_string());
            out.push_str(&format!("\x00PROT{idx}\x00"));
            last = m.end();
        }
        out.push_str(&s[last..]);
        out
    };

    // 0. Protect URLs first
    let mut cur = stash(text, &URL_RX, &mut protected);

    // 1. Em-dash and double-dash -> en-dash
    cur = cur.replace(EM_DASH, &EN_DASH.to_string());
    cur = replace_double_dashes(&cur);

    // Protect leading section numbers (e.g. "1.2 Введение") without breaking measurements ("12.5 дБ")
    cur = stash_leading_section_number(&cur, &mut protected);

    // Protect dates, IPs, standards, versions, filenames, section refs
    for pat in PROTECT_PATTERNS.iter() {
        cur = stash(&cur, pat, &mut protected);
    }

    // 2. Straight/English quotes -> Russian guillemets «...»
    cur = QUOTES_RX.replace_all(&cur, "«$1»").into_owned();

    // 3. Decimal point -> comma
    cur = replace_decimal_dots(&cur);

    // 4. Unary minus before digit -> Unicode minus U+2212
    cur = replace_unary_minus(&cur);

    // 5. Group >=5-digit numbers with NBSP
    cur = group_large_numbers_in_prose(&cur);

    // 6. NBSP after = and ≈
    cur = EQ_SPACE_RX
        .replace_all(&cur, |caps: &regex::Captures| format!("{}{NBSP}", &caps[1]))
        .into_owned();

    // 7. NBSP before Russian units and %
    cur = bind_units_nbsp(&cur);

    // 8. Hanging prepositions in headings/captions
    if bind_preps {
        cur = bind_hanging_prepositions(&cur);
    }

    // Restore protected tokens (in reverse order so nested placeholders resolve cleanly)
    for idx in (0..protected.len()).rev() {
        let key = format!("\x00PROT{idx}\x00");
        cur = cur.replace(&key, &protected[idx]);
    }
    cur
}

/// Normalizes paired quotes across inline spans (even when math or code sits inside quotes).
pub fn normalize_quotes_across_inline(text: &str) -> String {
    if !text.contains('"')
        && !text.contains('\u{201C}')
        && !text.contains('\u{201D}')
        && !text.contains('\u{201E}')
    {
        return text.to_string();
    }
    static MASK_RX: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"``[^\n]+?``|`[^`\n]+`|\$[^$\n]+\$|\[[^\]]+\]\((?:[^()\s]|\([^()\s]*\))+\)|https?://\S+",
        )
        .unwrap()
    });
    let mut masked = Vec::new();
    let mut tmp = String::with_capacity(text.len());
    let mut last = 0;
    for m in MASK_RX.find_iter(text) {
        tmp.push_str(&text[last..m.start()]);
        let idx = masked.len();
        masked.push(m.as_str().to_string());
        tmp.push_str(&format!("\x00INL{idx}\x00"));
        last = m.end();
    }
    tmp.push_str(&text[last..]);

    tmp = QUOTES_RX.replace_all(&tmp, "«$1»").into_owned();
    for (idx, val) in masked.iter().enumerate() {
        tmp = tmp.replace(&format!("\x00INL{idx}\x00"), val);
    }
    tmp
}
