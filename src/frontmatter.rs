use crate::{GostError, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::typography::{group_thousands_int_str, MINUS};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Frontmatter {
    pub preset: Option<serde_yaml::Value>,
    pub school: Option<String>,
    pub department: Option<String>,
    pub work: Option<String>,
    pub title: Option<String>,
    pub discipline: Option<String>,
    pub students: Option<StringOrList>,
    pub student: Option<StringOrList>,
    pub groups: Option<StringOrList>,
    pub group: Option<StringOrList>,
    pub teacher: Option<String>,
    pub city: Option<String>,
    pub year: Option<serde_yaml::Value>,
    pub data: Option<StringOrList>,
    pub toc: Option<bool>,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StringOrList {
    Single(String),
    List(Vec<String>),
}

impl StringOrList {
    pub fn into_vec(self) -> Vec<String> {
        match self {
            StringOrList::Single(s) => vec![s],
            StringOrList::List(v) => v,
        }
    }

    pub fn as_vec(&self) -> Vec<String> {
        match self {
            StringOrList::Single(s) => vec![s.clone()],
            StringOrList::List(v) => v.clone(),
        }
    }
}

impl Frontmatter {
    pub fn has_titlepage(&self) -> bool {
        match &self.preset {
            None => {
                self.title.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || self.work.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || self.students.is_some()
                    || self.student.is_some()
            }
            Some(v) => {
                let s = yaml_value_to_string(v).trim().to_ascii_lowercase();
                !matches!(s.as_str(), "none" | "false" | "0" | "")
            }
        }
    }

    pub fn year_string(&self) -> String {
        self.year
            .as_ref()
            .map(yaml_value_to_string)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "2026".to_string())
    }

    pub fn students_list(&self) -> Vec<String> {
        let raw = self.students.as_ref().or(self.student.as_ref());
        match raw {
            None => Vec::new(),
            Some(StringOrList::List(v)) => v
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            Some(StringOrList::Single(s)) => s
                .split(|c| c == ',' || c == ';')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
        }
    }

    pub fn groups_list(&self, num_students: usize) -> Vec<String> {
        let raw = self.groups.as_ref().or(self.group.as_ref());
        match raw {
            None => Vec::new(),
            Some(StringOrList::List(v)) => v
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            Some(StringOrList::Single(s)) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    Vec::new()
                } else if trimmed.contains(',') || trimmed.contains(';') {
                    trimmed
                        .split(|c| c == ',' || c == ';')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect()
                } else if num_students > 1 && trimmed.split_whitespace().count() > 1 {
                    trimmed.split_whitespace().map(|p| p.to_string()).collect()
                } else {
                    vec![trimmed.to_string()]
                }
            }
        }
    }
}

pub fn yaml_value_to_string(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::Null => String::new(),
        serde_yaml::Value::Bool(b) => b.to_string(),
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::String(s) => s.clone(),
        other => format!("{other:?}"),
    }
}

/// Parses optional YAML frontmatter from Markdown text.
/// Returns `(Frontmatter, body, line_offset)`.
pub fn parse_frontmatter(raw: &str) -> Result<(Frontmatter, String, usize)> {
    let normalized = raw.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split_inclusive('\n').collect();
    if lines.is_empty() || lines[0].trim() != "---" {
        return Ok((Frontmatter::default(), normalized, 0));
    }

    let mut end_idx = None;
    for (idx, line) in lines.iter().enumerate().skip(1) {
        let st = line.trim();
        if st == "---" || st == "..." {
            end_idx = Some(idx);
            break;
        }
    }

    let Some(end) = end_idx else {
        return Ok((Frontmatter::default(), normalized, 0));
    };

    let yaml_str: String = lines[1..end].concat();
    let body: String = lines[end + 1..].concat();

    if yaml_str.trim().is_empty() {
        return Ok((Frontmatter::default(), body, end + 1));
    }

    let meta: Frontmatter =
        serde_yaml::from_str(&yaml_str).map_err(|e| GostError::Yaml(e.to_string()))?;
    Ok((meta, body, end + 1))
}

static INTERP_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\{\{\s*([A-Za-z0-9_.-]+)(?::([^}\s]+))?\s*\}\}").unwrap());

static INLINE_CODE_SPAN_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"``[^\n]+?``|`[^`\n]+`").unwrap());

static MATH_SPAN_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\$\$[\s\S]*?\$\$|\$[^$\n]+\$").unwrap());

static NUM_FULL_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^([+-]?\d+)(?:\.(\d+))?(%)?$").unwrap());

static NUM_SCI_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^([+-]?\d+)(?:\.(\d+))?([eE])([+-]?\d+)$").unwrap());

