use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use walkdir::{DirEntry, WalkDir};

static VAULT_FILE_INDEX: Lazy<Mutex<HashMap<PathBuf, HashMap<OsString, PathBuf>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn is_skipped_vault_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    matches!(
        entry.file_name().to_str(),
        Some(".git" | ".obsidian" | ".trash" | "node_modules" | "target" | "dist" | ".venv" | "__pycache__")
    )
}

fn lookup_in_vault_cached(root: &Path, fname: &std::ffi::OsStr) -> Option<PathBuf> {
    let mut cache = VAULT_FILE_INDEX.lock().unwrap_or_else(|e| e.into_inner());
    let index = cache.entry(root.to_path_buf()).or_insert_with(|| {
        let mut map = HashMap::new();
        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_skipped_vault_dir(e))
            .filter_map(|e| e.ok())
        {
            if entry.file_type().is_file() {
                map.entry(entry.file_name().to_os_string())
                    .or_insert_with(|| entry.into_path());
            }
        }
        map
    });
    index
        .get(fname)
        .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
}

use crate::{GostError, Result};

#[derive(Debug, Clone)]
pub struct ListItem {
    pub marker: String,
    pub text: String,
    pub level: usize,
}

#[derive(Debug, Clone)]
pub enum Block {
    Toc,
    PageBreak,
    FootnoteDef {
        id: String,
        text: String,
    },
    Heading {
        level: u8,
        title: String,
        id: Option<String>,
        label: Option<String>,
    },
    Para {
        text: String,
        is_where: bool,
    },
    Where {
        lines: Vec<String>,
    },
    List {
        items: Vec<ListItem>,
    },
    Code {
        lang: String,
        text: String,
        caption: Option<String>,
        id: Option<String>,
        num: Option<String>,
        label: Option<String>,
    },
    Equation {
        expr: String,
        id: Option<String>,
        num: Option<String>,
        label: Option<String>,
    },
    Image {
        target: String,
        caption: String,
        width: Option<String>,
        explication: Option<String>,
        id: Option<String>,
        num: Option<String>,
        label: Option<String>,
    },
    Table {
        header: String,
        sep: String,
        rows: Vec<String>,
        caption: Option<String>,
        id: Option<String>,
        num: Option<String>,
        label: Option<String>,
    },
    Landscape {
        blocks: Vec<Block>,
    },
    Appendix {
        letter: String,
        status: String,
        title: String,
        id: Option<String>,
        label: Option<String>,
        blocks: Vec<Block>,
    },
    Bib {
        lines: Vec<String>,
        labels: Vec<String>,
    },
}

