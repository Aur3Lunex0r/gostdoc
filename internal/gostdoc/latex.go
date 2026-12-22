package gostdoc

import (
	"fmt"
	"math"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

// EscapeLatexText escapes plain text for XeLaTeX while preserving GOST NBSP (`~`)
// and emitting raw Unicode minus `−` (U+2212) directly (avoids forcing math mode on NoMath docs).
func EscapeLatexText(s string) string {
	var out strings.Builder
	out.Grow(len(s) + 16)
	for _, ch := range s {
		switch ch {
		case '\\':
			out.WriteString(`\textbackslash{}`)
		case '{':
			out.WriteString(`\{`)
		case '}':
			out.WriteString(`\}`)
		case '$':
			out.WriteString(`\$`)
		case '&':
			out.WriteString(`\&`)
		case '#':
			out.WriteString(`\#`)
		case '%':
			out.WriteString(`\%`)
		case '_':
			out.WriteString(`\_`)
		case '^':
			out.WriteString(`\textasciicircum{}`)
		case '~':
			out.WriteString(`\textasciitilde{}`)
		case NBSP:
			out.WriteByte('~')
		default:
			out.WriteRune(ch)
		}
	}
	return out.String()
}

// normalizeCodeBlockText unifies newlines, expands tabs to 4 spaces, removes BOM/ZW chars
// and trailing spaces, and drops empty/whitespace-only lines (no ghost lines in PDF listings).
func normalizeCodeBlockText(raw string) string {
	norm := strings.ReplaceAll(raw, "\r\n", "\n")
	norm = strings.ReplaceAll(norm, "\r", "\n")
	rawLines := strings.Split(norm, "\n")
	lines := make([]string, 0, len(rawLines))
	for _, ln := range rawLines {
		var expanded strings.Builder
		expanded.Grow(len(ln))
		col := 0
		for _, ch := range ln {
			if ch == '\uFEFF' || ch == '\u200B' || ch == '\u2060' {
				continue
			}
			if ch == '\t' {
				spaces := 4 - (col % 4)
				for k := 0; k < spaces; k++ {
					expanded.WriteByte(' ')
				}
				col += spaces
			} else {
				expanded.WriteRune(ch)
				col++
			}
		}
		cleaned := strings.TrimRight(expanded.String(), " ")
		if cleaned != "" {
			lines = append(lines, cleaned)
		}
	}
	return strings.Join(lines, "\n")
}

func escapeLatexBreakablePlain(s string) string {
	var out strings.Builder
	out.Grow(len(s) + 16)
	var tok strings.Builder

	flushTok := func() {
		t := tok.String()
		tok.Reset()
		if t == "" {
			return
		}
		runes := []rune(t)
		charCount := len(runes)
		allDigits := charCount >= LongNumMin
		if allDigits {
			for _, r := range runes {
				if !isASCIIDigit(r) {
					allDigits = false
					break
				}
			}
		}
		if charCount >= LongTokenMin || allDigits {
			for idx, r := range runes {
				if idx > 0 {
					out.WriteString(`\allowbreak{}`)
				}
				out.WriteString(EscapeLatexText(string(r)))
			}
		} else if charCount >= 12 && strings.ContainsRune(t, '_') {
			for _, r := range runes {
				out.WriteString(EscapeLatexText(string(r)))
				if r == '_' {
					out.WriteString(`\allowbreak{}`)
				}
			}
		} else {
			out.WriteString(EscapeLatexText(t))
		}
	}

	for _, ch := range s {
		if unicode.IsSpace(ch) && ch != NBSP {
			flushTok()
			out.WriteRune(ch)
		} else if ch == NBSP {
			flushTok()
			out.WriteByte('~')
		} else {
			tok.WriteRune(ch)
		}
	}
	flushTok()
	return out.String()
}

func escapeLatexBreakable(s string) string {
	if !strings.ContainsRune(s, '\x00') {
		return escapeLatexBreakablePlain(s)
	}
	var out strings.Builder
	out.Grow(len(s) + 16)
	rem := s
	for {
		start := strings.IndexByte(rem, '\x00')
		if start < 0 {
			break
		}
		out.WriteString(escapeLatexBreakablePlain(rem[:start]))
		after := rem[start+1:]
		endRel := strings.IndexByte(after, '\x00')
		if endRel >= 0 {
			out.WriteString(rem[start : start+1+endRel+1])
			rem = after[endRel+1:]
		} else {
			rem = after
		}
	}
	out.WriteString(escapeLatexBreakablePlain(rem))
	return out.String()
}

// escapeLatexInlineCode escapes inline monospace code so long tokens (IP ranges, paths, URLs,
// snake_case identifiers) can break cleanly at punctuation without overflowing the right margin,
// while preventing breaks immediately after leading CLI option hyphens like `-pthread`.
func escapeLatexInlineCode(s string) string {
	var out strings.Builder
	out.Grow(len(s) + 24)
	var tok strings.Builder

	flushTok := func() {
		t := tok.String()
		tok.Reset()
		if t == "" {
			return
		}
		runes := []rune(t)
		n := len(runes)
		allDigits := n >= LongNumMin
		if allDigits {
			for _, r := range runes {
				if !isASCIIDigit(r) {
					allDigits = false
					break
				}
			}
		}
		if n >= LongTokenMin || allDigits {
			for idx, r := range runes {
				if idx > 0 {
					out.WriteString(`\allowbreak{}`)
				}
				out.WriteString(EscapeLatexText(string(r)))
			}
			return
		}
		// Keep leading hyphens glued to flag names (e.g., `-pthread`, `--output`).
		leadHyphens := 0
		for leadHyphens < n && runes[leadHyphens] == '-' {
			leadHyphens++
		}
		for idx, r := range runes {
			if idx < leadHyphens && leadHyphens < n {
				out.WriteString(`\mbox{-}`)
				continue
			}
			out.WriteString(EscapeLatexText(string(r)))
			if n >= 12 && idx+1 < n {
				switch r {
				case '_', '/', ':', ',', ';', EnDash, EmDash, '.':
					out.WriteString(`\allowbreak{}`)
				}
			}
		}
	}

	for _, ch := range s {
		if unicode.IsSpace(ch) && ch != NBSP {
			flushTok()
			out.WriteRune(ch)
		} else if ch == NBSP {
			flushTok()
			out.WriteByte('~')
		} else {
			tok.WriteRune(ch)
		}
	}
	flushTok()
	return out.String()
}

func isSafeHrefURL(raw string) bool {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		return false
	}
	if colon := strings.IndexByte(trimmed, ':'); colon >= 0 {
		before := trimmed[:colon]
		if !strings.ContainsAny(before, "/?#") {
			switch strings.ToLower(before) {
			case "http", "https", "mailto", "ftp":
				return true
			default:
				return false
			}
		}
	}
	return true
}

func escapeHrefURL(raw string) string {
	var out strings.Builder
	out.Grow(len(raw) + 8)
	for _, ch := range raw {
		if unicode.IsControl(ch) {
			continue
		}
		switch ch {
		case '#':
			out.WriteString(`\#`)
		case '%':
			out.WriteString(`\%`)
		case '{':
			out.WriteString(`\{`)
		case '}':
			out.WriteString(`\}`)
		case '\\':
			out.WriteByte('/')
		default:
			out.WriteRune(ch)
		}
	}
	return out.String()
}

// capFirstOutsideCode capitalizes the first alphabetic character in prose without altering
// identifier casing inside leading inline code or math.
func capFirstOutsideCode(s string) string {
	trimmed := strings.TrimSpace(s)
	if trimmed == "" {
		return ""
	}
	if strings.HasPrefix(trimmed, "`") || strings.HasPrefix(trimmed, "$") {
		return trimmed
	}
	var out strings.Builder
	out.Grow(len(trimmed) + 4)
	done := false
	for _, ch := range trimmed {
		if !done && (ch == '*' || ch == '«' || ch == '"' || ch == '\u201C' || ch == '\u201E' || ch == '(' || ch == '[') {
			out.WriteRune(ch)
			continue
		}
		if !done && unicode.IsLetter(ch) {
			out.WriteRune(unicode.ToUpper(ch))
			done = true
		} else {
			out.WriteRune(ch)
			done = true
		}
	}
	return out.String()
}

func normalizeCaptionText(raw string) string {
	t := strings.TrimSpace(raw)
	stripped := t
	if !strings.HasSuffix(t, "...") {
		stripped = strings.TrimRight(t, ".")
	}
	return capFirstOutsideCode(stripped)
}

func normalizeTableHeaderCell(raw string) string {
	t := strings.TrimSpace(raw)
	lower := strings.ToLower(t)
	keepDot := strings.HasSuffix(lower, "...")
	if !keepDot {
		for _, abbr := range []string{
			"шт.", "экз.", "чел.", "руб.", "г.", "см.", "мм.", "т.д.", "т. д.", "д.р.", "пр.",
			"п. п.", "п.п.", "тыс.", "млн.", "ед.", "об.", "дб.", "с.",
		} {
			if strings.HasSuffix(lower, abbr) {
				keepDot = true
				break
			}
		}
	}
	cleaned := t
	if !keepDot {
		cleaned = strings.TrimRight(t, ".")
	}
	return capFirstOutsideCode(cleaned)
}

