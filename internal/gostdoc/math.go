package gostdoc

import (
	"fmt"
	"strings"
	"unicode"
)

func mapUnicodeMathChar(ch rune) (string, bool) {
	switch ch {
	// Lowercase Greek
	case 'α':
		return `\alpha `, true
	case 'β':
		return `\beta `, true
	case 'γ':
		return `\gamma `, true
	case 'δ':
		return `\delta `, true
	case 'ε':
		return `\varepsilon `, true
	case 'ϵ':
		return `\epsilon `, true
	case 'ζ':
		return `\zeta `, true
	case 'η':
		return `\eta `, true
	case 'θ':
		return `\theta `, true
	case 'ϑ':
		return `\vartheta `, true
	case 'ι':
		return `\iota `, true
	case 'κ':
		return `\kappa `, true
	case 'λ':
		return `\lambda `, true
	case 'μ':
		return `\mu `, true
	case 'ν':
		return `\nu `, true
	case 'ξ':
		return `\xi `, true
	case 'π':
		return `\pi `, true
	case 'ρ':
		return `\rho `, true
	case 'σ':
		return `\sigma `, true
	case 'ς':
		return `\varsigma `, true
	case 'τ':
		return `\tau `, true
	case 'υ':
		return `\upsilon `, true
	case 'φ':
		return `\varphi `, true
	case 'ϕ':
		return `\phi `, true
	case 'χ':
		return `\chi `, true
	case 'ψ':
		return `\psi `, true
	case 'ω':
		return `\omega `, true
	// Uppercase Greek
	case 'Γ':
		return `\Gamma `, true
	case 'Δ':
		return `\Delta `, true
	case 'Θ':
		return `\Theta `, true
	case 'Λ':
		return `\Lambda `, true
	case 'Ξ':
		return `\Xi `, true
	case 'Π':
		return `\Pi `, true
	case 'Σ':
		return `\Sigma `, true
	case 'Φ':
		return `\Phi `, true
	case 'Ψ':
		return `\Psi `, true
	case 'Ω':
		return `\Omega `, true
	// Operators & relations
	case '−', '–':
		return "-", true
	case '·', '∙', '‧':
		return `\cdot `, true
	case '×':
		return `\times `, true
	case '÷':
		return `\div `, true
	case '±':
		return `\pm `, true
	case '∓':
		return `\mp `, true
	case '≈':
		return `\approx `, true
	case '≠':
		return `\neq `, true
	case '≡':
		return `\equiv `, true
	case '≤':
		return `\le `, true
	case '≥':
		return `\ge `, true
	case '≪':
		return `\ll `, true
	case '≫':
		return `\gg `, true
	case '∞':
		return `\infty `, true
	case '°':
		return `^{\circ}`, true
	case '→':
		return `\to `, true
	case '←':
		return `\leftarrow `, true
	case '⇒':
		return `\Rightarrow `, true
	case '⇔':
		return `\Leftrightarrow `, true
	case '∈':
		return `\in `, true
	case '∉':
		return `\notin `, true
	case '⊂':
		return `\subset `, true
	case '⊆':
		return `\subseteq `, true
	case '∪':
		return `\cup `, true
	case '∩':
		return `\cap `, true
	case '∀':
		return `\forall `, true
	case '∃':
		return `\exists `, true
	case '∂':
		return `\partial `, true
	case '∇':
		return `\nabla `, true
	case '∑':
		return `\sum `, true
	case '∏':
		return `\prod `, true
	case '∫':
		return `\int `, true
	case '√':
		return `\sqrt `, true
	default:
		return "", false
	}
}

func unicodeSuperscriptChar(ch rune) (byte, bool) {
	switch ch {
	case '⁰':
		return '0', true
	case '¹':
		return '1', true
	case '²':
		return '2', true
	case '³':
		return '3', true
	case '⁴':
		return '4', true
	case '⁵':
		return '5', true
	case '⁶':
		return '6', true
	case '⁷':
		return '7', true
	case '⁸':
		return '8', true
	case '⁹':
		return '9', true
	case '⁺':
		return '+', true
	case '⁻':
		return '-', true
	case '⁼':
		return '=', true
	case '⁽':
		return '(', true
	case '⁾':
		return ')', true
	case 'ᵉ':
		return 'e', true
	case 'ᵈ':
		return 'd', true
	case 'ⁿ':
		return 'n', true
	case 'ᵐ':
		return 'm', true
	case 'ᵏ':
		return 'k', true
	case 'ⁱ':
		return 'i', true
	default:
		return 0, false
	}
}

func unicodeSubscriptChar(ch rune) (byte, bool) {
	switch ch {
	case '₀':
		return '0', true
	case '₁':
		return '1', true
	case '₂':
		return '2', true
	case '₃':
		return '3', true
	case '₄':
		return '4', true
	case '₅':
		return '5', true
	case '₆':
		return '6', true
	case '₇':
		return '7', true
	case '₈':
		return '8', true
	case '₉':
		return '9', true
	case '₊':
		return '+', true
	case '₋':
		return '-', true
	case '₌':
		return '=', true
	case '₍':
		return '(', true
	case '₎':
		return ')', true
	default:
		return 0, false
	}
}

func isCyrillic(ch rune) bool {
	return (ch >= 'А' && ch <= 'Я') || (ch >= 'а' && ch <= 'я') || ch == 'Ё' || ch == 'ё'
}

func isASCIIAlpha(ch rune) bool {
	return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z')
}

type mathSeg struct {
	isNum bool
	text  string
}

