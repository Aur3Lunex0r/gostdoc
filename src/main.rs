use clap::{Args, Parser, Subcommand};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use gostdoc::generate_latex_from_file;
use gostdoc::lint::lint_markdown_file;
use gostdoc::typography::normalize_md_double_dashes;

#[derive(Parser)]
#[command(
    name = "gostdoc",
    version,
    about = "Obsidian Markdown -> XeLaTeX -> ГОСТ 7.32 PDF компилятор",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Прямой путь к .md файлу (эквивалент `gostdoc build <file.md>`)
    input: Option<PathBuf>,

    #[command(flatten)]
    build_opts: BuildOpts,
}

#[derive(Args, Clone, Default)]
struct BuildOpts {
    /// Путь к выходному .pdf (или .tex для подкоманды `tex`)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Пропустить структурную проверку линтером перед сборкой
    #[arg(long)]
    no_lint: bool,

    /// Сохранить промежуточный .tex файл рядом с PDF
    #[arg(long, alias = "keep-typ")]
    keep_tex: bool,

    /// Движок LaTeX (по умолчанию xelatex; поддерживается также lualatex)
    #[arg(long, default_value = "xelatex")]
    engine: String,

    /// Количество проходов LaTeX (по умолчанию 2 — для оглавления и ссылок)
    #[arg(long, default_value_t = 2)]
    passes: u8,
}

#[derive(Subcommand)]
enum Commands {
    /// Собрать PDF из Obsidian Markdown через XeLaTeX
    Build {
        input: PathBuf,
        #[command(flatten)]
        opts: BuildOpts,
    },
    /// Только сгенерировать .tex файл без компиляции в PDF
    Tex {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Структурная проверка (битые ссылки, картинки, JSON-ключи, незакрытые блоки)
    Lint {
        input: PathBuf,
    },
    /// Запустить Python-скрипт расчётов без создания __pycache__
    Run {
        script: PathBuf,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

fn compile_pdf(input: &Path, opts: &BuildOpts) -> i32 {
    let md_path = match input.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            eprintln!("ERROR: Файл не найден: {}", input.display());
            return 2;
        }
    };

    // Silently normalize `--` to `–` in source Markdown (backward compatible with req-apply)
    if let Ok(raw_md) = fs::read_to_string(&md_path) {
        let norm_md = normalize_md_double_dashes(&raw_md);
        if norm_md != raw_md {
            if let Err(e) = fs::write(&md_path, norm_md) {
                eprintln!("WARNING: Не удалось обновить '--' в исходнике: {e}");
            }
        }
    }

    if !opts.no_lint {
        let errs = lint_markdown_file(&md_path);
        if !errs.is_empty() {
            for e in &errs {
                eprintln!("{e}");
            }
            eprintln!(
                "LINT WARNING: {} issue(s) (PDF build continues).",
                errs.len()
            );
        }
    }

    let out_pdf = match &opts.output {
        Some(p) => {
            if p.is_absolute() {
                p.clone()
            } else {
                env::current_dir().unwrap_or_default().join(p)
            }
        }
        None => md_path.with_extension("pdf"),
    };
    if let Some(parent) = out_pdf.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            eprintln!("ERROR: Не удалось создать каталог '{}': {e}", parent.display());
            return 1;
        }
    }

    let tex_code = match generate_latex_from_file(&md_path) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ERROR: {e}");
            return 1;
        }
    };

    // Build inside an isolated temporary directory so .aux/.log/.toc/.out never pollute the workspace
    let pid = process::id();
    let stem = out_pdf
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("report");
    let work_dir = env::temp_dir().join(format!("gostdoc-build-{pid}-{stem}"));
    if let Err(e) = fs::create_dir_all(&work_dir) {
        eprintln!("ERROR: Не удалось создать временный каталог: {e}");
        return 1;
    }

    let tmp_tex = work_dir.join("document.tex");
    let tmp_pdf = work_dir.join("document.pdf");

    if let Err(e) = fs::write(&tmp_tex, &tex_code) {
        eprintln!("ERROR: Не удалось записать '{}': {e}", tmp_tex.display());
        let _ = fs::remove_dir_all(&work_dir);
        return 1;
    }

    if opts.keep_tex {
        let kept_tex = out_pdf.with_extension("tex");
        if let Err(e) = fs::write(&kept_tex, &tex_code) {
            eprintln!("WARNING: Не удалось сохранить '{}': {e}", kept_tex.display());
        }
    }

    let passes = opts.passes.max(1);

    for pass in 1..=passes {
        let output = Command::new(&opts.engine)
            .arg("-interaction=nonstopmode")
            .arg("-halt-on-error")
            .arg("-output-directory")
            .arg(&work_dir)
            .arg(&tmp_tex)
            .output();

        match output {
            Ok(out) => {
                if !out.status.success() {
                    let last_stdout = String::from_utf8_lossy(&out.stdout);
                    let last_stderr = String::from_utf8_lossy(&out.stderr);
                    eprintln!(
                        "ERROR: {} failed on pass {pass}/{passes}:",
                        opts.engine
                    );
                    // Print the last 40 lines of LaTeX log for clear diagnostics
                    let log_lines: Vec<&str> = last_stdout.lines().collect();
                    let start = log_lines.len().saturating_sub(40);
                    for ln in &log_lines[start..] {
                        eprintln!("  {ln}");
                    }
                    if !last_stderr.trim().is_empty() {
                        eprintln!("{last_stderr}");
                    }
                    if !opts.keep_tex {
                        let debug_tex = out_pdf.with_extension("tex");
                        let _ = fs::write(&debug_tex, &tex_code);
                        eprintln!("Сохранён отладочный файл: {}", debug_tex.display());
                    }
                    let _ = fs::remove_dir_all(&work_dir);
                    return out.status.code().unwrap_or(1);
                }
            }
            Err(e) => {
                eprintln!(
                    "ERROR: Не удалось запустить '{}': {e}. Убедитесь, что XeLaTeX установлен или используйте Docker-образ gostdoc.",
                    opts.engine
                );
                let _ = fs::remove_dir_all(&work_dir);
                return 127;
            }
        }
    }

    if !tmp_pdf.is_file() {
        eprintln!("ERROR: {} завершился без создания PDF.", opts.engine);
        let _ = fs::remove_dir_all(&work_dir);
        return 1;
    }

    if let Err(e) = fs::copy(&tmp_pdf, &out_pdf) {
        eprintln!(
            "ERROR: Не удалось скопировать PDF в '{}': {e}",
            out_pdf.display()
        );
        let _ = fs::remove_dir_all(&work_dir);
        return 1;
    }

    let _ = fs::remove_dir_all(&work_dir);
    println!("PDF OK: {}", out_pdf.display());
    0
}

