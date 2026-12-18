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
        _ => return None,
    })
}

fn unicode_superscript_char(ch: char) -> Option<char> {
    Some(match ch {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁺' => '+',
        '⁻' => '-',
        '⁼' => '=',
        '⁽' => '(',
        '⁾' => ')',
        'ᵉ' => 'e',
        'ᵈ' => 'd',
        'ⁿ' => 'n',
        'ᵐ' => 'm',
        'ᵏ' => 'k',
        'ⁱ' => 'i',
        _ => return None,
    })
}

fn unicode_subscript_char(ch: char) -> Option<char> {
    Some(match ch {
        '₀' => '0',
        '₁' => '1',
        '₂' => '2',
        '₃' => '3',
        '₄' => '4',
        '₅' => '5',
        '₆' => '6',
        '₇' => '7',
        '₈' => '8',
        '₉' => '9',
        '₊' => '+',
        '₋' => '-',
        '₌' => '=',
        '₍' => '(',
        '₎' => ')',
        _ => return None,
    })
}

fn is_cyrillic(ch: char) -> bool {
    matches!(ch, 'А'..='Я' | 'а'..='я' | 'Ё' | 'ё')
}

/// Splits a LaTeX expression into segments `(is_long_num, text)` only when a bare integer
/// of >= LONG_NUM_MIN digits appears at top level (outside `{...}`, `\left...\right`,
/// `\begin...\end`, scripts `^`/`_`, and decimal numbers).
fn split_breakable_long_numbers(expr: &str) -> Option<Vec<(bool, String)>> {
    let trimmed = expr.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();
    let mut segs: Vec<(bool, String)> = Vec::new();
    let mut cur_math = String::new();
    let mut brace_depth = 0usize;
    let mut lr_depth = 0usize;
    let mut env_depth = 0usize;
    let mut has_long = false;
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\\' {
            if i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
                let start = i;
                i += 1;
                while i < n && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let cmd: String = chars[start..i].iter().collect();
                match cmd.as_str() {
                    r"\left" => lr_depth += 1,
                    r"\right" => lr_depth = lr_depth.saturating_sub(1),
                    r"\begin" => env_depth += 1,
                    r"\end" => env_depth = env_depth.saturating_sub(1),
                    _ => {}
                }
                cur_math.push_str(&cmd);
                continue;
            } else if i + 1 < n {
                cur_math.push(ch);
                cur_math.push(chars[i + 1]);
                i += 2;
                continue;
            }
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
        if ch.is_ascii_digit() && brace_depth == 0 && lr_depth == 0 && env_depth == 0 {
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
            let prev_is_decimal = (start > 0 && (chars[start - 1] == '.' || chars[start - 1] == ','))
                || (start >= 3
                    && chars[start - 3] == '{'
                    && chars[start - 2] == ','
                    && chars[start - 1] == '}');
            let next_is_decimal = (i + 1 < n
                && (chars[i] == '.' || chars[i] == ',')
                && chars[i + 1].is_ascii_digit())
                || (i + 3 < n
                    && chars[i] == '{'
                    && chars[i + 1] == ','
                    && chars[i + 2] == '}'
                    && chars[i + 3].is_ascii_digit());
            if run.len() >= LONG_NUM_MIN && !prev_is_script && !prev_is_decimal && !next_is_decimal
            {
                if !cur_math.trim().is_empty() {
                    segs.push((false, cur_math.clone()));
                }
                cur_math.clear();
                segs.push((true, run));
                has_long = true;
                continue;
            }
            cur_math.push_str(&run);
            continue;
        }
        cur_math.push(ch);
        i += 1;
    }

    if !has_long {
        return None;
    }
    if !cur_math.trim().is_empty() {
        segs.push((false, cur_math));
    }
    Some(segs)
}

