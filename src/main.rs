use clap::{Args, Parser, Subcommand, ValueEnum};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gostdoc::generate_latex_from_file;
use gostdoc::latex::{
    body_from_full_tex, log_requests_rerun, tex_has_math, tex_needs_multipass, FmtFlavor, FmtTier,
};
use gostdoc::lint::lint_markdown_file;
use gostdoc::typography::normalize_md_double_dashes;

#[cfg(windows)]
const KPATHSEA_SEP: &str = ";";
#[cfg(not(windows))]
const KPATHSEA_SEP: &str = ":";

#[cfg(windows)]
const PATH_ENV_SEP: &str = ";";
#[cfg(not(windows))]
const PATH_ENV_SEP: &str = ":";

const AUX_CACHE_FILES: &[&str] = &["document.aux", "document.toc", "document.out"];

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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, ValueEnum)]
enum LatexEngine {
    #[default]
    Xelatex,
    Lualatex,
}

impl LatexEngine {
    fn bin_name(self) -> &'static str {
        match self {
            LatexEngine::Xelatex => "xelatex",
            LatexEngine::Lualatex => "lualatex",
        }
    }

    fn draft_arg(self) -> &'static str {
        match self {
            LatexEngine::Xelatex => "-no-pdf",
            LatexEngine::Lualatex => "-draftmode",
        }
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug)]
struct CachedFmt {
    name: String,
    dir: PathBuf,
    tier: FmtTier,
    flavor: FmtFlavor,
    writable: bool,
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

    /// Движок LaTeX (поддерживаются только xelatex и lualatex)
    #[arg(long, value_enum, default_value_t = LatexEngine::Xelatex)]
    engine: LatexEngine,

    /// Максимальное количество проходов LaTeX (по умолчанию 2 — для оглавления и ссылок)
    #[arg(long, default_value_t = 2)]
    passes: u8,

    /// Отключить предкомпилированный формат преамбулы (.fmt)
    #[arg(long)]
    no_fmt: bool,

    /// Отключить кэширование .aux/.toc между повторными сборками
    #[arg(long)]
    no_cache: bool,

    /// Вывести подробный профиль времени выполнения по этапам (или GOSTDOC_TIMINGS=1)
    #[arg(long)]
    timings: bool,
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
    /// Прогреть (или очистить) кэш предкомпилированной преамбулы XeLaTeX (.fmt)
    Warmup {
        /// Очистить кэш .fmt и .aux перед выходом
        #[arg(long)]
        clear: bool,
    },
}

fn fnv1a64_hex(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn user_cache_root() -> PathBuf {
    if let Ok(v) = env::var("GOSTDOC_CACHE_DIR") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(v) = env::var("XDG_CACHE_HOME") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("gostdoc");
        }
    }
    if let Ok(home) = env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".cache").join("gostdoc");
        }
    }
    env::temp_dir().join("gostdoc-cache")
}

fn portable_runtime_candidates() -> Vec<PathBuf> {
    let mut cands = Vec::new();
    if let Ok(v) = env::var("GOSTDOC_RUNTIME_DIR") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            cands.push(PathBuf::from(trimmed));
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if let Some(parent) = exe_dir.parent() {
                cands.push(parent.to_path_buf());
                cands.push(parent.join("share").join("gostdoc").join("runtime"));
            }
        }
    }
    if let Ok(v) = env::var("XDG_DATA_HOME") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            cands.push(PathBuf::from(trimmed).join("gostdoc").join("runtime"));
        }
    }
    if let Ok(home) = env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            cands.push(
                PathBuf::from(trimmed)
                    .join(".local")
                    .join("share")
                    .join("gostdoc")
                    .join("runtime"),
            );
        }
    }
    cands.push(PathBuf::from("/usr/local/share/gostdoc/runtime"));
    cands.push(PathBuf::from("/opt/gostdoc/runtime"));
    cands
}