static FN_DEF_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\[\^([A-Za-z0-9_-]+)\]:\s*(.+)$").unwrap());
static FENCE_OPEN_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(`{3,}|~{3,})([A-Za-z0-9_+-]*)(?:\s*\{([^}]*)\})?\s*$").unwrap());
static DIV_OPEN_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^:::([A-Za-z0-9_-]+)(.*)$").unwrap());
static APP_ID_END_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\s*\{#app:([A-Za-z0-9_:-]+)\}\s*$").unwrap());
static APP_ARG_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([А-ЯЁа-яёA-Za-z0-9]+)(?:\s+\(([^)]+)\))?(?:\s+(.*))?$").unwrap()
});
static EQ_SINGLE_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\$\$(.+?)\$\$\s*(?:\{#eq:([A-Za-z0-9_:-]+)\})?\s*$").unwrap());
static EQ_MULTI_END_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(.*?)\$\$\s*(?:\{#eq:([A-Za-z0-9_:-]+)\})?\s*$").unwrap());
static HEADING_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(#{1,4})\s+(.+?)(?:\s*\{#([A-Za-z0-9_:-]+)\})?\s*$").unwrap());
static WIKI_IMG_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^!\[\[([^\]]+)\]\](?:\s*\{([^}]*)\})?\s*$").unwrap());
static MD_IMG_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^!\[([^\]]*)\]\(((?:[^()\n]|\([^()\n]*\))+)\)(?:\s*\{([^}]*)\})?\s*$").unwrap()
});
static WIDTH_ONLY_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\d+(?:\.\d+)?(?:cm|mm|px|pt|in)?$").unwrap());
static FIG_ID_ATTR_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"#fig:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap());
static FIG_ID_END_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\s*\{#fig:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)\}\s*$").unwrap());
static WIDTH_ATTR_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"width\s*=\s*([^\s}]+)").unwrap());
static EXPL_ATTR_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?:explication|legend)\s*=\s*"([^"]+)""#).unwrap());
static TCAP_PLAIN_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:Таблица\s+[А-ЯЁA-Z0-9.]+\s*[—–\-]\s*)(.+?)(?:\s*\{#tbl:([A-Za-z0-9_:-]+)\})?\s*$")
        .unwrap()
});
static TCAP_COLON_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^:\s+(.+?)(?:\s*\{#tbl:([A-Za-z0-9_:-]+)\})?\s*$").unwrap());
static LCAP_PLAIN_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:Листинг\s+[А-ЯЁA-Z0-9.]+\s*[—–\-]\s*)(.+?)(?:\s*\{#lst:([A-Za-z0-9_:-]+)\})?\s*$")
        .unwrap()
});
static LCAP_COLON_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^:\s+(.+?)\s*\{#lst:([A-Za-z0-9_:-]+)\}\s*$").unwrap());
static LST_ID_ATTR_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"#lst:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)").unwrap());
static LST_CAP_ATTR_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"caption\s*=\s*"([^"]+)""#).unwrap());
static TBL_SEP_LINE_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\|?[\s:|\-]+\|[\s:|\-]*$").unwrap());
static LIST_ITEM_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:([-*+–])\s+|(\d+[.)]|[а-яёa-z]\))\s+)(.+)$").unwrap()
});
static NOTE_PARA_RX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^Примечание\s*(?:[:\-–—]|\s+[-–—])\s*(.+)$").unwrap()
});

fn parse_code_attrs(attrs: &str) -> (Option<String>, Option<String>) {
    let lst_id = LST_ID_ATTR_RX.captures(attrs).map(|c| c[1].to_string());
    let cap = LST_CAP_ATTR_RX
        .captures(attrs)
        .map(|c| c[1].trim().trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty());
    (lst_id, cap)
}

fn split_code_div_arg(arg: &str) -> (String, Option<String>, Option<String>) {
    let trimmed = arg.trim();
    if let (Some(open), Some(close)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if open < close {
            let lang = trimmed[..open].trim().to_string();
            let (id, cap) = parse_code_attrs(&trimmed[open + 1..close]);
            return (lang, id, cap);
        }
    }
    (trimmed.to_string(), None, None)
}

fn is_table_sep_line(s: &str) -> bool {
    s.contains('-') && TBL_SEP_LINE_RX.is_match(s)
}

fn expand_tabs(line: &str, tab_size: usize) -> String {
    if !line.contains('\t') {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut col = 0;
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = tab_size - (col % tab_size);
            for _ in 0..spaces {
                out.push(' ');
            }
            col += spaces;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

fn trim_md_line(line: &str) -> &str {
    line.trim()
        .trim_matches(|c| matches!(c, '\u{FEFF}' | '\u{200B}' | '\u{2060}'))
        .trim()
}

/// Parses Obsidian / GOST-MD body text into structured blocks.
pub fn parse_blocks(body: &str) -> Vec<Block> {
    let lines: Vec<&str> = body.lines().collect();
    let n = lines.len();
    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0;

    while i < n {
        let ln = lines[i];
        let mut st = trim_md_line(ln);

        if st.is_empty() {
            i += 1;
            continue;
        }

        // Footnote definition: [^id]: text
        if let Some(caps) = FN_DEF_RX.captures(st) {
            blocks.push(Block::FootnoteDef {
                id: caps[1].to_string(),
                text: caps[2].trim().to_string(),
            });
            i += 1;
            continue;
        }

        // Explicit TOC directive
        if matches!(st, "[[TOC]]" | "<!-- TOC -->" | "<!--TOC-->") {
            blocks.push(Block::Toc);
            i += 1;
            continue;
        }

        // Explicit pagebreak directive
        if matches!(
            st,
            "[[PAGEBREAK]]" | "<!-- PAGEBREAK -->" | "<!--PAGEBREAK-->"
        ) {
            blocks.push(Block::PageBreak);
            i += 1;
            continue;
        }

        // Optional listing caption directly before code block: `Листинг N – ...` or `: Caption {#lst:id}`
        let mut pending_lst_caption: Option<String> = None;
        let mut pending_lst_id: Option<String> = None;
        if let Some(lc) = LCAP_PLAIN_RX.captures(st).or_else(|| LCAP_COLON_RX.captures(st)) {
            let mut j = i + 1;
            while j < n && trim_md_line(lines[j]).is_empty() {
                j += 1;
            }
            if j < n {
                let next_st = trim_md_line(lines[j]);
                let is_next_code = FENCE_OPEN_RX.is_match(next_st)
                    || DIV_OPEN_RX
                        .captures(next_st)
                        .is_some_and(|c| c[1].eq_ignore_ascii_case("code"));
                if is_next_code {
                    pending_lst_caption = Some(lc[1].trim().trim_end_matches('.').to_string());
                    pending_lst_id = lc.get(2).map(|m| m.as_str().to_string());
                    i = j;
                    st = trim_md_line(lines[i]);
                }
            }
        }

        // Fenced code blocks ```lang ... ``` or ~~~lang ... ~~~ (supports 3+ fence chars)
        if let Some(caps) = FENCE_OPEN_RX.captures(st) {
            let fence_str = &caps[1];
            let fence_char = fence_str.chars().next().unwrap_or('`');
            let fence_len = fence_str.len();
            let lang = caps[2].to_string();
            let (attr_id, attr_cap) = caps
                .get(3)
                .map(|m| parse_code_attrs(m.as_str()))
                .unwrap_or((None, None));
            i += 1;
            let mut code_lines = Vec::new();
            while i < n {
                let cur_st = lines[i].trim();
                let run = cur_st.chars().take_while(|&c| c == fence_char).count();
                if run >= fence_len && cur_st[run..].trim().is_empty() {
                    i += 1; // skip closing fence
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::Code {
                lang,
                text: code_lines.join("\n"),
                caption: pending_lst_caption.or(attr_cap),
                id: pending_lst_id.or(attr_id),
                num: None,
                label: None,
            });
            continue;
        }

        // Containers :::kind ... :::
        if let Some(caps) = DIV_OPEN_RX.captures(st) {
            let kind = caps[1].to_ascii_lowercase();
            let arg = caps[2].trim().to_string();
            i += 1;
            let mut inner_lines = Vec::new();
            let mut depth = 1usize;
            while i < n {
                let cur_st = lines[i].trim();
                if DIV_OPEN_RX.is_match(cur_st) {
                    depth += 1;
                } else if cur_st == ":::" {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                inner_lines.push(lines[i]);
                i += 1;
            }
            let inner_text = inner_lines.join("\n");
            match kind.as_str() {
                "code" => {
                    let (code_lang, attr_id, attr_cap) = split_code_div_arg(&arg);
                    blocks.push(Block::Code {
                        lang: code_lang,
                        text: inner_text,
                        caption: pending_lst_caption.or(attr_cap),
                        id: pending_lst_id.or(attr_id),
                        num: None,
                        label: None,
                    });
                }
                "where" => blocks.push(Block::Where {
                    lines: inner_lines
                        .into_iter()
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect(),
                }),
                "landscape" => blocks.push(Block::Landscape {
                    blocks: parse_blocks(&inner_text),
                }),
                "appendix" => {
                    let mut clean_arg = arg.clone();
                    let id = if let Some(idc) = APP_ID_END_RX.captures(&arg) {
                        let start = idc.get(0).unwrap().start();
                        clean_arg = arg[..start].trim().to_string();
                        Some(idc[1].to_string())
                    } else {
                        None
                    };
                    let (letter, status, title) = if let Some(mc) = APP_ARG_RX.captures(&clean_arg) {
                        (
                            mc[1].to_uppercase(),
                            mc.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_default(),
                            mc.get(3).map(|m| m.as_str().trim().to_string()).unwrap_or_default(),
                        )
                    } else {
                        ("А".to_string(), String::new(), clean_arg)
                    };
                    blocks.push(Block::Appendix {
                        letter,
                        status,
                        title,
                        id,
                        label: None,
                        blocks: parse_blocks(&inner_text),
                    });
                }
                "bib" => blocks.push(Block::Bib {
                    lines: inner_lines
                        .into_iter()
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect(),
                    labels: Vec::new(),
                }),
                _ => {
                    blocks.extend(parse_blocks(&inner_text));
                }
            }
            continue;
        }

        // Display equations: $$ ... $$ {#eq:id} (single-line or multi-line)
        if st.starts_with("$$") {
            let single_caps = EQ_SINGLE_RX
                .captures(st)
                .filter(|c| !c[1].contains("$$"));
            let (expr, eq_id) = if let Some(caps) = single_caps {
                i += 1;
                (
                    caps[1].trim().to_string(),
                    caps.get(2).map(|m| m.as_str().to_string()),
                )
            } else {
                let mut eq_lines = Vec::new();
                let first_tail = st[2..].trim();
                if !first_tail.is_empty() {
                    eq_lines.push(first_tail.to_string());
                }
                i += 1;
                let mut found_id = None;
                while i < n {
                    let cur_st = lines[i].trim();
                    if let Some(ec) = EQ_MULTI_END_RX.captures(cur_st) {
                        let before = ec[1].trim();
                        if !before.is_empty() {
                            eq_lines.push(before.to_string());
                        }
                        found_id = ec.get(2).map(|m| m.as_str().to_string());
                        i += 1;
                        break;
                    }
                    if !cur_st.is_empty() {
                        eq_lines.push(lines[i].to_string());
                    }
                    i += 1;
                }
                (eq_lines.join("\n").trim().to_string(), found_id)
            };
            blocks.push(Block::Equation {
                expr,
                id: eq_id,
                num: None,
                label: None,
            });
            continue;
        }

        // Headings # .. ####
        if let Some(caps) = HEADING_RX.captures(st) {
            let level = caps[1].len() as u8;
            let title = caps[2].trim().trim_end_matches('.').to_string();
            let id = caps.get(3).map(|m| {
                let raw = m.as_str();
                raw.strip_prefix("sec:").unwrap_or(raw).to_string()
            });
            blocks.push(Block::Heading {
                level,
                title,
                id,
                label: None,
            });
            i += 1;
            continue;
        }

        // Obsidian wiki-image: ![[path|caption|width]]{#fig:id}
        if let Some(caps) = WIKI_IMG_RX.captures(st) {
            let parts: Vec<&str> = caps[1].split('|').map(|p| p.trim()).collect();
            let target = parts[0].to_string();
            let mut caption = String::new();
            let mut width = None;
            if parts.len() == 2 {
                if WIDTH_ONLY_RX.is_match(parts[1]) {
                    width = Some(parts[1].to_string());
                } else {
                    caption = parts[1].to_string();
                }
            } else if parts.len() >= 3 {
                caption = parts[1].to_string();
                width = Some(parts[2].to_string());
            }

            let mut fig_id = None;
            let mut explication = None;
            if let Some(attrs) = caps.get(2).map(|m| m.as_str()) {
                if let Some(fid) = FIG_ID_ATTR_RX.captures(attrs) {
                    fig_id = Some(fid[1].to_string());
                }
                if let Some(exp) = EXPL_ATTR_RX.captures(attrs) {
                    explication = Some(exp[1].trim().to_string());
                }
                if width.is_none() {
                    if let Some(w) = WIDTH_ATTR_RX.captures(attrs) {
                        width = Some(w[1].to_string());
                    }
                }
            }
            if fig_id.is_none() && !caption.is_empty() {
                if let Some(m_in) = FIG_ID_END_RX.captures(&caption) {
                    fig_id = Some(m_in[1].to_string());
                    let start = m_in.get(0).unwrap().start();
                    caption = caption[..start].trim().to_string();
                }
            }
            blocks.push(Block::Image {
                target,
                caption: caption.trim_end_matches('.').to_string(),
                width,
                explication,
                id: fig_id,
                num: None,
                label: None,
            });
            i += 1;
            continue;
        }

        // Standard Markdown image: ![caption](path){#fig:id width=14cm explication="..."}
        if let Some(caps) = MD_IMG_RX.captures(st) {
            let caption = caps[1].trim().trim_end_matches('.').to_string();
            let target = caps[2].trim().to_string();
            let attrs = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let fig_id = FIG_ID_ATTR_RX.captures(attrs).map(|c| c[1].to_string());
            let width = WIDTH_ATTR_RX.captures(attrs).map(|c| c[1].to_string());
            let explication = EXPL_ATTR_RX
                .captures(attrs)
                .map(|c| c[1].trim().to_string());
            blocks.push(Block::Image {
                target,
                caption,
                width,
                explication,
                id: fig_id,
                num: None,
                label: None,
            });
            i += 1;
            continue;
        }

        // Optional table caption directly before table: `Таблица N – ...` or `: Caption {#tbl:id}`
        let mut pending_tbl_caption: Option<String> = None;
        let mut pending_tbl_id: Option<String> = None;
        if let Some(tc) = TCAP_PLAIN_RX.captures(st).or_else(|| TCAP_COLON_RX.captures(st)) {
            let mut j = i + 1;
            while j < n && lines[j].trim().is_empty() {
                j += 1;
            }
            if j + 1 < n
                && lines[j].contains('|')
                && is_table_sep_line(lines[j + 1].trim())
            {
                pending_tbl_caption = Some(tc[1].trim().trim_end_matches('.').to_string());
                pending_tbl_id = tc.get(2).map(|m| m.as_str().to_string());
                i = j;
                st = lines[i].trim();
            }
        }

        // Markdown table
        if st.contains('|') && i + 1 < n && is_table_sep_line(lines[i + 1].trim()) {
            let header = st.to_string();
            let sep = lines[i + 1].trim().to_string();
            i += 2;
            let mut rows = Vec::new();
            while i < n {
                let row_st = lines[i].trim();
                let is_other_block = row_st.starts_with('#')
                    || row_st.starts_with("$$")
                    || row_st.starts_with("```")
                    || row_st.starts_with("~~~")
                    || row_st.starts_with(":::")
                    || row_st.starts_with("![");
                if row_st.contains('|') && !is_other_block {
                    rows.push(row_st.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            // Optional caption right after table (`: Caption {#tbl:id}`), allowing blank lines
            if pending_tbl_caption.is_none() {
                let mut k = i;
                while k < n && trim_md_line(lines[k]).is_empty() {
                    k += 1;
                }
                if k < n {
                    let nxt = trim_md_line(lines[k]);
                    if let Some(post) = TCAP_COLON_RX.captures(nxt) {
                        pending_tbl_caption = Some(post[1].trim().trim_end_matches('.').to_string());
                        pending_tbl_id = post.get(2).map(|m| m.as_str().to_string());
                        i = k + 1;
                    }
                }
            }
            blocks.push(Block::Table {
                header,
                sep,
                rows,
                caption: pending_tbl_caption,
                id: pending_tbl_id,
                num: None,
                label: None,
            });
            continue;
        }

        // Lists (-, *, –, 1., 1), а)) with indentation nesting
        if LIST_ITEM_RX.is_match(st) {
            let mut items = Vec::new();
            while i < n {
                let expanded = expand_tabs(lines[i], 4);
                let cst = expanded.trim();
                let Some(caps) = LIST_ITEM_RX.captures(cst) else {
                    break;
                };
                let lead_spaces = expanded.len() - expanded.trim_start_matches(' ').len();
                let level = (lead_spaces / 2).min(3);
                let marker = if caps.get(1).is_some() {
                    "–".to_string()
                } else {
                    let raw_m = &caps[2];
                    if let Some(num_stem) = raw_m.strip_suffix('.') {
                        // GOST 7.32-2017 p. 6.4.6: numeric list markers use ')' (1), 2), ...) instead of '.'
                        format!("{num_stem})")
                    } else {
                        raw_m.to_string()
                    }
                };
                items.push(ListItem {
                    marker,
                    text: caps[3].trim().to_string(),
                    level,
                });
                i += 1;
            }
            blocks.push(Block::List { items });
            continue;
        }

        // Normalize single GOST note: "Примечание: текст" / "Примечание - текст" -> "Примечание – Текст" (p. 6.7.3)
        let para_text = if let Some(nc) = NOTE_PARA_RX.captures(st) {
            let body = nc[1].trim();
            let mut chs = body.chars();
            let cap_body = match chs.next() {
                None => String::new(),
                Some(c) if c.is_alphabetic() => c.to_uppercase().collect::<String>() + chs.as_str(),
                Some(c) => format!("{c}{}", chs.as_str()),
            };
            format!("Примечание – {cap_body}")
        } else {
            st.to_string()
        };

        // Plain paragraph (or `где ...` and its semicolon continuation)
        let prev_is_where_cont = matches!(
            blocks.last(),
            Some(Block::Para { text, is_where: true }) if text.trim_end().ends_with(';')
        );
        let is_where =
            para_text.starts_with("где ") || para_text.starts_with("где\u{00A0}") || prev_is_where_cont;
        blocks.push(Block::Para {
            text: para_text,
            is_where,
        });
        i += 1;
    }

    blocks
}

/// Splits a Markdown table row by `|`, ignoring pipes inside `$...$`, `` `...` ``, and escaped `\|`.
pub fn split_md_row(row_line: &str) -> Vec<String> {
    let mut s = row_line.trim();
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    if s.ends_with('|') && !s.ends_with(r"\|") {
        s = &s[..s.len() - 1];
    }

    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut cells = Vec::new();
    let mut buf = String::new();
    let mut in_code = false;
    let mut in_math = false;
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\\' && i + 1 < n && chars[i + 1] == '|' {
            buf.push('|');
            i += 2;
            continue;
        }
        if ch == '`' && !in_math {
            in_code = !in_code;
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == '$' && !in_code {
            in_math = !in_math;
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == '|' && !in_code && !in_math {
            cells.push(buf.trim().to_string());
            buf.clear();
            i += 1;
            continue;
        }
        buf.push(ch);
        i += 1;
    }
    cells.push(buf.trim().to_string());
    cells
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColAlign {
    Left,
    Center,
    Right,
}

pub fn parse_alignments(sep_line: &str, ncols: usize) -> Vec<ColAlign> {
    let cells = split_md_row(sep_line);
    let mut out = Vec::with_capacity(ncols);
    for c in cells.iter().take(ncols) {
        let t = c.trim();
        if t.starts_with(':') && t.ends_with(':') {
            out.push(ColAlign::Center);
        } else if t.ends_with(':') {
            out.push(ColAlign::Right);
        } else {
            out.push(ColAlign::Left);
        }
    }
    while out.len() < ncols {
        out.push(ColAlign::Left);
    }
    out
}

/// Resolves an Obsidian or Markdown image path relative to `md_dir`, common asset folders,
/// parent `img/`, and upward `.obsidian` vault root.
pub fn find_obsidian_image(target: &str, md_dir: &Path) -> Result<PathBuf> {
    let t_clean = target.trim();
    let p = PathBuf::from(t_clean);
    if p.is_absolute() && p.is_file() {
        return Ok(p);
    }

    let file_name = Path::new(t_clean).file_name();
    let mut search_dirs = vec![
        md_dir.to_path_buf(),
        md_dir.join("img"),
        md_dir.join("report_assets"),
        md_dir.join("attachments"),
    ];
    if let Some(parent) = md_dir.parent() {
        search_dirs.push(parent.join("img"));
        search_dirs.push(parent.join("attachments"));
    }

    for sd in &search_dirs {
        let cand = sd.join(t_clean);
        if cand.is_file() {
            return Ok(cand.canonicalize().unwrap_or(cand));
        }
        if sd.is_dir() {
            if let Some(fname) = file_name {
                let cand_name = sd.join(fname);
                if cand_name.is_file() {
                    return Ok(cand_name.canonicalize().unwrap_or(cand_name));
                }
            }
        }
    }

    // Walk up to Obsidian vault root (.obsidian/)
    let abs_dir = md_dir.canonicalize().unwrap_or_else(|_| md_dir.to_path_buf());
    let mut vault_root: Option<PathBuf> = None;
    for ancestor in abs_dir.ancestors() {
        if ancestor.join(".obsidian").is_dir() {
            vault_root = Some(ancestor.to_path_buf());
            break;
        }
    }
    if let (Some(root), Some(fname)) = (vault_root, file_name) {
        if let Some(found) = lookup_in_vault_cached(&root, fname) {
            return Ok(found);
        }
    }

    Err(GostError::ImageNotFound {
        target: target.to_string(),
        base: md_dir.to_path_buf(),
    })
}

/// Reads PNG or JPEG pixel dimensions without external image crates (assuming 96 DPI -> cm).
/// Reads only the first 64 KiB of the image file rather than loading the entire file into RAM.
pub fn get_image_size_cm(img_path: &Path) -> Option<(f64, f64)> {
    let file = File::open(img_path).ok()?;
    let mut slice = Vec::with_capacity(65536);
    file.take(65536).read_to_end(&mut slice).ok()?;

    // PNG signature
    if slice.len() >= 24 && &slice[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([slice[16], slice[17], slice[18], slice[19]]) as f64;
        let h = u32::from_be_bytes([slice[20], slice[21], slice[22], slice[23]]) as f64;
        if w > 0.0 && h > 0.0 {
            return Some((w * 2.54 / 96.0, h * 2.54 / 96.0));
        }
    }

    // JPEG signature
    if slice.len() >= 4 && slice[0] == 0xFF && slice[1] == 0xD8 {
        let mut i = 2;
        while i + 1 < slice.len() {
            if slice[i] != 0xFF {
                break;
            }
            // Skip any legal 0xFF fill bytes before marker
            while i < slice.len() && slice[i] == 0xFF {
                i += 1;
            }
            if i >= slice.len() {
                break;
            }
            let marker = slice[i];
            i += 1;
            // Standalone markers without length
            if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
                continue;
            }
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if i + 2 > slice.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([slice[i], slice[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > slice.len() {
                break;
            }
            if matches!(marker, 0xC0 | 0xC1 | 0xC2) && i + 7 <= slice.len() {
                let h = u16::from_be_bytes([slice[i + 3], slice[i + 4]]) as f64;
                let w = u16::from_be_bytes([slice[i + 5], slice[i + 6]]) as f64;
                if w > 0.0 && h > 0.0 {
                    return Some((w * 2.54 / 96.0, h * 2.54 / 96.0));
                }
            }
            i += seg_len;
        }
    }

    None
}

static WIDTH_SPEC_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^([\d.]+)\s*(cm|mm|px|pt|in)$").unwrap());

pub fn parse_width_cm(spec: Option<&str>) -> Option<f64> {
    let s = spec?.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<f64>().ok().map(|px| px * 2.54 / 96.0);
    }
    let caps = WIDTH_SPEC_RX.captures(s)?;
    let val: f64 = caps[1].parse().ok()?;
    match caps[2].to_ascii_lowercase().as_str() {
        "cm" => Some(val),
        "mm" => Some(val / 10.0),
        "px" => Some(val * 2.54 / 96.0),
        "pt" => Some(val * 2.54 / 72.0),
        "in" => Some(val * 2.54),
        _ => None,
    }
}