func splitBreakableLongNumbers(expr string) ([]mathSeg, bool) {
	trimmed := strings.TrimSpace(expr)
	chars := []rune(trimmed)
	n := len(chars)
	var segs []mathSeg
	var cur strings.Builder
	braceDepth := 0
	lrDepth := 0
	envDepth := 0
	hasLong := false

	for i := 0; i < n; {
		ch := chars[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(chars[i+1]) {
				start := i
				i++
				for i < n && isASCIIAlpha(chars[i]) {
					i++
				}
				cmd := string(chars[start:i])
				switch cmd {
				case `\left`:
					lrDepth++
				case `\right`:
					if lrDepth > 0 {
						lrDepth--
					}
				case `\begin`:
					envDepth++
				case `\end`:
					if envDepth > 0 {
						envDepth--
					}
				}
				cur.WriteString(cmd)
				continue
			} else if i+1 < n {
				cur.WriteRune(ch)
				cur.WriteRune(chars[i+1])
				i += 2
				continue
			}
		}
		if ch == '{' {
			braceDepth++
			cur.WriteRune(ch)
			i++
			continue
		}
		if ch == '}' {
			if braceDepth > 0 {
				braceDepth--
			}
			cur.WriteRune(ch)
			i++
			continue
		}
		if isASCIIDigit(ch) && braceDepth == 0 && lrDepth == 0 && envDepth == 0 {
			start := i
			for i < n && isASCIIDigit(chars[i]) {
				i++
			}
			run := string(chars[start:i])
			k := start
			for k > 0 && unicode.IsSpace(chars[k-1]) {
				k--
			}
			prevIsScript := k > 0 && (chars[k-1] == '^' || chars[k-1] == '_')
			prevIsDecimal := (start > 0 && (chars[start-1] == '.' || chars[start-1] == ',')) ||
				(start >= 3 && chars[start-3] == '{' && chars[start-2] == ',' && chars[start-1] == '}')
			nextIsDecimal := (i+1 < n && (chars[i] == '.' || chars[i] == ',') && isASCIIDigit(chars[i+1])) ||
				(i+3 < n && chars[i] == '{' && chars[i+1] == ',' && chars[i+2] == '}' && isASCIIDigit(chars[i+3]))
			if len(run) >= LongNumMin && !prevIsScript && !prevIsDecimal && !nextIsDecimal {
				if strings.TrimSpace(cur.String()) != "" {
					segs = append(segs, mathSeg{isNum: false, text: cur.String()})
				}
				cur.Reset()
				segs = append(segs, mathSeg{isNum: true, text: run})
				hasLong = true
				continue
			}
			cur.WriteString(run)
			continue
		}
		cur.WriteRune(ch)
		i++
	}

	if !hasLong {
		return nil, false
	}
	if strings.TrimSpace(cur.String()) != "" {
		segs = append(segs, mathSeg{isNum: false, text: cur.String()})
	}
	return segs, true
}

// ContainsLongNumber checks if expr contains a top-level breakable bare integer >= 16 digits.
func ContainsLongNumber(expr string) bool {
	if HasTopLevelLinebreak(expr) {
		return false
	}
	_, ok := splitBreakableLongNumbers(expr)
	return ok
}

// normalizeObsidianMathEnvs converts top-level Obsidian/MathJax environments that cannot be
// nested inside LaTeX equation/\[...\] (align, align*, gather, gather*) into their inner
// amsmath equivalents (aligned, gathered).
func normalizeObsidianMathEnvs(expr string) string {
	if !strings.Contains(expr, `\begin{`) {
		return expr
	}
	repl := strings.NewReplacer(
		`\begin{align*}`, `\begin{aligned}`,
		`\end{align*}`, `\end{aligned}`,
		`\begin{align}`, `\begin{aligned}`,
		`\end{align}`, `\end{aligned}`,
		`\begin{gather*}`, `\begin{gathered}`,
		`\end{gather*}`, `\end{gathered}`,
		`\begin{gather}`, `\begin{gathered}`,
		`\end{gather}`, `\end{gathered}`,
		`\begin{eqnarray*}`, `\begin{aligned}`,
		`\end{eqnarray*}`, `\end{aligned}`,
		`\begin{eqnarray}`, `\begin{aligned}`,
		`\end{eqnarray}`, `\end{aligned}`,
	)
	return repl.Replace(expr)
}