fn resolve_portable_runtime_dir() -> Option<PathBuf> {
    for dir in portable_runtime_candidates() {
        if dir.join("bin").join("xelatex").is_file()
            || (dir.join("lib").join("ld-linux.so").is_file()
                && dir.join("libexec").join("xelatex").is_file())
        {
            return Some(dir);
        }
    }
    None
}

fn portable_direct_fonts_dir(runtime_dir: Option<&Path>) -> Option<PathBuf> {
    let rt = runtime_dir?;
    let direct = rt.join("fonts").join("direct");
    if direct.join("gost-main-regular.ttf").is_file()
        && direct.join("gost-mono-regular.ttf").is_file()
    {
        Some(direct)
    } else {
        None
    }
}

/// Builds a `Command` for XeLaTeX/LuaLaTeX.
/// For the portable runtime, invokes bundled `ld-linux.so` directly (zero `/bin/sh` or subshell fork).
fn build_engine_command(engine: LatexEngine, runtime_dir: Option<&Path>) -> Command {
    if let Some(rt) = runtime_dir {
        let ld = rt.join("lib").join("ld-linux.so");
        let lib_dir = rt.join("lib");
        let bin_dir = rt.join("bin");
        let libexec_bin = rt.join("libexec").join(engine.bin_name());

        if ld.is_file() && libexec_bin.is_file() {
            let mut cmd = Command::new(&ld);
            cmd.arg("--library-path").arg(&lib_dir).arg(&libexec_bin);

            let mut new_path = OsString::from(&bin_dir);
            if let Some(old_path) = env::var_os("PATH") {
                new_path.push(PATH_ENV_SEP);
                new_path.push(old_path);
            }
            cmd.env("PATH", new_path)
                .env("GOSTDOC_TEXMFROOT", rt.join("texmf"))
                .env("TEXMFCNF", rt.join("texmf").join("web2c"))
                .env("OSFONTDIR", rt.join("fonts").join("ttf"))
                .env("FONTCONFIG_FILE", rt.join("fonts").join("fonts.conf"))
                .env("FONTCONFIG_PATH", rt.join("fonts"));
            if env::var_os("HOME").is_none() {
                cmd.env("HOME", "/tmp");
            }
            return cmd;
        }

        let wrapper = bin_dir.join(engine.bin_name());
        if wrapper.is_file() {
            return Command::new(wrapper);
        }
    }

    Command::new(engine.bin_name())
}

fn system_fmt_dir(runtime_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(v) = env::var("GOSTDOC_SYSTEM_FMT_DIR") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    if let Some(rt) = runtime_dir {
        let rt_fmt = rt.join("fmt");
        if rt_fmt.is_dir() {
            return Some(rt_fmt);
        }
    }
    let default_sys = PathBuf::from("/opt/gostdoc-cache/fmt");
    if default_sys.is_dir() {
        return Some(default_sys);
    }
    None
}

fn engine_fingerprint(runtime_dir: Option<&Path>) -> String {
    if let Some(rt) = runtime_dir {
        let bin = rt.join("libexec").join("xetex");
        if let Ok(meta) = fs::metadata(&bin) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            return format!("portable:{}:{}:{}", bin.display(), meta.len(), mtime);
        }
    }
    "system:xelatex".to_string()
}