fn find_code_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut offset = 0usize;
    let mut fence: Option<(char, usize, usize)> = None;
    let mut div_code_start: Option<usize> = None;

    for line in text.split_inclusive('\n') {
        let line_end = offset + line.len();
        let st = line.trim();
        if let Some((fch, flen, start_off)) = fence {
            let run = st.chars().take_while(|&c| c == fch).count();
            if run >= flen && st[run..].trim().is_empty() {
                spans.push((start_off, line_end));
                fence = None;
            }
        } else if let Some(start_off) = div_code_start {
            if st == ":::" {
                spans.push((start_off, line_end));
                div_code_start = None;
            }
        } else if st.starts_with("```") {
            let flen = st.chars().take_while(|&c| c == '`').count();
            fence = Some(('`', flen, offset));
        } else if st.starts_with("~~~") {
            let flen = st.chars().take_while(|&c| c == '~').count();
            fence = Some(('~', flen, offset));
        } else if st.starts_with(":::code") {
            div_code_start = Some(offset);
        } else {
            for m in INLINE_CODE_SPAN_RX.find_iter(line) {
                spans.push((offset + m.start(), offset + m.end()));
            }
        }
        offset = line_end;
    }

    if let Some((_, _, start_off)) = fence {
        spans.push((start_off, text.len()));
    }
    if let Some(start_off) = div_code_start {
        spans.push((start_off, text.len()));
    }
    spans
}