// PrepareLatexMath normalizes Obsidian LaTeX math for native XeLaTeX compilation:
// - Converts nested-unsafe MathJax envs (align*/gather*) to aligned/gathered
// - Preserves \text{...}/\mbox{...}/\operatorname{...} verbatim
// - Wraps bare Cyrillic runs outside \text{...} in \text{...}
// - Converts raw Unicode math/Greek/super/subscripts into native LaTeX
// - Converts decimal `.` between digits into GOST decimal comma `{,}`
func PrepareLatexMath(expr string) string {
	expr = normalizeObsidianMathEnvs(strings.TrimSpace(expr))
	chars := []rune(expr)
	n := len(chars)
	var out strings.Builder
	out.Grow(len(expr) + 32)

	for i := 0; i < n; {
		ch := chars[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(chars[i+1]) {
				start := i
				i++
				for i < n && isASCIIAlpha(chars[i]) {
					i++
				}
				cmd := string(chars[start:i])
				out.WriteString(cmd)

				switch cmd {
				case `\text`, `\mbox`, `\textrm`, `\textbf`, `\textit`, `\texttt`, `\textsf`, `\operatorname`:
					for i < n && unicode.IsSpace(chars[i]) {
						out.WriteRune(chars[i])
						i++
					}
					if i < n && chars[i] == '{' {
						d := 0
						for i < n {
							c := chars[i]
							if c == '\\' && i+1 < n {
								out.WriteRune(c)
								out.WriteRune(chars[i+1])
								i += 2
								continue
							}
							if c == '{' {
								d++
							} else if c == '}' {
								d--
							}
							out.WriteRune(c)
							i++
							if d == 0 {
								break
							}
						}
					}
				}
				continue
			} else if i+1 < n {
				out.WriteRune(ch)
				out.WriteRune(chars[i+1])
				i += 2
				continue
			}
		}

		if isCyrillic(ch) {
			start := i
			for i < n && (isCyrillic(chars[i]) || (chars[i] == '.' && i+1 < n && isCyrillic(chars[i+1]))) {
				i++
			}
			word := string(chars[start:i])
			curTrim := strings.TrimRightFunc(out.String(), unicode.IsSpace)
			needsBraces := strings.HasSuffix(curTrim, "_") || strings.HasSuffix(curTrim, "^")
			if needsBraces {
				out.WriteString(`{\text{`)
				out.WriteString(word)
				out.WriteString(`}}`)
			} else {
				out.WriteString(`\text{`)
				out.WriteString(word)
				out.WriteByte('}')
			}
			continue
		}

		if _, ok := unicodeSuperscriptChar(ch); ok {
			out.WriteString("^{")
			for i < n {
				if mapped, ok := unicodeSuperscriptChar(chars[i]); ok {
					out.WriteByte(mapped)
					i++
				} else {
					break
				}
			}
			out.WriteByte('}')
			continue
		}

		if _, ok := unicodeSubscriptChar(ch); ok {
			out.WriteString("_{")
			for i < n {
				if mapped, ok := unicodeSubscriptChar(chars[i]); ok {
					out.WriteByte(mapped)
					i++
				} else {
					break
				}
			}
			out.WriteByte('}')
			continue
		}

		if mapped, ok := mapUnicodeMathChar(ch); ok {
			out.WriteString(mapped)
			i++
			continue
		}

		if isASCIIDigit(ch) {
			start := i
			for i < n && isASCIIDigit(chars[i]) {
				i++
			}
			run := string(chars[start:i])
			if i+1 < n && chars[i] == '.' && isASCIIDigit(chars[i+1]) {
				out.WriteString(run)
				out.WriteString("{,}")
				i++
				continue
			}
			out.WriteString(run)
			continue
		}

		out.WriteRune(ch)
		i++
	}
	return out.String()
}

