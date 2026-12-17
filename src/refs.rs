use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::parser::Block;

pub static STRUCTURAL_H1: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "СОДЕРЖАНИЕ",
        "ОГЛАВЛЕНИЕ",
        "РЕФЕРАТ",
        "АННОТАЦИЯ",
        "ТЕРМИНЫ И ОПРЕДЕЛЕНИЯ",
        "ПЕРЕЧЕНЬ СОКРАЩЕНИЙ И ОБОЗНАЧЕНИЙ",
        "ПЕРЕЧЕНЬ СОКРАЩЕНИЙ И УСЛОВНЫХ ОБОЗНАЧЕНИЙ",
        "ПЕРЕЧЕНЬ СОКРАЩЕНИЙ, УСЛОВНЫХ ОБОЗНАЧЕНИЙ, СИМВОЛОВ, ЕДИНИЦ И ТЕРМИНОВ",
        "ОПРЕДЕЛЕНИЯ, ОБОЗНАЧЕНИЯ И СОКРАЩЕНИЯ",
        "ОБОЗНАЧЕНИЯ И СОКРАЩЕНИЯ",
        "СПИСОК СОКРАЩЕНИЙ",
        "ВВЕДЕНИЕ",
        "ХОД РАБОТЫ",
        "ВЫВОДЫ",
        "ВЫВОД",
        "ЗАКЛЮЧЕНИЕ",
        "СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ",
        "СПИСОК ЛИТЕРАТУРЫ",
        "СПИСОК ИСПОЛЬЗУЕМЫХ ИСТОЧНИКОВ",
        "СПИСОК ИСПОЛНИТЕЛЕЙ",
    ]
    .into_iter()
    .collect()
});

#[derive(Debug, Default)]
pub struct Counters {
    pub sec: [usize; 4],
    pub h2_root: bool,
    pub fig: usize,
    pub tbl: usize,
    pub eq: usize,
    pub lst: usize,
}

#[derive(Debug, Default)]
pub struct RefRegistry {
    pub eq: HashMap<String, String>,
    pub fig: HashMap<String, String>,
    pub tbl: HashMap<String, String>,
    pub sec: HashMap<String, String>,
    pub app: HashMap<String, String>,
    pub bib: HashMap<String, String>,
    pub lst: HashMap<String, String>,

    pub lbl_eq: HashMap<String, String>,
    pub lbl_fig: HashMap<String, String>,
    pub lbl_tbl: HashMap<String, String>,
    pub lbl_sec: HashMap<String, String>,
    pub lbl_app: HashMap<String, String>,
    pub lbl_bib: HashMap<String, String>,
    pub lbl_lst: HashMap<String, String>,

    pub num_lbl_eq: HashMap<String, String>,
    pub num_lbl_fig: HashMap<String, String>,
    pub num_lbl_tbl: HashMap<String, String>,
    pub num_lbl_sec: HashMap<String, String>,
    pub num_lbl_app: HashMap<String, String>,
    pub num_lbl_bib: HashMap<String, String>,
    pub num_lbl_lst: HashMap<String, String>,

    pub footnotes: HashMap<String, String>,
    pub duplicates: Vec<String>,
    pub has_bib_heading: bool,
    pub uid: usize,
}

impl RefRegistry {
    pub fn next_label(&mut self, kind: &str) -> String {
        self.uid += 1;
        format!("gost-ref-{kind}-{}", self.uid)
    }

    pub fn lookup_value(&self, kind: &str, key: &str) -> Option<&String> {
        match kind {
            "eq" => self.eq.get(key),
            "fig" => self.fig.get(key),
            "tbl" => self.tbl.get(key),
            "sec" => self.sec.get(key),
            "app" => self.app.get(key),
            "bib" => self.bib.get(key),
            "lst" => self.lst.get(key),
            _ => None,
        }
    }

    pub fn lookup_label(&self, kind: &str, key: &str) -> Option<&String> {
        match kind {
            "eq" => self.lbl_eq.get(key),
            "fig" => self.lbl_fig.get(key),
            "tbl" => self.lbl_tbl.get(key),
            "sec" => self.lbl_sec.get(key),
            "app" => self.lbl_app.get(key),
            "bib" => self.lbl_bib.get(key),
            "lst" => self.lbl_lst.get(key),
            _ => None,
        }
    }

    pub fn lookup_num_label(&self, kind: &str, num: &str) -> Option<&String> {
        match kind {
            "eq" => self
                .num_lbl_eq
                .get(num)
                .or_else(|| self.num_lbl_eq.get(&format!("({num})"))),
            "fig" => self.num_lbl_fig.get(num),
            "tbl" => self.num_lbl_tbl.get(num),
            "sec" => self.num_lbl_sec.get(num),
            "app" => self
                .num_lbl_app
                .get(num)
                .or_else(|| self.num_lbl_app.get(&num.to_uppercase())),
            "bib" => self.num_lbl_bib.get(num),
            "lst" => self.num_lbl_lst.get(num),
            _ => None,
        }
    }
}