var (
	bareURLRx       = regexp.MustCompile(`https?://[^\s<>]+`)
	eqExplParenRx   = regexp.MustCompile(`(?i)((?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)?\(@eq:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)\)`)
	eqExplBareRx    = regexp.MustCompile(`(?i)((?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)?@eq:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	figExplRx       = regexp.MustCompile(`(?i)((?:рисун(?:ок|к[а-яё]*)|рис\.)\s+)?@fig:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	tblExplRx       = regexp.MustCompile(`(?i)((?:таблиц[а-яё]*|табл\.)\s+)?@tbl:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	secExplRx       = regexp.MustCompile(`(?i)((?:раздел[а-яё]*|подраздел[а-яё]*|п\.)\s+)?@sec:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	appExplRx       = regexp.MustCompile(`(?i)((?:приложени[а-яё]*|прил\.)\s+)?@app:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	lstExplRx       = regexp.MustCompile(`(?i)((?:листинг[а-яё]*)\s+)?@lst:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	bibExplRx       = regexp.MustCompile(`\[(@[^\]]+)\]`)
	bibCommaListRx  = regexp.MustCompile(`^@[A-Za-z0-9_:-]+(?:\s*,\s*@[A-Za-z0-9_:-]+)+$`)
	bibOneRx        = regexp.MustCompile(`^@([A-Za-z0-9_:-]+)(.*)$`)
	plainFigRx      = regexp.MustCompile(`(?i)((?:рисун(?:ок|к[а-яё]*)|рис\.)\s+)([А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)`)
	plainTblRx      = regexp.MustCompile(`(?i)((?:таблиц[а-яё]*|табл\.)\s+)([А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)`)
	plainSecRx      = regexp.MustCompile(`(?i)((?:раздел[а-яё]*|подраздел[а-яё]*|п\.)\s+)(\d+(?:\.\d+)*)`)
	plainAppRx      = regexp.MustCompile(`(?i)((?:приложени[а-яё]*|прил\.)\s+)([А-ЯЁA-Z])`)
	plainLstRx      = regexp.MustCompile(`(?i)((?:листинг[а-яё]*)\s+)([А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)`)
	plainEqRx       = regexp.MustCompile(`(?i)((?:формул[а-яё]*|уравнени[а-яё]*|выражени[а-яё]*)\s+)\(([А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\)(?:(\s*[–\-]\s*)\(([А-ЯЁA-Z]\.\d+|\d+(?:\.\d+)?)\))?`)
	plainBibRx      = regexp.MustCompile(`\[(\d[^\]]*)\]`)
	plainBibValidRx = regexp.MustCompile(`(?i)^\d+(?:\s*[–\-]\s*\d+)?(?:\s*,\s*(?:(?:с\.|стр\.|разд\.|п\.|гл\.)[^;,\]]+|\d+(?:\s*[–\-]\s*\d+)?))*(?:\s*;\s*\d+(?:\s*[–\-]\s*\d+)?(?:\s*,\s*(?:(?:с\.|стр\.|разд\.|п\.|гл\.)[^;,\]]+|\d+(?:\s*[–\-]\s*\d+)?))*)*$`)
	plainBibLocRx   = regexp.MustCompile(`(?i)^(\s*[\d,\s–\-]+)(,\s*(?:с\.|стр\.|разд\.|п\.|гл\.).*)$`)
	digitsRx        = regexp.MustCompile(`\d+`)
	headingUpTokRx  = regexp.MustCompile("``[^\\n]+?``|`[^`\\n]+`|\\$[^$\\n]+\\$")
	leadingHNumRx   = regexp.MustCompile(`^((?:[А-ЯЁA-Z]\.)?\d+(?:\.\d+)*\s+)(.+)$`)
	numberedH1Rx    = regexp.MustCompile(`^\d+(?:\.\d+)*\s+`)
	bibStrip1Rx     = regexp.MustCompile(`^\[@?[A-Za-z0-9_:-]+\]\s*:?\s*`)
	bibStrip2Rx     = regexp.MustCompile(`^\d+\.\s+`)
	bibStrip3Rx     = regexp.MustCompile(`^\{#[A-Za-z0-9_:-]+\}\s*`)
	bibStrip4Rx       = regexp.MustCompile(`\s*\{#[A-Za-z0-9_:-]+\}\s*$`)
	bibStrip5Rx       = regexp.MustCompile(`^@[A-Za-z0-9_:-]+\s*:\s*`)
	prevBareRefPrepRx = regexp.MustCompile(`(?i)(?:^|[\s(\[«"])(по\s+данным|из\s+данных|на\s+основе|на\s+основании|в\s+соответствии\s+с|согласно|см\.|в|во|на|по|к|ко|из|до|от|для|без|о|об|с|со|над|под)(?:\s+также)?\s+$`)
	prevParenRefRx    = regexp.MustCompile(`[\(\[]$`)
	nextSameRefSepRx  = regexp.MustCompile(`(?i)^\s*(?:,|и|или|[–—-])\s*\(?@([a-z]+):`)
)

func polishAndLinkPlain(plain string, refs *RefRegistry, doPolish, autoLink, linkURLs, bindPreps bool) string {
	if plain == "" {
		return ""
	}

	var links []string
	stash := func(code string) string {
		idx := len(links)
		links = append(links, code)
		return fmt.Sprintf("\x00LNK%d\x00", idx)
	}

	fmtDisp := func(txt string) string {
		t := txt
		if doPolish {
			t = PolishGOSTProse(txt, bindPreps)
		}
		return escapeLatexBreakable(t)
	}

	makeLink := func(lbl string, hasLbl bool, disp string) string {
		esc := fmtDisp(disp)
		if hasLbl && lbl != "" {
			return stash(fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, esc))
		}
		return stash(esc)
	}

	cur := plain

	// 0. Bare http(s):// URLs
	if linkURLs && (strings.Contains(cur, "http://") || strings.Contains(cur, "https://")) {
		var out strings.Builder
		out.Grow(len(cur))
		last := 0
		for _, loc := range bareURLRx.FindAllStringIndex(cur, -1) {
			out.WriteString(cur[last:loc[0]])
			rawURL := cur[loc[0]:loc[1]]
			trail := ""
			for len(rawURL) > 0 {
				r, sz := utf8.DecodeLastRuneInString(rawURL)
				if strings.ContainsRune(".,;:!?»\"'", r) {
					rawURL = rawURL[:len(rawURL)-sz]
					trail = string(r) + trail
				} else {
					break
				}
			}
			for strings.HasSuffix(rawURL, ")") && strings.Count(rawURL, "(") < strings.Count(rawURL, ")") {
				rawURL = rawURL[:len(rawURL)-1]
				trail = ")" + trail
			}
			for strings.HasSuffix(rawURL, "]") && strings.Count(rawURL, "[") < strings.Count(rawURL, "]") {
				rawURL = rawURL[:len(rawURL)-1]
				trail = "]" + trail
			}
			if rawURL == "" || rawURL == "http://" || rawURL == "https://" {
				out.WriteString(cur[loc[0]:loc[1]])
			} else {
				href := escapeHrefURL(rawURL)
				var urlDisp strings.Builder
				urlDisp.Grow(len(rawURL) + 32)
				for _, ch := range rawURL {
					urlDisp.WriteString(EscapeLatexText(string(ch)))
					if strings.ContainsRune("/?&=_-.", ch) {
						urlDisp.WriteString(`\allowbreak{}`)
					}
				}
				out.WriteString(stash(fmt.Sprintf(`\href{%s}{%s}`, href, urlDisp.String())))
				out.WriteString(trail)
			}
			last = loc[1]
		}
		out.WriteString(cur[last:])
		cur = out.String()
	}

	if refs != nil {
		autoNounForBareRef := func(kind, before, after string) string {
			prep := ""
			if pm := prevBareRefPrepRx.FindStringSubmatch(before); pm != nil {
				prep = strings.Join(strings.Fields(strings.ToLower(pm[1])), " ")
			} else if kind != "eq" && prevParenRefRx.MatchString(before) {
				prep = "("
			} else {
				return ""
			}
			plural := false
			if nm := nextSameRefSepRx.FindStringSubmatch(after); nm != nil && strings.ToLower(nm[1]) == kind {
				plural = true
			}
			var nom, gen, dat, acc, inst, loc string
			switch kind {
			case "tbl":
				if plural {
					nom, gen, dat, acc, inst, loc = "таблицы", "таблиц", "таблицам", "таблицы", "таблицами", "таблицах"
				} else {
					nom, gen, dat, acc, inst, loc = "таблица", "таблицы", "таблице", "таблицу", "таблицей", "таблице"
				}
			case "fig":
				if plural {
					nom, gen, dat, acc, inst, loc = "рисунки", "рисунков", "рисункам", "рисунки", "рисунками", "рисунках"
				} else {
					nom, gen, dat, acc, inst, loc = "рисунок", "рисунка", "рисунку", "рисунок", "рисунком", "рисунке"
				}
			case "lst":
				if plural {
					nom, gen, dat, acc, inst, loc = "листинги", "листингов", "листингам", "листинги", "листингами", "листингах"
				} else {
					nom, gen, dat, acc, inst, loc = "листинг", "листинга", "листингу", "листинг", "листингом", "листинге"
				}
			case "app":
				if plural {
					nom, gen, dat, acc, inst, loc = "приложения", "приложений", "приложениям", "приложения", "приложениями", "приложениях"
				} else {
					nom, gen, dat, acc, inst, loc = "приложение", "приложения", "приложению", "приложение", "приложением", "приложении"
				}
			case "sec":
				if plural {
					nom, gen, dat, acc, inst, loc = "разделы", "разделов", "разделам", "разделы", "разделами", "разделах"
				} else {
					nom, gen, dat, acc, inst, loc = "раздел", "раздела", "разделу", "раздел", "разделом", "разделе"
				}
			case "eq":
				if plural {
					nom, gen, dat, acc, inst, loc = "формулы", "формул", "формулам", "формулы", "формулами", "формулах"
				} else {
					nom, gen, dat, acc, inst, loc = "формула", "формулы", "формуле", "формулу", "формулой", "формуле"
				}
			default:
				return ""
			}
			switch prep {
			case "в", "во", "о", "об":
				return loc + string(NBSP)
			case "на":
				if kind == "fig" {
					return loc + string(NBSP)
				}
				return acc + string(NBSP)
			case "к", "ко", "по", "согласно":
				return dat + string(NBSP)
			case "из", "до", "от", "для", "без", "по данным", "из данных", "на основе", "на основании":
				return gen + string(NBSP)
			case "с", "со", "над", "под", "в соответствии с":
				return inst + string(NBSP)
			case "см.":
				return acc + string(NBSP)
			case "(":
				return nom + string(NBSP)
			default:
				return ""
			}
		}

		// 1. Explicit GOST-MD cross-references (@eq:, @fig:, @tbl:, @sec:, @app:, @lst:)
		for _, eqRx := range []*regexp.Regexp{eqExplParenRx, eqExplBareRx} {
			var out strings.Builder
			out.Grow(len(cur))
			last := 0
			for _, m := range eqRx.FindAllStringSubmatchIndex(cur, -1) {
				before := cur[last:m[0]]
				out.WriteString(before)
				pre := ""
				if m[2] >= 0 && m[3] >= 0 {
					pre = cur[m[2]:m[3]]
				}
				key := cur[m[4]:m[5]]
				if val, ok := refs.Eq[key]; ok {
					lbl, hasLbl := refs.LblEq[key]
					if pre == "" {
						pre = autoNounForBareRef("eq", before, cur[m[1]:])
					}
					out.WriteString(makeLink(lbl, hasLbl, pre+val))
				} else {
					out.WriteString(cur[m[0]:m[1]])
				}
				last = m[1]
			}
			out.WriteString(cur[last:])
			cur = out.String()
		}

		explSpecs := []struct {
			kind string
			rx   *regexp.Regexp
		}{
			{"fig", figExplRx},
			{"tbl", tblExplRx},
			{"sec", secExplRx},
			{"app", appExplRx},
			{"lst", lstExplRx},
		}

		for _, sp := range explSpecs {
			var out strings.Builder
			out.Grow(len(cur))
			last := 0
			for _, m := range sp.rx.FindAllStringSubmatchIndex(cur, -1) {
				before := cur[last:m[0]]
				out.WriteString(before)
				pre := ""
				if m[2] >= 0 && m[3] >= 0 {
					pre = cur[m[2]:m[3]]
				}
				key := cur[m[4]:m[5]]
				if val, ok := refs.LookupValue(sp.kind, key); ok {
					lbl, hasLbl := refs.LookupLabel(sp.kind, key)
					if pre == "" {
						pre = autoNounForBareRef(sp.kind, before, cur[m[1]:])
					}
					out.WriteString(makeLink(lbl, hasLbl, pre+val))
				} else {
					out.WriteString(cur[m[0]:m[1]])
				}
				last = m[1]
			}
			out.WriteString(cur[last:])
			cur = out.String()
		}

		// Explicit bibliography refs [@key], [@key, с. 20], [@k1; @k2]
		{
			var out strings.Builder
			out.Grow(len(cur))
			last := 0
			for _, m := range bibExplRx.FindAllStringSubmatchIndex(cur, -1) {
				out.WriteString(cur[last:m[0]])
				inner := cur[m[2]:m[3]]
				var renderedGroups []string
				for _, grp := range strings.Split(inner, ";") {
					g := strings.TrimSpace(grp)
					if g == "" {
						continue
					}
					if bibCommaListRx.MatchString(g) {
						rawKeys := strings.Split(g, ",")
						sub := make([]string, 0, len(rawKeys))
						for _, kRaw := range rawKeys {
							k := strings.TrimPrefix(strings.TrimSpace(kRaw), "@")
							num, ok := refs.Bib[k]
							if !ok {
								num = k
							}
							esc := EscapeLatexText(num)
							if lbl, hasLbl := refs.LblBib[k]; hasLbl {
								sub = append(sub, fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, esc))
							} else {
								sub = append(sub, esc)
							}
						}
						renderedGroups = append(renderedGroups, strings.Join(sub, ", "))
					} else if mc := bibOneRx.FindStringSubmatch(g); mc != nil {
						k := mc[1]
						tailRaw := mc[2]
						num, ok := refs.Bib[k]
						if !ok {
							num = k
						}
						esc := EscapeLatexText(num)
						head := esc
						if lbl, hasLbl := refs.LblBib[k]; hasLbl {
							head = fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, esc)
						}
						tail := ""
						if tailRaw != "" {
							tail = fmtDisp(tailRaw)
						}
						renderedGroups = append(renderedGroups, head+tail)
					} else {
						renderedGroups = append(renderedGroups, fmtDisp(g))
					}
				}
				out.WriteString(stash("[" + strings.Join(renderedGroups, "; ") + "]"))
				last = m[1]
			}
			out.WriteString(cur[last:])
			cur = out.String()
		}

		// 2. Plain-text automatic cross-reference linking (with Unicode-aware word boundaries!)
		if autoLink {
			plainSpecs := []struct {
				kind string
				rx   *regexp.Regexp
			}{
				{"fig", plainFigRx},
				{"tbl", plainTblRx},
				{"sec", plainSecRx},
				{"app", plainAppRx},
				{"lst", plainLstRx},
			}
			for _, sp := range plainSpecs {
				var out strings.Builder
				out.Grow(len(cur))
				last := 0
				for _, m := range sp.rx.FindAllStringSubmatchIndex(cur, -1) {
					out.WriteString(cur[last:m[0]])
					full := cur[m[0]:m[1]]
					if isWordRune(prevRuneOrZero(cur, m[0])) || isWordRune(nextRuneOrZero(cur, m[1])) {
						out.WriteString(full)
						last = m[1]
						continue
					}
					num := cur[m[4]:m[5]]
					if lbl, ok := refs.LookupNumLabel(sp.kind, num); ok {
						out.WriteString(makeLink(lbl, true, full))
					} else {
						out.WriteString(full)
					}
					last = m[1]
				}
				out.WriteString(cur[last:])
				cur = out.String()
			}

			if len(refs.NumLblEq) > 0 {
				var out strings.Builder
				out.Grow(len(cur))
				last := 0
				for _, m := range plainEqRx.FindAllStringSubmatchIndex(cur, -1) {
					out.WriteString(cur[last:m[0]])
					full := cur[m[0]:m[1]]
					if isWordRune(prevRuneOrZero(cur, m[0])) {
						out.WriteString(full)
						last = m[1]
						continue
					}
					pre := cur[m[2]:m[3]]
					num1 := cur[m[4]:m[5]]
					if lbl1, ok := refs.LookupNumLabel("eq", num1); ok {
						if m[8] >= 0 && m[9] >= 0 {
							sep := "–"
							if m[6] >= 0 && m[7] >= 0 {
								sep = cur[m[6]:m[7]]
							}
							num2 := cur[m[8]:m[9]]
							p1 := fmt.Sprintf(`\hyperref[%s]{%s}`, lbl1, fmtDisp(pre+"("+num1+")"))
							var p2 string
							if lbl2, ok2 := refs.LookupNumLabel("eq", num2); ok2 {
								p2 = fmt.Sprintf(`\hyperref[%s]{%s}`, lbl2, fmtDisp("("+num2+")"))
							} else {
								p2 = fmtDisp("(" + num2 + ")")
							}
							out.WriteString(stash(p1 + fmtDisp(sep) + p2))
						} else {
							out.WriteString(makeLink(lbl1, true, full))
						}
					} else {
						out.WriteString(full)
					}
					last = m[1]
				}
				out.WriteString(cur[last:])
				cur = out.String()
			}

			if len(refs.NumLblBib) > 0 {
				var out strings.Builder
				out.Grow(len(cur))
				last := 0
				for _, m := range plainBibRx.FindAllStringSubmatchIndex(cur, -1) {
					out.WriteString(cur[last:m[0]])
					full := cur[m[0]:m[1]]
					inner := cur[m[2]:m[3]]
					if !plainBibValidRx.MatchString(strings.TrimSpace(inner)) {
						out.WriteString(full)
						last = m[1]
						continue
					}
					foundAny := false
					var outSemi []string
					for _, sp := range strings.Split(inner, ";") {
						if lm := plainBibLocRx.FindStringSubmatch(sp); lm != nil {
							numsPart := strings.TrimSpace(lm[1])
							locPart := lm[2]
							linkedNums := digitsRx.ReplaceAllStringFunc(numsPart, func(ns string) string {
								if lbl, ok := refs.NumLblBib[ns]; ok {
									foundAny = true
									return fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, ns)
								}
								return ns
							})
							outSemi = append(outSemi, linkedNums+fmtDisp(locPart))
						} else {
							linkedNums := digitsRx.ReplaceAllStringFunc(strings.TrimSpace(sp), func(ns string) string {
								if lbl, ok := refs.NumLblBib[ns]; ok {
									foundAny = true
									return fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, ns)
								}
								return ns
							})
							outSemi = append(outSemi, linkedNums)
						}
					}
					if foundAny {
						out.WriteString(stash("[" + strings.Join(outSemi, "; ") + "]"))
					} else {
						out.WriteString(full)
					}
					last = m[1]
				}
				out.WriteString(cur[last:])
				cur = out.String()
			}
		}
	}

	if doPolish {
		cur = PolishGOSTProse(cur, bindPreps)
	}
	cur = escapeLatexBreakable(cur)
	for idx, val := range links {
		cur = strings.ReplaceAll(cur, fmt.Sprintf("\x00LNK%d\x00", idx), val)
	}
	return cur
}

// RenderInline converts inline Obsidian Markdown to XeLaTeX.
func RenderInline(rawText string, refs *RefRegistry, doPolish, autoLink, linkURLs, bindPreps bool) string {
	return renderInlineOpts(rawText, refs, doPolish, autoLink, linkURLs, bindPreps, true, true, false)
}

func isEscapableMDChar(b byte) bool {
	switch b {
	case '\\', '`', '*', '_', '{', '}', '[', ']', '(', ')', '#', '+', '-', '.', '!', '|', '~', '=', '$', '<', '>':
		return true
	default:
		return false
	}
}

func wrapStrikePerWord(tex string) string {
	// Wrap each whitespace-separated piece in \gostStrike{...} so multi-word strikethrough
	// can wrap cleanly across line breaks (an \hbox cannot break across lines).
	var out strings.Builder
	out.Grow(len(tex) + 32)
	var word strings.Builder
	braceDepth := 0

	flushWord := func() {
		if word.Len() > 0 {
			out.WriteString(`\gostStrike{`)
			out.WriteString(word.String())
			out.WriteByte('}')
			word.Reset()
		}
	}

	for i := 0; i < len(tex); {
		ch := tex[i]
		if ch == '\\' && i+1 < len(tex) {
			word.WriteByte(ch)
			word.WriteByte(tex[i+1])
			i += 2
			continue
		}
		if ch == '{' {
			braceDepth++
			word.WriteByte(ch)
			i++
			continue
		}
		if ch == '}' {
			if braceDepth > 0 {
				braceDepth--
			}
			word.WriteByte(ch)
			i++
			continue
		}
		if braceDepth == 0 && (ch == ' ' || ch == '\t') {
			flushWord()
			out.WriteByte(ch)
			i++
			continue
		}
		word.WriteByte(ch)
		i++
	}
	flushWord()
	return out.String()
}