// insertInlineMathBreakPoints inserts \allowbreak after `;` (and `,` followed by whitespace)
// at top level and inside multi-element vector/list groups `[...; ...; ...]` or `(...; ...; ...)`,
// outside braces, environments, `\text{...}`, and short 2-element intervals like `[0{,}025; 0{,}4]`.
// For flat multi-semicolon `\left[...\right]` / `\left(...\right)` lists with no tall constructs,
// outer `\left`/`\right` are downgraded to plain delimiters so TeX can wrap them across lines.
func insertInlineMathBreakPoints(expr string) string {
	if !strings.ContainsAny(expr, ";,") {
		return expr
	}
	n := len(expr)

	isTextWrapCmd := func(cmd string) bool {
		switch cmd {
		case `\text`, `\mbox`, `\textrm`, `\textbf`, `\textit`, `\texttt`, `\textsf`, `\operatorname`:
			return true
		}
		return false
	}
	isTallMathCmd := func(cmd string) bool {
		switch cmd {
		case `\frac`, `\dfrac`, `\tfrac`, `\cfrac`, `\sum`, `\prod`, `\int`, `\oint`, `\sqrt`,
			`\binom`, `\begin`, `\overline`, `\underline`, `\widehat`, `\widetilde`,
			`\overbrace`, `\underbrace`, `\overset`, `\underset`, `\stackrel`:
			return true
		}
		return false
	}
	skipBracedArg := func(i int) int {
		for i < n && (expr[i] == ' ' || expr[i] == '\t') {
			i++
		}
		if i < n && expr[i] == '{' {
			d := 0
			for i < n {
				c := expr[i]
				if c == '\\' && i+1 < n {
					i += 2
					continue
				}
				if c == '{' {
					d++
				} else if c == '}' {
					d--
				}
				i++
				if d == 0 {
					break
				}
			}
		}
		return i
	}

	type delimFrame struct {
		openPos     int // index of `[` or `(` (or `\` of `\left`)
		delimChar   byte
		isLR        bool
		semi        int
		spacedComma int
		hasTall     bool
	}
	allowOpen := make(map[int]bool)
	dropLR := make(map[int]bool)

	// Pass 1: find bracket/paren groups that represent multi-element lists/vectors.
	var stack []delimFrame
	braceDepth := 0
	envDepth := 0
	for i := 0; i < n; {
		ch := expr[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(rune(expr[i+1])) {
				start := i
				i++
				for i < n && isASCIIAlpha(rune(expr[i])) {
					i++
				}
				cmd := expr[start:i]
				if isTextWrapCmd(cmd) {
					i = skipBracedArg(i)
					continue
				}
				if cmd == `\begin` {
					if len(stack) > 0 {
						stack[len(stack)-1].hasTall = true
					}
					envDepth++
					continue
				}
				if cmd == `\end` {
					if envDepth > 0 {
						envDepth--
					}
					continue
				}
				if len(stack) > 0 && isTallMathCmd(cmd) {
					stack[len(stack)-1].hasTall = true
				}
				if braceDepth == 0 && envDepth == 0 {
					if cmd == `\left` {
						j := i
						for j < n && (expr[j] == ' ' || expr[j] == '\t') {
							j++
						}
						if j < n && (expr[j] == '[' || expr[j] == '(') {
							stack = append(stack, delimFrame{
								openPos:   start,
								delimChar: expr[j],
								isLR:      true,
							})
							i = j + 1
							continue
						}
						stack = append(stack, delimFrame{openPos: start, delimChar: 0, isLR: true})
						continue
					}
					if cmd == `\right` {
						j := i
						for j < n && (expr[j] == ' ' || expr[j] == '\t') {
							j++
						}
						var closeChar byte
						closeEnd := j
						if j < n && (expr[j] == ']' || expr[j] == ')') {
							closeChar = expr[j]
							closeEnd = j + 1
						}
						if len(stack) > 0 {
							f := stack[len(stack)-1]
							stack = stack[:len(stack)-1]
							match := f.isLR && ((f.delimChar == '[' && closeChar == ']') || (f.delimChar == '(' && closeChar == ')'))
							if match {
								isMulti := f.semi >= 2 || (f.spacedComma >= 2 && j-f.openPos >= 18)
								if isMulti && !f.hasTall {
									allowOpen[f.openPos] = true
									dropLR[f.openPos] = true
									dropLR[start] = true
								}
							}
							if f.hasTall && len(stack) > 0 {
								stack[len(stack)-1].hasTall = true
							}
						}
						i = closeEnd
						continue
					}
				}
				continue
			}
			if i+1 < n {
				i += 2
				continue
			}
		}

		switch ch {
		case '{':
			braceDepth++
		case '}':
			if braceDepth > 0 {
				braceDepth--
			}
		case '[', '(':
			if braceDepth == 0 && envDepth == 0 {
				stack = append(stack, delimFrame{openPos: i, delimChar: ch})
			}
		case ']', ')':
			if braceDepth == 0 && envDepth == 0 && len(stack) > 0 {
				want := byte('[')
				if ch == ')' {
					want = '('
				}
				matchIdx := -1
				for k := len(stack) - 1; k >= 0; k-- {
					if !stack[k].isLR && stack[k].delimChar == want {
						matchIdx = k
						break
					}
					if stack[k].isLR {
						break
					}
				}
				if matchIdx >= 0 {
					f := stack[matchIdx]
					stack = stack[:matchIdx]
					isMulti := f.semi >= 2 || (f.spacedComma >= 2 && i-f.openPos >= 18)
					if isMulti {
						allowOpen[f.openPos] = true
					}
					if f.hasTall && len(stack) > 0 {
						stack[len(stack)-1].hasTall = true
					}
				}
			}
		case ';':
			if braceDepth == 0 && envDepth == 0 && len(stack) > 0 {
				stack[len(stack)-1].semi++
			}
		case ',':
			if braceDepth == 0 && envDepth == 0 && len(stack) > 0 && i+1 < n && (expr[i+1] == ' ' || expr[i+1] == '\t') {
				stack[len(stack)-1].spacedComma++
			}
		}
		i++
	}

	// Pass 2: emit expression with \allowbreak at top level and inside multi-element groups.
	var out strings.Builder
	out.Grow(n + 32)
	braceDepth = 0
	envDepth = 0
	lrBlockDepth := 0
	var allowStack []struct {
		delimChar byte
		isLR      bool
		allow     bool
	}
	inBreakableGroup := func() bool {
		if len(allowStack) == 0 {
			return true
		}
		return allowStack[len(allowStack)-1].allow
	}

	for i := 0; i < n; {
		ch := expr[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(rune(expr[i+1])) {
				start := i
				i++
				for i < n && isASCIIAlpha(rune(expr[i])) {
					i++
				}
				cmd := expr[start:i]
				if isTextWrapCmd(cmd) {
					out.WriteString(cmd)
					end := skipBracedArg(i)
					out.WriteString(expr[i:end])
					i = end
					continue
				}
				if cmd == `\begin` {
					envDepth++
					out.WriteString(cmd)
					continue
				}
				if cmd == `\end` {
					if envDepth > 0 {
						envDepth--
					}
					out.WriteString(cmd)
					continue
				}
				if braceDepth == 0 && envDepth == 0 && cmd == `\left` {
					if dropLR[start] {
						allowStack = append(allowStack, struct {
							delimChar byte
							isLR      bool
							allow     bool
						}{delimChar: '[', isLR: true, allow: true})
						// Wait for the actual delimiter byte (`[` or `(`) without emitting \left
						for i < n && (expr[i] == ' ' || expr[i] == '\t') {
							i++
						}
						if i < n && (expr[i] == '[' || expr[i] == '(') {
							allowStack[len(allowStack)-1].delimChar = expr[i]
							out.WriteByte(expr[i])
							i++
						}
						continue
					}
					lrBlockDepth++
					out.WriteString(cmd)
					continue
				}
				if braceDepth == 0 && envDepth == 0 && cmd == `\right` {
					if dropLR[start] {
						if len(allowStack) > 0 && allowStack[len(allowStack)-1].isLR {
							allowStack = allowStack[:len(allowStack)-1]
						}
						for i < n && (expr[i] == ' ' || expr[i] == '\t') {
							i++
						}
						if i < n && (expr[i] == ']' || expr[i] == ')') {
							out.WriteByte(expr[i])
							i++
						}
						continue
					}
					if lrBlockDepth > 0 {
						lrBlockDepth--
					}
					out.WriteString(cmd)
					continue
				}
				out.WriteString(cmd)
				continue
			}
			if i+1 < n {
				out.WriteByte(ch)
				out.WriteByte(expr[i+1])
				i += 2
				continue
			}
		}

		switch ch {
		case '{':
			braceDepth++
		case '}':
			if braceDepth > 0 {
				braceDepth--
			}
		case '[', '(':
			if braceDepth == 0 && envDepth == 0 && lrBlockDepth == 0 {
				allowStack = append(allowStack, struct {
					delimChar byte
					isLR      bool
					allow     bool
				}{delimChar: ch, isLR: false, allow: allowOpen[i]})
			}
		case ']', ')':
			if braceDepth == 0 && envDepth == 0 && lrBlockDepth == 0 && len(allowStack) > 0 {
				want := byte('[')
				if ch == ')' {
					want = '('
				}
				for k := len(allowStack) - 1; k >= 0; k-- {
					if !allowStack[k].isLR && allowStack[k].delimChar == want {
						allowStack = allowStack[:k]
						break
					}
					if allowStack[k].isLR {
						break
					}
				}
			}
		}

		if braceDepth == 0 && envDepth == 0 && lrBlockDepth == 0 && inBreakableGroup() {
			if ch == ';' || (ch == ',' && i+1 < n && (expr[i+1] == ' ' || expr[i+1] == '\t')) {
				rest := strings.TrimLeft(expr[i+1:], " \t")
				out.WriteByte(ch)
				if rest != "" &&
					!strings.HasPrefix(rest, `\allowbreak`) &&
					!strings.HasPrefix(rest, `\linebreak`) &&
					!strings.HasPrefix(rest, `\newline`) &&
					!strings.HasPrefix(rest, `\right`) &&
					!strings.HasPrefix(rest, `)`) &&
					!strings.HasPrefix(rest, `]`) &&
					!strings.HasPrefix(rest, `}`) {
					if i+1 < n && (expr[i+1] == ' ' || expr[i+1] == '\t') {
						out.WriteString(`\allowbreak`)
					} else {
						out.WriteString(`\allowbreak `)
					}
				}
				i++
				continue
			}
		}

		out.WriteByte(ch)
		i++
	}
	return out.String()
}