static LEADING_NUM_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:[А-ЯЁA-Z]\.)?(\d+(?:\.\d+)*)\b").unwrap());
static STEM_ID_RX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").unwrap());
static BIB_K1_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\[@?([A-Za-z0-9_:-]+)\]\s*:?\s*(.+)$").unwrap());
static BIB_K2_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:\d+\.\s+)?(.+?)\s*\{#([A-Za-z0-9_:-]+)\}\s*$").unwrap());
static BIB_K3_RX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:\d+\.\s*)?\{#([A-Za-z0-9_:-]+)\}\s*(.+)$").unwrap());

pub fn is_structural_h1(title: &str) -> bool {
    let upper = title.trim().to_uppercase();
    STRUCTURAL_H1.contains(upper.as_str()) || upper.starts_with("ПРИЛОЖЕНИЕ")
}

/// First pass over parsed blocks: assigns section, figure, table, equation, appendix,
/// and bibliography numbers & hyperref labels.
pub fn collect_refs(
    blocks: &mut [Block],
    refs: &mut RefRegistry,
    counters: &mut Counters,
    app_prefix: Option<&str>,
) {
    for blk in blocks.iter_mut() {
        match blk {
            Block::Heading {
                level,
                title,
                id,
                label,
            } => {
                let lvl = *level as usize;
                let trimmed = title.trim().to_string();
                let upper = trimmed.to_uppercase();
                let is_struct = lvl == 1 && is_structural_h1(&trimmed);

                let mut m_num_full: Option<String> = LEADING_NUM_RX
                    .captures(&trimmed)
                    .map(|c| c.get(0).unwrap().as_str().to_string());

                if is_struct {
                    if upper == "ХОД РАБОТЫ" && counters.sec[0] == 0 {
                        counters.h2_root = true;
                    }
                } else if let Some(caps) = LEADING_NUM_RX.captures(&trimmed) {
                    let parts: Vec<usize> = caps[1]
                        .split('.')
                        .filter_map(|p| p.parse::<usize>().ok())
                        .collect();
                    if lvl == 1 {
                        counters.h2_root = false;
                    } else if lvl == 2 && parts.len() == 1 && counters.sec[0] == 0 {
                        counters.h2_root = true;
                    }
                    for k in 0..4 {
                        counters.sec[k] = *parts.get(k).unwrap_or(&0);
                    }
                } else {
                    if lvl == 1 {
                        counters.h2_root = false;
                    }
                    let eff_depth = if counters.h2_root && lvl >= 2 {
                        (lvl - 2).min(3)
                    } else {
                        lvl.saturating_sub(1).min(3)
                    };
                    counters.sec[eff_depth] += 1;
                    for k in (eff_depth + 1)..4 {
                        counters.sec[k] = 0;
                    }
                    for k in 0..eff_depth {
                        if counters.sec[k] == 0 {
                            counters.sec[k] = 1;
                        }
                    }
                    let mut num_str = (0..=eff_depth)
                        .map(|k| counters.sec[k].to_string())
                        .collect::<Vec<_>>()
                        .join(".");
                    if let Some(pref) = app_prefix {
                        num_str = format!("{pref}.{num_str}");
                    }
                    *title = format!("{num_str} {trimmed}");
                    m_num_full = Some(num_str);
                }

                if id.is_some() || m_num_full.is_some() {
                    let lbl = refs.next_label("sec");
                    *label = Some(lbl.clone());
                    let sec_key = m_num_full.clone().unwrap_or_else(|| title.clone());
                    if let Some(sec_id) = id {
                        if refs.sec.contains_key(sec_id) {
                            refs.duplicates.push(format!("@sec:{sec_id}"));
                        }
                        refs.sec.insert(sec_id.clone(), sec_key.clone());
                        refs.lbl_sec.insert(sec_id.clone(), lbl.clone());
                    }
                    if let Some(num_key) = m_num_full {
                        refs.num_lbl_sec.entry(num_key).or_insert(lbl);
                    }
                }
                if lvl == 1 && upper.contains("СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ") {
                    refs.has_bib_heading = true;
                }
            }

            Block::Image {
                target,
                id,
                num,
                label,
                ..
            } => {
                counters.fig += 1;
                let n_str = match app_prefix {
                    Some(pref) => format!("{pref}.{}", counters.fig),
                    None => counters.fig.to_string(),
                };
                *num = Some(n_str.clone());
                let lbl = refs.next_label("fig");
                *label = Some(lbl.clone());
                refs.num_lbl_fig.insert(n_str.clone(), lbl.clone());
                if let Some(fid) = id {
                    if refs.fig.contains_key(fid) {
                        refs.duplicates.push(format!("@fig:{fid}"));
                    }
                    refs.fig.insert(fid.clone(), n_str.clone());
                    refs.lbl_fig.insert(fid.clone(), lbl.clone());
                }
                if let Some(stem) = Path::new(target).file_stem().and_then(|s| s.to_str()) {
                    if STEM_ID_RX.is_match(stem) {
                        refs.fig.entry(stem.to_string()).or_insert(n_str);
                        refs.lbl_fig.entry(stem.to_string()).or_insert(lbl);
                    }
                }
            }

            Block::Table {
                caption,
                id,
                num,
                label,
                ..
            } => {
                if caption.is_some() {
                    counters.tbl += 1;
                    let n_str = match app_prefix {
                        Some(pref) => format!("{pref}.{}", counters.tbl),
                        None => counters.tbl.to_string(),
                    };
                    *num = Some(n_str.clone());
                    let lbl = refs.next_label("tbl");
                    *label = Some(lbl.clone());
                    refs.num_lbl_tbl.insert(n_str.clone(), lbl.clone());
                    if let Some(tid) = id {
                        if refs.tbl.contains_key(tid) {
                            refs.duplicates.push(format!("@tbl:{tid}"));
                        }
                        refs.tbl.insert(tid.clone(), n_str);
                        refs.lbl_tbl.insert(tid.clone(), lbl);
                    }
                }
            }

            Block::Code {
                caption,
                id,
                num,
                label,
                ..
            } => {
                if caption.is_some() || id.is_some() {
                    counters.lst += 1;
                    let n_str = match app_prefix {
                        Some(pref) => format!("{pref}.{}", counters.lst),
                        None => counters.lst.to_string(),
                    };
                    *num = Some(n_str.clone());
                    let lbl = refs.next_label("lst");
                    *label = Some(lbl.clone());
                    refs.num_lbl_lst.insert(n_str.clone(), lbl.clone());
                    if let Some(lid) = id {
                        if refs.lst.contains_key(lid) {
                            refs.duplicates.push(format!("@lst:{lid}"));
                        }
                        refs.lst.insert(lid.clone(), n_str);
                        refs.lbl_lst.insert(lid.clone(), lbl);
                    }
                }
            }

            Block::Equation {
                id, num, label, ..
            } => {
                if let Some(eid) = id {
                    counters.eq += 1;
                    let bare = match app_prefix {
                        Some(pref) => format!("{pref}.{}", counters.eq),
                        None => counters.eq.to_string(),
                    };
                    let paren = format!("({bare})");
                    *num = Some(bare.clone());
                    let lbl = refs.next_label("eq");
                    *label = Some(lbl.clone());
                    if refs.eq.contains_key(eid) {
                        refs.duplicates.push(format!("@eq:{eid}"));
                    }
                    refs.eq.insert(eid.clone(), paren.clone());
                    refs.lbl_eq.insert(eid.clone(), lbl.clone());
                    refs.num_lbl_eq.insert(paren, lbl.clone());
                    refs.num_lbl_eq.insert(bare, lbl);
                }
            }

            Block::Landscape { blocks: inner } => {
                collect_refs(inner, refs, counters, app_prefix);
            }

            Block::Appendix {
                letter,
                id,
                label,
                blocks: inner,
                ..
            } => {
                let lbl = refs.next_label("app");
                *label = Some(lbl.clone());
                refs.num_lbl_app.insert(letter.clone(), lbl.clone());
                if let Some(aid) = id {
                    if refs.app.contains_key(aid) {
                        refs.duplicates.push(format!("@app:{aid}"));
                    }
                    refs.app.insert(aid.clone(), letter.clone());
                    refs.lbl_app.insert(aid.clone(), lbl);
                }
                let mut app_counters = Counters {
                    h2_root: true,
                    ..Counters::default()
                };
                collect_refs(inner, refs, &mut app_counters, Some(letter.as_str()));
            }

            Block::FootnoteDef { id, text } => {
                if refs.footnotes.contains_key(id) {
                    refs.duplicates.push(format!("[^{id}]"));
                }
                refs.footnotes.insert(id.clone(), text.clone());
            }

            Block::Bib { lines, labels } => {
                labels.clear();
                for (idx0, ln) in lines.iter().enumerate() {
                    let idx_str = (idx0 + 1).to_string();
                    let lbl = refs.next_label("bib");
                    labels.push(lbl.clone());
                    refs.num_lbl_bib.entry(idx_str.clone()).or_insert_with(|| lbl.clone());
                    let bib_key = BIB_K1_RX
                        .captures(ln)
                        .map(|c| c[1].to_string())
                        .or_else(|| BIB_K3_RX.captures(ln).map(|c| c[1].to_string()))
                        .or_else(|| BIB_K2_RX.captures(ln).map(|c| c[2].to_string()));
                    if let Some(k) = bib_key {
                        if refs.bib.contains_key(&k) {
                            refs.duplicates.push(format!("[@{k}]"));
                        }
                        refs.bib.insert(k.clone(), idx_str);
                        refs.lbl_bib.insert(k, lbl);
                    }
                }
            }

            _ => {}
        }
    }
}