// findClosingDelim searches for delim starting at from, respecting backslash escapes and inline code.
// If wordBoundaryUnderscore is true, ensures the closing delimiter is NOT followed by a word rune.
func findClosingDelim(s string, from int, delim string, wordBoundaryUnderscore bool) int {
	n := len(s)
	dLen := len(delim)
	for i := from; i+dLen <= n; {
		if s[i] == '\\' && i+1 < n {
			i += 2
			continue
		}
		if s[i] == '`' {
			tickStart := i
			for i < n && s[i] == '`' {
				i++
			}
			tLen := i - tickStart
			if closeIdx := strings.Index(s[i:], strings.Repeat("`", tLen)); closeIdx >= 0 {
				i = i + closeIdx + tLen
				continue
			}
			continue
		}
		if s[i:i+dLen] == delim {
			// Ensure delimiter isn't immediately preceded by whitespace for emphasis
			if i > from && !unicode.IsSpace(prevRuneOrZero(s, i)) {
				if !wordBoundaryUnderscore || !isWordRune(nextRuneOrZero(s, i+dLen)) {
					return i
				}
			}
		}
		i++
	}
	return -1
}

// findBalancedBracket finds the matching closing `]` starting after `[` at openPos.
func findBalancedBracket(s string, openPos int) int {
	depth := 0
	for i := openPos; i < len(s); i++ {
		if s[i] == '\\' && i+1 < len(s) {
			i++
			continue
		}
		if s[i] == '[' {
			depth++
		} else if s[i] == ']' {
			depth--
			if depth == 0 {
				return i
			}
		}
	}
	return -1
}