/// Checks if the expression contains a top-level breakable bare integer of >= LONG_NUM_MIN digits
/// (such as 1024-bit RSA keys) outside nested braces, `\left...\right`, `\begin...\end`, scripts, and decimals.
pub fn contains_long_number(expr: &str) -> bool {
    !has_top_level_linebreak(expr) && split_breakable_long_numbers(expr).is_some()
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
                    r"\text"
                        | r"\mbox"
                        | r"\textrm"
                        | r"\textbf"
                        | r"\textit"
                        | r"\texttt"
                        | r"\textsf"
                        | r"\operatorname"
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

        // Bare Cyrillic words in math mode -> \text{...} (wrapped in {...} if right after _ or ^)
        if is_cyrillic(ch) {
            let start = i;
            while i < n
                && (is_cyrillic(chars[i])
                    || (chars[i] == '.' && i + 1 < n && is_cyrillic(chars[i + 1])))
            {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let needs_braces = out
                .trim_end()
                .chars()
                .last()
                .is_some_and(|c| c == '_' || c == '^');
            if needs_braces {
                out.push_str(r"{\text{");
                out.push_str(&word);
                out.push_str("}}");
            } else {
                out.push_str(r"\text{");
                out.push_str(&word);
                out.push('}');
            }
            continue;
        }

        // Consecutive Unicode superscripts (e.g. 10⁻³, x²³, Mᵉ) grouped into a single ^{...}
        if unicode_superscript_char(ch).is_some() {
            out.push_str("^{");
            while i < n {
                if let Some(mapped) = unicode_superscript_char(chars[i]) {
                    out.push(mapped);
                    i += 1;
                } else {
                    break;
                }
            }
            out.push('}');
            continue;
        }

        // Consecutive Unicode subscripts (e.g. a₁₂, x₋₁) grouped into a single _{...}
        if unicode_subscript_char(ch).is_some() {
            out.push_str("_{");
            while i < n {
                if let Some(mapped) = unicode_subscript_char(chars[i]) {
                    out.push(mapped);
                    i += 1;
                } else {
                    break;
                }
            }
            out.push('}');
            continue;
        }

        // Raw Unicode math symbols / Greek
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
    let Some(segs) = split_breakable_long_numbers(trimmed) else {
        return format!("${}$", prepare_latex_math(trimmed));
    };

    let rel_tail = |s: &str| -> bool {
        let t = s.trim_end();
        t.ends_with('=')
            || t.ends_with('<')
            || t.ends_with('>')
            || t.ends_with(r"\approx")
            || t.ends_with(r"\equiv")
            || t.ends_with(r"\le")
            || t.ends_with(r"\leq")
            || t.ends_with(r"\ge")
            || t.ends_with(r"\geq")
            || t.ends_with(r"\neq")
            || t.ends_with(r"\ne")
    };
    let rel_head = |s: &str| -> bool {
        let t = s.trim_start();
        t.starts_with('=')
            || t.starts_with('<')
            || t.starts_with('>')
            || t.starts_with(r"\approx")
            || t.starts_with(r"\equiv")
            || t.starts_with(r"\le")
            || t.starts_with(r"\leq")
            || t.starts_with(r"\ge")
            || t.starts_with(r"\geq")
            || t.starts_with(r"\neq")
            || t.starts_with(r"\ne")
    };
    let bin_tail = |s: &str| -> bool {
        let t = s.trim_end();
        t.ends_with('+')
            || t.ends_with('-')
            || t.ends_with(r"\cdot")
            || t.ends_with(r"\times")
            || t.ends_with(r"\pm")
            || t.ends_with(r"\mp")
    };
    let bin_head = |s: &str| -> bool {
        let t = s.trim_start();
        t.starts_with('+')
            || t.starts_with('-')
            || t.starts_with(r"\cdot")
            || t.starts_with(r"\times")
            || t.starts_with(r"\pm")
            || t.starts_with(r"\mp")
    };

    let mut out = String::new();
    for (idx, (is_num, val)) in segs.iter().enumerate() {
        if *is_num {
            out.push_str(r"\seqsplit{");
            out.push_str(val);
            out.push('}');
        } else {
            let norm = prepare_latex_math(val);
            if norm.is_empty() {
                continue;
            }
            let prev_is_num = idx > 0 && segs[idx - 1].0;
            let next_is_num = idx + 1 < segs.len() && segs[idx + 1].0;

            let starts_script = norm.starts_with('^') || norm.starts_with('_');
            if prev_is_num {
                if starts_script {
                    out.push_str(r"\nolinebreak");
                } else if rel_head(&norm) {
                    out.push_str(r"\hspace{0.28em}");
                } else if bin_head(&norm) {
                    out.push_str(r"\hspace{0.22em}");
                } else if !norm.starts_with(',') && !norm.starts_with(';') && !norm.starts_with(')') && !norm.starts_with(']') {
                    out.push_str(r"\hspace{0.18em}");
                }
            }

            out.push('$');
            if starts_script && prev_is_num {
                out.push_str("{}");
            }
            out.push_str(&norm);
            out.push('$');

            if next_is_num {
                if rel_tail(&norm) {
                    out.push_str(r"\hspace{0.28em}");
                } else if bin_tail(&norm) {
                    out.push_str(r"\hspace{0.22em}");
                } else if norm.ends_with(',') || norm.ends_with(';') {
                    out.push_str(r"\hspace{0.17em}");
                } else if !norm.ends_with('(') && !norm.ends_with('[') {
                    out.push_str(r"\hspace{0.18em}");
                }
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
        if bytes[i..].starts_with(br"\begin{") {
            env_depth += 1;
            i += 7;
            continue;
        }
        if bytes[i..].starts_with(br"\end{") {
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

/// Splits a prepared LaTeX expression at top-level operators outside `{...}`, `\left...\right`,
/// `\begin...\end`, and `(...)`/`[...]`.
fn split_latex_top_level(expr: &str, include_binary: bool) -> (Vec<String>, Vec<String>) {
    let chars: Vec<char> = expr.chars().collect();
    let n = chars.len();
    let mut parts: Vec<String> = Vec::new();
    let mut ops: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut lr_depth = 0usize;
    let mut env_depth = 0usize;
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\\' {
            if i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
                let start = i;
                i += 1;
                while i < n && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let cmd: String = chars[start..i].iter().collect();
                match cmd.as_str() {
                    r"\left" => {
                        lr_depth += 1;
                        buf.push_str(&cmd);
                        continue;
                    }
                    r"\right" => {
                        lr_depth = lr_depth.saturating_sub(1);
                        buf.push_str(&cmd);
                        continue;
                    }
                    r"\begin" => {
                        env_depth += 1;
                        buf.push_str(&cmd);
                        continue;
                    }
                    r"\end" => {
                        env_depth = env_depth.saturating_sub(1);
                        buf.push_str(&cmd);
                        continue;
                    }
                    _ => {}
                }
                let is_rel_cmd = matches!(
                    cmd.as_str(),
                    r"\approx" | r"\equiv" | r"\le" | r"\leq" | r"\ge" | r"\geq" | r"\neq" | r"\ne"
                );
                let is_bin_cmd = include_binary
                    && matches!(cmd.as_str(), r"\cdot" | r"\times" | r"\pm" | r"\mp");
                if brace_depth == 0
                    && paren_depth == 0
                    && lr_depth == 0
                    && env_depth == 0
                    && (is_rel_cmd || is_bin_cmd)
                {
                    let left = buf.trim().to_string();
                    if !left.is_empty() {
                        parts.push(left);
                        ops.push(cmd);
                        buf.clear();
                        continue;
                    }
                }
                buf.push_str(&cmd);
                continue;
            } else if i + 1 < n {
                buf.push(ch);
                buf.push(chars[i + 1]);
                i += 2;
                continue;
            }
        }

        if ch == '{' {
            brace_depth += 1;
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == '}' {
            brace_depth = brace_depth.saturating_sub(1);
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == '(' || ch == '[' {
            paren_depth += 1;
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == ')' || ch == ']' {
            paren_depth = paren_depth.saturating_sub(1);
            buf.push(ch);
            i += 1;
            continue;
        }

        if brace_depth == 0 && paren_depth == 0 && lr_depth == 0 && env_depth == 0 {
            let is_rel_ch = ch == '=';
            let is_bin_ch = include_binary && (ch == '+' || ch == '-');
            if is_rel_ch || is_bin_ch {
                let prev_trim = buf.trim_end();
                let unary = is_bin_ch
                    && (prev_trim.is_empty()
                        || prev_trim.ends_with('=')
                        || prev_trim.ends_with('+')
                        || prev_trim.ends_with('-')
                        || prev_trim.ends_with(',')
                        || prev_trim.ends_with('<')
                        || prev_trim.ends_with('>'));
                let compound_eq = is_rel_ch
                    && ((i > 0 && matches!(chars[i - 1], '<' | '>' | '!' | ':' | '='))
                        || (i + 1 < n && matches!(chars[i + 1], '=' | '>')));
                if !unary && !compound_eq && !prev_trim.is_empty() {
                    parts.push(prev_trim.to_string());
                    ops.push(ch.to_string());
                    buf.clear();
                    i += 1;
                    continue;
                }
            }
        }

        buf.push(ch);
        i += 1;
    }

    let tail = buf.trim().to_string();
    if !tail.is_empty() {
        parts.push(tail);
    } else if let Some(last_op) = ops.pop() {
        if let Some(last_part) = parts.last_mut() {
            last_part.push(' ');
            last_part.push_str(&last_op);
        }
    }
    (parts, ops)
}

fn approx_math_visual_len(s: &str) -> usize {
    let mut score = 0usize;
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i] == '\\' {
            i += 1;
            while i < n && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            score += 2;
        } else if matches!(chars[i], '{' | '}' | '^' | '_') {
            i += 1;
        } else {
            score += 1;
            i += 1;
        }
    }
    score
}

fn pack_gost_lines(parts: &[String], ops: &[String], target_len: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = parts[0].clone();
    let mut cur_len = approx_math_visual_len(&cur);

    for idx in 0..ops.len() {
        let op_in = &ops[idx];
        // GOST 7.32-2017 p. 6.7.3: multiplication break uses \times instead of \cdot
        let op_brk = if op_in == r"\cdot" {
            r"\times"
        } else {
            op_in.as_str()
        };
        let nxt = &parts[idx + 1];
        let add_len = 3 + approx_math_visual_len(nxt);
        if cur_len + add_len <= target_len {
            cur.push(' ');
            cur.push_str(op_in);
            cur.push(' ');
            cur.push_str(nxt);
            cur_len += add_len;
        } else {
            lines.push(format!("{cur} {op_brk}"));
            cur = format!("{op_brk} {nxt}");
            cur_len = 2 + approx_math_visual_len(nxt);
        }
    }
    lines.push(cur);
    lines
}

/// Builds a GOST 7.32-2017 p. 6.7.3 multi-line `gathered` fallback for a single-line display equation
/// by splitting at top-level relations first (or binary operators) and repeating the operator at line breaks.
/// Returns `None` if the expression has no top-level split points.
pub fn split_gost_display_equation(math_body: &str) -> Option<String> {
    if has_alignment_env(math_body) || has_top_level_linebreak(math_body) {
        return None;
    }
    let target_len = 54usize;
    let (rel_parts, rel_ops) = split_latex_top_level(math_body, false);
    let (all_parts, all_ops) = split_latex_top_level(math_body, true);

    if rel_parts.len() <= 1 && all_parts.len() <= 1 {
        return None;
    }

    let chosen = if rel_parts.len() > 1 {
        let rel_lines = pack_gost_lines(&rel_parts, &rel_ops, target_len);
        let max_rel = rel_lines
            .iter()
            .map(|l| approx_math_visual_len(l))
            .max()
            .unwrap_or(0);
        if rel_lines.len() > 1 && max_rel <= target_len + 10 {
            rel_lines
        } else if all_parts.len() > 1 {
            pack_gost_lines(&all_parts, &all_ops, target_len)
        } else {
            rel_lines
        }
    } else {
        pack_gost_lines(&all_parts, &all_ops, target_len)
    };

    if chosen.len() <= 1 {
        // Force a clean split near the midpoint so the overflow branch truly wraps if XeLaTeX measures overflow
        let (p, o) = if rel_parts.len() > 1 {
            (rel_parts, rel_ops)
        } else {
            (all_parts, all_ops)
        };
        let mid = o.len() / 2;
        let op_brk = if o[mid] == r"\cdot" {
            r"\times"
        } else {
            o[mid].as_str()
        };
        let mut lhs = p[0].clone();
        for k in 0..mid {
            lhs.push(' ');
            lhs.push_str(&o[k]);
            lhs.push(' ');
            lhs.push_str(&p[k + 1]);
        }
        let mut rhs = p[mid + 1].clone();
        for k in (mid + 1)..o.len() {
            rhs.push(' ');
            rhs.push_str(&o[k]);
            rhs.push(' ');
            rhs.push_str(&p[k + 1]);
        }
        return Some(format!(
            "\\begin{{gathered}}\n{lhs} {op_brk} \\\\\n{op_brk} {rhs}\n\\end{{gathered}}"
        ));
    }

    Some(format!(
        "\\begin{{gathered}}\n{}\n\\end{{gathered}}",
        chosen.join(" \\\\\n")
    ))
}

fn to_unicode_superscript(ch: char) -> Option<char> {
    Some(match ch {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'e' => 'ᵉ',
        'd' => 'ᵈ',
        'n' => 'ⁿ',
        'm' => 'ᵐ',
        'k' => 'ᵏ',
        'i' => 'ⁱ',
        _ => return None,
    })
}

fn to_unicode_subscript(ch: char) -> Option<char> {
    Some(match ch {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        _ => return None,
    })
}

fn latex_cmd_to_pdf(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Lowercase Greek
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "varpi" => "ϖ",
        "rho" => "ρ",
        "varrho" => "ϱ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Uppercase Greek
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Operators & relations
        "cdot" => "·",
        "times" => "×",
        "div" => "÷",
        "pm" => "±",
        "mp" => "∓",
        "approx" => "≈",
        "neq" | "ne" => "≠",
        "equiv" => "≡",
        "le" | "leq" => "≤",
        "ge" | "geq" => "≥",
        "ll" => "≪",
        "gg" => "≫",
        "infty" => "∞",
        "circ" => "°",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "Rightarrow" => "⇒",
        "Leftrightarrow" => "⇔",
        "in" => "∈",
        "notin" => "∉",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "cup" => "∪",
        "cap" => "∩",
        "forall" => "∀",
        "exists" => "∃",
        "partial" => "∂",
        "nabla" => "∇",
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "ldots" | "dots" | "cdots" => "…",
        "emptyset" | "varnothing" => "∅",
        "propto" => "∝",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "perp" => "⊥",
        "parallel" => "∥",
        "angle" => "∠",
        "mid" => "|",
        "prime" => "′",
        // Common math functions
        "mod" | "bmod" => "mod",
        "gcd" => "gcd",
        "lcm" => "lcm",
        "log" => "log",
        "ln" => "ln",
        "lg" => "lg",
        "exp" => "exp",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "tg" => "tg",
        "ctg" => "ctg",
        "cot" => "cot",
        "min" => "min",
        "max" => "max",
        "sup" => "sup",
        "inf" => "inf",
        "lim" => "lim",
        "det" => "det",
        "dim" => "dim",
        "ker" => "ker",
        "deg" => "deg",
        "arg" => "arg",
        "sgn" => "sgn",
        _ => return None,
    })
}

fn read_latex_group(chars: &[char], i: &mut usize) -> String {
    let n = chars.len();
    while *i < n && chars[*i].is_whitespace() {
        *i += 1;
    }
    if *i >= n {
        return String::new();
    }
    if chars[*i] == '{' {
        let mut depth = 0usize;
        let start = *i + 1;
        while *i < n {
            let c = chars[*i];
            if c == '\\' && *i + 1 < n {
                *i += 2;
                continue;
            }
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    let s: String = chars[start..*i].iter().collect();
                    *i += 1;
                    return s;
                }
            }
            *i += 1;
        }
        return chars[start..n].iter().collect();
    }
    if chars[*i] == '\\' {
        let start = *i;
        *i += 1;
        if *i < n && chars[*i].is_ascii_alphabetic() {
            while *i < n && chars[*i].is_ascii_alphabetic() {
                *i += 1;
            }
        } else if *i < n {
            *i += 1;
        }
        return chars[start..*i].iter().collect();
    }
    let ch = chars[*i];
    *i += 1;
    ch.to_string()
}