fn xelatex_version_sig(runtime_dir: Option<&Path>) -> Option<String> {
    // 1. Zero-subprocess path for portable bundle: pre-baked engine-sig.txt
    if let Some(rt) = runtime_dir {
        let baked = rt.join("fmt").join("engine-sig.txt");
        if let Ok(raw) = fs::read_to_string(&baked) {
            let sig = raw.lines().next().unwrap_or("").trim().to_string();
            if !sig.is_empty() {
                return Some(sig);
            }
        }
    }

    // 2. Zero-subprocess cache in user cache dir keyed by binary fingerprint
    let fp = engine_fingerprint(runtime_dir);
    let cache_file = user_cache_root().join("fmt").join("engine-sig.cache");
    if let Ok(raw) = fs::read_to_string(&cache_file) {
        let mut lines = raw.lines();
        if let (Some(cached_fp), Some(cached_sig)) = (lines.next(), lines.next()) {
            if cached_fp == fp && !cached_sig.trim().is_empty() {
                return Some(cached_sig.trim().to_string());
            }
        }
    }

    // 3. Fallback: invoke `xelatex --version` once and persist the signature
    let out = build_engine_command(LatexEngine::Xelatex, runtime_dir)
        .arg("--version")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first_line = text.lines().next().unwrap_or("").trim().to_string();
    if first_line.is_empty() {
        return None;
    }
    if let Some(parent) = cache_file.parent() {
        let _ = fs::create_dir_all(parent);
        let _ = fs::write(&cache_file, format!("{fp}\n{first_line}\n"));
    }
    Some(first_line)
}

/// Computes the `.fmt` cache key purely from engine version + tier + flavor + `.ini` source
/// (never from runtime font paths), so a `.fmt` pre-warmed inside Docker matches on any host path.
fn fmt_key_for_tier(engine_sig: &str, tier: FmtTier, flavor: FmtFlavor) -> String {
    let mut payload = String::new();
    payload.push_str(engine_sig);
    payload.push('\n');
    payload.push_str(tier.id());
    payload.push('\n');
    payload.push_str(flavor.id());
    payload.push('\n');
    payload.push_str(&tier.ini_source(flavor));
    format!(
        "gostdoc-{}-{}-{}",
        tier.id(),
        flavor.id(),
        fnv1a64_hex(payload.as_bytes())
    )
}

fn build_texformats_env(dir: &Path) -> OsString {
    let mut texformats = OsString::from(dir);
    texformats.push(KPATHSEA_SEP);
    if let Some(existing) = env::var_os("TEXFORMATS") {
        texformats.push(existing);
    }
    texformats
}

fn try_build_fmt_tier(
    fmt_dir: &Path,
    fmt_name: &str,
    tier: FmtTier,
    flavor: FmtFlavor,
    runtime_dir: Option<&Path>,
    direct_fonts_dir: Option<&Path>,
) -> bool {
    if fs::create_dir_all(fmt_dir).is_err() {
        return false;
    }

    let pid = process::id();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = fmt_dir.join(format!(".tmp-fmt-{pid}-{ts}"));
    if fs::create_dir_all(&tmp_dir).is_err() {
        return false;
    }
    let _guard = TempDirGuard(tmp_dir.clone());

    let ini_path = tmp_dir.join("preamble.tex");
    if fs::write(&ini_path, tier.ini_source(flavor)).is_err() {
        return false;
    }

    let init_out = build_engine_command(LatexEngine::Xelatex, runtime_dir)
        .current_dir(&tmp_dir)
        .arg("-ini")
        .arg("-no-shell-escape")
        .arg("-interaction=nonstopmode")
        .arg("-halt-on-error")
        .arg(format!("-jobname={fmt_name}"))
        .arg("&xelatex")
        .arg("preamble.tex")
        .output();

    let built_fmt = tmp_dir.join(format!("{fmt_name}.fmt"));
    let init_ok = matches!(init_out, Ok(ref o) if o.status.success()) && built_fmt.is_file();
    if !init_ok {
        return false;
    }

    // Smoke-test the freshly dumped format on Cyrillic, headings, longtable, Verbatim, hyperref (+ math when Math).
    let smoke_path = tmp_dir.join("smoke.tex");
    if fs::write(&smoke_path, tier.smoke_test_tex(flavor, direct_fonts_dir)).is_err() {
        return false;
    }
    let smoke_out = build_engine_command(LatexEngine::Xelatex, runtime_dir)
        .current_dir(&tmp_dir)
        .env("TEXFORMATS", build_texformats_env(&tmp_dir))
        .arg("-no-shell-escape")
        .arg("-interaction=nonstopmode")
        .arg("-halt-on-error")
        .arg("-no-pdf")
        .arg(format!("-fmt={fmt_name}"))
        .arg("smoke.tex")
        .output();

    let smoke_ok = matches!(smoke_out, Ok(ref o) if o.status.success());
    if !smoke_ok {
        return false;
    }

    let target_fmt = fmt_dir.join(format!("{fmt_name}.fmt"));
    if fs::rename(&built_fmt, &target_fmt).is_err() {
        if fs::copy(&built_fmt, &target_fmt).is_err() {
            return false;
        }
    }
    true
}