// RenderBreakableMath renders an inline or fallback display math expression that may contain
// ultra-long (>=16-digit) integers via \seqsplit{...} and allows wrapping at top-level `;`/`, `.
func RenderBreakableMath(expr string) string {
	trimmed := strings.TrimSpace(expr)
	segs, ok := splitBreakableLongNumbers(trimmed)
	if !ok {
		return "$" + insertInlineMathBreakPoints(PrepareLatexMath(trimmed)) + "$"
	}

	relTail := func(s string) bool {
		t := strings.TrimRightFunc(s, unicode.IsSpace)
		for _, suf := range []string{"=", "<", ">", `\approx`, `\equiv`, `\le`, `\leq`, `\ge`, `\geq`, `\neq`, `\ne`} {
			if strings.HasSuffix(t, suf) {
				return true
			}
		}
		return false
	}
	relHead := func(s string) bool {
		t := strings.TrimLeftFunc(s, unicode.IsSpace)
		for _, pre := range []string{"=", "<", ">", `\approx`, `\equiv`, `\le`, `\leq`, `\ge`, `\geq`, `\neq`, `\ne`} {
			if strings.HasPrefix(t, pre) {
				return true
			}
		}
		return false
	}
	binTail := func(s string) bool {
		t := strings.TrimRightFunc(s, unicode.IsSpace)
		for _, suf := range []string{"+", "-", `\cdot`, `\times`, `\pm`, `\mp`} {
			if strings.HasSuffix(t, suf) {
				return true
			}
		}
		return false
	}
	binHead := func(s string) bool {
		t := strings.TrimLeftFunc(s, unicode.IsSpace)
		for _, pre := range []string{"+", "-", `\cdot`, `\times`, `\pm`, `\mp`} {
			if strings.HasPrefix(t, pre) {
				return true
			}
		}
		return false
	}

	var out strings.Builder
	for idx, seg := range segs {
		if seg.isNum {
			out.WriteString(`\seqsplit{`)
			out.WriteString(seg.text)
			out.WriteByte('}')
			continue
		}
		norm := insertInlineMathBreakPoints(PrepareLatexMath(seg.text))
		if norm == "" {
			continue
		}
		prevIsNum := idx > 0 && segs[idx-1].isNum
		nextIsNum := idx+1 < len(segs) && segs[idx+1].isNum
		startsScript := strings.HasPrefix(norm, "^") || strings.HasPrefix(norm, "_")

		if prevIsNum {
			switch {
			case startsScript:
				out.WriteString(`\nolinebreak`)
			case relHead(norm):
				out.WriteString(`\hspace{0.28em}`)
			case binHead(norm):
				out.WriteString(`\hspace{0.22em}`)
			case !strings.HasPrefix(norm, ",") && !strings.HasPrefix(norm, ";") && !strings.HasPrefix(norm, ")") && !strings.HasPrefix(norm, "]"):
				out.WriteString(`\hspace{0.18em}`)
			}
		}
		out.WriteByte('$')
		if startsScript && prevIsNum {
			out.WriteString("{}")
		}
		out.WriteString(norm)
		out.WriteByte('$')

		if nextIsNum {
			switch {
			case relTail(norm):
				out.WriteString(`\hspace{0.28em}`)
			case binTail(norm):
				out.WriteString(`\hspace{0.22em}`)
			case strings.HasSuffix(norm, ",") || strings.HasSuffix(norm, ";"):
				out.WriteString(`\hspace{0.17em}`)
			case !strings.HasSuffix(norm, "(") && !strings.HasSuffix(norm, "["):
				out.WriteString(`\hspace{0.18em}`)
			}
		}
	}
	return out.String()
}

// HasAlignmentEnv returns true if expr already contains a multi-line LaTeX math alignment env.
func HasAlignmentEnv(expr string) bool {
	t := strings.TrimSpace(expr)
	for _, m := range []string{
		`\begin{aligned}`, `\begin{align`, `\begin{gather`,
		`\begin{multline`, `\begin{split}`, `\begin{cases}`,
	} {
		if strings.Contains(t, m) {
			return true
		}
	}
	return false
}

// HasTopLevelLinebreak checks for top-level `\\` outside `\begin{...}...\end{...}`.
func HasTopLevelLinebreak(expr string) bool {
	envDepth := 0
	n := len(expr)
	for i := 0; i < n; {
		if strings.HasPrefix(expr[i:], `\begin{`) {
			envDepth++
			i += 7
			continue
		}
		if strings.HasPrefix(expr[i:], `\end{`) {
			if envDepth > 0 {
				envDepth--
			}
			i += 5
			continue
		}
		if envDepth == 0 && i+1 < n && expr[i] == '\\' && expr[i+1] == '\\' {
			return true
		}
		i++
	}
	return false
}