fn resolve_json_key<'a>(data: &'a JsonValue, key_path: &str) -> Option<&'a JsonValue> {
    let mut cur = data;
    for part in key_path.split('.') {
        match cur {
            JsonValue::Object(map) => {
                cur = map.get(part)?;
            }
            JsonValue::Array(arr) => {
                let idx: usize = part.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

fn format_with_spec(val: &JsonValue, fmt_spec: Option<&str>) -> String {
    if let Some(spec) = fmt_spec {
        if let Some(stripped) = spec.strip_suffix('d') {
            if let Some(iv) = val.as_i64() {
                if let Some(width_str) = stripped.strip_prefix('0') {
                    if let Ok(w) = width_str.parse::<usize>() {
                        return format!("{iv:0w$}");
                    }
                }
                return iv.to_string();
            }
            if let Some(uv) = val.as_u64() {
                if let Some(width_str) = stripped.strip_prefix('0') {
                    if let Ok(w) = width_str.parse::<usize>() {
                        return format!("{uv:0w$}");
                    }
                }
                return uv.to_string();
            }
        }
        if let Some(f) = val.as_f64() {
            // Support common Python format specs like ".2f", ".3e", ".2E", ".1%", "d", "04d"
            if let Some(stripped) = spec.strip_suffix('f') {
                if let Some(prec_str) = stripped.strip_prefix('.') {
                    if let Ok(prec) = prec_str.parse::<usize>() {
                        return format!("{f:.prec$}");
                    }
                } else if stripped.is_empty() {
                    return format!("{f:.6}");
                }
            } else if let Some(stripped) = spec.strip_suffix('%') {
                let pct = f * 100.0;
                if let Some(prec_str) = stripped.strip_prefix('.') {
                    if let Ok(prec) = prec_str.parse::<usize>() {
                        return format!("{pct:.prec$}%");
                    }
                }
                return format!("{pct:.2}%");
            } else if let Some(stripped) = spec.strip_suffix('e') {
                if let Some(prec_str) = stripped.strip_prefix('.') {
                    if let Ok(prec) = prec_str.parse::<usize>() {
                        return format!("{f:.prec$e}");
                    }
                } else if stripped.is_empty() {
                    return format!("{f:e}");
                }
            } else if let Some(stripped) = spec.strip_suffix('E') {
                if let Some(prec_str) = stripped.strip_prefix('.') {
                    if let Ok(prec) = prec_str.parse::<usize>() {
                        return format!("{f:.prec$E}");
                    }
                } else if stripped.is_empty() {
                    return format!("{f:E}");
                }
            } else if let Some(stripped) = spec.strip_suffix('d') {
                let iv = f.round() as i64;
                if let Some(width_str) = stripped.strip_prefix('0') {
                    if let Ok(w) = width_str.parse::<usize>() {
                        return format!("{iv:0w$}");
                    }
                }
                return iv.to_string();
            }
        }
    }

    match val {
        JsonValue::Null => String::new(),
        JsonValue::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        JsonValue::Number(n) => n.to_string(),
        JsonValue::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn format_interp_value(val: &JsonValue, fmt_spec: Option<&str>, in_math: bool) -> String {
    let rendered = format_with_spec(val, fmt_spec);
    if let Some(caps) = NUM_FULL_RX.captures(&rendered) {
        let mut int_part = caps[1].to_string();
        let frac_part = caps.get(2).map(|m| m.as_str());
        let has_pct = caps.get(3).is_some();
        if !in_math {
            int_part = group_thousands_int_str(&int_part);
        }
        let mut out = if let Some(frac) = frac_part {
            if in_math {
                format!("{int_part}{{,}}{frac}")
            } else {
                format!("{int_part},{frac}")
            }
        } else {
            int_part
        };
        if !in_math && out.starts_with('-') {
            out = format!("{MINUS}{}", &out[1..]);
        }
        if has_pct {
            if in_math {
                out.push_str(r"\%");
            } else {
                out.push('%');
            }
        }
        return out;
    }
    if let Some(caps) = NUM_SCI_RX.captures(&rendered) {
        let mut int_part = caps[1].to_string();
        let frac_part = caps.get(2).map(|m| m.as_str());
        let exp_ch = &caps[3];
        let mut exp_part = caps[4].to_string();
        if !in_math {
            if int_part.starts_with('-') {
                int_part = format!("{MINUS}{}", &int_part[1..]);
            }
            if exp_part.starts_with('-') {
                exp_part = format!("{MINUS}{}", &exp_part[1..]);
            }
            return if let Some(frac) = frac_part {
                format!("{int_part},{frac}{exp_ch}{exp_part}")
            } else {
                format!("{int_part}{exp_ch}{exp_part}")
            };
        } else {
            return if let Some(frac) = frac_part {
                format!(r"{int_part}{{,}}{frac}\cdot 10^{{{exp_part}}}")
            } else {
                format!(r"{int_part}\cdot 10^{{{exp_part}}}")
            };
        }
    }
    rendered
}

/// Interpolates `{{key}}` and `{{key:.2f}}` placeholders from JSON files declared in `data:`.
/// Returns `(interpolated_text, optional_traceability_message)`.
pub fn interpolate_data(
    text: &str,
    meta: &Frontmatter,
    base_dir: &Path,
) -> Result<(String, Option<String>)> {
    let mut merged = serde_json::Map::new();
    let mut sources = Vec::new();

    if let Some(data_spec) = &meta.data {
        for sp in data_spec.as_vec() {
            let p = PathBuf::from(sp.trim());
            let resolved = if p.is_absolute() {
                p
            } else {
                base_dir.join(&p)
            };
            if !resolved.is_file() {
                return Err(GostError::Data(format!(
                    "Файл данных JSON не найден: {}",
                    resolved.display()
                )));
            }
            let content = fs::read_to_string(&resolved).map_err(|e| GostError::Io {
                path: resolved.clone(),
                source: e,
            })?;
            let loaded: JsonValue = serde_json::from_str(&content).map_err(|e| {
                GostError::Data(format!(
                    "Некорректный JSON в '{}': {e}",
                    resolved.display()
                ))
            })?;
            if let JsonValue::Object(map) = loaded {
                for (k, v) in map {
                    merged.insert(k, v);
                }
            }
            if let Some(name) = resolved.file_name().and_then(|n| n.to_str()) {
                sources.push(name.to_string());
            }
        }
    }

    let code_spans = find_code_spans(text);
    let in_code = |pos: usize| -> bool { code_spans.iter().any(|&(s, e)| pos >= s && pos < e) };

    let Some(first_m) = INTERP_RX.find_iter(text).find(|m| !in_code(m.start())) else {
        return Ok((text.to_string(), None));
    };

    if meta.data.is_none() {
        return Err(GostError::Data(format!(
            "Найдена подстановка '{}', но в YAML frontmatter не указан ключ 'data:'.",
            first_m.as_str()
        )));
    }

    let data_root = JsonValue::Object(merged);
    let math_spans: Vec<(usize, usize)> = MATH_SPAN_RX
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect();

    let in_math = |pos: usize| -> bool {
        math_spans.iter().any(|&(s, e)| pos >= s && pos < e)
    };

    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0usize;

    for caps in INTERP_RX.captures_iter(text) {
        let m = caps.get(0).unwrap();
        if in_code(m.start()) {
            continue;
        }
        out.push_str(&text[last..m.start()]);

        let key = &caps[1];
        let spec = caps.get(2).map(|x| x.as_str());
        let Some(val) = resolve_json_key(&data_root, key) else {
            return Err(GostError::Data(format!(
                "Ключ '{{{{{key}}}}}' не найден в JSON данных ({}).",
                sources.join(", ")
            )));
        };

        count += 1;
        out.push_str(&format_interp_value(val, spec, in_math(m.start())));
        last = m.end();
    }
    out.push_str(&text[last..]);

    let trace = if count > 0 {
        Some(format!(
            "TRACEABILITY: interpolated {count} value(s) from {}",
            sources.join(", ")
        ))
    } else {
        None
    };

    Ok((out, trace))
}