fn ensure_xelatex_fmt(
    flavor: FmtFlavor,
    runtime_dir: Option<&Path>,
    direct_fonts_dir: Option<&Path>,
    verbose: bool,
) -> Option<CachedFmt> {
    let engine_sig = xelatex_version_sig(runtime_dir)?;
    let user_fmt_dir = user_cache_root().join("fmt");
    let sys_fmt_dir = system_fmt_dir(runtime_dir);

    // 1. Fast path: check already-built format in user cache or read-only runtime/system cache
    for tier in FmtTier::all_in_priority_order() {
        let name = fmt_key_for_tier(&engine_sig, tier, flavor);
        let user_path = user_fmt_dir.join(format!("{name}.fmt"));
        if user_path.is_file() {
            return Some(CachedFmt {
                name,
                dir: user_fmt_dir,
                tier,
                flavor,
                writable: true,
            });
        }
        if let Some(ref sys_dir) = sys_fmt_dir {
            let sys_path = sys_dir.join(format!("{name}.fmt"));
            if sys_path.is_file() {
                return Some(CachedFmt {
                    name,
                    dir: sys_dir.clone(),
                    tier,
                    flavor,
                    writable: false,
                });
            }
        }
    }

    // 2. Slow path (runs once per TeX Live / gostdoc version): build and verify .fmt
    for tier in FmtTier::all_in_priority_order() {
        let name = fmt_key_for_tier(&engine_sig, tier, flavor);
        let skip_marker = user_fmt_dir.join(format!("{name}.skip"));
        if skip_marker.is_file() {
            continue;
        }
        if verbose {
            eprintln!("Подготовка кэша XeLaTeX ({}-{})...", tier.id(), flavor.id());
        }
        if try_build_fmt_tier(
            &user_fmt_dir,
            &name,
            tier,
            flavor,
            runtime_dir,
            direct_fonts_dir,
        ) {
            return Some(CachedFmt {
                name,
                dir: user_fmt_dir,
                tier,
                flavor,
                writable: true,
            });
        }
        let _ = fs::create_dir_all(&user_fmt_dir);
        let _ = fs::write(&skip_marker, b"skip\n");
    }

    None
}

fn aux_cache_dir_for(md_path: &Path) -> PathBuf {
    let key = fnv1a64_hex(md_path.to_string_lossy().as_bytes());
    user_cache_root().join("aux").join(key)
}

fn seed_aux_from_cache(aux_dir: &Path, work_dir: &Path) -> bool {
    if !aux_dir.is_dir() {
        return false;
    }
    let mut copied_any = false;
    for name in AUX_CACHE_FILES {
        let src = aux_dir.join(name);
        if src.is_file() {
            if fs::copy(&src, work_dir.join(name)).is_ok() {
                copied_any = true;
            }
        }
    }
    copied_any
}

fn save_aux_to_cache(work_dir: &Path, aux_dir: &Path) {
    if fs::create_dir_all(aux_dir).is_err() {
        return;
    }
    for name in AUX_CACHE_FILES {
        let src = work_dir.join(name);
        let dst = aux_dir.join(name);
        if src.is_file() {
            let _ = fs::copy(&src, &dst);
        } else {
            let _ = fs::remove_file(&dst);
        }
    }
}