func splitLatexTopLevel(expr string, includeBinary bool) ([]string, []string) {
	chars := []rune(expr)
	n := len(chars)
	var parts, ops []string
	var buf strings.Builder
	braceDepth, parenDepth, lrDepth, envDepth := 0, 0, 0, 0

	for i := 0; i < n; {
		ch := chars[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(chars[i+1]) {
				start := i
				i++
				for i < n && isASCIIAlpha(chars[i]) {
					i++
				}
				cmd := string(chars[start:i])
				switch cmd {
				case `\left`:
					lrDepth++
					buf.WriteString(cmd)
					continue
				case `\right`:
					if lrDepth > 0 {
						lrDepth--
					}
					buf.WriteString(cmd)
					continue
				case `\begin`:
					envDepth++
					buf.WriteString(cmd)
					continue
				case `\end`:
					if envDepth > 0 {
						envDepth--
					}
					buf.WriteString(cmd)
					continue
				}
				isRel := cmd == `\approx` || cmd == `\equiv` || cmd == `\le` || cmd == `\leq` ||
					cmd == `\ge` || cmd == `\geq` || cmd == `\neq` || cmd == `\ne`
				isBin := includeBinary && (cmd == `\cdot` || cmd == `\times` || cmd == `\pm` || cmd == `\mp`)
				if braceDepth == 0 && parenDepth == 0 && lrDepth == 0 && envDepth == 0 && (isRel || isBin) {
					left := strings.TrimSpace(buf.String())
					if left != "" {
						parts = append(parts, left)
						ops = append(ops, cmd)
						buf.Reset()
						continue
					}
				}
				buf.WriteString(cmd)
				continue
			} else if i+1 < n {
				buf.WriteRune(ch)
				buf.WriteRune(chars[i+1])
				i += 2
				continue
			}
		}

		switch ch {
		case '{':
			braceDepth++
			buf.WriteRune(ch)
			i++
			continue
		case '}':
			if braceDepth > 0 {
				braceDepth--
			}
			buf.WriteRune(ch)
			i++
			continue
		case '(', '[':
			parenDepth++
			buf.WriteRune(ch)
			i++
			continue
		case ')', ']':
			if parenDepth > 0 {
				parenDepth--
			}
			buf.WriteRune(ch)
			i++
			continue
		}

		if braceDepth == 0 && parenDepth == 0 && lrDepth == 0 && envDepth == 0 {
			isRel := ch == '='
			isBin := includeBinary && (ch == '+' || ch == '-')
			if isRel || isBin {
				prevTrim := strings.TrimRightFunc(buf.String(), unicode.IsSpace)
				unary := isBin && (prevTrim == "" ||
					strings.HasSuffix(prevTrim, "=") || strings.HasSuffix(prevTrim, "+") ||
					strings.HasSuffix(prevTrim, "-") || strings.HasSuffix(prevTrim, ",") ||
					strings.HasSuffix(prevTrim, "<") || strings.HasSuffix(prevTrim, ">"))
				compoundEq := isRel && ((i > 0 && strings.ContainsRune("<>!:=", chars[i-1])) ||
					(i+1 < n && (chars[i+1] == '=' || chars[i+1] == '>')))
				if !unary && !compoundEq && prevTrim != "" {
					parts = append(parts, prevTrim)
					ops = append(ops, string(ch))
					buf.Reset()
					i++
					continue
				}
			}
		}
		buf.WriteRune(ch)
		i++
	}

	tail := strings.TrimSpace(buf.String())
	if tail != "" {
		parts = append(parts, tail)
	} else if len(ops) > 0 {
		lastOp := ops[len(ops)-1]
		ops = ops[:len(ops)-1]
		if len(parts) > 0 {
			parts[len(parts)-1] += " " + lastOp
		}
	}
	return parts, ops
}

func approxMathVisualLen(s string) int {
	score := 0
	chars := []rune(s)
	for i := 0; i < len(chars); {
		if chars[i] == '\\' {
			i++
			for i < len(chars) && isASCIIAlpha(chars[i]) {
				i++
			}
			score += 2
		} else if chars[i] == '{' || chars[i] == '}' || chars[i] == '^' || chars[i] == '_' {
			i++
		} else {
			score++
			i++
		}
	}
	return score
}

func packGOSTLines(parts, ops []string, targetLen int) []string {
	var lines []string
	cur := parts[0]
	curLen := approxMathVisualLen(cur)
	for idx, opIn := range ops {
		opBrk := opIn
		if opIn == `\cdot` {
			opBrk = `\times`
		}
		nxt := parts[idx+1]
		addLen := 3 + approxMathVisualLen(nxt)
		if curLen+addLen <= targetLen {
			cur += " " + opIn + " " + nxt
			curLen += addLen
		} else {
			lines = append(lines, cur+" "+opBrk)
			cur = opBrk + " " + nxt
			curLen = 2 + approxMathVisualLen(nxt)
		}
	}
	lines = append(lines, cur)
	return lines
}