fn format_pdf_math_atom(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    let simple = t.chars().count() == 1 || t.chars().all(|c| c.is_alphanumeric());
    if simple {
        t.to_string()
    } else {
        format!("({t})")
    }
}

fn convert_math_to_pdf_inner(expr: &str) -> String {
    let chars: Vec<char> = expr.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(expr.len());
    let mut i = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\\' {
            if i + 1 < n && chars[i + 1].is_ascii_alphabetic() {
                let start = i + 1;
                i += 1;
                while i < n && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let cmd: String = chars[start..i].iter().collect();
                match cmd.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let a = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
                        let b = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
                        out.push_str(&format!(
                            "{}/{}",
                            format_pdf_math_atom(&a),
                            format_pdf_math_atom(&b)
                        ));
                    }
                    "sqrt" => {
                        while i < n && chars[i].is_whitespace() {
                            i += 1;
                        }
                        if i < n && chars[i] == '[' {
                            i += 1;
                            let r_start = i;
                            while i < n && chars[i] != ']' {
                                i += 1;
                            }
                            let root = convert_math_to_pdf_inner(
                                &chars[r_start..i].iter().collect::<String>(),
                            );
                            if i < n {
                                i += 1;
                            }
                            if !root.is_empty() && !root.contains('\\') {
                                if let Some(sup) = root
                                    .chars()
                                    .map(to_unicode_superscript)
                                    .collect::<Option<String>>()
                                {
                                    out.push_str(&sup);
                                }
                            }
                        }
                        let inner = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
                        out.push('√');
                        out.push_str(&format_pdf_math_atom(&inner));
                    }
                    "pmod" => {
                        let m = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
                        out.push_str(&format!(" (mod {})", m.trim()));
                    }
                    "text" | "mbox" | "textrm" | "textbf" | "textit" | "texttt" | "textsf"
                    | "operatorname" | "mathrm" | "mathit" | "mathbf" | "mathsf" | "mathtt"
                    | "mathbb" | "mathcal" | "mathfrak" | "boldsymbol" | "bm" | "hat" | "bar"
                    | "vec" | "tilde" | "dot" | "ddot" | "overline" | "underline" | "widetilde"
                    | "widehat" => {
                        let inner = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
                        out.push_str(&inner);
                    }
                    "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr"
                    | "Bigl" | "Bigr" => {}
                    "quad" | "qquad" => out.push(' '),
                    _ => {
                        if let Some(u) = latex_cmd_to_pdf(&cmd) {
                            out.push_str(u);
                        }
                    }
                }
                continue;
            } else if i + 1 < n {
                let next = chars[i + 1];
                i += 2;
                match next {
                    ',' | ';' | ':' | ' ' | '\\' => out.push(' '),
                    '!' | '{' | '}' | '^' | '~' => {}
                    '%' => out.push_str(r"\%"),
                    '#' => out.push_str(r"\#"),
                    '&' => out.push_str(r"\&"),
                    '$' => out.push_str(r"\$"),
                    '_' => out.push_str(r"\_"),
                    _ => out.push(next),
                }
                continue;
            } else {
                i += 1;
                continue;
            }
        }

        if ch == '^' {
            i += 1;
            let inner = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                if !trimmed.contains('\\') {
                    if let Some(sup) = trimmed
                        .chars()
                        .map(to_unicode_superscript)
                        .collect::<Option<String>>()
                    {
                        out.push_str(&sup);
                        continue;
                    }
                }
                out.push_str(r"\textasciicircum{}");
                out.push_str(&format_pdf_math_atom(trimmed));
            }
            continue;
        }

        if ch == '_' {
            i += 1;
            let inner = convert_math_to_pdf_inner(&read_latex_group(&chars, &mut i));
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                if !trimmed.contains('\\') {
                    if let Some(sub) = trimmed
                        .chars()
                        .map(to_unicode_subscript)
                        .collect::<Option<String>>()
                    {
                        out.push_str(&sub);
                        continue;
                    }
                }
                out.push_str(r"\_");
                out.push_str(trimmed);
            }
            continue;
        }

        if matches!(ch, '{' | '}' | '$' | '%' | '#' | '&') {
            i += 1;
            continue;
        }

        if ch == '~' {
            out.push(' ');
            i += 1;
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

/// Converts raw inline math content (without outer `$...$`) into clean Unicode text
/// safe for `\texorpdfstring{<tex>}{<pdf>}` in `hyperref` PDF bookmarks.
pub fn math_to_pdf_string(expr: &str) -> String {
    let raw = convert_math_to_pdf_inner(expr);
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

