package gostdoc

import (
	"net/url"
	"strings"
)

// StripObsidianComments removes Obsidian `%%...%%` (inline and multiline) and standard
// HTML `<!-- ... -->` comments (preserving explicit `<!-- TOC -->` / `<!-- PAGEBREAK -->`
// directives), while leaving fenced code blocks, `:::code`, inline code, and math untouched.
func StripObsidianComments(body string) string {
	if !strings.Contains(body, "%%") && !strings.Contains(body, "<!--") {
		return body
	}

	lines := splitLinesInclusive(body)
	var out strings.Builder
	out.Grow(len(body))

	var fenceChar byte
	fenceLen := 0
	inDivCode := false
	inMathBlk := false
	inObsBlock := false
	inHTMLBlock := false

	for _, ln := range lines {
		st := strings.TrimSpace(ln)

		if inObsBlock {
			if end := strings.Index(ln, "%%"); end >= 0 {
				inObsBlock = false
				rest := ln[end+2:]
				if strings.TrimSpace(rest) != "" {
					out.WriteString(stripInlineComments(rest))
				} else if strings.HasSuffix(ln, "\n") {
					out.WriteByte('\n')
				}
			} else if strings.HasSuffix(ln, "\n") {
				out.WriteByte('\n')
			}
			continue
		}

		if inHTMLBlock {
			if end := strings.Index(ln, "-->"); end >= 0 {
				inHTMLBlock = false
				rest := ln[end+3:]
				if strings.TrimSpace(rest) != "" {
					out.WriteString(stripInlineComments(rest))
				} else if strings.HasSuffix(ln, "\n") {
					out.WriteByte('\n')
				}
			} else if strings.HasSuffix(ln, "\n") {
				out.WriteByte('\n')
			}
			continue
		}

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

		// Preserve explicit TOC / PAGEBREAK directives
		if st == "<!-- TOC -->" || st == "<!--TOC-->" || st == "<!-- PAGEBREAK -->" || st == "<!--PAGEBREAK-->" {
			out.WriteString(ln)
			continue
		}

		// Check if line opens a multi-line comment outside inline code/math
		cleaned, openedObs, openedHTML := stripLineComments(ln)
		if openedObs {
			inObsBlock = true
		} else if openedHTML {
			inHTMLBlock = true
		}
		out.WriteString(cleaned)
	}

	return out.String()
}

func stripInlineComments(s string) string {
	cleaned, _, _ := stripLineComments(s)
	return cleaned
}

func stripLineComments(ln string) (string, bool, bool) {
	if !strings.Contains(ln, "%%") && !strings.Contains(ln, "<!--") {
		return ln, false, false
	}

	var out strings.Builder
	out.Grow(len(ln))
	n := len(ln)
	inCode := false
	codeTicks := 0
	inMath := false

	for i := 0; i < n; {
		if !inMath && ln[i] == '`' {
			start := i
			for i < n && ln[i] == '`' {
				i++
			}
			ticks := i - start
			if !inCode {
				inCode = true
				codeTicks = ticks
			} else if ticks == codeTicks {
				inCode = false
				codeTicks = 0
			}
			out.WriteString(ln[start:i])
			continue
		}
		if inCode {
			out.WriteByte(ln[i])
			i++
			continue
		}

		if ln[i] == '\\' && i+1 < n {
			out.WriteByte(ln[i])
			out.WriteByte(ln[i+1])
			i += 2
			continue
		}

		if ln[i] == '$' {
			inMath = !inMath
			out.WriteByte(ln[i])
			i++
			continue
		}
		if inMath {
			out.WriteByte(ln[i])
			i++
			continue
		}

		if i+1 < n && ln[i] == '%' && ln[i+1] == '%' {
			end := strings.Index(ln[i+2:], "%%")
			if end >= 0 {
				i = i + 2 + end + 2
				continue
			}
			if strings.HasSuffix(ln, "\n") {
				out.WriteByte('\n')
			}
			return out.String(), true, false
		}

		if strings.HasPrefix(ln[i:], "<!--") {
			end := strings.Index(ln[i+4:], "-->")
			if end >= 0 {
				comment := strings.TrimSpace(ln[i : i+4+end+3])
				if comment == "<!-- TOC -->" || comment == "<!--TOC-->" ||
					comment == "<!-- PAGEBREAK -->" || comment == "<!--PAGEBREAK-->" {
					out.WriteString(ln[i : i+4+end+3])
				}
				i = i + 4 + end + 3
				continue
			}
			if strings.HasSuffix(ln, "\n") {
				out.WriteByte('\n')
			}
			return out.String(), false, true
		}

		out.WriteByte(ln[i])
		i++
	}

	return out.String(), false, false
}

// DecodeLocalImageTarget unwraps `<path with spaces>`, strips optional Markdown title
// `"title"` / `'title'`, and percent-decodes `%20` / UTF-8 escapes used by Obsidian.
func DecodeLocalImageTarget(raw string) string {
	s := strings.TrimSpace(raw)
	if s == "" {
		return ""
	}
	if strings.HasPrefix(s, "<") {
		if closeIdx := strings.IndexByte(s, '>'); closeIdx > 1 {
			s = strings.TrimSpace(s[1:closeIdx])
		}
	}
	// Strip trailing optional title: path.png "Title" or path.png 'Title'
	if idx := strings.Index(s, ` "`); idx > 0 && strings.HasSuffix(s, `"`) {
		s = strings.TrimSpace(s[:idx])
	} else if idx := strings.Index(s, ` '`); idx > 0 && strings.HasSuffix(s, `'`) {
		s = strings.TrimSpace(s[:idx])
	}
	if strings.ContainsRune(s, '%') {
		if decoded, err := url.PathUnescape(s); err == nil {
			s = decoded
		}
	}
	return s
}

// CalloutDefaultLabel maps an Obsidian callout type (e.g. "note", "warning", "tip")
// to a clean Russian GOST-appropriate label.
func CalloutDefaultLabel(kind string) string {
	switch strings.ToLower(strings.TrimSpace(kind)) {
	case "note", "info":
		return "Примечание"
	case "tip", "hint":
		return "Рекомендация"
	case "important":
		return "Важно"
	case "warning", "caution", "attention":
		return "Предупреждение"
	case "danger", "error", "bug", "failure", "fail", "missing":
		return "Внимание"
	case "example":
		return "Пример"
	case "quote", "cite":
		return "Цитата"
	case "abstract", "summary", "tldr":
		return "Резюме"
	case "question", "help", "faq":
		return "Вопрос"
	case "success", "check", "done":
		return "Результат"
	case "todo":
		return "Задача"
	default:
		if kind == "" {
			return "Примечание"
		}
		return CapFirst(kind)
	}
}