// SplitGOSTDisplayEquation builds a GOST 7.32-2017 p. 6.8.1 multi-line `gathered` fallback
// for a single-line display equation with repeated operator at breaks.
func SplitGOSTDisplayEquation(mathBody string) (string, bool) {
	if HasAlignmentEnv(mathBody) || HasTopLevelLinebreak(mathBody) {
		return "", false
	}
	const targetLen = 54
	relParts, relOps := splitLatexTopLevel(mathBody, false)
	allParts, allOps := splitLatexTopLevel(mathBody, true)
	if len(relParts) <= 1 && len(allParts) <= 1 {
		return "", false
	}

	var chosen []string
	if len(relParts) > 1 {
		relLines := packGOSTLines(relParts, relOps, targetLen)
		maxRel := 0
		for _, l := range relLines {
			if v := approxMathVisualLen(l); v > maxRel {
				maxRel = v
			}
		}
		if len(relLines) > 1 && maxRel <= targetLen+10 {
			chosen = relLines
		} else if len(allParts) > 1 {
			chosen = packGOSTLines(allParts, allOps, targetLen)
		} else {
			chosen = relLines
		}
	} else {
		chosen = packGOSTLines(allParts, allOps, targetLen)
	}

	if len(chosen) <= 1 {
		p, o := relParts, relOps
		if len(p) <= 1 {
			p, o = allParts, allOps
		}
		mid := len(o) / 2
		opBrk := o[mid]
		if opBrk == `\cdot` {
			opBrk = `\times`
		}
		lhs := p[0]
		for k := 0; k < mid; k++ {
			lhs += " " + o[k] + " " + p[k+1]
		}
		rhs := p[mid+1]
		for k := mid + 1; k < len(o); k++ {
			rhs += " " + o[k] + " " + p[k+1]
		}
		return fmt.Sprintf("\\begin{gathered}\n%s %s \\\\\n%s %s\n\\end{gathered}", lhs, opBrk, opBrk, rhs), true
	}

	return fmt.Sprintf("\\begin{gathered}\n%s\n\\end{gathered}", strings.Join(chosen, " \\\\\n")), true
}

func toUnicodeSuperscript(ch rune) (rune, bool) {
	m := map[rune]rune{
		'0': '⁰', '1': '¹', '2': '²', '3': '³', '4': '⁴',
		'5': '⁵', '6': '⁶', '7': '⁷', '8': '⁸', '9': '⁹',
		'+': '⁺', '-': '⁻', '=': '⁼', '(': '⁽', ')': '⁾',
		'e': 'ᵉ', 'd': 'ᵈ', 'n': 'ⁿ', 'm': 'ᵐ', 'k': 'ᵏ', 'i': 'ⁱ',
	}
	r, ok := m[ch]
	return r, ok
}

func toUnicodeSubscript(ch rune) (rune, bool) {
	m := map[rune]rune{
		'0': '₀', '1': '₁', '2': '₂', '3': '₃', '4': '₄',
		'5': '₅', '6': '₆', '7': '₇', '8': '₈', '9': '₉',
		'+': '₊', '-': '₋', '=': '₌', '(': '₍', ')': '₎',
	}
	r, ok := m[ch]
	return r, ok
}

var latexCmdPDFMap = map[string]string{
	"alpha": "α", "beta": "β", "gamma": "γ", "delta": "δ", "epsilon": "ϵ",
	"varepsilon": "ε", "zeta": "ζ", "eta": "η", "theta": "θ", "vartheta": "ϑ",
	"iota": "ι", "kappa": "κ", "lambda": "λ", "mu": "μ", "nu": "ν", "xi": "ξ",
	"pi": "π", "varpi": "ϖ", "rho": "ρ", "varrho": "ϱ", "sigma": "σ",
	"varsigma": "ς", "tau": "τ", "upsilon": "υ", "phi": "ϕ", "varphi": "φ",
	"chi": "χ", "psi": "ψ", "omega": "ω",
	"Gamma": "Γ", "Delta": "Δ", "Theta": "Θ", "Lambda": "Λ", "Xi": "Ξ",
	"Pi": "Π", "Sigma": "Σ", "Upsilon": "Υ", "Phi": "Φ", "Psi": "Ψ", "Omega": "Ω",
	"cdot": "·", "times": "×", "div": "÷", "pm": "±", "mp": "∓",
	"approx": "≈", "neq": "≠", "ne": "≠", "equiv": "≡", "le": "≤", "leq": "≤",
	"ge": "≥", "geq": "≥", "ll": "≪", "gg": "≫", "infty": "∞", "circ": "°",
	"to": "→", "rightarrow": "→", "leftarrow": "←", "Rightarrow": "⇒", "Leftrightarrow": "⇔",
	"in": "∈", "notin": "∉", "subset": "⊂", "subseteq": "⊆", "cup": "∪", "cap": "∩",
	"forall": "∀", "exists": "∃", "partial": "∂", "nabla": "∇", "sum": "∑",
	"prod": "∏", "int": "∫", "ldots": "…", "dots": "…", "cdots": "…",
	"emptyset": "∅", "varnothing": "∅", "propto": "∝", "sim": "∼", "simeq": "≃",
	"cong": "≅", "perp": "⊥", "parallel": "∥", "angle": "∠", "mid": "|", "prime": "′",
	"mod": "mod", "bmod": "mod", "gcd": "gcd", "lcm": "lcm", "log": "log",
	"ln": "ln", "lg": "lg", "exp": "exp", "sin": "sin", "cos": "cos", "tan": "tan",
	"tg": "tg", "ctg": "ctg", "cot": "cot", "min": "min", "max": "max",
	"sup": "sup", "inf": "inf", "lim": "lim", "det": "det", "dim": "dim",
	"ker": "ker", "deg": "deg", "arg": "arg", "sgn": "sgn",
}

func readLatexGroup(chars []rune, i *int) string {
	n := len(chars)
	for *i < n && unicode.IsSpace(chars[*i]) {
		*i++
	}
	if *i >= n {
		return ""
	}
	if chars[*i] == '{' {
		depth := 0
		start := *i + 1
		for *i < n {
			c := chars[*i]
			if c == '\\' && *i+1 < n {
				*i += 2
				continue
			}
			if c == '{' {
				depth++
			} else if c == '}' {
				depth--
				if depth == 0 {
					s := string(chars[start:*i])
					*i++
					return s
				}
			}
			*i++
		}
		return string(chars[start:n])
	}
	if chars[*i] == '\\' {
		start := *i
		*i++
		if *i < n && isASCIIAlpha(chars[*i]) {
			for *i < n && isASCIIAlpha(chars[*i]) {
				*i++
			}
		} else if *i < n {
			*i++
		}
		return string(chars[start:*i])
	}
	ch := chars[*i]
	*i++
	return string(ch)
}