fn clear_work_aux(work_dir: &Path) {
    for name in AUX_CACHE_FILES {
        let _ = fs::remove_file(work_dir.join(name));
    }
}

fn snapshot_aux_state(work_dir: &Path) -> Vec<Option<Vec<u8>>> {
    AUX_CACHE_FILES
        .iter()
        .map(|name| fs::read(work_dir.join(name)).ok())
        .collect()
}

fn is_format_error(stdout: &str, stderr: &str) -> bool {
    let combined_check = |s: &str| {
        s.contains("Fatal format file error")
            || s.contains("I'm stymied")
            || s.contains("I can't find the format file")
            || s.contains("Cannot find the format file")
    };
    combined_check(stdout) || combined_check(stderr)
}

fn shell_single_quote(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "'\\''")
}

/// Builds an explicit `-output-driver` command for XeLaTeX so `xdvipdfmx` runs directly via the
/// bundled `ld-linux.so` + `lib/` with fast `-z 1` compression (never falling back to an unwrapped
/// ELF binary or host glibc).
fn portable_xdvipdfmx_driver(runtime_dir: Option<&Path>) -> Option<String> {
    let rt = runtime_dir?;
    let ld = rt.join("lib").join("ld-linux.so");
    let lib_dir = rt.join("lib");
    let xdv_new = rt.join("libexec").join("xdv").join("xdvipdfmx");
    let xdv_old = rt.join("libexec").join("xdvipdfmx");
    let xdv = if xdv_new.is_file() {
        xdv_new
    } else if xdv_old.is_file() {
        xdv_old
    } else {
        return None;
    };
    if !ld.is_file() {
        return None;
    }
    Some(format!(
        "'{}' --library-path '{}' '{}' -q -E -z 1",
        shell_single_quote(&ld),
        shell_single_quote(&lib_dir),
        shell_single_quote(&xdv),
    ))
}

fn run_latex_pass(
    engine: LatexEngine,
    runtime_dir: Option<&Path>,
    work_dir: &Path,
    tex_file: &Path,
    fmt: Option<&CachedFmt>,
    draft: bool,
) -> std::io::Result<Output> {
    let mut cmd = build_engine_command(engine, runtime_dir);
    if let Some(f) = fmt {
        cmd.env("TEXFORMATS", build_texformats_env(&f.dir));
        cmd.arg(format!("-fmt={}", f.name));
    }
    cmd.arg("-no-shell-escape")
        .arg("-interaction=nonstopmode")
        .arg("-halt-on-error");
    if draft {
        cmd.arg(engine.draft_arg());
    } else if engine == LatexEngine::Xelatex {
        if let Some(driver) = portable_xdvipdfmx_driver(runtime_dir) {
            cmd.arg(format!("-output-driver={driver}"));
        }
    }
    cmd.arg("-output-directory").arg(work_dir).arg(tex_file);
    cmd.output()
}

fn print_latex_failure(
    engine_bin: &str,
    pass: u8,
    passes: u8,
    out: &Output,
    tex_code: &str,
    out_pdf: &Path,
    keep_tex: bool,
) {
    let last_stdout = String::from_utf8_lossy(&out.stdout);
    let last_stderr = String::from_utf8_lossy(&out.stderr);
    eprintln!("ERROR: {engine_bin} failed on pass {pass}/{passes}:");
    let log_lines: Vec<&str> = last_stdout.lines().collect();
    let start = log_lines.len().saturating_sub(40);
    for ln in &log_lines[start..] {
        eprintln!("  {ln}");
    }
    if !last_stderr.trim().is_empty() {
        eprintln!("{last_stderr}");
    }
    if !keep_tex {
        let debug_tex = out_pdf.with_extension("tex");
        let _ = fs::write(&debug_tex, tex_code);
        eprintln!("Сохранён отладочный файл: {}", debug_tex.display());
    }
}