fn emit_tex(input: &Path, output: Option<&Path>) -> i32 {
    let md_path = match input.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            eprintln!("ERROR: Файл не найден: {}", input.display());
            return 2;
        }
    };
    let tex_code = match generate_latex_from_file(&md_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {e}");
            return 1;
        }
    };
    let out_tex = match output {
        Some(p) => p.to_path_buf(),
        None => md_path.with_extension("tex"),
    };
    if let Err(e) = fs::write(&out_tex, tex_code) {
        eprintln!("ERROR: Не удалось записать '{}': {e}", out_tex.display());
        return 1;
    }
    println!("TEX OK: {}", out_tex.display());
    0
}

fn run_lint(input: &Path) -> i32 {
    let md_path = match input.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            eprintln!("ERROR: Файл не найден: {}", input.display());
            return 2;
        }
    };
    let errs = lint_markdown_file(&md_path);
    if errs.is_empty() {
        let name = md_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("report.md");
        println!("LINT OK: {name} (0 errors)");
        0
    } else {
        for e in &errs {
            eprintln!("{e}");
        }
        eprintln!("LINT FAILED: {} error(s).", errs.len());
        1
    }
}

fn run_script(script: &Path, args: &[String]) -> i32 {
    let py = env::var("GOSTDOC_PYTHON").unwrap_or_else(|_| "python3".to_string());
    let status = Command::new(&py)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .arg("-B")
        .arg(script)
        .args(args)
        .status();
    match status {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("ERROR: Не удалось запустить '{py}': {e}");
            127
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Some(Commands::Build { input, opts }) => compile_pdf(&input, &opts),
        Some(Commands::Tex { input, output }) => emit_tex(&input, output.as_deref()),
        Some(Commands::Lint { input }) => run_lint(&input),
        Some(Commands::Run { script, args }) => run_script(&script, &args),
        None => {
            if let Some(input) = cli.input {
                compile_pdf(&input, &cli.build_opts)
            } else {
                eprintln!("Использование: gostdoc <report.md> [-o out.pdf] [--keep-tex] [--no-lint]");
                eprintln!("См. `gostdoc --help` для всех подкоманд.");
                2
            }
        }
    };
    process::exit(code);
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn test_cli_direct_and_subcommands() {
        let c1 = Cli::try_parse_from(["gostdoc", "report.md", "-o", "out.pdf", "--keep-tex"])
            .expect("direct build args should parse");
        assert!(c1.command.is_none());
        assert_eq!(c1.input, Some(PathBuf::from("report.md")));
        assert_eq!(c1.build_opts.output, Some(PathBuf::from("out.pdf")));
        assert!(c1.build_opts.keep_tex);

        let c2 = Cli::try_parse_from(["gostdoc", "build", "report.md", "--no-lint"])
            .expect("build subcommand should parse");
        assert!(matches!(c2.command, Some(Commands::Build { .. })));

        let c3 = Cli::try_parse_from(["gostdoc", "lint", "report.md"])
            .expect("lint subcommand should parse");
        assert!(matches!(c3.command, Some(Commands::Lint { .. })));

        let c4 = Cli::try_parse_from(["gostdoc", "tex", "report.md", "-o", "out.tex"])
            .expect("tex subcommand should parse");
        assert!(matches!(c4.command, Some(Commands::Tex { .. })));

        let c5 = Cli::try_parse_from(["gostdoc", "run", "calc.py", "--seed", "42"])
            .expect("run subcommand should parse");
        match c5.command {
            Some(Commands::Run { script, args }) => {
                assert_eq!(script, PathBuf::from("calc.py"));
                assert_eq!(args, vec!["--seed", "42"]);
            }
            _ => panic!("expected Run subcommand"),
        }
    }
}

