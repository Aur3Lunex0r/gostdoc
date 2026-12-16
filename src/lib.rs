pub mod frontmatter;
pub mod latex;
pub mod lint;
pub mod math;
pub mod parser;
pub mod refs;
pub mod typography;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GostError {
    #[error("Ошибка чтения/записи файла '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Ошибка YAML frontmatter: {0}")]
    Yaml(String),
    #[error("Ошибка JSON-данных: {0}")]
    Data(String),
    #[error("Изображение '{target}' не найдено рядом с '{base}'")]
    ImageNotFound { target: String, base: PathBuf },
    #[error("Ошибка запуска XeLaTeX: {0}")]
    LatexExec(String),
}

pub type Result<T> = std::result::Result<T, GostError>;

/// Generates complete XeLaTeX source for a GOST 7.32 report from an Obsidian Markdown file.
pub fn generate_latex_from_file(md_path: &Path) -> Result<String> {
    let raw = fs::read_to_string(md_path).map_err(|e| GostError::Io {
        path: md_path.to_path_buf(),
        source: e,
    })?;
    let base_dir = md_path.parent().unwrap_or_else(|| Path::new("."));
    generate_latex_from_str(&raw, base_dir)
}

/// Generates complete XeLaTeX source from raw Markdown text and a base directory for data/images.
pub fn generate_latex_from_str(raw: &str, base_dir: &Path) -> Result<String> {
    let clean_raw = if raw.contains('\0') {
        raw.replace('\0', "")
    } else {
        raw.to_string()
    };
    let (meta, body, _fm_lines) = frontmatter::parse_frontmatter(&clean_raw)?;
    let (interpolated, trace_msg) = frontmatter::interpolate_data(&body, &meta, base_dir)?;
    if let Some(msg) = trace_msg {
        eprintln!("{msg}");
    }

    let has_tp = meta.has_titlepage();
    let mut blocks = parser::parse_blocks(&interpolated);

    if meta.toc == Some(true) && !blocks.iter().any(|b| matches!(b, parser::Block::Toc)) {
        blocks.insert(0, parser::Block::Toc);
    }

    let mut registry = refs::RefRegistry::default();
    let mut counters = refs::Counters::default();
    refs::collect_refs(&mut blocks, &mut registry, &mut counters, None);

    latex::render_document(&meta, &blocks, &registry, base_dir, has_tp)
}