fn compile_pdf(input: &Path, opts: &BuildOpts) -> i32 {
    let total_start = Instant::now();
    let show_timings = opts.timings
        || matches!(
            env::var("GOSTDOC_TIMINGS").ok().as_deref(),
            Some("1" | "true" | "TRUE" | "yes")
        );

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

    let lint_start = Instant::now();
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
    let lint_ms = lint_start.elapsed().as_millis();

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

    let tex_start = Instant::now();
    let tex_code = match generate_latex_from_file(&md_path) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ERROR: {e}");
            return 1;
        }
    };
    let tex_ms = tex_start.elapsed().as_millis();

    if opts.keep_tex {
        let kept_tex = out_pdf.with_extension("tex");
        if let Err(e) = fs::write(&kept_tex, &tex_code) {
            eprintln!("WARNING: Не удалось сохранить '{}': {e}", kept_tex.display());
        }
    }

    // Build inside an isolated temporary directory so .aux/.log/.toc/.out never pollute the workspace
    let pid = process::id();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stem = out_pdf
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("report");
    let work_dir = env::temp_dir().join(format!("gostdoc-build-{pid}-{ts}-{stem}"));
    if let Err(e) = fs::create_dir_all(&work_dir) {
        eprintln!("ERROR: Не удалось создать временный каталог: {e}");
        return 1;
    }
    let _guard = TempDirGuard(work_dir.clone());

    let tmp_tex = work_dir.join("document.tex");
    let tmp_pdf = work_dir.join("document.pdf");

    let runtime_dir = resolve_portable_runtime_dir();
    let direct_fonts_dir = portable_direct_fonts_dir(runtime_dir.as_deref());
    let flavor = if tex_has_math(&tex_code) {
        FmtFlavor::Math
    } else {
        FmtFlavor::NoMath
    };

    let fmt_start = Instant::now();
    let mut active_fmt: Option<CachedFmt> = if opts.engine == LatexEngine::Xelatex && !opts.no_fmt {
        ensure_xelatex_fmt(
            flavor,
            runtime_dir.as_deref(),
            direct_fonts_dir.as_deref(),
            false,
        )
    } else {
        None
    };
    let fmt_ms = fmt_start.elapsed().as_millis();

    let write_compile_tex = |fmt_opt: Option<&CachedFmt>| -> std::io::Result<()> {
        if let Some(fmt) = fmt_opt {
            if let Some(body) = body_from_full_tex(&tex_code) {
                let mut fast_tex = fmt
                    .tier
                    .runtime_header(fmt.flavor, direct_fonts_dir.as_deref());
                fast_tex.push('\n');
                fast_tex.push_str(body);
                return fs::write(&tmp_tex, fast_tex);
            }
        }
        fs::write(&tmp_tex, &tex_code)
    };

    if let Err(e) = write_compile_tex(active_fmt.as_ref()) {
        eprintln!("ERROR: Не удалось записать '{}': {e}", tmp_tex.display());
        return 1;
    }

    let aux_dir = aux_cache_dir_for(&md_path);
    let mut seeded_from_cache = if !opts.no_cache {
        seed_aux_from_cache(&aux_dir, &work_dir)
    } else {
        false
    };

    let engine_bin = opts.engine.bin_name();
    let passes = opts.passes.max(1);
    let static_multipass = tex_needs_multipass(&tex_code);

    let mut pass: u8 = 1;
    let mut retried_clean_aux = false;
    let mut retried_without_fmt = false;
    let mut pass_timings: Vec<String> = Vec::new();

    while pass <= passes {
        let is_final = pass == passes;
        // Skip heavy xdvipdfmx PDF/image encoding on intermediate cold passes
        let use_draft = !is_final && !seeded_from_cache && static_multipass;
        let pre_aux = if !use_draft && !is_final {
            Some(snapshot_aux_state(&work_dir))
        } else {
            None
        };

        let pass_start = Instant::now();
        let output = run_latex_pass(
            opts.engine,
            runtime_dir.as_deref(),
            &work_dir,
            &tmp_tex,
            active_fmt.as_ref(),
            use_draft,
        );
        let pass_ms = pass_start.elapsed().as_millis();

        match output {
            Ok(out) => {
                let stdout_str = String::from_utf8_lossy(&out.stdout);
                let stderr_str = String::from_utf8_lossy(&out.stderr);

                if !out.status.success() {
                    // Self-heal 1: stale/incompatible .fmt -> remove and transparently compile full .tex
                    if active_fmt.is_some()
                        && !retried_without_fmt
                        && is_format_error(&stdout_str, &stderr_str)
                    {
                        if let Some(ref f) = active_fmt {
                            if f.writable {
                                let _ = fs::remove_file(f.dir.join(format!("{}.fmt", f.name)));
                            }
                        }
                        active_fmt = None;
                        retried_without_fmt = true;
                        if let Err(e) = write_compile_tex(None) {
                            eprintln!("ERROR: Не удалось записать '{}': {e}", tmp_tex.display());
                            return 1;
                        }
                        clear_work_aux(&work_dir);
                        seeded_from_cache = false;
                        pass = 1;
                        pass_timings.clear();
                        continue;
                    }

                    // Self-heal 2: stale cached .aux/.toc caused a pass-1 error -> wipe and retry clean
                    if seeded_from_cache && !retried_clean_aux {
                        retried_clean_aux = true;
                        seeded_from_cache = false;
                        clear_work_aux(&work_dir);
                        let _ = fs::remove_dir_all(&aux_dir);
                        pass = 1;
                        pass_timings.clear();
                        continue;
                    }

                    print_latex_failure(
                        engine_bin,
                        pass,
                        passes,
                        &out,
                        &tex_code,
                        &out_pdf,
                        opts.keep_tex,
                    );
                    return out.status.code().unwrap_or(1);
                }

                let mode_tag = if use_draft { "no-pdf" } else { "pdf" };
                pass_timings.push(format!("pass{pass}({mode_tag})={pass_ms}ms"));

                // Early exit when a non-draft pass produced PDF and .aux/.toc are completely converged
                if let Some(before) = pre_aux {
                    let after = snapshot_aux_state(&work_dir);
                    if before == after && !log_requests_rerun(&stdout_str) && tmp_pdf.is_file() {
                        break;
                    }
                    seeded_from_cache = false;
                }
            }
            Err(e) => {
                eprintln!(
                    "ERROR: Не удалось запустить '{engine_bin}': {e}. Запустите `bash install.sh` для установки автономного комплекта."
                );
                return 127;
            }
        }

        pass += 1;
    }

    if !tmp_pdf.is_file() {
        eprintln!("ERROR: {engine_bin} завершился без создания PDF.");
        return 1;
    }

    if !opts.no_cache {
        save_aux_to_cache(&work_dir, &aux_dir);
    }

    if let Err(e) = fs::copy(&tmp_pdf, &out_pdf) {
        eprintln!(
            "ERROR: Не удалось скопировать PDF в '{}': {e}",
            out_pdf.display()
        );
        return 1;
    }

    if show_timings {
        let fmt_label = match &active_fmt {
            Some(f) => format!("{}-{}", f.tier.id(), f.flavor.id()),
            None => "none".to_string(),
        };
        let font_mode = if direct_fonts_dir.is_some() {
            "direct"
        } else {
            "fontconfig"
        };
        eprintln!(
            "TIMINGS: lint={}ms | tex={}ms | fmt={}ms ({}, fonts={}) | {} | total={}ms",
            lint_ms,
            tex_ms,
            fmt_ms,
            fmt_label,
            font_mode,
            pass_timings.join(" | "),
            total_start.elapsed().as_millis()
        );
    }

    println!("PDF OK: {}", out_pdf.display());
    0
}