func formatPDFMathAtom(s string) string {
	t := strings.TrimSpace(s)
	if t == "" {
		return ""
	}
	runes := []rune(t)
	simple := len(runes) == 1
	if !simple {
		simple = true
		for _, r := range runes {
			if !unicode.IsLetter(r) && !unicode.IsDigit(r) {
				simple = false
				break
			}
		}
	}
	if simple {
		return t
	}
	return "(" + t + ")"
}

func convertToUnicodeScript(s string, conv func(rune) (rune, bool)) (string, bool) {
	if s == "" || strings.ContainsRune(s, '\\') {
		return "", false
	}
	var out strings.Builder
	for _, r := range s {
		mapped, ok := conv(r)
		if !ok {
			return "", false
		}
		out.WriteRune(mapped)
	}
	return out.String(), true
}

func convertMathToPDFInner(expr string) string {
	chars := []rune(expr)
	n := len(chars)
	var out strings.Builder
	out.Grow(len(expr))

	for i := 0; i < n; {
		ch := chars[i]
		if ch == '\\' {
			if i+1 < n && isASCIIAlpha(chars[i+1]) {
				start := i + 1
				i++
				for i < n && isASCIIAlpha(chars[i]) {
					i++
				}
				cmd := string(chars[start:i])
				switch cmd {
				case "frac", "dfrac", "tfrac":
					a := convertMathToPDFInner(readLatexGroup(chars, &i))
					b := convertMathToPDFInner(readLatexGroup(chars, &i))
					out.WriteString(formatPDFMathAtom(a) + "/" + formatPDFMathAtom(b))
				case "sqrt":
					for i < n && unicode.IsSpace(chars[i]) {
						i++
					}
					if i < n && chars[i] == '[' {
						i++
						rStart := i
						for i < n && chars[i] != ']' {
							i++
						}
						root := convertMathToPDFInner(string(chars[rStart:i]))
						if i < n {
							i++
						}
						if sup, ok := convertToUnicodeScript(root, toUnicodeSuperscript); ok {
							out.WriteString(sup)
						}
					}
					inner := convertMathToPDFInner(readLatexGroup(chars, &i))
					out.WriteRune('√')
					out.WriteString(formatPDFMathAtom(inner))
				case "pmod":
					m := convertMathToPDFInner(readLatexGroup(chars, &i))
					out.WriteString(" (mod " + strings.TrimSpace(m) + ")")
				case "text", "mbox", "textrm", "textbf", "textit", "texttt", "textsf",
					"operatorname", "mathrm", "mathit", "mathbf", "mathsf", "mathtt",
					"mathbb", "mathcal", "mathfrak", "boldsymbol", "bm", "hat", "bar",
					"vec", "tilde", "dot", "ddot", "overline", "underline", "widetilde", "widehat":
					out.WriteString(convertMathToPDFInner(readLatexGroup(chars, &i)))
				case "left", "right", "big", "Big", "bigg", "Bigg", "bigl", "bigr", "Bigl", "Bigr":
					// skip sizing commands
				case "quad", "qquad":
					out.WriteByte(' ')
				default:
					if u, ok := latexCmdPDFMap[cmd]; ok {
						out.WriteString(u)
					}
				}
				continue
			} else if i+1 < n {
				next := chars[i+1]
				i += 2
				switch next {
				case ',', ';', ':', ' ', '\\':
					out.WriteByte(' ')
				case '!', '{', '}', '^', '~':
				case '%':
					out.WriteString(`\%`)
				case '#':
					out.WriteString(`\#`)
				case '&':
					out.WriteString(`\&`)
				case '$':
					out.WriteString(`\$`)
				case '_':
					out.WriteString(`\_`)
				default:
					out.WriteRune(next)
				}
				continue
			}
			i++
			continue
		}

		if ch == '^' {
			i++
			inner := strings.TrimSpace(convertMathToPDFInner(readLatexGroup(chars, &i)))
			if inner != "" {
				if sup, ok := convertToUnicodeScript(inner, toUnicodeSuperscript); ok {
					out.WriteString(sup)
				} else {
					out.WriteString(`\textasciicircum{}` + formatPDFMathAtom(inner))
				}
			}
			continue
		}
		if ch == '_' {
			i++
			inner := strings.TrimSpace(convertMathToPDFInner(readLatexGroup(chars, &i)))
			if inner != "" {
				if sub, ok := convertToUnicodeScript(inner, toUnicodeSubscript); ok {
					out.WriteString(sub)
				} else {
					out.WriteString(`\_` + inner)
				}
			}
			continue
		}

		if strings.ContainsRune("{}$%#&", ch) {
			i++
			continue
		}
		if ch == '~' {
			out.WriteByte(' ')
			i++
			continue
		}
		out.WriteRune(ch)
		i++
	}
	return out.String()
}

// MathToPDFString converts raw inline math into clean Unicode safe for hyperref PDF bookmarks.
func MathToPDFString(expr string) string {
	raw := convertMathToPDFInner(expr)
	var out strings.Builder
	out.Grow(len(raw))
	prevSpace := false
	for _, r := range raw {
		if unicode.IsSpace(r) {
			if out.Len() > 0 && !prevSpace {
				out.WriteByte(' ')
				prevSpace = true
			}
		} else {
			out.WriteRune(r)
			prevSpace = false
		}
	}
	return strings.TrimSuffix(out.String(), " ")
}
