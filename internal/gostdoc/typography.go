package gostdoc

import (
	"fmt"
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

const (
	NBSP         = '\u00A0'
	MinusChar    = '\u2212'
	EnDash       = '\u2013'
	EmDash       = '\u2014'
	LongNumMin   = 16
	LongTokenMin = 40
)

const ruUnitsAlt = `дБ/км|мм/ч|дБм|дБВт|дБи|дБ|МГц|ГГц|кГц|Гц|км|см|мм|мкм|нм|м|` +
	`мрад|рад|мкс|мс|нс|с|мин|ч|сут|кВт|мВт|мкВт|Вт|кВ|мВ|В|мА|мкА|А|` +
	`МОм|кОм|Ом|ТБ|ГБ|МБ|КБ|Б|Гбит/с|Мбит/с|кбит/с|бит/с|` +
	`°С|°C|%|шт\.|экз\.|чел\.|руб\.|мг|кг|г|т|л|мл|Па|кПа|МПа|Н|кН|Дж|кДж|К`

func isWordRune(r rune) bool {
	return unicode.IsLetter(r) || unicode.IsDigit(r) || r == '_'
}

func isASCIIDigit(r rune) bool {
	return r >= '0' && r <= '9'
}

func prevRuneBefore(s string, idx int) (rune, bool) {
	if idx <= 0 {
		return 0, false
	}
	r, _ := utf8.DecodeLastRuneInString(s[:idx])
	return r, true
}

func nextRuneAt(s string, idx int) (rune, bool) {
	if idx >= len(s) {
		return 0, false
	}
	r, _ := utf8.DecodeRuneInString(s[idx:])
	return r, true
}

func prevRuneOrZero(s string, idx int) rune {
	r, ok := prevRuneBefore(s, idx)
	if !ok {
		return 0
	}
	return r
}

func nextRuneOrZero(s string, idx int) rune {
	r, ok := nextRuneAt(s, idx)
	if !ok {
		return 0
	}
	return r
}

// GroupThousandsIntStr groups integers of 5..15 digits with NBSP every 3 digits.
// Leaves integers of >= 16 digits ungrouped (handled as breakable long numbers in LaTeX).
func GroupThousandsIntStr(raw string) string {
	sign := ""
	digits := raw
	if strings.HasPrefix(raw, "-") {
		sign = "-"
		digits = raw[1:]
	} else if strings.HasPrefix(raw, "+") {
		sign = "+"
		digits = raw[1:]
	}
	if len(digits) < 5 || len(digits) >= LongNumMin {
		return sign + digits
	}

	var chunks []string
	rem := digits
	for len(rem) > 3 {
		split := len(rem) - 3
		chunks = append(chunks, rem[split:])
		rem = rem[:split]
	}
	chunks = append(chunks, rem)

	var b strings.Builder
	b.Grow(len(raw) + len(chunks)*2)
	b.WriteString(sign)
	for i := len(chunks) - 1; i >= 0; i-- {
		if i < len(chunks)-1 {
			b.WriteRune(NBSP)
		}
		b.WriteString(chunks[i])
	}
	return b.String()
}

// ReplaceDoubleDashes replaces exact `--` (not `---`) with `–` (U+2013).
func ReplaceDoubleDashes(s string) string {
	if !strings.Contains(s, "--") {
		return s
	}
	var out strings.Builder
	out.Grow(len(s))
	n := len(s)
	for i := 0; i < n; {
		if s[i] == '-' {
			start := i
			for i < n && s[i] == '-' {
				i++
			}
			if i-start == 2 {
				out.WriteRune(EnDash)
			} else {
				out.WriteString(s[start:i])
			}
		} else {
			r, sz := utf8.DecodeRuneInString(s[i:])
			out.WriteRune(r)
			i += sz
		}
	}
	return out.String()
}

var (
	inlineProtMDRx   = regexp.MustCompile("<!--.*?-->|%%.*?%%|``[^\\n]+?``|`[^`\\n]+`|\\$[^$\\n]+\\$|https?://\\S+")
	tableSepLineRx   = regexp.MustCompile(`^\s*\|?[\s:\-|]+\|[\s:\-|]*$`)
	singleLineEqMD   = regexp.MustCompile(`^\$\$.+?\$\$\s*(?:\{#eq:[^}]+\})?\s*$`)
	urlRx            = regexp.MustCompile(`(?i)https?://\S+`)
	leadingSecNumRx  = regexp.MustCompile("^(\\s*\\d+(?:\\.\\d+)+\\.?)([ \\t\u00A0]+)(.+)$")
	unitPrefixRx     = regexp.MustCompile(`^(?:` + ruUnitsAlt + `)`)
	quotesRx         = regexp.MustCompile("[\"\u201C\u201E]([^\"\u201C\u201D\u201E]+)[\"\u201D]")
	eqSpaceRx        = regexp.MustCompile(`([=≈])[ \t]+`)
	unitSpaceRx      = regexp.MustCompile(`([\d\)])[ \t]+(` + ruUnitsAlt + `)`)
	inlineQuoteMask  = regexp.MustCompile("``[^\\n]+?``|`[^`\\n]+`|\\$[^$\\n]+\\$|\\[[^\\]]+\\]\\((?:[^()\\s]|\\([^()\\s]*\\))+\\)|https?://\\S+")
)

type protectRule struct {
	rx        *regexp.Regexp
	wordStart bool
	wordEnd   bool
}

var protectRules = []protectRule{
	// IPv4 addresses
	{rx: regexp.MustCompile(`\d{1,3}(?:\.\d{1,3}){3}`), wordStart: true, wordEnd: true},
	// Dates DD.MM.YYYY
	{rx: regexp.MustCompile(`\d{2}\.\d{2}\.\d{4}`), wordStart: true, wordEnd: true},
	// Standards: ГОСТ, ИСО, МЭК, IEEE, СП, СНиП, МСЭ, ITU
	{rx: regexp.MustCompile(`(?i)(?:ГОСТ(?:\s+Р)?|ИСО|МЭК|IEEE|СП|СНиП|МСЭ(?:-R|-T)?|ITU(?:-R|-T)?)\s+[А-ЯЁA-Z0-9.\x{2013}\-]+`), wordStart: true, wordEnd: false},
	// Software / protocol versions
	{rx: regexp.MustCompile(`(?i)(?:Python|HTTP/|USB|TLS|SSL|MATLAB|Windows|Linux|PostgreSQL|Go|DRRL|Wi-Fi|Bluetooth|LTE|NR|Flask|Debian|Ubuntu|v)\s*\d+\.\d+(?:\.\d+)*`), wordStart: true, wordEnd: true},
	// Filenames like app.py, calc_results.json
	{rx: regexp.MustCompile(`[A-Za-zА-Яа-яЁё0-9_-]+\.[A-Za-z][A-Za-z0-9]{0,4}`), wordStart: true, wordEnd: true},
	// Multi-part semver 1.2.3
	{rx: regexp.MustCompile(`v?\d+\.\d+\.\d+(?:\.\d+)*`), wordStart: true, wordEnd: true},
	// References like п. 1.5, ф. 16.2–16.8, табл. 1.10
	{rx: regexp.MustCompile(`(?i)(?:п\.|пп\.|рис\.|рисун(?:ок|к[а-яё]*)|табл\.|таблиц[а-яё]*|прил\.|ф\.|форм\.|раздел[а-яё]*|подраздел[а-яё]*)\s*\d+\.\d+(?:\.\d+)*(?:\s*[–\-—]\s*\d+\.\d+(?:\.\d+)*)*`), wordStart: true, wordEnd: false},
	// Parenthesized composite numbers (1.4), (А.1)
	{rx: regexp.MustCompile(`\([А-ЯЁA-Z0-9]+\.\d+(?:\.\d+)*\)`), wordStart: false, wordEnd: false},
}

var hangingPrepWords = map[string]struct{}{
	"в": {}, "и": {}, "к": {}, "о": {}, "с": {}, "у": {}, "а": {},
	"на": {}, "по": {}, "из": {}, "от": {}, "до": {}, "за": {},
	"не": {}, "ни": {}, "но": {}, "во": {}, "со": {}, "ко": {},
	"об": {}, "для": {}, "при": {}, "под": {}, "над": {}, "без": {}, "или": {},
}

func splitLinesInclusive(s string) []string {
	if s == "" {
		return nil
	}
	var lines []string
	start := 0
	for i := 0; i < len(s); i++ {
		if s[i] == '\n' {
			lines = append(lines, s[start:i+1])
			start = i + 1
		}
	}
	if start < len(s) {
		lines = append(lines, s[start:])
	}
	return lines
}

// NormalizeMDDoubleDashes replaces `--` with `–` in source Markdown prose while skipping
// YAML frontmatter, code blocks, math blocks, Obsidian/HTML comments, inline code/math,
// URLs, and Markdown table separators.
func NormalizeMDDoubleDashes(raw string) string {
	if !strings.Contains(raw, "--") {
		return raw
	}
	lines := splitLinesInclusive(raw)
	startIdx := 0
	if len(lines) > 0 && strings.TrimSpace(lines[0]) == "---" {
		for i := 1; i < len(lines); i++ {
			st := strings.TrimSpace(lines[i])
			if st == "---" || st == "..." {
				startIdx = i + 1
				break
			}
		}
	}

	var out strings.Builder
	out.Grow(len(raw))
	for _, ln := range lines[:startIdx] {
		out.WriteString(ln)
	}

	var fenceChar byte
	fenceLen := 0
	inDivCode := false
	inMathBlk := false
	inObsComment := false
	inHTMLComment := false

	for _, ln := range lines[startIdx:] {
		st := strings.TrimSpace(ln)
		if fenceLen > 0 {
			out.WriteString(ln)
			run := countLeadingByte(st, fenceChar)
			if run >= fenceLen && strings.TrimSpace(st[run:]) == "" {
				fenceLen = 0
			}
			continue
		}
		if inDivCode {
			out.WriteString(ln)
			if st == ":::" {
				inDivCode = false
			}
			continue
		}
		if inObsComment {
			out.WriteString(ln)
			if strings.Contains(st, "%%") {
				inObsComment = false
			}
			continue
		}
		if inHTMLComment {
			out.WriteString(ln)
			if strings.Contains(st, "-->") {
				inHTMLComment = false
			}
			continue
		}
		if strings.HasPrefix(st, "```") {
			fenceChar = '`'
			fenceLen = countLeadingByte(st, '`')
			out.WriteString(ln)
			continue
		}
		if strings.HasPrefix(st, "~~~") {
			fenceChar = '~'
			fenceLen = countLeadingByte(st, '~')
			out.WriteString(ln)
			continue
		}
		if strings.HasPrefix(st, ":::code") {
			inDivCode = true
			out.WriteString(ln)
			continue
		}
		if st == "%%" || (strings.HasPrefix(st, "%%") && !strings.Contains(st[2:], "%%")) {
			inObsComment = true
			out.WriteString(ln)
			continue
		}
		if strings.HasPrefix(st, "<!--") && !strings.Contains(st[4:], "-->") {
			inHTMLComment = true
			out.WriteString(ln)
			continue
		}
		if strings.HasPrefix(st, "$$") {
			if !singleLineEqMD.MatchString(st) {
				inMathBlk = !inMathBlk
			}
			out.WriteString(ln)
			continue
		}
		if inMathBlk {
			out.WriteString(ln)
			continue
		}
		if tableSepLineRx.MatchString(st) && strings.Contains(st, "-") {
			out.WriteString(ln)
			continue
		}
		if !strings.Contains(ln, "--") {
			out.WriteString(ln)
			continue
		}

		locs := inlineProtMDRx.FindAllStringIndex(ln, -1)
		last := 0
		for _, loc := range locs {
			out.WriteString(ReplaceDoubleDashes(ln[last:loc[0]]))
			out.WriteString(ln[loc[0]:loc[1]])
			last = loc[1]
		}
		out.WriteString(ReplaceDoubleDashes(ln[last:]))
	}
	return out.String()
}

func countLeadingByte(s string, b byte) int {
	n := 0
	for n < len(s) && s[n] == b {
		n++
	}
	return n
}

func stashByRule(s string, rule protectRule, prot *[]string) string {
	locs := rule.rx.FindAllStringIndex(s, -1)
	if len(locs) == 0 {
		return s
	}
	var out strings.Builder
	out.Grow(len(s))
	last := 0
	for _, loc := range locs {
		if rule.wordStart {
			if prev, ok := prevRuneBefore(s, loc[0]); ok && isWordRune(prev) {
				continue
			}
		}
		if rule.wordEnd {
			if next, ok := nextRuneAt(s, loc[1]); ok && isWordRune(next) {
				continue
			}
		}
		out.WriteString(s[last:loc[0]])
		idx := len(*prot)
		*prot = append(*prot, s[loc[0]:loc[1]])
		fmt.Fprintf(&out, "\x00PROT%d\x00", idx)
		last = loc[1]
	}
	out.WriteString(s[last:])
	return out.String()
}

func stashLeadingSectionNumber(s string, prot *[]string) string {
	idx := leadingSecNumRx.FindStringSubmatchIndex(s)
	if idx == nil {
		return s
	}
	rest := s[idx[6]:idx[7]]
	if uloc := unitPrefixRx.FindStringIndex(rest); uloc != nil {
		after := rest[uloc[1]:]
		if next, ok := nextRuneAt(after, 0); !ok || !isWordRune(next) {
			return s
		}
	}
	firstR, ok := nextRuneAt(rest, 0)
	if !ok {
		return s
	}
	startsTitle := unicode.IsUpper(firstR) || firstR == '«' || firstR == '"' || firstR == '\u201C' || firstR == '\u201E'
	if !startsTitle {
		return s
	}
	pidx := len(*prot)
	*prot = append(*prot, s[idx[2]:idx[3]])
	return fmt.Sprintf("\x00PROT%d\x00%s", pidx, s[idx[3]:])
}

func replaceDecimalDots(s string) string {
	if !strings.ContainsRune(s, '.') {
		return s
	}
	runes := []rune(s)
	n := len(runes)
	var out strings.Builder
	out.Grow(len(s))
	for i := 0; i < n; i++ {
		if runes[i] == '.' && i > 0 && i+1 < n && isASCIIDigit(runes[i-1]) && isASCIIDigit(runes[i+1]) {
			j := i
			for j > 0 && isASCIIDigit(runes[j-1]) {
				j--
			}
			prevIsDot := j > 0 && runes[j-1] == '.'
			k := i + 1
			for k < n && isASCIIDigit(runes[k]) {
				k++
			}
			nextIsDot := k+1 < n && runes[k] == '.' && isASCIIDigit(runes[k+1])
			if !prevIsDot && !nextIsDot {
				out.WriteRune(',')
				continue
			}
		}
		out.WriteRune(runes[i])
	}
	return out.String()
}

func replaceUnaryMinus(s string) string {
	if !strings.ContainsRune(s, '-') {
		return s
	}
	runes := []rune(s)
	n := len(runes)
	var out strings.Builder
	out.Grow(len(s) + 8)
	for i := 0; i < n; i++ {
		if runes[i] == '-' && i+1 < n && isASCIIDigit(runes[i+1]) {
			prevAlnum := i > 0 && (unicode.IsLetter(runes[i-1]) || unicode.IsDigit(runes[i-1]))
			if !prevAlnum {
				out.WriteRune(MinusChar)
				continue
			}
		}
		out.WriteRune(runes[i])
	}
	return out.String()
}

func groupLargeNumbersInProse(s string) string {
	runes := []rune(s)
	n := len(runes)
	var out strings.Builder
	out.Grow(len(s) + 16)
	for i := 0; i < n; {
		if isASCIIDigit(runes[i]) {
			prevIsSep := i > 0 && (runes[i-1] == ',' || runes[i-1] == '.' || runes[i-1] == '_' ||
				runes[i-1] == '-' || runes[i-1] == '/' || runes[i-1] == ':' || unicode.IsLetter(runes[i-1]))
			start := i
			for i < n && isASCIIDigit(runes[i]) {
				i++
			}
			nextIsIdent := i < n && (unicode.IsLetter(runes[i]) || runes[i] == '_' ||
				(runes[i] == '-' && i+1 < n && (unicode.IsLetter(runes[i+1]) || unicode.IsDigit(runes[i+1]))))
			run := string(runes[start:i])
			if !prevIsSep && !nextIsIdent && len(run) >= 5 && len(run) < LongNumMin {
				out.WriteString(GroupThousandsIntStr(run))
			} else {
				out.WriteString(run)
			}
		} else {
			out.WriteRune(runes[i])
			i++
		}
	}
	return out.String()
}

func bindUnitsNBSP(s string) string {
	matches := unitSpaceRx.FindAllStringSubmatchIndex(s, -1)
	if len(matches) == 0 {
		return s
	}
	var out strings.Builder
	out.Grow(len(s) + 8)
	last := 0
	for _, m := range matches {
		if next, ok := nextRuneAt(s, m[1]); ok && (unicode.IsLetter(next) || unicode.IsDigit(next)) {
			continue
		}
		out.WriteString(s[last:m[0]])
		out.WriteString(s[m[2]:m[3]])
		out.WriteRune(NBSP)
		out.WriteString(s[m[4]:m[5]])
		last = m[1]
	}
	out.WriteString(s[last:])
	return out.String()
}

func bindHangingPrepositions(s string) string {
	runes := []rune(s)
	n := len(runes)
	var out strings.Builder
	out.Grow(len(s) + 16)
	for i := 0; i < n; {
		if unicode.IsLetter(runes[i]) {
			prevWord := i > 0 && isWordRune(runes[i-1])
			start := i
			for i < n && unicode.IsLetter(runes[i]) {
				i++
			}
			word := string(runes[start:i])
			out.WriteString(word)
			if !prevWord && i < n && runes[i] == ' ' {
				if _, ok := hangingPrepWords[strings.ToLower(word)]; ok {
					j := i
					for j < n && runes[j] == ' ' {
						j++
					}
					if j < n && !unicode.IsSpace(runes[j]) {
						out.WriteRune(NBSP)
						i = j
					}
				}
			}
		} else {
			out.WriteRune(runes[i])
			i++
		}
	}
	return out.String()
}

var initialsBeforeSurnameRx = regexp.MustCompile(`([А-ЯЁA-Z]\.) ([А-ЯЁA-Z]\.) ([А-ЯЁA-Z][а-яёa-z]+)`)
var initialsAfterSurnameRx = regexp.MustCompile(`([А-ЯЁA-Z][а-яёa-z]+) ([А-ЯЁA-Z]\.) ([А-ЯЁA-Z]\.)`)

func bindInitialsNBSP(s string) string {
	if !strings.ContainsRune(s, '.') {
		return s
	}
	s = initialsBeforeSurnameRx.ReplaceAllString(s, "${1}"+string(NBSP)+"${2}"+string(NBSP)+"${3}")
	s = initialsAfterSurnameRx.ReplaceAllString(s, "${1}"+string(NBSP)+"${2}"+string(NBSP)+"${3}")
	return s
}

func bindThousandsNBSP(s string) string {
	if !strings.ContainsRune(s, ' ') {
		return s
	}
	runes := []rune(s)
	n := len(runes)
	var out strings.Builder
	out.Grow(len(s) + 16)
	i := 0
	for i < n {
		if isASCIIDigit(runes[i]) {
			prevBad := i > 0 && (runes[i-1] == ',' || runes[i-1] == '.' || runes[i-1] == '_' ||
				runes[i-1] == '/' || runes[i-1] == ':' || unicode.IsLetter(runes[i-1]))
			start := i
			for i < n && isASCIIDigit(runes[i]) {
				i++
			}
			firstLen := i - start
			out.WriteString(string(runes[start:i]))
			if !prevBad && firstLen >= 1 && firstLen <= 3 {
				for i+4 <= n && runes[i] == ' ' && isASCIIDigit(runes[i+1]) && isASCIIDigit(runes[i+2]) && isASCIIDigit(runes[i+3]) {
					if i+4 < n && (isASCIIDigit(runes[i+4]) || unicode.IsLetter(runes[i+4]) || runes[i+4] == '_') {
						break
					}
					out.WriteRune(NBSP)
					out.WriteString(string(runes[i+1 : i+4]))
					i += 4
				}
			}
		} else {
			out.WriteRune(runes[i])
			i++
		}
	}
	return out.String()
}

// PolishGOSTProse applies GOST 7.32 typography normalization to plain prose text:
// - em-dash and `--` -> en-dash `–`
// - straight/typographic English quotes -> Russian guillemets `«...»`
// - decimal `.` -> `,` (preserving URLs, dates, IPs, standards, versions, filenames, section refs)
// - unary `-` before digit -> Unicode minus `−` (U+2212)
// - 5..15-digit numbers and manually spaced thousands grouped with NBSP
// - NBSP after `=`/`≈`, before Russian measurement units / `%`, and in initials
// - optional NBSP after short hanging prepositions (for headings & captions)
func PolishGOSTProse(text string, bindPreps bool) string {
	if text == "" {
		return ""
	}
	var protected []string

	cur := stashByRule(text, protectRule{rx: urlRx}, &protected)
	cur = strings.ReplaceAll(cur, string(EmDash), string(EnDash))
	cur = ReplaceDoubleDashes(cur)
	cur = stashLeadingSectionNumber(cur, &protected)

	for _, rule := range protectRules {
		cur = stashByRule(cur, rule, &protected)
	}

	cur = quotesRx.ReplaceAllString(cur, "«$1»")
	cur = replaceDecimalDots(cur)
	cur = replaceUnaryMinus(cur)
	cur = groupLargeNumbersInProse(cur)
	cur = bindThousandsNBSP(cur)
	cur = eqSpaceRx.ReplaceAllString(cur, "${1}"+string(NBSP))
	cur = bindUnitsNBSP(cur)
	cur = bindInitialsNBSP(cur)
	if bindPreps {
		cur = bindHangingPrepositions(cur)
	}

	for idx := len(protected) - 1; idx >= 0; idx-- {
		key := fmt.Sprintf("\x00PROT%d\x00", idx)
		cur = strings.ReplaceAll(cur, key, protected[idx])
	}
	return cur
}

// NormalizeQuotesAcrossInline normalizes paired quotes across inline spans even when math or code sits inside quotes.
func NormalizeQuotesAcrossInline(text string) string {
	if !strings.ContainsAny(text, "\"\u201C\u201D\u201E") {
		return text
	}
	locs := inlineQuoteMask.FindAllStringIndex(text, -1)
	var masked []string
	var tmp strings.Builder
	tmp.Grow(len(text))
	last := 0
	for _, loc := range locs {
		tmp.WriteString(text[last:loc[0]])
		idx := len(masked)
		masked = append(masked, text[loc[0]:loc[1]])
		fmt.Fprintf(&tmp, "\x00INL%d\x00", idx)
		last = loc[1]
	}
	tmp.WriteString(text[last:])

	out := quotesRx.ReplaceAllString(tmp.String(), "«$1»")
	for idx, val := range masked {
		out = strings.ReplaceAll(out, fmt.Sprintf("\x00INL%d\x00", idx), val)
	}
	return out
}