fn run_warmup(clear: bool) -> i32 {
    let root = user_cache_root();
    if clear {
        if root.exists() {
            if let Err(e) = fs::remove_dir_all(&root) {
                eprintln!("ERROR: Не удалось очистить кэш '{}': {e}", root.display());
                return 1;
            }
            println!("CACHE CLEARED: {}", root.display());
        } else {
            println!("CACHE EMPTY: {}", root.display());
        }
        return 0;
    }

    let runtime_dir = resolve_portable_runtime_dir();
    let direct_fonts_dir = portable_direct_fonts_dir(runtime_dir.as_deref());
    let mut ok_count = 0usize;

    for flavor in [FmtFlavor::NoMath, FmtFlavor::Math] {
        let started = Instant::now();
        match ensure_xelatex_fmt(
            flavor,
            runtime_dir.as_deref(),
            direct_fonts_dir.as_deref(),
            true,
        ) {
            Some(fmt) => {
                let ms = started.elapsed().as_millis();
                println!(
                    "FMT OK: {} (tier={}-{}, {} ms, {})",
                    fmt.name,
                    fmt.tier.id(),
                    fmt.flavor.id(),
                    ms,
                    fmt.dir.display()
                );
                ok_count += 1;
            }
            None => {
                eprintln!(
                    "WARNING: Не удалось создать .fmt для режима {} (сборка PDF продолжит работать в обычном режиме).",
                    flavor.id()
                );
            }
        }
    }

    if ok_count > 0 { 0 } else { 1 }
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
        Some(p) => {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                env::current_dir().unwrap_or_default().join(p)
            }
        }
        None => md_path.with_extension("tex"),
    };
    if let Some(parent) = out_tex.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("ERROR: Не удалось создать каталог '{}': {e}", parent.display());
                return 1;
            }
        }
    }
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
        Some(Commands::Warmup { clear }) => run_warmup(clear),
        None => {
            if let Some(input) = cli.input {
                compile_pdf(&input, &cli.build_opts)
            } else {
                eprintln!(
                    "Использование: gostdoc <report.md> [-o out.pdf] [--keep-tex] [--no-lint] [--no-fmt] [--no-cache] [--timings]"
                );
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
        let c1 = Cli::try_parse_from([
            "gostdoc",
            "report.md",
            "-o",
            "out.pdf",
            "--keep-tex",
            "--no-fmt",
            "--no-cache",
            "--timings",
        ])
        .expect("direct build args should parse");
        assert!(c1.command.is_none());
        assert_eq!(c1.input, Some(PathBuf::from("report.md")));
        assert_eq!(c1.build_opts.output, Some(PathBuf::from("out.pdf")));
        assert!(c1.build_opts.keep_tex);
        assert!(c1.build_opts.no_fmt);
        assert!(c1.build_opts.no_cache);
        assert!(c1.build_opts.timings);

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

        let c6 = Cli::try_parse_from(["gostdoc", "report.md", "--engine", "lualatex"])
            .expect("allowed engine lualatex should parse");
        assert_eq!(c6.build_opts.engine, LatexEngine::Lualatex);

        assert!(
            Cli::try_parse_from(["gostdoc", "report.md", "--engine", "/bin/sh"]).is_err(),
            "arbitrary executable must be rejected by --engine allowlist"
        );

        let c7 = Cli::try_parse_from(["gostdoc", "warmup"]).expect("warmup should parse");
        assert!(matches!(c7.command, Some(Commands::Warmup { clear: false })));

        let c8 = Cli::try_parse_from(["gostdoc", "warmup", "--clear"])
            .expect("warmup --clear should parse");
        assert!(matches!(c8.command, Some(Commands::Warmup { clear: true })));
    }
}