func renderInlineOpts(
	rawText string,
	refs *RefRegistry,
	doPolish, autoLink, linkURLs, bindPreps bool,
	allowMono, allowEmphasis, pdfBookmarkSafe bool,
) string {
	text := rawText
	if doPolish {
		text = NormalizeQuotesAcrossInline(rawText)
	}

	var out strings.Builder
	out.Grow(len(text) + 16)
	var plainBuf strings.Builder

	flushPlain := func() {
		if plainBuf.Len() == 0 {
			return
		}
		out.WriteString(polishAndLinkPlain(plainBuf.String(), refs, doPolish, autoLink, linkURLs, bindPreps))
		plainBuf.Reset()
	}

	n := len(text)
	for i := 0; i < n; {
		// 1. Backslash escapes (\*, \_, \$, \|, \[, \], \~, \=, \\, \`)
		if text[i] == '\\' && i+1 < n && isEscapableMDChar(text[i+1]) {
			flushPlain()
			out.WriteString(EscapeLatexText(string(text[i+1])))
			i += 2
			continue
		}

		// 2. Inline code: ``...`` or `...`
		if text[i] == '`' {
			if i+1 < n && text[i+1] == '`' {
				if closeRel := strings.Index(text[i+2:], "``"); closeRel > 0 {
					flushPlain()
					inner := escapeLatexInlineCode(strings.TrimSpace(text[i+2 : i+2+closeRel]))
					if allowMono {
						out.WriteString(`{\ttfamily ` + inner + `}`)
					} else {
						out.WriteString(inner)
					}
					i = i + 2 + closeRel + 2
					continue
				}
			} else {
				if closeRel := strings.IndexByte(text[i+1:], '`'); closeRel > 0 {
					flushPlain()
					inner := escapeLatexInlineCode(text[i+1 : i+1+closeRel])
					if allowMono {
						out.WriteString(`{\ttfamily ` + inner + `}`)
					} else {
						out.WriteString(inner)
					}
					i = i + 1 + closeRel + 1
					continue
				}
			}
		}

		// 3. Inline LaTeX math: $...$
		if text[i] == '$' && (i+1 >= n || text[i+1] != '$') {
			closeIdx := -1
			for j := i + 1; j < n; j++ {
				if text[j] == '\\' && j+1 < n {
					j++
					continue
				}
				if text[j] == '\n' {
					break
				}
				if text[j] == '$' {
					closeIdx = j
					break
				}
			}
			if closeIdx > i+1 {
				flushPlain()
				rawMath := text[i+1 : closeIdx]
				texMath := RenderBreakableMath(rawMath)
				if pdfBookmarkSafe {
					pdfMath := MathToPDFString(rawMath)
					out.WriteString(fmt.Sprintf(`\texorpdfstring{%s}{%s}`, texMath, pdfMath))
				} else {
					out.WriteString(texMath)
				}
				i = closeIdx + 1
				continue
			}
		}

		// 4. Inline HTML tags commonly used in Obsidian: <br>, <br/>, <sup>...</sup>, <sub>...</sub>
		if text[i] == '<' {
			restLower := strings.ToLower(text[i:])
			if strings.HasPrefix(restLower, "<br>") {
				flushPlain()
				if pdfBookmarkSafe {
					out.WriteByte(' ')
				} else {
					out.WriteString(`\newline `)
				}
				i += 4
				continue
			}
			if strings.HasPrefix(restLower, "<br/>") {
				flushPlain()
				if pdfBookmarkSafe {
					out.WriteByte(' ')
				} else {
					out.WriteString(`\newline `)
				}
				i += 5
				continue
			}
			if strings.HasPrefix(restLower, "<br />") {
				flushPlain()
				if pdfBookmarkSafe {
					out.WriteByte(' ')
				} else {
					out.WriteString(`\newline `)
				}
				i += 6
				continue
			}
			if strings.HasPrefix(restLower, "<sup>") {
				if endRel := strings.Index(restLower[5:], "</sup>"); endRel >= 0 {
					flushPlain()
					inner := renderInlineOpts(text[i+5:i+5+endRel], refs, false, false, false, false, allowMono, allowEmphasis, pdfBookmarkSafe)
					if pdfBookmarkSafe {
						out.WriteString(inner)
					} else {
						out.WriteString(`\textsuperscript{` + inner + `}`)
					}
					i = i + 5 + endRel + 6
					continue
				}
			}
			if strings.HasPrefix(restLower, "<sub>") {
				if endRel := strings.Index(restLower[5:], "</sub>"); endRel >= 0 {
					flushPlain()
					inner := renderInlineOpts(text[i+5:i+5+endRel], refs, false, false, false, false, allowMono, allowEmphasis, pdfBookmarkSafe)
					if pdfBookmarkSafe {
						out.WriteString(inner)
					} else {
						out.WriteString(`\textsubscript{` + inner + `}`)
					}
					i = i + 5 + endRel + 6
					continue
				}
			}
		}

		// 5. Obsidian inline footnote: ^[footnote text]
		if text[i] == '^' && i+1 < n && text[i+1] == '[' {
			if closeIdx := findBalancedBracket(text, i+1); closeIdx > i+2 {
				flushPlain()
				fnRaw := strings.TrimSpace(text[i+2 : closeIdx])
				if !pdfBookmarkSafe {
					body := renderInlineOpts(fnRaw, refs, doPolish, false, true, false, true, true, false)
					out.WriteString(`\footnote{` + body + `}`)
				}
				i = closeIdx + 1
				continue
			}
		}

		// 6. Obsidian wikilinks: [[target|alias]], [[#Heading]], [[Note#Heading|Alias]]
		if text[i] == '[' && i+1 < n && text[i+1] == '[' {
			if closeRel := strings.Index(text[i+2:], "]]"); closeRel > 0 {
				flushPlain()
				content := text[i+2 : i+2+closeRel]
				target := content
				alias := ""
				if pipeIdx := strings.IndexByte(content, '|'); pipeIdx >= 0 {
					target = strings.TrimSpace(content[:pipeIdx])
					alias = strings.TrimSpace(content[pipeIdx+1:])
				}
				disp := alias
				lbl := ""
				if strings.HasPrefix(target, "#") {
					headingName := strings.TrimSpace(target[1:])
					if disp == "" {
						disp = headingName
					}
					if refs != nil {
						lbl = refs.HeadingLabels[strings.ToLower(headingName)]
					}
				} else if hashIdx := strings.IndexByte(target, '#'); hashIdx >= 0 {
					headingName := strings.TrimSpace(target[hashIdx+1:])
					if disp == "" {
						if headingName != "" {
							disp = headingName
						} else {
							disp = strings.TrimSpace(target[:hashIdx])
						}
					}
					if refs != nil && headingName != "" {
						lbl = refs.HeadingLabels[strings.ToLower(headingName)]
					}
				} else if disp == "" {
					disp = target
				}
				renderedDisp := renderInlineOpts(disp, refs, doPolish, false, false, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if lbl != "" && !pdfBookmarkSafe {
					out.WriteString(fmt.Sprintf(`\hyperref[%s]{%s}`, lbl, renderedDisp))
				} else {
					out.WriteString(renderedDisp)
				}
				i = i + 2 + closeRel + 2
				continue
			}
		}

		// 7. Footnote reference [^id] or Markdown link [label](url)
		if text[i] == '[' {
			// Check [^id]
			if i+2 < n && text[i+1] == '^' {
				j := i + 2
				for j < n && (isASCIIAlpha(rune(text[j])) || isASCIIDigit(rune(text[j])) || text[j] == '_' || text[j] == '-') {
					j++
				}
				if j > i+2 && j < n && text[j] == ']' {
					flushPlain()
					fnID := text[i+2 : j]
					if refs != nil && !pdfBookmarkSafe {
						if fnText, ok := refs.Footnotes[fnID]; ok {
							body := renderInlineOpts(fnText, refs, doPolish, false, true, false, true, true, false)
							out.WriteString(`\footnote{` + body + `}`)
							i = j + 1
							continue
						}
					}
					out.WriteString(EscapeLatexText(text[i : j+1]))
					i = j + 1
					continue
				}
			}

			// Check [label](url)
			if closeBracket := findBalancedBracket(text, i); closeBracket > i+1 && closeBracket+1 < n && text[closeBracket+1] == '(' {
				// Find matching closing paren supporting balanced inner parens
				pDepth := 0
				closeParen := -1
				for j := closeBracket + 1; j < n; j++ {
					if text[j] == '\\' && j+1 < n {
						j++
						continue
					}
					if text[j] == '\n' {
						break
					}
					if text[j] == '(' {
						pDepth++
					} else if text[j] == ')' {
						pDepth--
						if pDepth == 0 {
							closeParen = j
							break
						}
					}
				}
				if closeParen > closeBracket+2 {
					flushPlain()
					rawLbl := text[i+1 : closeBracket]
					rawURL := strings.TrimSpace(text[closeBracket+2 : closeParen])
					// Strip optional link title
					if strings.HasPrefix(rawURL, "<") {
						if gt := strings.IndexByte(rawURL, '>'); gt > 1 {
							rawURL = rawURL[1:gt]
						}
					} else if sp := strings.IndexByte(rawURL, ' '); sp > 0 {
						rawURL = rawURL[:sp]
					}
					lbl := renderInlineOpts(rawLbl, nil, doPolish, false, false, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
					if isSafeHrefURL(rawURL) && !pdfBookmarkSafe {
						out.WriteString(fmt.Sprintf(`\href{%s}{%s}`, escapeHrefURL(rawURL), lbl))
					} else {
						out.WriteString(lbl)
					}
					i = closeParen + 1
					continue
				}
			}
		}

		// 8. Strikethrough ~~text~~
		if i+1 < n && text[i] == '~' && text[i+1] == '~' {
			if closeIdx := findClosingDelim(text, i+2, "~~", false); closeIdx > i+2 {
				flushPlain()
				inner := renderInlineOpts(text[i+2:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(wrapStrikePerWord(inner))
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 2
				continue
			}
		}

		// 9. Obsidian highlight ==text== (GOST monochrome: bold accent in body, plain in headings/captions)
		if i+1 < n && text[i] == '=' && text[i+1] == '=' {
			if closeIdx := findClosingDelim(text, i+2, "==", false); closeIdx > i+2 {
				flushPlain()
				inner := renderInlineOpts(text[i+2:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textbf{` + inner + `}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 2
				continue
			}
		}

		// 10. Bold+italic ***text*** or ___text___
		if i+2 < n && text[i] == '*' && text[i+1] == '*' && text[i+2] == '*' && (i+3 < n && !unicode.IsSpace(nextRuneOrZero(text, i+3))) {
			if closeIdx := findClosingDelim(text, i+3, "***", false); closeIdx > i+3 {
				flushPlain()
				inner := renderInlineOpts(text[i+3:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textbf{\textit{` + inner + `}}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 3
				continue
			}
		}
		if i+2 < n && text[i] == '_' && text[i+1] == '_' && text[i+2] == '_' && !isWordRune(prevRuneOrZero(text, i)) && (i+3 < n && !unicode.IsSpace(nextRuneOrZero(text, i+3))) {
			if closeIdx := findClosingDelim(text, i+3, "___", true); closeIdx > i+3 {
				flushPlain()
				inner := renderInlineOpts(text[i+3:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textbf{\textit{` + inner + `}}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 3
				continue
			}
		}

		// 11. Bold **text** or __text__ (word-boundary safe for _)
		if i+1 < n && text[i] == '*' && text[i+1] == '*' && (i+2 < n && !unicode.IsSpace(nextRuneOrZero(text, i+2))) {
			if closeIdx := findClosingDelim(text, i+2, "**", false); closeIdx > i+2 {
				flushPlain()
				inner := renderInlineOpts(text[i+2:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textbf{` + inner + `}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 2
				continue
			}
		}
		if i+1 < n && text[i] == '_' && text[i+1] == '_' && !isWordRune(prevRuneOrZero(text, i)) && (i+2 < n && !unicode.IsSpace(nextRuneOrZero(text, i+2))) {
			if closeIdx := findClosingDelim(text, i+2, "__", true); closeIdx > i+2 {
				flushPlain()
				inner := renderInlineOpts(text[i+2:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textbf{` + inner + `}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 2
				continue
			}
		}

		// 12. Italic *text* or _text_ (word-boundary safe for _ so snake_case stays intact!)
		if text[i] == '*' && (i+1 < n && text[i+1] != '*' && !unicode.IsSpace(nextRuneOrZero(text, i+1))) {
			if closeIdx := findClosingDelim(text, i+1, "*", false); closeIdx > i+1 {
				flushPlain()
				inner := renderInlineOpts(text[i+1:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textit{` + inner + `}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 1
				continue
			}
		}
		if text[i] == '_' && !isWordRune(prevRuneOrZero(text, i)) && (i+1 < n && text[i+1] != '_' && !unicode.IsSpace(nextRuneOrZero(text, i+1))) {
			if closeIdx := findClosingDelim(text, i+1, "_", true); closeIdx > i+1 {
				flushPlain()
				inner := renderInlineOpts(text[i+1:closeIdx], refs, doPolish, autoLink, linkURLs, bindPreps, allowMono, allowEmphasis, pdfBookmarkSafe)
				if allowEmphasis && !pdfBookmarkSafe {
					out.WriteString(`\textit{` + inner + `}`)
				} else {
					out.WriteString(inner)
				}
				i = closeIdx + 1
				continue
			}
		}

		// Plain character
		_, sz := utf8.DecodeRuneInString(text[i:])
		plainBuf.WriteString(text[i : i+sz])
		i += sz
	}

	flushPlain()
	return out.String()
}

func renderHeadingUpper(title string, refs *RefRegistry) string {
	var uppered strings.Builder
	uppered.Grow(len(title))
	pos := 0
	for _, loc := range headingUpTokRx.FindAllStringIndex(title, -1) {
		if loc[0] > pos {
			uppered.WriteString(strings.ToUpper(title[pos:loc[0]]))
		}
		uppered.WriteString(title[loc[0]:loc[1]])
		pos = loc[1]
	}
	if pos < len(title) {
		uppered.WriteString(strings.ToUpper(title[pos:]))
	}
	return renderInlineOpts(uppered.String(), refs, true, false, false, true, false, false, true)
}

func renderHeadingSentence(title string, refs *RefRegistry) string {
	trimmed := strings.TrimSpace(title)
	normalized := capFirstOutsideCode(trimmed)
	if m := leadingHNumRx.FindStringSubmatch(trimmed); m != nil {
		normalized = m[1] + capFirstOutsideCode(m[2])
	}
	return renderInlineOpts(normalized, refs, true, false, false, true, false, false, true)
}

var (
	visLinkRx = regexp.MustCompile(`\[([^\]]+)\]\([^)]+\)`)
	visWikiRx = regexp.MustCompile(`\[\[(?:[^|\]]+\|)?([^\]]+)\]\]`)
	visEmphRx = regexp.MustCompile(`\*\*|\*|~~|==`)
	visUnitRx = regexp.MustCompile(`(\d)\s+(` + ruUnitsAlt + `)`)
	visBrRx   = regexp.MustCompile(`(?i)<br\s*/?>`)
)

func tableCharWidthPt(ch rune, isMono bool) float64 {
	if isMono {
		return 7.4
	}
	switch ch {
	case ' ', NBSP, '.', ',', ':', ';', '!', '\'', '"', 'i', 'l', 'I', 'j', 't', 'f', 'r', '(', ')', '[', ']', '|', '/':
		return 3.8
	case '-':
		return 4.2
	case MinusChar, '–', '+', '=', '<', '>', '±', '≤', '≥', '≈', '×', '÷':
		return 7.0
	case '—':
		return 12.0
	case 'Ж', 'Ш', 'Щ', 'Ю', 'Ы', 'Ф', 'М', 'Д', 'W', 'M', 'ж', 'ш', 'щ', 'ю', 'ы', 'ф', 'м', 'w', 'm', '%', '@':
		return 8.0
	default:
		if isASCIIDigit(ch) {
			return 6.2
		}
		if unicode.IsUpper(ch) {
			return 7.2
		}
		return 6.0
	}
}

type styledChar struct {
	ch     rune
	w      float64
	isMono bool
}

func parseMathGroupRaw(s string, i int) (string, int) {
	n := len(s)
	if i >= n {
		return "", n
	}
	if s[i] == '{' {
		depth := 1
		j := i + 1
		for j < n && depth > 0 {
			if s[j] == '\\' && j+1 < n {
				j += 2
				continue
			}
			if s[j] == '{' {
				depth++
			} else if s[j] == '}' {
				depth--
			}
			j++
		}
		if depth == 0 {
			return s[i+1 : j-1], j
		}
		return s[i+1:], n
	}
	if s[i] == '\\' {
		j := i + 1
		for j < n && isASCIIAlpha(rune(s[j])) {
			j++
		}
		if j == i+1 && j < n {
			j++
		}
		return s[i:j], j
	}
	r, sz := utf8.DecodeRuneInString(s[i:])
	return string(r), i + sz
}

func sumStyledWidth(items []styledChar) float64 {
	total := 0.0
	for _, sc := range items {
		total += sc.w
	}
	return total
}

func appendMathStyledChars(expr string, scale float64, out *[]styledChar) {
	appendMathStyledCharsMode(expr, scale, false, out)
}

func appendMathStyledCharsMode(expr string, scale float64, preserveSpace bool, out *[]styledChar) {
	i := 0
	n := len(expr)
	for i < n {
		r, sz := utf8.DecodeRuneInString(expr[i:])
		if unicode.IsSpace(r) {
			if preserveSpace {
				*out = append(*out, styledChar{ch: ' ', w: 3.8 * scale})
			}
			i += sz
			continue
		}
		if r == '{' {
			grp, ni := parseMathGroupRaw(expr, i)
			if grp == "," {
				*out = append(*out, styledChar{ch: ',', w: 3.4 * scale})
			} else {
				appendMathStyledCharsMode(grp, scale, preserveSpace, out)
			}
			i = ni
			continue
		}
		if r == '^' || r == '_' {
			grp, ni := parseMathGroupRaw(expr, i+1)
			appendMathStyledCharsMode(grp, scale*0.76, false, out)
			i = ni
			continue
		}
		if r == '\\' {
			j := i + 1
			for j < n && isASCIIAlpha(rune(expr[j])) {
				j++
			}
			if j == i+1 {
				if j < n {
					sym, ssz := utf8.DecodeRuneInString(expr[j:])
					switch sym {
					case ',':
						*out = append(*out, styledChar{ch: NBSP, w: 2.5 * scale})
					case ';':
						*out = append(*out, styledChar{ch: NBSP, w: 3.5 * scale})
					case ':':
						*out = append(*out, styledChar{ch: NBSP, w: 3.0 * scale})
					case ' ':
						*out = append(*out, styledChar{ch: ' ', w: 3.8 * scale})
					case '!':
						// negative thin space
					case '{', '}', '%', '$', '&', '#', '_':
						*out = append(*out, styledChar{ch: sym, w: tableCharWidthPt(sym, false) * scale})
					default:
						*out = append(*out, styledChar{ch: sym, w: tableCharWidthPt(sym, false) * scale})
					}
					i = j + ssz
				} else {
					i = n
				}
				continue
			}
			cmd := expr[i+1 : j]
			i = j
			switch cmd {
			case "text", "textrm", "textbf", "textit", "mbox", "mathrm", "mathbf", "mathit", "mathsf", "operatorname", "mathbb", "mathcal", "boldsymbol":
				for i < n && (expr[i] == ' ' || expr[i] == '\t') {
					i++
				}
				grp, ni := parseMathGroupRaw(expr, i)
				textSpaces := cmd == "text" || cmd == "textrm" || cmd == "textbf" || cmd == "textit" || cmd == "mbox"
				appendMathStyledCharsMode(grp, scale, textSpaces, out)
				i = ni
			case "frac", "dfrac", "tfrac":
				for i < n && (expr[i] == ' ' || expr[i] == '\t') {
					i++
				}
				a, ni := parseMathGroupRaw(expr, i)
				i = ni
				for i < n && (expr[i] == ' ' || expr[i] == '\t') {
					i++
				}
				b, ni2 := parseMathGroupRaw(expr, i)
				i = ni2
				var oa, ob []styledChar
				appendMathStyledChars(a, scale*0.85, &oa)
				appendMathStyledChars(b, scale*0.85, &ob)
				w := math.Max(sumStyledWidth(oa), sumStyledWidth(ob)) + 4.0*scale
				*out = append(*out, styledChar{ch: 'X', w: w})
			case "sqrt":
				for i < n && (expr[i] == ' ' || expr[i] == '\t') {
					i++
				}
				if i < n && expr[i] == '[' {
					if end := strings.IndexByte(expr[i:], ']'); end >= 0 {
						i += end + 1
					}
				}
				for i < n && (expr[i] == ' ' || expr[i] == '\t') {
					i++
				}
				a, ni := parseMathGroupRaw(expr, i)
				i = ni
				*out = append(*out, styledChar{ch: '√', w: 7.0 * scale})
				appendMathStyledChars(a, scale, out)
			case "quad":
				*out = append(*out, styledChar{ch: ' ', w: 12.0 * scale})
			case "qquad":
				*out = append(*out, styledChar{ch: ' ', w: 24.0 * scale})
			case "left", "right", "big", "Big", "bigg", "Bigg", "limits", "nolimits", "displaystyle", "textstyle", "scriptstyle":
				// sizing/delimiter modifiers consume zero width here
			case "cdot":
				*out = append(*out, styledChar{ch: '·', w: 3.5 * scale})
			case "ldots", "cdots", "dots":
				*out = append(*out, styledChar{ch: '…', w: 12.0 * scale})
			case "le", "leq", "ge", "geq", "ne", "neq", "approx", "equiv", "pm", "mp", "times", "div", "to", "rightarrow", "leftarrow":
				if scale >= 0.99 {
					*out = append(*out, styledChar{ch: ' ', w: 2.5})
				}
				*out = append(*out, styledChar{ch: '=', w: 7.0 * scale})
				if scale >= 0.99 {
					*out = append(*out, styledChar{ch: ' ', w: 2.5})
				}
			case "sum", "prod", "int", "oplus", "Omega", "Delta", "Sigma", "Phi", "Pi", "infty":
				*out = append(*out, styledChar{ch: 'Ω', w: 8.0 * scale})
			default:
				*out = append(*out, styledChar{ch: 'α', w: 6.5 * scale})
			}
			continue
		}
		if (r == '=' || r == '+' || r == '<' || r == '>') && scale >= 0.99 {
			*out = append(*out, styledChar{ch: ' ', w: 2.5})
			*out = append(*out, styledChar{ch: r, w: 7.0 * scale})
			*out = append(*out, styledChar{ch: ' ', w: 2.5})
			i += sz
			continue
		}
		if r == '-' {
			*out = append(*out, styledChar{ch: MinusChar, w: 7.0 * scale})
			i += sz
			continue
		}
		if !preserveSpace && scale >= 0.99 && r == ';' {
			*out = append(*out, styledChar{ch: ';', w: 3.8 * scale})
			if i+sz < n {
				*out = append(*out, styledChar{ch: ' ', w: 3.5})
			}
			i += sz
			continue
		}
		if !preserveSpace && scale >= 0.99 && r == ',' && i+sz < n && (expr[i+sz] == ' ' || expr[i+sz] == '\t') {
			*out = append(*out, styledChar{ch: ',', w: 3.8 * scale})
			*out = append(*out, styledChar{ch: ' ', w: 3.0})
			i += sz
			continue
		}
		*out = append(*out, styledChar{ch: r, w: tableCharWidthPt(r, false) * scale})
		i += sz
	}
}

func appendPlainStyledChars(seg string, out *[]styledChar) {
	plain := visEmphRx.ReplaceAllString(seg, "")
	plain = visUnitRx.ReplaceAllString(plain, "$1"+string(NBSP)+"$2")
	for i := 0; i < len(plain); {
		r, sz := utf8.DecodeRuneInString(plain[i:])
		w := tableCharWidthPt(r, false)
		if r == '-' && i+sz < len(plain) && isASCIIDigit(rune(plain[i+sz])) {
			w = 7.0
		}
		*out = append(*out, styledChar{ch: r, w: w})
		i += sz
	}
}

func measureTableLinePt(raw string, allowMono, isHeader bool) (float64, float64, int) {
	s1 := visLinkRx.ReplaceAllString(raw, "$1")
	s2 := visWikiRx.ReplaceAllString(s1, "$1")

	styled := make([]styledChar, 0, len(s2))
	plainStart := 0
	n := len(s2)
	for i := 0; i < n; {
		if s2[i] == '`' {
			if strings.HasPrefix(s2[i:], "``") {
				if rel := strings.Index(s2[i+2:], "``"); rel >= 0 {
					if i > plainStart {
						appendPlainStyledChars(s2[plainStart:i], &styled)
					}
					inner := strings.TrimSpace(s2[i+2 : i+2+rel])
					for _, ch := range inner {
						styled = append(styled, styledChar{ch: ch, w: tableCharWidthPt(ch, allowMono), isMono: allowMono})
					}
					i = i + 2 + rel + 2
					plainStart = i
					continue
				}
			}
			if rel := strings.IndexByte(s2[i+1:], '`'); rel >= 0 {
				if i > plainStart {
					appendPlainStyledChars(s2[plainStart:i], &styled)
				}
				inner := s2[i+1 : i+1+rel]
				for _, ch := range inner {
					styled = append(styled, styledChar{ch: ch, w: tableCharWidthPt(ch, allowMono), isMono: allowMono})
				}
				i = i + 1 + rel + 1
				plainStart = i
				continue
			}
		}
		if s2[i] == '$' && (i == 0 || s2[i-1] != '\\') && (i+1 < n && s2[i+1] != '$') {
			end := -1
			for j := i + 1; j < n; j++ {
				if s2[j] == '\n' {
					break
				}
				if s2[j] == '$' && s2[j-1] != '\\' {
					end = j
					break
				}
			}
			if end > i+1 {
				if i > plainStart {
					appendPlainStyledChars(s2[plainStart:i], &styled)
				}
				appendMathStyledChars(s2[i+1:end], 1.0, &styled)
				i = end + 1
				plainStart = i
				continue
			}
		}
		i++
	}
	if plainStart < n {
		appendPlainStyledChars(s2[plainStart:], &styled)
	}

	start := 0
	for start < len(styled) && unicode.IsSpace(styled[start].ch) && styled[start].ch != NBSP {
		start++
	}
	end := len(styled)
	for end > start && unicode.IsSpace(styled[end-1].ch) && styled[end-1].ch != NBSP {
		end--
	}
	trimmed := styled[start:end]

	totalPt := sumStyledWidth(trimmed)
	visChars := len(trimmed)

	maxTokPt := 0.0
	for i := 0; i < len(trimmed); {
		for i < len(trimmed) && unicode.IsSpace(trimmed[i].ch) && trimmed[i].ch != NBSP {
			i++
		}
		tokStart := i
		for i < len(trimmed) && !(unicode.IsSpace(trimmed[i].ch) && trimmed[i].ch != NBSP) {
			i++
		}
		tok := trimmed[tokStart:i]
		if len(tok) == 0 {
			continue
		}

		tokLen := len(tok)
		allDigits := tokLen >= LongNumMin
		hasMono := false
		hasUnderscore := false
		for _, sc := range tok {
			if !isASCIIDigit(sc.ch) {
				allDigits = false
			}
			if sc.isMono {
				hasMono = true
			}
			if sc.ch == '_' {
				hasUnderscore = true
			}
		}

		var effTokPt float64
		if tokLen >= LongTokenMin || allDigits {
			effTokPt = 65.0
		} else if tokLen >= 12 && hasUnderscore {
			bestSeg, curSeg := 0.0, 0.0
			for _, sc := range tok {
				curSeg += sc.w
				if sc.ch == '_' {
					if curSeg > bestSeg {
						bestSeg = curSeg
					}
					curSeg = 0.0
				}
			}
			if curSeg > bestSeg {
				bestSeg = curSeg
			}
			effTokPt = math.Min(bestSeg, 115.0)
		} else {
			fullPt := sumStyledWidth(tok)
			if hasMono {
				effTokPt = math.Min(fullPt, 130.0)
			} else if isHeader {
				effTokPt = math.Min(fullPt, 108.0)
			} else {
				effTokPt = math.Min(fullPt, 96.0)
			}
		}

		if effTokPt > maxTokPt {
			maxTokPt = effTokPt
		}
	}

	return totalPt, maxTokPt, visChars
}

func measureTableCellPt(raw string, allowMono, isHeader bool) (float64, float64, int) {
	if !visBrRx.MatchString(raw) {
		return measureTableLinePt(raw, allowMono, isHeader)
	}
	maxTotal, maxMin, maxChars := 0.0, 0.0, 0
	for _, part := range visBrRx.Split(raw, -1) {
		t, m, c := measureTableLinePt(part, allowMono, isHeader)
		if t > maxTotal {
			maxTotal = t
		}
		if m > maxMin {
			maxMin = m
		}
		if c > maxChars {
			maxChars = c
		}
	}
	return maxTotal, maxMin, maxChars
}

// ComputeTableColWeights computes physically accurate fractional column weights summing to 0.999
// using floor-first pt allocation so headers, negative/math numbers, and monospace identifiers
// never overflow into neighbors and surplus space is shared proportionally (no winner-take-all).
func ComputeTableColWeights(hdrCells []string, parsedRows [][]string, inLandscape bool) []float64 {
	ncols := len(hdrCells)
	if ncols == 0 {
		return []float64{0.999}
	}

	availPt := 467.7
	if inLandscape {
		availPt = 728.0
	}
	tabcolsepPt := 5.0
	if ncols >= 6 {
		tabcolsepPt = 3.5
	}
	padPt := 2.0*tabcolsepPt + 0.5*float64(ncols+1)/float64(ncols)
	totalTextPt := math.Max(availPt-padPt*float64(ncols), 40.0*float64(ncols))

	minPts := make([]float64, ncols)
	prefPts := make([]float64, ncols)
	natPts := make([]float64, ncols)

	for j := 0; j < ncols; j++ {
		normHdr := normalizeTableHeaderCell(hdrCells[j])
		hTotalPt, hMinPt, hChars := measureTableCellPt(normHdr, false, true)
		hWords := len(strings.Fields(normHdr))
		hdrPref := hTotalPt + 6.0
		if hWords > 1 {
			hdrPref = math.Min(hTotalPt+6.0, math.Max(hMinPt+5.0, hTotalPt/1.4))
		}

		bTotals := make([]float64, 0, len(parsedRows))
		bMinPt := 0.0
		bMaxPt := 0.0
		maxChars := hChars
		for _, row := range parsedRows {
			if j < len(row) {
				cTotal, cMin, cChars := measureTableCellPt(row[j], true, false)
				bTotals = append(bTotals, cTotal)
				if cMin > bMinPt {
					bMinPt = cMin
				}
				if cTotal > bMaxPt {
					bMaxPt = cTotal
				}
				if cChars > maxChars {
					maxChars = cChars
				}
			}
		}
		sort.Float64s(bTotals)
		bP85 := 0.0
		if len(bTotals) > 0 {
			idx := int(float64(len(bTotals)-1) * 0.85)
			bP85 = bTotals[idx]
		}
		bodyPref := math.Max(bP85, math.Min(bMaxPt*0.80, 180.0)) + 6.0

		floorBase := 28.0
		if maxChars <= 4 {
			floorBase = 18.0
		}
		floorPt := math.Max(math.Max(hMinPt+5.0, bMinPt+5.0), floorBase)
		prefPt := math.Max(math.Max(floorPt, hdrPref), bodyPref)

		minPts[j] = floorPt
		prefPts[j] = prefPt
		natPts[j] = math.Max(prefPt, 24.0)
	}

	sumMin := 0.0
	for _, m := range minPts {
		sumMin += m
	}

	allocTextPts := make([]float64, ncols)
	if sumMin <= totalTextPt {
		extra := totalTextPt - sumMin
		needs := make([]float64, ncols)
		sumNeed := 0.0
		for j := 0; j < ncols; j++ {
			nd := math.Max(prefPts[j]-minPts[j], 0.0)
			needs[j] = nd
			sumNeed += nd
		}
		if extra <= sumNeed {
			surplus := make([]float64, ncols)
			sumSurplus := 0.0
			for j := 0; j < ncols; j++ {
				s := math.Pow(needs[j], 0.85)
				surplus[j] = s
				sumSurplus += s
			}
			if sumSurplus > 1e-6 {
				for j := 0; j < ncols; j++ {
					allocTextPts[j] = minPts[j] + extra*(surplus[j]/sumSurplus)
				}
			} else {
				for j := 0; j < ncols; j++ {
					allocTextPts[j] = minPts[j] + extra/float64(ncols)
				}
			}
		} else {
			rem := extra - sumNeed
			share := make([]float64, ncols)
			sumShare := 0.0
			for j := 0; j < ncols; j++ {
				s := math.Pow(natPts[j], 0.75)
				share[j] = s
				sumShare += s
			}
			for j := 0; j < ncols; j++ {
				allocTextPts[j] = prefPts[j] + rem*(share[j]/math.Max(sumShare, 1e-9))
			}
		}
	} else {
		scale := totalTextPt / math.Max(sumMin, 1.0)
		for j := 0; j < ncols; j++ {
			allocTextPts[j] = math.Max(minPts[j]*scale, 16.0)
		}
	}

	weights := make([]float64, ncols)
	wSum := 0.0
	for j := 0; j < ncols; j++ {
		weights[j] = allocTextPts[j] + padPt
		wSum += weights[j]
	}
	wSum = math.Max(wSum, 1e-9)
	for j := 0; j < ncols; j++ {
		weights[j] = (weights[j] / wSum) * 0.999
	}
	return weights
}

func renderBlocks(blocks []Block, refs *RefRegistry, mdDir string, inLandscape bool, bibEmitted *bool) (string, error) {
	var out strings.Builder
	n := len(blocks)
	prevWasBibHeading := false

	for idx := 0; idx < n; idx++ {
		blk := blocks[idx]
		switch blk.Kind {
		case BlockToc:
			out.WriteString("\\clearpage\n\\gostToc\n\n")
			nextStartsNewPage := idx+1 >= n ||
				blocks[idx+1].Kind == BlockPageBreak ||
				blocks[idx+1].Kind == BlockAppendix ||
				(blocks[idx+1].Kind == BlockHeading && blocks[idx+1].Level == 1)
			if !nextStartsNewPage {
				out.WriteString("\\clearpage\n\n")
			}
			prevWasBibHeading = false

		case BlockPageBreak:
			out.WriteString("\\clearpage\n\n")
			prevWasBibHeading = false

		case BlockFootnoteDef:
			// Definitions are rendered inline where referenced via [^id]

		case BlockHeading:
			lblCmd := ""
			if blk.Label != "" {
				lblCmd = fmt.Sprintf(`\label{%s}`, blk.Label)
			}
			nextIsTable := idx+1 < n && blocks[idx+1].Kind == BlockTable
			if blk.Level >= 2 && nextIsTable {
				out.WriteString("\\gostNeedspace{5.5cm}\n")
			}
			switch blk.Level {
			case 1:
				isNum := numberedH1Rx.MatchString(strings.TrimSpace(blk.Title)) && !IsStructuralH1(blk.Title)
				prevWasBibHeading = strings.Contains(strings.ToUpper(blk.Title), "СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ")
				if isNum {
					body := renderHeadingSentence(blk.Title, refs)
					out.WriteString(fmt.Sprintf("\\gostHOneNum{%s}{%s}\n\n", lblCmd, body))
				} else {
					body := renderHeadingUpper(blk.Title, refs)
					out.WriteString(fmt.Sprintf("\\gostHOneStruct{%s}{%s}\n\n", lblCmd, body))
				}
			case 2:
				body := renderHeadingSentence(blk.Title, refs)
				out.WriteString(fmt.Sprintf("\\gostHTwo{%s}{%s}\n\n", lblCmd, body))
				prevWasBibHeading = false
			case 3:
				body := renderHeadingSentence(blk.Title, refs)
				out.WriteString(fmt.Sprintf("\\gostHThree{%s}{%s}\n\n", lblCmd, body))
				prevWasBibHeading = false
			default:
				body := renderHeadingSentence(blk.Title, refs)
				out.WriteString(fmt.Sprintf("\\gostHFour{%s}{%s}\n\n", lblCmd, body))
				prevWasBibHeading = false
			}

		case BlockPara:
			rendered := RenderInline(blk.Text, refs, true, true, true, false)
			if blk.IsWhere {
				out.WriteString(fmt.Sprintf("{\\noindent %s\\par}\n\n", rendered))
			} else {
				nextIsEq := idx+1 < n && blocks[idx+1].Kind == BlockEquation
				nextIsTbl := idx+1 < n && blocks[idx+1].Kind == BlockTable
				keepNext := strings.HasSuffix(strings.TrimSpace(blk.Text), ":") &&
					idx+1 < n &&
					blocks[idx+1].Kind != BlockToc &&
					blocks[idx+1].Kind != BlockPageBreak &&
					blocks[idx+1].Kind != BlockHeading
				if nextIsEq {
					if keepNext {
						out.WriteString(rendered + "\\nopagebreak[4]%\n")
					} else {
						out.WriteString(rendered + "%\n")
					}
				} else if keepNext && nextIsTbl {
					out.WriteString(fmt.Sprintf("\\gostNeedspace{6cm}\n%s\n\n", rendered))
				} else if keepNext {
					out.WriteString(rendered + "\\nopagebreak[4]\n\n")
				} else {
					out.WriteString(rendered + "\n\n")
				}
			}
			prevWasBibHeading = false

		case BlockWhere:
			for _, ln := range blk.Lines {
				rendered := RenderInline(ln, refs, true, true, true, false)
				out.WriteString(fmt.Sprintf("{\\noindent %s\\par}\n\n", rendered))
			}
			prevWasBibHeading = false

		case BlockList:
			for _, item := range blk.Items {
				rendered := RenderInline(item.Text, refs, true, true, true, false)
				var markerTex string
				switch item.Task {
				case TaskUnchecked:
					markerTex = `\gostTaskBox`
				case TaskChecked:
					markerTex = `\gostTaskChecked`
				default:
					markerTex = EscapeLatexText(item.Marker)
				}
				keep := ""
				if strings.HasSuffix(strings.TrimSpace(item.Text), ":") {
					keep = `\nopagebreak[4]`
				}
				if item.Level > 0 {
					padCM := 1.25 + float64(item.Level)*0.75
					out.WriteString(fmt.Sprintf("{\\leftskip=%.2fcm\\noindent %s\\hspace{0.25em}%s%s\\par}\n\n", padCM, markerTex, rendered, keep))
				} else {
					out.WriteString(fmt.Sprintf("%s\\hspace{0.25em}%s%s\n\n", markerTex, rendered, keep))
				}
			}
			prevWasBibHeading = false

		case BlockCallout:
			titleTex := renderInlineOpts(CapFirst(blk.Title), refs, true, false, false, true, false, false, false)
			innerTex, err := renderBlocks(blk.Blocks, refs, mdDir, inLandscape, bibEmitted)
			if err != nil {
				return "", err
			}
			out.WriteString(fmt.Sprintf(
				"\\par\\gostNeedspace{3.5\\baselineskip}\\vspace{0.35\\baselineskip}\n"+
					"{\\noindent\\rule{\\linewidth}{0.5pt}\\par}\\nopagebreak[4]\\vspace{0.2\\baselineskip}\\nopagebreak[4]\n"+
					"{\\noindent\\textbf{%s}\\par}\\nopagebreak[4]\\vspace{0.15\\baselineskip}\\nopagebreak[4]\n"+
					"{\\leftskip=0.6cm\\rightskip=0.3cm\\setlength{\\parindent}{0pt}%%\n%s\\par}\n"+
					"\\nopagebreak[4]\\vspace{0.1\\baselineskip}\\nopagebreak[4]{\\noindent\\rule{\\linewidth}{0.5pt}\\par}\n"+
					"\\vspace{0.35\\baselineskip}\n\n",
				titleTex, innerTex,
			))
			prevWasBibHeading = false

		case BlockQuote:
			innerTex, err := renderBlocks(blk.Blocks, refs, mdDir, inLandscape, bibEmitted)
			if err != nil {
				return "", err
			}
			out.WriteString(fmt.Sprintf(
				"\\par\\vspace{0.3\\baselineskip}\n"+
					"{\\leftskip=1.25cm\\rightskip=0.5cm\\setlength{\\parindent}{0pt}%%\n%s\\par}\n"+
					"\\vspace{0.3\\baselineskip}\n\n",
				innerTex,
			))
			prevWasBibHeading = false

		case BlockCode:
			cleanText := normalizeCodeBlockText(blk.Text)
			if blk.HasCaption || blk.Num != "" {
				lNum := blk.Num
				if lNum == "" {
					lNum = "1"
				}
				cleanCap := normalizeCaptionText(blk.Caption)
				fullCap := "Листинг " + lNum
				if cleanCap != "" {
					fullCap = fmt.Sprintf("Листинг %s – %s", lNum, cleanCap)
				}
				capTex := renderInlineOpts(fullCap, refs, true, false, false, true, false, false, false)
				lblAnchor := ""
				if blk.Label != "" {
					lblAnchor = fmt.Sprintf(`\phantomsection\label{%s}`, blk.Label)
				}
				out.WriteString(fmt.Sprintf(
					"\\gostNeedspace{4\\baselineskip}\n"+
						"\\vspace{0.45\\baselineskip}\n"+
						"{\\noindent\\normalsize\\setstretch{1}\\hyphenpenalty=10000\\exhyphenpenalty=10000%s%s\\par}\n"+
						"\\nopagebreak[4]\\vspace{0.15\\baselineskip}\\nopagebreak[4]%%\n",
					lblAnchor, capTex,
				))
			} else {
				prevKeepNext := idx > 0 && blocks[idx-1].Kind == BlockPara && strings.HasSuffix(strings.TrimSpace(blocks[idx-1].Text), ":")
				if prevKeepNext {
					out.WriteString("\\par\\nopagebreak[4]\\vspace{0.35\\baselineskip}\\nopagebreak[4]\n")
				} else {
					out.WriteString("\\par\\vspace{0.35\\baselineskip}\n")
				}
			}

			verbOpts := `fontsize=\linespread{1}\fontsize{12pt}{14pt}\selectfont,tabsize=4,breaklines=true,breakanywhere=true,breaksymbolleft={},breaksymbolright={},listparameters={\setlength{\topsep}{0pt}\setlength{\partopsep}{0pt}\setlength{\parsep}{0pt}\setlength{\itemsep}{0pt}\setlength{\parskip}{0pt}}`
			if !strings.Contains(cleanText, `\end{Verbatim}`) {
				out.WriteString(fmt.Sprintf(
					"\\begingroup\n"+
						"\\setstretch{1}%%\n"+
						"\\setlength{\\parindent}{0pt}%%\n"+
						"\\setlength{\\parskip}{0pt}%%\n"+
						"\\finalhyphendemerits=0%%\n"+
						"\\linepenalty=10000%%\n"+
						"\\begin{Verbatim}[%s]\n",
					verbOpts,
				))
				if cleanText != "" {
					out.WriteString(cleanText)
					if !strings.HasSuffix(cleanText, "\n") {
						out.WriteByte('\n')
					}
				}
				out.WriteString("\\end{Verbatim}\n\\endgroup\n\\vspace{0.3\\baselineskip}\n\n")
			} else {
				envIdx := 1
				var envName string
				for {
					cand := fmt.Sprintf("GostVerb%d", envIdx)
					if !strings.Contains(cleanText, fmt.Sprintf(`\end{%s}`, cand)) {
						envName = cand
						break
					}
					envIdx++
				}
				out.WriteString(fmt.Sprintf(
					"\\begingroup\n"+
						"\\setstretch{1}%%\n"+
						"\\setlength{\\parindent}{0pt}%%\n"+
						"\\setlength{\\parskip}{0pt}%%\n"+
						"\\finalhyphendemerits=0%%\n"+
						"\\linepenalty=10000%%\n"+
						"\\DefineVerbatimEnvironment{%s}{Verbatim}{%s}\n"+
						"\\begin{%s}\n",
					envName, verbOpts, envName,
				))
				if cleanText != "" {
					out.WriteString(cleanText)
					if !strings.HasSuffix(cleanText, "\n") {
						out.WriteByte('\n')
					}
				}
				out.WriteString(fmt.Sprintf("\\end{%s}\n\\endgroup\n\\vspace{0.3\\baselineskip}\n\n", envName))
			}
			prevWasBibHeading = false

		case BlockEquation:
			startIdx := idx
			for idx+1 < n && blocks[idx+1].Kind == BlockEquation {
				idx++
			}
			prevWasAttachedPara := startIdx > 0 && blocks[startIdx-1].Kind == BlockPara && !blocks[startIdx-1].IsWhere

			emitStdEq := func(dst *strings.Builder, inner, num, label string, inHmode bool) {
				if !inHmode {
					dst.WriteString("\\ifvmode\\nointerlineskip\\fi\n")
				}
				lblInner := ""
				if label != "" {
					lblInner = fmt.Sprintf("\\label{%s}\n", label)
				}
				if num != "" {
					dst.WriteString(fmt.Sprintf("\\begin{equation}\n%s\n%s\\tag{%s}\n\\end{equation}\n", inner, lblInner, num))
				} else {
					dst.WriteString(fmt.Sprintf("\\[\n%s\n\\]\n", inner))
				}
			}

			hasOuterDisplayEnv := func(s string) bool {
				for _, env := range []string{
					`\begin{align}`, `\begin{align*}`,
					`\begin{gather}`, `\begin{gather*}`,
					`\begin{multline}`, `\begin{multline*}`,
					`\begin{eqnarray}`, `\begin{eqnarray*}`,
				} {
					if strings.Contains(s, env) {
						return true
					}
				}
				return false
			}

			emitFitOrShrinkEq := func(dst *strings.Builder, inner, num, label string, inHmode bool, fiEnd string) {
				if hasOuterDisplayEnv(inner) {
					emitStdEq(dst, inner, num, label, inHmode)
					return
				}
				maxWExpr := `\dimexpr\linewidth-0.4cm\relax`
				if num != "" {
					maxWExpr = `\dimexpr\linewidth-2.4cm\relax`
				}
				var shrunkEq, normalEq strings.Builder
				emitStdEq(&shrunkEq, fmt.Sprintf(`\resizebox{%s}{!}{\usebox{\gostEqBox}}`, maxWExpr), num, label, inHmode)
				emitStdEq(&normalEq, inner, num, label, inHmode)
				dst.WriteString(fmt.Sprintf(
					"\\sbox{\\gostEqBox}{$\\displaystyle %s$}%%\n"+
						"\\ifdim\\wd\\gostEqBox>%s%%\n"+
						"%s\\else%%\n%s%s",
					inner, maxWExpr, shrunkEq.String(), normalEq.String(), fiEnd,
				))
			}

			eqCount := idx - startIdx + 1
			for eqI := 0; eqI < eqCount; eqI++ {
				eqBlk := blocks[startIdx+eqI]
				inHmode := eqI == 0 && prevWasAttachedPara
				fiEnd := "\\fi\n"
				if eqI+1 < eqCount {
					fiEnd = "\\fi%\n"
				}
				mathBody := PrepareLatexMath(eqBlk.Expr)
				lblPhantom := ""
				if eqBlk.Label != "" {
					lblPhantom = fmt.Sprintf(`\phantomsection\label{%s}`, eqBlk.Label)
				}

				if ContainsLongNumber(eqBlk.Expr) && !HasAlignmentEnv(mathBody) {
					flow := RenderBreakableMath(eqBlk.Expr)
					var wrapBox string
					if eqBlk.Num != "" {
						wrapBox = fmt.Sprintf(
							"\\par\\vspace{0.85\\baselineskip}\n"+
								"{\\noindent%s\\begin{minipage}[b]{\\dimexpr\\linewidth-2.4cm\\relax}\\raggedright %s\\end{minipage}\\hfill(%s)\\par}\n"+
								"\\vspace{0.85\\baselineskip}\n",
							lblPhantom, flow, eqBlk.Num,
						)
					} else {
						wrapBox = fmt.Sprintf(
							"\\par\\vspace{0.85\\baselineskip}\n"+
								"{\\noindent\\raggedright %s\\par}\n"+
								"\\vspace{0.85\\baselineskip}\n",
							flow,
						)
					}
					var fitEq strings.Builder
					emitStdEq(&fitEq, mathBody, eqBlk.Num, eqBlk.Label, inHmode)
					out.WriteString(fmt.Sprintf(
						"\\sbox{\\gostEqBox}{$\\displaystyle %s$}%%\n"+
							"\\ifdim\\wd\\gostEqBox>\\dimexpr\\linewidth-2.4cm\\relax%%\n"+
							"%s\\else%%\n%s%s",
						mathBody, wrapBox, fitEq.String(), fiEnd,
					))
				} else if !HasTopLevelLinebreak(mathBody) && !HasAlignmentEnv(mathBody) {
					if wrapped, ok := SplitGOSTDisplayEquation(mathBody); ok {
						var wrappedEq, singleEq strings.Builder
						emitStdEq(&wrappedEq, wrapped, eqBlk.Num, eqBlk.Label, inHmode)
						emitStdEq(&singleEq, mathBody, eqBlk.Num, eqBlk.Label, inHmode)
						out.WriteString(fmt.Sprintf(
							"\\sbox{\\gostEqBox}{$\\displaystyle %s$}%%\n"+
								"\\ifdim\\wd\\gostEqBox>\\dimexpr\\linewidth-2.4cm\\relax%%\n"+
								"%s\\else%%\n%s%s",
							mathBody, wrappedEq.String(), singleEq.String(), fiEnd,
						))
					} else {
						emitFitOrShrinkEq(&out, mathBody, eqBlk.Num, eqBlk.Label, inHmode, fiEnd)
					}
				} else {
					inner := mathBody
					if HasTopLevelLinebreak(mathBody) && !HasAlignmentEnv(mathBody) {
						inner = "\\begin{gathered}\n" + mathBody + "\n\\end{gathered}"
					}
					emitFitOrShrinkEq(&out, inner, eqBlk.Num, eqBlk.Label, inHmode, fiEnd)
				}
			}
			out.WriteByte('\n')
			prevWasBibHeading = false

		case BlockImage:
			imgPath, err := FindObsidianImage(blk.Target, mdDir)
			if err != nil {
				return "", err
			}
			maxW := 16.5
			maxH := 19.0
			if inLandscape {
				maxW = 25.2
				maxH = 12.0
			}
			reqW, hasReqW, reqH, hasReqH := ParseWidthHeightCM(blk.Width)
			if hasReqH && reqH < maxH {
				maxH = reqH
			}
			natW, natH, hasNat := GetImageSizeCM(imgPath)

			var imgOpt string
			if hasReqW {
				wCM := math.Min(reqW, maxW)
				if hasNat && natW > 0 && wCM*(natH/natW) > maxH {
					imgOpt = fmt.Sprintf("height=%.2fcm,keepaspectratio", maxH)
				} else {
					imgOpt = fmt.Sprintf("width=%.2fcm,keepaspectratio", wCM)
				}
			} else if hasNat && natW > 0 && natH > 0 {
				scale := math.Min(maxW/natW, maxH/natH)
				wCM := natW * scale
				imgOpt = fmt.Sprintf("width=%.2fcm,keepaspectratio", wCM)
			} else {
				imgOpt = fmt.Sprintf("width=%.2fcm,height=%.2fcm,keepaspectratio", maxW, maxH)
			}

			figNum := blk.Num
			if figNum == "" {
				figNum = "1"
			}
			cleanCap := normalizeCaptionText(blk.Caption)
			capText := "Рисунок " + figNum
			if cleanCap != "" {
				capText = fmt.Sprintf("Рисунок %s – %s", figNum, cleanCap)
			}
			capTex := renderInlineOpts(capText, refs, true, false, false, true, false, false, false)

			explTex := ""
			if strings.TrimSpace(blk.Explication) != "" {
				renderedExpl := renderInlineOpts(strings.TrimSpace(blk.Explication), refs, true, false, false, true, false, false, false)
				explTex = fmt.Sprintf("\\vspace{0.25em}\n{\\normalsize\\setstretch{1} %s\\par}\n", renderedExpl)
			}

			pathStr := filepath.ToSlash(imgPath)
			for _, c := range pathStr {
				if c == '{' || c == '}' || c == '%' || c == '#' || unicode.IsControl(c) {
					return "", fmt.Errorf("путь к изображению содержит недопустимые спецсимволы TeX: '%s'", pathStr)
				}
			}

			lblAnchor := ""
			if blk.Label != "" {
				lblAnchor = fmt.Sprintf(`\phantomsection\label{%s}`, blk.Label)
			}
			prevKeepNext := idx > 0 && blocks[idx-1].Kind == BlockPara && strings.HasSuffix(strings.TrimSpace(blocks[idx-1].Text), ":")
			preImgSpace := `\par\vspace{0.55\baselineskip}`
			if prevKeepNext {
				preImgSpace = `\nopagebreak[4]\vspace{0.55\baselineskip}\nopagebreak[4]`
			}

			out.WriteString(fmt.Sprintf(
				"%s\n"+
					"\\noindent\\begin{minipage}{\\linewidth}\n"+
					"\\centering\\setstretch{1}%s\n"+
					"\\includegraphics[%s]{\\detokenize{%s}}\\par\n"+
					"%s"+
					"\\vspace{0.35em}\n"+
					"{\\normalsize\\setstretch{1}\\hyphenpenalty=10000\\exhyphenpenalty=10000 %s\\par}\n"+
					"\\end{minipage}\\par\n"+
					"\\vspace{0.55\\baselineskip}\n\n",
				preImgSpace, lblAnchor, imgOpt, pathStr, explTex, capTex,
			))
			prevWasBibHeading = false

		case BlockTable:
			hdrCells := SplitMDRow(blk.Header)
			ncols := len(hdrCells)
			if ncols < 1 {
				ncols = 1
				hdrCells = []string{""}
			}
			aligns := ParseAlignments(blk.Sep, ncols)
			parsedRows := make([][]string, 0, len(blk.Rows))
			for _, rLine := range blk.Rows {
				rc := SplitMDRow(rLine)
				for len(rc) < ncols {
					rc = append(rc, "")
				}
				parsedRows = append(parsedRows, rc[:ncols])
			}

			weights := ComputeTableColWeights(hdrCells, parsedRows, inLandscape)
			tabcolsepPt := 5.0
			if ncols >= 6 {
				tabcolsepPt = 3.5
			}
			ruleAdjPt := 0.5 * float64(ncols+1) / float64(ncols)

			var colSpecs strings.Builder
			colSpecs.WriteByte('|')
			for j := 0; j < ncols; j++ {
				alignCmd := `\raggedright\arraybackslash`
				if aligns[j] == AlignCenter {
					alignCmd = `\centering\arraybackslash`
				} else if aligns[j] == AlignRight {
					alignCmd = `\raggedleft\arraybackslash`
				}
				colSpecs.WriteString(fmt.Sprintf(
					">{%s}p{\\dimexpr %.4f\\linewidth - %.1fpt - %.2fpt\\relax}|",
					alignCmd, weights[j], 2.0*tabcolsepPt, ruleAdjPt,
				))
			}

			hdrParts := make([]string, ncols)
			for j, c := range hdrCells {
				normHdr := normalizeTableHeaderCell(c)
				rendered := renderInlineOpts(normHdr, refs, true, true, true, false, false, false, false)
				leftBar := ""
				if j == 0 {
					leftBar = "|"
				}
				hdrParts[j] = fmt.Sprintf(
					`\multicolumn{1}{%s>{\centering\arraybackslash}m{\dimexpr %.4f\linewidth - %.1fpt - %.2fpt\relax}|}{%s}`,
					leftBar, weights[j], 2.0*tabcolsepPt, ruleAdjPt, rendered,
				)
			}
			hdrRow := strings.Join(hdrParts, " & ")

			lblAnchor := ""
			if blk.Label != "" {
				lblAnchor = fmt.Sprintf(`\phantomsection\label{%s}`, blk.Label)
			}

			var preTableAnchor, firstCapRow, contCapRow string
			if blk.HasCaption {
				tNum := blk.Num
				if tNum == "" {
					tNum = "1"
				}
				cleanCap := normalizeCaptionText(blk.Caption)
				fullCap := "Таблица " + tNum
				if cleanCap != "" {
					fullCap = fmt.Sprintf("Таблица %s – %s", tNum, cleanCap)
				}
				capTex := renderInlineOpts(fullCap, refs, true, false, false, true, false, false, false)
				contTex := renderInlineOpts("Продолжение таблицы "+tNum, refs, true, false, false, false, false, false, false)
				firstCapRow = fmt.Sprintf(
					"\\multicolumn{%d}{@{}>{\\raggedright\\arraybackslash}p{\\linewidth}@{}}{%s\\normalsize\\setstretch{1}\\hyphenpenalty=10000\\exhyphenpenalty=10000 %s}\\\\[5pt]\n\\hline\n",
					ncols, lblAnchor, capTex,
				)
				contCapRow = fmt.Sprintf(
					"\\multicolumn{%d}{@{}>{\\raggedright\\arraybackslash}p{\\linewidth}@{}}{\\normalsize\\setstretch{1}\\hyphenpenalty=10000\\exhyphenpenalty=10000 %s}\\\\[5pt]\n\\hline\n",
					ncols, contTex,
				)
			} else {
				preTableAnchor = lblAnchor
				firstCapRow = "\\hline\n"
				contCapRow = "\\hline\n"
			}

			lastFoot := "\\endfoot\n\\hline\n\\endlastfoot\n"
			if len(parsedRows) == 0 {
				lastFoot = "\\endfoot\n\\endlastfoot\n"
			}

			out.WriteString(fmt.Sprintf(
				"\\gostNeedspace{3.5cm}\n"+
					"\\begingroup\n"+
					"\\setstretch{1}\n"+
					"\\fontsize{12pt}{14pt}\\selectfont\n"+
					"\\hyphenpenalty=50\\exhyphenpenalty=50\n"+
					"\\setlength{\\tabcolsep}{%.1fpt}\n"+
					"\\renewcommand{\\arraystretch}{1.2}\n"+
					"\\setlength{\\LTpre}{12pt plus 2pt minus 2pt}\n"+
					"\\setlength{\\LTpost}{12pt plus 2pt minus 2pt}\n"+
					"%s"+
					"\\begin{longtable}{%s}\n"+
					"%s"+
					"%s \\\\\n"+
					"\\hline\n"+
					"\\endfirsthead\n"+
					"%s"+
					"%s \\\\\n"+
					"\\hline\n"+
					"\\endhead\n"+
					"%s",
				tabcolsepPt, preTableAnchor, colSpecs.String(), firstCapRow, hdrRow, contCapRow, hdrRow, lastFoot,
			))

			for rIdx, row := range parsedRows {
				if rIdx > 0 {
					out.WriteString("\\hline\n")
				}
				cellsTex := make([]string, len(row))
				for ci, c := range row {
					cellsTex[ci] = RenderInline(c, refs, true, true, true, false)
				}
				out.WriteString(strings.Join(cellsTex, " & "))
				if rIdx+1 < len(parsedRows) {
					out.WriteString(" \\\\*\n")
				} else {
					out.WriteString(" \\\\\n")
				}
			}
			out.WriteString("\\end{longtable}\n\\endgroup\n\n")
			prevWasBibHeading = false

		case BlockLandscape:
			innerTex, err := renderBlocks(blk.Blocks, refs, mdDir, true, bibEmitted)
			if err != nil {
				return "", err
			}
			out.WriteString(fmt.Sprintf("\\begin{landscape}\n%s\\end{landscape}\n\n", innerTex))
			prevWasBibHeading = false

		case BlockAppendix:
			appLetter := EscapeLatexText(strings.ToUpper(blk.Letter))
			appStatus := EscapeLatexText(strings.ToLower(strings.TrimSpace(blk.Status)))
			appTitle := ""
			if strings.TrimSpace(blk.Title) != "" {
				normT := normalizeCaptionText(blk.Title)
				appTitle = renderInlineOpts(normT, refs, true, false, false, true, false, false, true)
			}
			lblCmd := ""
			if blk.Label != "" {
				lblCmd = fmt.Sprintf(`\label{%s}`, blk.Label)
			}

			tocText := "ПРИЛОЖЕНИЕ " + appLetter
			if appStatus != "" {
				tocText += " (" + appStatus + ")"
			}
			if appTitle != "" {
				tocText += " " + appTitle
			}

			visLines := []string{fmt.Sprintf(`\textbf{ПРИЛОЖЕНИЕ %s}`, appLetter)}
			if appStatus != "" {
				visLines = append(visLines, "("+appStatus+")")
			}
			if appTitle != "" {
				visLines = append(visLines, fmt.Sprintf(`\textbf{%s}`, appTitle))
			}

			out.WriteString(fmt.Sprintf(
				"\\clearpage\n"+
					"\\phantomsection%s\n"+
					"\\addcontentsline{toc}{section}{%s}\n"+
					"{\\centering\\normalsize\\setstretch{1}\\hyphenpenalty=10000\\exhyphenpenalty=10000 %s\\par}\n"+
					"\\nopagebreak[4]\\vspace{0.6\\baselineskip}\\nopagebreak[4]\n\n",
				lblCmd, tocText, strings.Join(visLines, "\\\\\n"),
			))

			innerTex, err := renderBlocks(blk.Blocks, refs, mdDir, inLandscape, bibEmitted)
			if err != nil {
				return "", err
			}
			out.WriteString(innerTex + "\n")
			prevWasBibHeading = false

		case BlockBib:
			if !prevWasBibHeading && !*bibEmitted {
				out.WriteString("\\gostHOneStruct{}{СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ}\n\n")
				*bibEmitted = true
			}
			for bIdx, ln := range blk.Lines {
				bNum := bIdx + 1
				s1 := bibStrip1Rx.ReplaceAllString(ln, "")
				s2 := bibStrip2Rx.ReplaceAllString(s1, "")
				s2b := bibStrip5Rx.ReplaceAllString(s2, "")
				s3 := bibStrip3Rx.ReplaceAllString(s2b, "")
				clean := bibStrip4Rx.ReplaceAllString(s3, "")
				rendered := RenderInline(clean, refs, true, false, true, false)
				anchor := ""
				if bIdx < len(blk.Labels) && blk.Labels[bIdx] != "" {
					anchor = fmt.Sprintf(`\phantomsection\label{%s}`, blk.Labels[bIdx])
				}
				out.WriteString(fmt.Sprintf("%s%d.\\hspace{0.25em}%s\n\n", anchor, bNum, rendered))
			}
			prevWasBibHeading = false
		}
	}

	return out.String(), nil
}

func buildTitlepageLatex(meta *Frontmatter) string {
	ministry := strings.TrimSpace(meta.Ministry)
	if ministry == "" {
		ministry = "Министерство науки и высшего образования Российской Федерации"
	}
	university := strings.TrimSpace(meta.University)
	if university == "" {
		university = "ФГАОУ ВО «Уральский федеральный университет имени первого Президента России Б.Н. Ельцина»"
	}
	school := meta.SchoolText()
	if school == "" {
		school = "Школа бакалавриата ИРИТ-РтФ"
	}
	work := meta.WorkText()
	title := strings.TrimSpace(meta.Title)
	discipline := meta.DisciplineText()
	students := meta.StudentsList()
	groups := meta.GroupsList(len(students))
	teacher := strings.TrimSpace(meta.Teacher)
	if teacher == "" {
		teacher = "________________"
	}
	city := strings.TrimSpace(meta.City)
	if city == "" {
		city = "Екатеринбург"
	}
	year := meta.YearString()

	var studentLines []string
	if len(students) > 0 {
		for idx, stName := range students {
			grp := ""
			if idx < len(groups) {
				grp = groups[idx]
			} else if len(groups) > 0 {
				grp = groups[len(groups)-1]
			}
			studentLines = append(studentLines, "Студент: "+EscapeLatexText(stName))
			studentLines = append(studentLines, "Группа: "+EscapeLatexText(grp))
		}
	} else {
		grp := ""
		if len(groups) > 0 {
			grp = groups[0]
		}
		studentLines = append(studentLines, "Студент:")
		studentLines = append(studentLines, "Группа: "+EscapeLatexText(grp))
	}
	studentBlock := strings.Join(studentLines, " \\\\\n")

	centerLines := []string{"ОТЧЕТ"}
	if work != "" {
		centerLines = append(centerLines, EscapeLatexText(CapFirst(work)))
	}
	if title != "" {
		centerLines = append(centerLines, fmt.Sprintf("«%s»", EscapeLatexText(CapFirst(title))))
	}
	if discipline != "" {
		centerLines = append(centerLines, "По дисциплине")
		centerLines = append(centerLines, fmt.Sprintf("«%s»", EscapeLatexText(CapFirst(discipline))))
	}
	centerBlock := strings.Join(centerLines, " \\\\\n")

	return fmt.Sprintf(
		"\\begin{titlepage}\n"+
			"\\thispagestyle{empty}\n"+
			"\\setstretch{1}\n"+
			"\\fontsize{14pt}{17pt}\\selectfont\n"+
			"\\setlength{\\parindent}{0pt}\n"+
			"\\begin{center}\n"+
			"%s \\\\\n"+
			"%s \\\\\n"+
			"%s\n"+
			"\\end{center}\n"+
			"\\vspace{1.8cm}\n"+
			"\\begin{flushright}\n"+
			"\\begin{minipage}{8.5cm}\n"+
			"\\raggedright\n"+
			"Оценка работы: \\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_ \\\\\n"+
			"Преподаватель: %s\n"+
			"\\end{minipage}\n"+
			"\\end{flushright}\n"+
			"\\vfill\n"+
			"\\begin{center}\n"+
			"%s\n"+
			"\\end{center}\n"+
			"\\vfill\n"+
			"\\begin{flushleft}\n"+
			"%s\n"+
			"\\end{flushleft}\n"+
			"\\vfill\n"+
			"\\begin{center}\n"+
			"{\\fontsize{12pt}{14pt}\\selectfont %s %s}\n"+
			"\\end{center}\n"+
			"\\end{titlepage}\n"+
			"\\setcounter{page}{2}\n\n",
		EscapeLatexText(ministry),
		EscapeLatexText(university),
		EscapeLatexText(school),
		EscapeLatexText(teacher),
		centerBlock,
		studentBlock,
		EscapeLatexText(city),
		EscapeLatexText(year),
	)
}

const preambleFontsTextByName = `\IfFontExistsTF{Times New Roman}{%
  \setmainfont{Times New Roman}%
}{%
  \setmainfont{Liberation Serif}%
}
\IfFontExistsTF{Courier New}{%
  \setmonofont{Courier New}%
}{%
  \setmonofont{Liberation Mono}[Scale=0.86]%
}`

const preambleFontsMathByName = `\IfFontExistsTF{texgyretermes-math.otf}{%
  \setmathfont{texgyretermes-math.otf}%
}{%
  \IfFontExistsTF{TeX Gyre Termes Math}{%
    \setmathfont{TeX Gyre Termes Math}%
  }{}%
}`

const preambleRussianHyphen = `\makeatletter
\AtBeginDocument{%
  \@ifundefined{l@russian}{}{\language=\l@russian\lefthyphenmin=2\righthyphenmin=2}%
}
\makeatother`

const preambleMathOperators = `% Russian GOST math operators
\DeclareMathOperator{\tg}{tg}
\DeclareMathOperator{\ctg}{ctg}
\DeclareMathOperator{\arctg}{arctg}
\DeclareMathOperator{\arcctg}{arcctg}
\DeclareMathOperator{\sh}{sh}
\DeclareMathOperator{\ch}{ch}
\DeclareMathOperator{\cth}{cth}
\DeclareMathOperator{\arsh}{arsh}
\DeclareMathOperator{\arch}{arch}
\DeclareMathOperator{\arth}{arth}
\DeclareMathOperator{\const}{const}
\DeclareMathOperator{\opt}{opt}
\AtBeginDocument{%
  \def\th{\operatorname{th}}%
  \def\lg{\operatorname{lg}}%
}`

const preambleGOSTCoreMacros = `% Reusable measurement box for GOST 7.32 auto-wrapping equations & long numbers
\newsavebox{\gostEqBox}

% Zero-dependency pure-LaTeX macros for Obsidian strikethrough & task checkboxes (no ulem.sty needed)
\newcommand{\gostStrike}[1]{{\setbox0=\hbox{#1}\rlap{\raisebox{0.45ex}{\rule{\wd0}{0.5pt}}}\box0}}
\newcommand{\gostTaskBox}{\raisebox{0.05ex}{\fboxsep=1.3pt\fboxrule=0.6pt\fbox{\phantom{\rule{0.42em}{0.42em}}}}}
\newcommand{\gostTaskChecked}{\raisebox{0.05ex}{\fboxsep=1.3pt\fboxrule=0.6pt\fbox{\rule{0.42em}{0.42em}}}}

% GOST 7.32 indentation, hyphenation & widow/orphan control
\setlength{\parindent}{1.25cm}
\setlength{\parskip}{0pt}
\hyphenpenalty=50
\exhyphenpenalty=50
\emergencystretch=1.5em
\clubpenalty=10000
\widowpenalty=10000
\displaywidowpenalty=10000
\brokenpenalty=500

% Pagination: Arabic bottom-center, no dots
\pagestyle{fancy}
\fancyhf{}
\renewcommand{\headrulewidth}{0pt}
\renewcommand{\footrulewidth}{0pt}
\fancyfoot[C]{\normalsize\thepage}
\setlength{\footskip}{12mm}

% Footnotes: 5cm left separator, 1.25cm first-line indent (GOST 7.32 p. 6.7.4), 10pt
\renewcommand{\footnoterule}{\kern-3pt\hrule width 5cm height 0.5pt\kern 2.5pt}
\renewcommand{\footnotesize}{\fontsize{10pt}{12pt}\selectfont}

% Table of contents styling (GOST: centered bold СОДЕРЖАНИЕ, dotted leaders, uniform body size)
\setcounter{tocdepth}{3}
\renewcommand{\cftsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftsubsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftsubsubsecleader}{\cftdotfill{\cftdotsep}}
\renewcommand{\cftdotsep}{1.5}
\renewcommand{\cftsecfont}{\normalfont\normalsize}
\renewcommand{\cftsecpagefont}{\normalfont\normalsize}
\renewcommand{\cftsubsecfont}{\normalfont\normalsize}
\renewcommand{\cftsubsecpagefont}{\normalfont\normalsize}
\renewcommand{\cftsubsubsecfont}{\normalfont\normalsize}
\renewcommand{\cftsubsubsecpagefont}{\normalfont\normalsize}
\setlength{\cftbeforesecskip}{3pt}
\setlength{\cftbeforesubsecskip}{2pt}
\setlength{\cftbeforesubsubsecskip}{2pt}
\setlength{\cftsecindent}{0pt}
\setlength{\cftsubsecindent}{1.2em}
\setlength{\cftsubsubsecindent}{2.4em}

\makeatletter
% GOST 7.32 footnote layout: 1.25cm first-line indent, mark + space + text, continuation flush left
\renewcommand{\@makefntext}[1]{%
  \parindent 1.25cm\noindent\hspace*{1.25cm}\@makefnmark\hspace{0.25em}#1%
}
% Exact space guard without leaving stretchable glue / negative penalties on the MVL.
% Never emit \break when already overflowing (\pagetotal + \pagedepth >= \pagegoal),
% otherwise TeX carries the overflowing line onto the next page and then breaks it immediately,
% leaving a nearly blank page with a single orphaned line.
\newcommand{\gostNeedspace}[1]{%
  \par
  \ifdim\pagegoal<\maxdimen
    \ifdim\pagetotal>\z@
      \begingroup
        \setlength{\dimen@}{#1}%
        \dimen@ii\pagegoal \advance\dimen@ii-\pagetotal \advance\dimen@ii-\pagedepth
        \ifdim\dimen@ii>2pt
          \ifdim\dimen@ii<\dimen@
            \vfil\break
          \fi
        \fi
      \endgroup
    \fi
  \fi
}
\newcommand{\gostToc}{%
  {\centering\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\textbf{СОДЕРЖАНИЕ}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
  {\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\@starttoc{toc}}%
}
\makeatother

% GOST Headings 1-4 (GOST 7.32-2017 p. 6.2: bold, no hyphenation, no trailing dot)
\newcommand{\gostHOneStruct}[2]{%
  \clearpage
  \phantomsection#1%
  \addcontentsline{toc}{section}{#2}%
  {\centering\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHOneNum}[2]{%
  \clearpage
  \phantomsection#1%
  \addcontentsline{toc}{section}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.6\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHTwo}[2]{%
  \gostNeedspace{4\baselineskip}%
  \vspace{0.8\baselineskip}%
  \phantomsection#1%
  \addcontentsline{toc}{subsection}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.4\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHThree}[2]{%
  \gostNeedspace{4\baselineskip}%
  \vspace{0.6\baselineskip}%
  \phantomsection#1%
  \addcontentsline{toc}{subsubsection}{#2}%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.3\baselineskip}\nopagebreak[4]%
}
\newcommand{\gostHFour}[2]{%
  \gostNeedspace{3\baselineskip}%
  \vspace{0.5\baselineskip}%
  \phantomsection#1%
  {\raggedright\normalsize\setstretch{1}\hyphenpenalty=10000\exhyphenpenalty=10000\hspace*{1.25cm}\textbf{#2}\par}%
  \nopagebreak[4]\vspace{0.25\baselineskip}\nopagebreak[4]%
}`

const preambleSpacing = `\onehalfspacing

% Equation spacing (GOST 7.32-2017 p. 6.8.1: at least one free line above and below display formulas).
% Hooked into \normalsize because extarticle's \normalsize resets display skips at \begin{document}.
\makeatletter
\g@addto@macro\normalsize{%
  \setlength{\abovedisplayskip}{0.85\baselineskip plus 0.1\baselineskip}%
  \setlength{\belowdisplayskip}{0.85\baselineskip plus 0.1\baselineskip}%
  \setlength{\abovedisplayshortskip}{0.65\baselineskip plus 0.1\baselineskip}%
  \setlength{\belowdisplayshortskip}{0.65\baselineskip plus 0.1\baselineskip}%
}
\makeatother`

const preambleFastPDF = `\AtBeginDocument{\special{dvipdfmx:config z 1}}`

type FmtFlavor int

const (
	FmtFlavorNoMath FmtFlavor = iota
	FmtFlavorMath
)

func (f FmtFlavor) ID() string {
	if f == FmtFlavorMath {
		return "math"
	}
	return "nomath"
}

type FmtTier int

const (
	FmtTierFast FmtTier = iota
	FmtTierSafe
)

func (t FmtTier) ID() string {
	if t == FmtTierFast {
		return "fast"
	}
	return "safe"
}

func AllFmtTiers() []FmtTier {
	return []FmtTier{FmtTierFast, FmtTierSafe}
}

// DirectFontsLatex builds a zero-Fontconfig fontspec block when canonical bundled font files exist.
func DirectFontsLatex(directDir string, withMath bool) (string, bool) {
	if directDir == "" {
		return "", false
	}
	if !isRegularFile(filepath.Join(directDir, "gost-main-regular.ttf")) ||
		!isRegularFile(filepath.Join(directDir, "gost-mono-regular.ttf")) {
		return "", false
	}
	if withMath && !isRegularFile(filepath.Join(directDir, "gost-math.otf")) {
		return "", false
	}
	for _, r := range directDir {
		if r > 127 || strings.ContainsRune("%{}#~\\\",[]", r) {
			return "", false
		}
	}
	pathOpt := directDir
	if !strings.HasSuffix(pathOpt, "/") {
		pathOpt += "/"
	}

	buildFamily := func(cmd, prefix string) string {
		opts := []string{"Path=" + pathOpt}
		if isRegularFile(filepath.Join(directDir, prefix+"-bold.ttf")) {
			opts = append(opts, "BoldFont="+prefix+"-bold.ttf")
		}
		if isRegularFile(filepath.Join(directDir, prefix+"-italic.ttf")) {
			opts = append(opts, "ItalicFont="+prefix+"-italic.ttf")
		}
		if isRegularFile(filepath.Join(directDir, prefix+"-bolditalic.ttf")) {
			opts = append(opts, "BoldItalicFont="+prefix+"-bolditalic.ttf")
		}
		return fmt.Sprintf("\\%s{%s-regular.ttf}[%s]\n", cmd, prefix, strings.Join(opts, ","))
	}

	var out strings.Builder
	out.WriteString(buildFamily("setmainfont", "gost-main"))
	out.WriteString(buildFamily("setmonofont", "gost-mono"))
	if withMath {
		out.WriteString(fmt.Sprintf("\\setmathfont{gost-math.otf}[Path=%s]\n", pathOpt))
	}
	return out.String(), true
}

func (t FmtTier) IniSource(flavor FmtFlavor) string {
	var s strings.Builder
	s.WriteString("\\def\\encodingdefault{OT1}\\normalfont\n")
	s.WriteString("\\everyjob\\expandafter{\\the\\everyjob\\def\\encodingdefault{TU}}\n")
	s.WriteString("\\documentclass[a4paper,14pt]{extarticle}\n")
	s.WriteString("\\usepackage[xetex,left=30mm,right=15mm,top=20mm,bottom=20mm]{geometry}\n")
	if t == FmtTierFast {
		s.WriteString("\\usepackage{expl3}\n")
		s.WriteString("\\usepackage{xparse}\n")
	}
	if flavor == FmtFlavorMath {
		s.WriteString("\\usepackage{amsmath}\n")
	}
	s.WriteString("\\usepackage{seqsplit}\n")
	s.WriteString("\\usepackage{setspace}\n")
	s.WriteString("\\usepackage{indentfirst}\n")
	s.WriteString("\\usepackage{fancyhdr}\n")
	s.WriteString("\\usepackage{graphicx}\n")
	s.WriteString("\\usepackage{longtable}\n")
	s.WriteString("\\usepackage{array}\n")
	s.WriteString("\\usepackage{calc}\n")
	s.WriteString("\\usepackage{pdflscape}\n")
	s.WriteString("\\usepackage{fvextra}\n")
	s.WriteString("\\usepackage{needspace}\n")
	s.WriteString("\\usepackage{tocloft}\n")
	s.WriteString("\\usepackage[bottom]{footmisc}\n")
	if t == FmtTierFast {
		s.WriteString("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}\n")
		s.WriteString("\\IfFileExists{bookmark.sty}{\\usepackage{bookmark}}{}\n")
	}
	s.WriteByte('\n')
	s.WriteString(preambleRussianHyphen)
	s.WriteByte('\n')
	if flavor == FmtFlavorMath {
		s.WriteString(preambleMathOperators)
		s.WriteByte('\n')
	}
	s.WriteString(preambleGOSTCoreMacros)
	s.WriteByte('\n')
	s.WriteString(preambleFastPDF)
	s.WriteByte('\n')
	s.WriteString("\\dump\n")
	return s.String()
}

func (t FmtTier) RuntimeHeader(flavor FmtFlavor, directFontsDir string) string {
	withMath := flavor == FmtFlavorMath
	var s strings.Builder
	if withMath {
		s.WriteString("\\usepackage{unicode-math}\n")
	} else {
		s.WriteString("\\usepackage[no-config]{fontspec}\n")
	}
	if direct, ok := DirectFontsLatex(directFontsDir, withMath); ok {
		s.WriteString(direct)
	} else {
		s.WriteString(preambleFontsTextByName + "\n")
		if withMath {
			s.WriteString(preambleFontsMathByName + "\n")
		}
	}
	if withMath {
		s.WriteString("\\usepackage{icomma}\n")
	}
	if t == FmtTierSafe {
		s.WriteString("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}\n")
		s.WriteString("\\IfFileExists{bookmark.sty}{\\usepackage{bookmark}}{}\n")
	}
	s.WriteString(preambleSpacing + "\n")
	return s.String()
}

func (t FmtTier) SmokeTestTex(flavor FmtFlavor, directFontsDir string) string {
	mathLine := "Кириллица и программирование со ссылкой на \\hyperref[gost-smoke-1]{раздел 1}.\n"
	if flavor == FmtFlavorMath {
		mathLine = "Кириллица и формула $E = mc^2$ со ссылкой на \\hyperref[gost-smoke-1]{раздел 1}.\n"
	}
	return fmt.Sprintf(
		"%s\n"+
			"\\begin{document}\n"+
			"\\gostHOneNum{\\label{gost-smoke-1}}{1 Проверка формата}\n"+
			"%s"+
			"\\gostStrike{зачеркнуто} \\gostTaskBox{} \\gostTaskChecked{}\n\n"+
			"\\begin{longtable}{|p{4cm}|p{4cm}|}\n"+
			"\\hline\n"+
			"Ключ & Значение \\\\\n"+
			"\\hline\n"+
			"\\endfirsthead\n"+
			"\\endfoot\n"+
			"\\hline\n"+
			"\\endlastfoot\n"+
			"a & 1 \\\\\n"+
			"\\end{longtable}\n"+
			"\\begin{Verbatim}[fontsize=\\linespread{1}\\fontsize{12pt}{14pt}\\selectfont]\n"+
			"echo $HOME\n"+
			"\\end{Verbatim}\n"+
			"\\end{document}\n",
		t.RuntimeHeader(flavor, directFontsDir),
		mathLine,
	)
}

// BodyFromFullTex extracts `\begin{document}...\end{document}` for `.fmt` execution.
func BodyFromFullTex(fullTex string) (string, bool) {
	const marker = "\n\\begin{document}\n"
	idx := strings.Index(fullTex, marker)
	if idx < 0 {
		return "", false
	}
	return fullTex[idx+1:], true
}

// TexHasMath returns true if the document body contains any LaTeX math
// (ignoring Verbatim blocks and escaped `\$`).
func TexHasMath(fullTex string) bool {
	body, ok := BodyFromFullTex(fullTex)
	if !ok {
		body = fullTex
	}
	rest := body
	for rest != "" {
		var chunk string
		if vStart := strings.Index(rest, `\begin{Verbatim}`); vStart >= 0 {
			chunk = rest[:vStart]
			after := rest[vStart+len(`\begin{Verbatim}`):]
			if vEnd := strings.Index(after, `\end{Verbatim}`); vEnd >= 0 {
				rest = after[vEnd+len(`\end{Verbatim}`):]
			} else {
				rest = ""
			}
		} else {
			chunk = rest
			rest = ""
		}

		for _, marker := range []string{`\begin{equation`, `\begin{align`, `\begin{gather`, `\begin{multline`, `\ensuremath{`} {
			if strings.Contains(chunk, marker) {
				return true
			}
		}
		for i := 0; i < len(chunk); {
			if chunk[i] == '\\' {
				bs := 0
				for i < len(chunk) && chunk[i] == '\\' {
					bs++
					i++
				}
				if i < len(chunk) {
					if bs%2 == 1 {
						if chunk[i] == '[' || chunk[i] == '(' {
							return true
						}
						// Escaped literal char (e.g. `\$`)
						i++
					} else if chunk[i] == '$' {
						// Even backslashes followed by `$` (e.g. `\\$`)
						return true
					}
				}
				continue
			}
			if chunk[i] == '$' {
				return true
			}
			i++
		}
	}
	return false
}

// TexNeedsMultipass returns true when a cold build requires at least 2 LaTeX passes.
func TexNeedsMultipass(fullTex string) bool {
	body, ok := BodyFromFullTex(fullTex)
	if !ok {
		body = fullTex
	}
	for _, m := range []string{`\gostToc`, `\begin{longtable}`, `\hyperref[`, `\ref{`, `\pageref{`} {
		if strings.Contains(body, m) {
			return true
		}
	}
	return false
}

// LogRequestsRerun inspects XeLaTeX stdout/log for markers requesting another pass.
func LogRequestsRerun(logText string) bool {
	for _, m := range []string{
		"Rerun to get",
		"Label(s) may have changed",
		"Table widths have changed",
		"Rerun LaTeX",
		"Rerun to make",
		"Please rerun",
		"has changed.\n",
	} {
		if strings.Contains(logText, m) {
			return true
		}
	}
	return false
}

// RenderDocument renders a complete standalone XeLaTeX document compliant with GOST 7.32-2017.
// Uses native \language=\l@russian (no slow polyglossia) and zero-dependency macros.
func RenderDocument(meta *Frontmatter, blocks []Block, refs *RefRegistry, mdDir string, hasTP bool) (string, error) {
	bibEmitted := refs.HasBibHeading
	bodyTex, err := renderBlocks(blocks, refs, mdDir, false, &bibEmitted)
	if err != nil {
		return "", err
	}
	tpTex := ""
	if hasTP {
		tpTex = buildTitlepageLatex(meta)
	}

	var pre strings.Builder
	pre.WriteString("\\documentclass[a4paper,14pt]{extarticle}\n")
	pre.WriteString("\\usepackage[xetex,left=30mm,right=15mm,top=20mm,bottom=20mm]{geometry}\n")
	pre.WriteString("\\usepackage{amsmath}\n")
	pre.WriteString("\\usepackage{unicode-math}\n\n")
	pre.WriteString(preambleFontsTextByName + "\n")
	pre.WriteString(preambleFontsMathByName + "\n\n")
	pre.WriteString("\\usepackage{icomma}\n")
	pre.WriteString("\\usepackage{seqsplit}\n")
	pre.WriteString("\\usepackage{setspace}\n")
	pre.WriteString("\\usepackage{indentfirst}\n")
	pre.WriteString("\\usepackage{fancyhdr}\n")
	pre.WriteString("\\usepackage{graphicx}\n")
	pre.WriteString("\\usepackage{longtable}\n")
	pre.WriteString("\\usepackage{array}\n")
	pre.WriteString("\\usepackage{calc}\n")
	pre.WriteString("\\usepackage{pdflscape}\n")
	pre.WriteString("\\usepackage{fvextra}\n")
	pre.WriteString("\\usepackage{needspace}\n")
	pre.WriteString("\\usepackage{tocloft}\n")
	pre.WriteString("\\usepackage[bottom]{footmisc}\n")
	pre.WriteString("\\usepackage[hidelinks,unicode,pdfpagelabels=false]{hyperref}\n")
	pre.WriteString("\\IfFileExists{bookmark.sty}{\\usepackage{bookmark}}{}\n\n")
	pre.WriteString(preambleRussianHyphen + "\n\n")
	pre.WriteString(preambleMathOperators + "\n\n")
	pre.WriteString(preambleGOSTCoreMacros + "\n\n")
	pre.WriteString(preambleSpacing + "\n")
	pre.WriteString(preambleFastPDF + "\n\n")
	pre.WriteString("\\begin{document}\n")

	return pre.String() + "\n" + tpTex + bodyTex + "\\end{document}\n", nil
}

// Keep unused imports clean if needed.
var _ = os.Stat
var _ = strconv.Itoa
