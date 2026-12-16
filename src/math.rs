use crate::typography::LONG_NUM_MIN;

/// Maps common Unicode math/Greek/superscript characters typed directly in Obsidian
/// into native LaTeX commands so XeLaTeX math mode always compiles cleanly.
fn map_unicode_math_char(ch: char) -> Option<&'static str> {
    Some(match ch {
        // Lowercase Greek
        'α' => r"\alpha ",
        'β' => r"\beta ",
        'γ' => r"\gamma ",
        'δ' => r"\delta ",
        'ε' => r"\varepsilon ",
        'ϵ' => r"\epsilon ",
        'ζ' => r"\zeta ",
        'η' => r"\eta ",
        'θ' => r"\theta ",
        'ϑ' => r"\vartheta ",
        'ι' => r"\iota ",
        'κ' => r"\kappa ",
        'λ' => r"\lambda ",
        'μ' => r"\mu ",
        'ν' => r"\nu ",
        'ξ' => r"\xi ",
        'π' => r"\pi ",
        'ρ' => r"\rho ",
        'σ' => r"\sigma ",
        'ς' => r"\varsigma ",
        'τ' => r"\tau ",
        'υ' => r"\upsilon ",
        'φ' => r"\varphi ",
        'ϕ' => r"\phi ",
        'χ' => r"\chi ",
        'ψ' => r"\psi ",
        'ω' => r"\omega ",
        // Uppercase Greek
        'Γ' => r"\Gamma ",
        'Δ' => r"\Delta ",
        'Θ' => r"\Theta ",
        'Λ' => r"\Lambda ",
        'Ξ' => r"\Xi ",
        'Π' => r"\Pi ",
        'Σ' => r"\Sigma ",
        'Φ' => r"\Phi ",
        'Ψ' => r"\Psi ",
        'Ω' => r"\Omega ",
        // Operators & relations
        '−' => "-",
        '–' => "-",
        '·' | '∙' | '‧' => r"\cdot ",
        '×' => r"\times ",
        '÷' => r"\div ",
        '±' => r"\pm ",
        '∓' => r"\mp ",
        '≈' => r"\approx ",
        '≠' => r"\neq ",
        '≡' => r"\equiv ",
        '≤' => r"\le ",
        '≥' => r"\ge ",
        '≪' => r"\ll ",
        '≫' => r"\gg ",
        '∞' => r"\infty ",
        '°' => r"^{\circ}",
        '→' => r"\to ",
        '←' => r"\leftarrow ",
        '⇒' => r"\Rightarrow ",
        '⇔' => r"\Leftrightarrow ",
        '∈' => r"\in ",
        '∉' => r"\notin ",
        '⊂' => r"\subset ",
        '⊆' => r"\subseteq ",
        '∪' => r"\cup ",
        '∩' => r"\cap ",
        '∀' => r"\forall ",
        '∃' => r"\exists ",
        '∂' => r"\partial ",
        '∇' => r"\nabla ",
        '∑' => r"\sum ",
        '∏' => r"\prod ",
        '∫' => r"\int ",
        '√' => r"\sqrt ",
        // Common Unicode superscripts pasted in Obsidian notes
        '⁰' => "^{0}",
        '¹' => "^{1}",
        '²' => "^{2}",
        '³' => "^{3}",
        '⁴' => "^{4}",
        '⁵' => "^{5}",
        '⁶' => "^{6}",
        '⁷' => "^{7}",
        '⁸' => "^{8}",
        '⁹' => "^{9}",
        'ᵉ' => "^{e}",
        'ᵈ' => "^{d}",
        'ⁿ' => "^{n}",
        'ᵐ' => "^{m}",
        'ᵏ' => "^{k}",
        'ⁱ' => "^{i}",
        // Common Unicode subscripts
        '₀' => "_{0}",
        '₁' => "_{1}",
        '₂' => "_{2}",
        '₃' => "_{3}",
        '₄' => "_{4}",
        '₅' => "_{5}",
        '₆' => "_{6}",
        '₇' => "_{7}",
        '₈' => "_{8}",
        '₉' => "_{9}",
        _ => return None,
    })
}

fn is_cyrillic(ch: char) -> bool {
    matches!(ch, 'А'..='Я' | 'а'..='я' | 'Ё' | 'ё')
}

/// Checks if the expression contains a bare integer of >= LONG_NUM_MIN digits
/// (such as 1024-bit RSA keys) outside nested braces/commands.
pub fn contains_long_number(expr: &str) -> bool {
    let mut run = 0usize;
    for ch in expr.chars() {
        if ch.is_ascii_digit() {
            run += 1;
            if run >= LONG_NUM_MIN {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Lightly normalizes Obsidian LaTeX math for native XeLaTeX compilation (zero translation!):
/// - Leaves all standard LaTeX commands untouched (`\frac`, `\text`, `\operatorname`, `\begin{cases}`, etc.)
/// - Preserves contents of `\text{...}` / `\mbox{...}` / `\operatorname{...}` verbatim
/// - Wraps bare Cyrillic runs outside `\text{...}` in `\text{...}` so XeLaTeX renders Russian words/subscripts cleanly
/// - Converts raw Unicode math/Greek/superscript chars (`φ`, `−`, `≡`, `ᵉ`, `ᵈ`, `°`, etc.) into native LaTeX
/// - Converts decimal `.` between digits into `{,}` (GOST decimal comma, no trailing math space)
pub fn prepare_latex_math(expr: &str) -> String {
    let chars: Vec<char> = expr.trim().chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(expr.len() + 32);
    let mut i = 0;

    while i < n {
        let ch = chars[i];

        // LaTeX commands: pass straight through; keep \text{...}/\mbox{...}/\operatorname{...} body verbatim
        if ch == '\\' {
            if i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
                let start = i;
                i += 1;
                while i < n && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let cmd: String = chars[start..i].iter().collect();
                out.push_str(&cmd);

                if matches!(
                    cmd.as_str(),
                    r"\text" | r"\mbox" | r"\textrm" | r"\textbf" | r"\textit" | r"\operatorname"
                ) {
                    // Copy optional whitespace + balanced {...} verbatim (with decimal dot untouched)
                    while i < n && chars[i].is_whitespace() {
                        out.push(chars[i]);
                        i += 1;
                    }
                    if i < n && chars[i] == '{' {
                        let mut d = 0usize;
                        while i < n {
                            let c = chars[i];
                            if c == '\\' && i + 1 < n {
                                out.push(c);
                                out.push(chars[i + 1]);
                                i += 2;
                                continue;
                            }
                            if c == '{' {
                                d += 1;
                            } else if c == '}' {
                                d -= 1;
                            }
                            out.push(c);
                            i += 1;
                            if d == 0 {
                                break;
                            }
                        }
                    }
                }
                continue;
            } else if i + 1 < n {
                out.push(ch);
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
        }

        // Bare Cyrillic words in math mode -> \text{...}
        if is_cyrillic(ch) {
            let start = i;
            while i < n && (is_cyrillic(chars[i]) || chars[i] == '.' && i + 1 < n && is_cyrillic(chars[i + 1])) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push_str(r"\text{");
            out.push_str(&word);
            out.push('}');
            continue;
        }

        // Raw Unicode math symbols / Greek / superscripts
        if let Some(mapped) = map_unicode_math_char(ch) {
            out.push_str(mapped);
            i += 1;
            continue;
        }

        // Digit runs: handle decimal `.` -> `{,}`
        if ch.is_ascii_digit() {
            let start = i;
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            let run: String = chars[start..i].iter().collect();

            // Check if followed by decimal `.` + digits
            if i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                out.push_str(&run);
                out.push_str("{,}");
                i += 1; // skip '.'
                continue;
            }

            out.push_str(&run);
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

/// Renders a LaTeX math expression that may contain ultra-long (>=16-digit) integers
/// by exiting math mode for `\seqsplit{...}` so XeLaTeX breaks digits cleanly across lines.
pub fn render_breakable_math(expr: &str) -> String {
    let trimmed = expr.trim();
    if !contains_long_number(trimmed) {
        return format!("${}$", prepare_latex_math(trimmed));
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();
    let mut segs: Vec<(bool, String)> = Vec::new(); // (is_long_num, content)
    let mut cur_math = String::new();
    let mut brace_depth = 0usize;
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\\' && i + 1 < n {
            cur_math.push(ch);
            cur_math.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if ch == '{' {
            brace_depth += 1;
            cur_math.push(ch);
            i += 1;
            continue;
        }
        if ch == '}' {
            brace_depth = brace_depth.saturating_sub(1);
            cur_math.push(ch);
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() && brace_depth == 0 {
            let start = i;
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            let run: String = chars[start..i].iter().collect();
            let prev_is_script = {
                let mut k = start;
                while k > 0 && chars[k - 1].is_whitespace() {
                    k -= 1;
                }
                k > 0 && (chars[k - 1] == '^' || chars[k - 1] == '_')
            };
            let is_decimal = i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit();
            if run.len() >= LONG_NUM_MIN && !prev_is_script && !is_decimal {
                if !cur_math.trim().is_empty() {
                    segs.push((false, cur_math.clone()));
                }
                cur_math.clear();
                segs.push((true, run));
                continue;
            }
            cur_math.push_str(&run);
            continue;
        }
        cur_math.push(ch);
        i += 1;
    }
    if !cur_math.trim().is_empty() {
        segs.push((false, cur_math));
    }

    let mut out = String::new();
    for (idx, (is_num, val)) in segs.iter().enumerate() {
        if *is_num {
            if idx > 0 {
                out.push_str(r"\hspace{0.22em}");
            }
            out.push_str(r"\seqsplit{");
            out.push_str(val);
            out.push('}');
            if idx + 1 < segs.len() {
                out.push_str(r"\hspace{0.22em}");
            }
        } else {
            let norm = prepare_latex_math(val);
            if !norm.is_empty() {
                out.push('$');
                out.push_str(&norm);
                out.push('$');
            }
        }
    }
    out
}

/// Checks if a display math expression already starts a multi-line LaTeX alignment environment.
pub fn has_alignment_env(expr: &str) -> bool {
    let trimmed = expr.trim();
    trimmed.contains(r"\begin{aligned}")
        || trimmed.contains(r"\begin{align")
        || trimmed.contains(r"\begin{gather")
        || trimmed.contains(r"\begin{multline")
        || trimmed.contains(r"\begin{split}")
        || trimmed.contains(r"\begin{cases}")
}

/// Checks if a display equation contains top-level `\\` line breaks outside `\begin{...}...\end{...}`.
pub fn has_top_level_linebreak(expr: &str) -> bool {
    let mut env_depth = 0usize;
    let bytes = expr.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    while i < n {
        if expr[i..].starts_with(r"\begin{") {
            env_depth += 1;
            i += 7;
            continue;
        }
        if expr[i..].starts_with(r"\end{") {
            env_depth = env_depth.saturating_sub(1);
            i += 5;
            continue;
        }
        if env_depth == 0 && i + 1 < n && bytes[i] == b'\\' && bytes[i + 1] == b'\\' {
            return true;
        }
        i += 1;
    }
    false
}
