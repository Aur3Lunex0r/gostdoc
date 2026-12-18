package gostdoc

import (
	"encoding/json"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"

	"gopkg.in/yaml.v3"
)

// StringOrList unmarshals either a YAML scalar or a YAML list of scalars.
type StringOrList []string

func (s *StringOrList) UnmarshalYAML(value *yaml.Node) error {
	switch value.Kind {
	case yaml.ScalarNode:
		var single string
		if err := value.Decode(&single); err != nil {
			return err
		}
		*s = StringOrList{single}
		return nil
	case yaml.SequenceNode:
		var raw []any
		if err := value.Decode(&raw); err != nil {
			return err
		}
		out := make([]string, 0, len(raw))
		for _, item := range raw {
			if item == nil {
				continue
			}
			out = append(out, fmt.Sprint(item))
		}
		*s = out
		return nil
	case 0:
		*s = nil
		return nil
	default:
		return nil
	}
}

// Frontmatter represents YAML Properties at the top of an Obsidian Markdown document.
// Arbitrary Obsidian properties (tags, aliases, cssclasses, date, etc.) are tolerated in Extra.
type Frontmatter struct {
	Preset     any            `yaml:"preset"`
	Ministry   string         `yaml:"ministry"`
	University string         `yaml:"university"`
	School     string         `yaml:"school"`
	Institute  string         `yaml:"institute"`
	Department string         `yaml:"department"`
	Work       string         `yaml:"work"`
	WorkType   string         `yaml:"work_type"`
	Title      string         `yaml:"title"`
	Discipline string         `yaml:"discipline"`
	Subject    string         `yaml:"subject"`
	Students   StringOrList   `yaml:"students"`
	Student    StringOrList   `yaml:"student"`
	Author     StringOrList   `yaml:"author"`
	Groups     StringOrList   `yaml:"groups"`
	Group      StringOrList   `yaml:"group"`
	Teacher    string         `yaml:"teacher"`
	City       string         `yaml:"city"`
	Year       any            `yaml:"year"`
	Data       StringOrList   `yaml:"data"`
	TOC        *bool          `yaml:"toc"`
	Extra      map[string]any `yaml:",inline"`
}

// HasTitlepage returns true when a lab/report titlepage should be generated.
// Default preset is "lab" (backwards-compatible aliases: "urfu-irit", "urfu_irit_rtf").
// Setting preset to "none", "false", or "0" disables the titlepage.
func (fm *Frontmatter) HasTitlepage() bool {
	if fm.Preset == nil {
		return strings.TrimSpace(fm.Title) != "" ||
			strings.TrimSpace(fm.Work) != "" ||
			strings.TrimSpace(fm.WorkType) != "" ||
			len(fm.Students) > 0 ||
			len(fm.Student) > 0 ||
			len(fm.Author) > 0
	}
	switch v := fm.Preset.(type) {
	case bool:
		return v
	default:
		s := strings.ToLower(strings.TrimSpace(fmt.Sprint(v)))
		return s != "" && s != "none" && s != "false" && s != "0"
	}
}

func (fm *Frontmatter) WorkText() string {
	if strings.TrimSpace(fm.Work) != "" {
		return strings.TrimSpace(fm.Work)
	}
	return strings.TrimSpace(fm.WorkType)
}

func (fm *Frontmatter) SchoolText() string {
	if strings.TrimSpace(fm.School) != "" {
		return strings.TrimSpace(fm.School)
	}
	if strings.TrimSpace(fm.Institute) != "" {
		return strings.TrimSpace(fm.Institute)
	}
	return strings.TrimSpace(fm.Department)
}

func (fm *Frontmatter) DisciplineText() string {
	if strings.TrimSpace(fm.Discipline) != "" {
		return strings.TrimSpace(fm.Discipline)
	}
	return strings.TrimSpace(fm.Subject)
}

func (fm *Frontmatter) YearString() string {
	if fm.Year == nil {
		return "2026"
	}
	s := strings.TrimSpace(fmt.Sprint(fm.Year))
	if s == "" || s == "<nil>" {
		return "2026"
	}
	return s
}

func (fm *Frontmatter) StudentsList() []string {
	raw := fm.Students
	if len(raw) == 0 {
		raw = fm.Student
	}
	if len(raw) == 0 {
		raw = fm.Author
	}
	if len(raw) == 0 {
		return nil
	}
	var out []string
	if len(raw) == 1 {
		for _, part := range strings.FieldsFunc(raw[0], func(r rune) bool { return r == ',' || r == ';' }) {
			if t := strings.TrimSpace(part); t != "" {
				out = append(out, t)
			}
		}
		return out
	}
	for _, item := range raw {
		if t := strings.TrimSpace(item); t != "" {
			out = append(out, t)
		}
	}
	return out
}

func (fm *Frontmatter) GroupsList(numStudents int) []string {
	raw := fm.Groups
	if len(raw) == 0 {
		raw = fm.Group
	}
	if len(raw) == 0 {
		return nil
	}
	if len(raw) > 1 {
		var out []string
		for _, item := range raw {
			if t := strings.TrimSpace(item); t != "" {
				out = append(out, t)
			}
		}
		return out
	}
	trimmed := strings.TrimSpace(raw[0])
	if trimmed == "" {
		return nil
	}
	if strings.ContainsAny(trimmed, ",;") {
		var out []string
		for _, part := range strings.FieldsFunc(trimmed, func(r rune) bool { return r == ',' || r == ';' }) {
			if t := strings.TrimSpace(part); t != "" {
				out = append(out, t)
			}
		}
		return out
	}
	fields := strings.Fields(trimmed)
	if numStudents > 1 && len(fields) > 1 {
		return fields
	}
	return []string{trimmed}
}

// ParseFrontmatter extracts optional YAML frontmatter from Markdown text.
// Returns (Frontmatter, body, lineOffset, error).
func ParseFrontmatter(raw string) (Frontmatter, string, int, error) {
	normalized := strings.ReplaceAll(raw, "\r\n", "\n")
	lines := splitLinesInclusive(normalized)
	if len(lines) == 0 || strings.TrimSpace(lines[0]) != "---" {
		return Frontmatter{}, normalized, 0, nil
	}

	endIdx := -1
	for i := 1; i < len(lines); i++ {
		st := strings.TrimSpace(lines[i])
		if st == "---" || st == "..." {
			endIdx = i
			break
		}
	}
	if endIdx < 0 {
		return Frontmatter{}, normalized, 0, nil
	}

	yamlStr := strings.Join(lines[1:endIdx], "")
	body := strings.Join(lines[endIdx+1:], "")
	if strings.TrimSpace(yamlStr) == "" {
		return Frontmatter{}, body, endIdx + 1, nil
	}

	var meta Frontmatter
	if err := yaml.Unmarshal([]byte(yamlStr), &meta); err != nil {
		return Frontmatter{}, "", 0, fmt.Errorf("ошибка YAML frontmatter: %w", err)
	}
	return meta, body, endIdx + 1, nil
}

var (
	interpRx         = regexp.MustCompile(`\{\{\s*([A-Za-z0-9_.-]+)(?::([^}\s]+))?\s*\}\}`)
	inlineCodeSpanRx = regexp.MustCompile("``[^\\n]+?``|`[^`\\n]+`")
	mathSpanRx       = regexp.MustCompile(`\$\$[\s\S]*?\$\$|\$[^$\n]+\$`)
	numFullRx        = regexp.MustCompile(`^([+-]?\d+)(?:\.(\d+))?(%)?$`)
	numSciRx         = regexp.MustCompile(`^([+-]?\d+)(?:\.(\d+))?([eE])([+-]?\d+)$`)
)

type byteSpan struct {
	start int
	end   int
}

func findCodeSpans(text string) []byteSpan {
	var spans []byteSpan
	offset := 0
	var fenceChar byte
	fenceLen := 0
	fenceStart := 0
	divCodeStart := -1

	for _, line := range splitLinesInclusive(text) {
		lineEnd := offset + len(line)
		st := strings.TrimSpace(line)
		if fenceLen > 0 {
			run := countLeadingByte(st, fenceChar)
			if run >= fenceLen && strings.TrimSpace(st[run:]) == "" {
				spans = append(spans, byteSpan{fenceStart, lineEnd})
				fenceLen = 0
			}
		} else if divCodeStart >= 0 {
			if st == ":::" {
				spans = append(spans, byteSpan{divCodeStart, lineEnd})
				divCodeStart = -1
			}
		} else if strings.HasPrefix(st, "```") {
			fenceChar = '`'
			fenceLen = countLeadingByte(st, '`')
			fenceStart = offset
		} else if strings.HasPrefix(st, "~~~") {
			fenceChar = '~'
			fenceLen = countLeadingByte(st, '~')
			fenceStart = offset
		} else if strings.HasPrefix(st, ":::code") {
			divCodeStart = offset
		} else {
			for _, loc := range inlineCodeSpanRx.FindAllStringIndex(line, -1) {
				spans = append(spans, byteSpan{offset + loc[0], offset + loc[1]})
			}
		}
		offset = lineEnd
	}
	if fenceLen > 0 {
		spans = append(spans, byteSpan{fenceStart, len(text)})
	}
	if divCodeStart >= 0 {
		spans = append(spans, byteSpan{divCodeStart, len(text)})
	}
	return spans
}

func resolveJSONKey(root any, keyPath string) (any, bool) {
	cur := root
	for _, part := range strings.Split(keyPath, ".") {
		switch node := cur.(type) {
		case map[string]any:
			v, ok := node[part]
			if !ok {
				return nil, false
			}
			cur = v
		case []any:
			idx, err := strconv.Atoi(part)
			if err != nil || idx < 0 || idx >= len(node) {
				return nil, false
			}
			cur = node[idx]
		default:
			return nil, false
		}
	}
	return cur, true
}

func jsonToFloat(val any) (float64, bool) {
	switch v := val.(type) {
	case json.Number:
		f, err := v.Float64()
		return f, err == nil
	case float64:
		return v, true
	case int64:
		return float64(v), true
	case int:
		return float64(v), true
	default:
		return 0, false
	}
}

func jsonToInt64(val any) (int64, bool) {
	switch v := val.(type) {
	case json.Number:
		i, err := v.Int64()
		return i, err == nil
	case int64:
		return v, true
	case int:
		return int64(v), true
	default:
		return 0, false
	}
}

func formatWithSpec(val any, spec string) string {
	if spec != "" {
		if strings.HasSuffix(spec, "d") {
			stripped := strings.TrimSuffix(spec, "d")
			if iv, ok := jsonToInt64(val); ok {
				if strings.HasPrefix(stripped, "0") {
					if w, err := strconv.Atoi(stripped[1:]); err == nil && w > 0 {
						return fmt.Sprintf("%0*d", w, iv)
					}
				}
				return strconv.FormatInt(iv, 10)
			}
			if f, ok := jsonToFloat(val); ok {
				iv := int64(math.Round(f))
				if strings.HasPrefix(stripped, "0") {
					if w, err := strconv.Atoi(stripped[1:]); err == nil && w > 0 {
						return fmt.Sprintf("%0*d", w, iv)
					}
				}
				return strconv.FormatInt(iv, 10)
			}
		}
		if f, ok := jsonToFloat(val); ok {
			switch {
			case strings.HasSuffix(spec, "f"):
				stripped := strings.TrimSuffix(spec, "f")
				if strings.HasPrefix(stripped, ".") {
					if prec, err := strconv.Atoi(stripped[1:]); err == nil && prec >= 0 {
						return strconv.FormatFloat(f, 'f', prec, 64)
					}
				} else if stripped == "" {
					return strconv.FormatFloat(f, 'f', 6, 64)
				}
			case strings.HasSuffix(spec, "%"):
				stripped := strings.TrimSuffix(spec, "%")
				pct := f * 100.0
				if strings.HasPrefix(stripped, ".") {
					if prec, err := strconv.Atoi(stripped[1:]); err == nil && prec >= 0 {
						return strconv.FormatFloat(pct, 'f', prec, 64) + "%"
					}
				}
				return strconv.FormatFloat(pct, 'f', 2, 64) + "%"
			case strings.HasSuffix(spec, "e"):
				stripped := strings.TrimSuffix(spec, "e")
				if strings.HasPrefix(stripped, ".") {
					if prec, err := strconv.Atoi(stripped[1:]); err == nil && prec >= 0 {
						return strconv.FormatFloat(f, 'e', prec, 64)
					}
				} else if stripped == "" {
					return strconv.FormatFloat(f, 'e', -1, 64)
				}
			case strings.HasSuffix(spec, "E"):
				stripped := strings.TrimSuffix(spec, "E")
				if strings.HasPrefix(stripped, ".") {
					if prec, err := strconv.Atoi(stripped[1:]); err == nil && prec >= 0 {
						return strconv.FormatFloat(f, 'E', prec, 64)
					}
				} else if stripped == "" {
					return strconv.FormatFloat(f, 'E', -1, 64)
				}
			}
		}
	}

	switch v := val.(type) {
	case nil:
		return ""
	case bool:
		if v {
			return "true"
		}
		return "false"
	case json.Number:
		return v.String()
	case string:
		return v
	default:
		b, err := json.Marshal(v)
		if err == nil {
			return string(b)
		}
		return fmt.Sprint(v)
	}
}

func formatInterpValue(val any, spec string, inMath bool) string {
	rendered := formatWithSpec(val, spec)
	if m := numFullRx.FindStringSubmatch(rendered); m != nil {
		intPart := m[1]
		fracPart := m[2]
		hasPct := m[3] != ""
		if !inMath {
			intPart = GroupThousandsIntStr(intPart)
		}
		out := intPart
		if fracPart != "" {
			if inMath {
				out = intPart + "{,}" + fracPart
			} else {
				out = intPart + "," + fracPart
			}
		}
		if !inMath && strings.HasPrefix(out, "-") {
			out = string(MinusChar) + out[1:]
		}
		if hasPct {
			if inMath {
				out += `\%`
			} else {
				out += "%"
			}
		}
		return out
	}
	if m := numSciRx.FindStringSubmatch(rendered); m != nil {
		intPart := m[1]
		fracPart := m[2]
		expCh := m[3]
		expPart := m[4]
		if !inMath {
			if strings.HasPrefix(intPart, "-") {
				intPart = string(MinusChar) + intPart[1:]
			}
			if strings.HasPrefix(expPart, "-") {
				expPart = string(MinusChar) + expPart[1:]
			}
			if fracPart != "" {
				return intPart + "," + fracPart + expCh + expPart
			}
			return intPart + expCh + expPart
		}
		if fracPart != "" {
			return fmt.Sprintf(`%s{,}%s\cdot 10^{%s}`, intPart, fracPart, expPart)
		}
		return fmt.Sprintf(`%s\cdot 10^{%s}`, intPart, expPart)
	}
	return rendered
}

// InterpolateData replaces `{{key}}` and `{{key:.2f}}` placeholders from JSON files declared in `data:`.
func InterpolateData(text string, meta *Frontmatter, baseDir string) (string, string, error) {
	merged := make(map[string]any)
	var sources []string

	for _, sp := range meta.Data {
		sp = strings.TrimSpace(sp)
		if sp == "" {
			continue
		}
		resolved := sp
		if !filepath.IsAbs(resolved) {
			resolved = filepath.Join(baseDir, resolved)
		}
		rawBytes, err := os.ReadFile(resolved)
		if err != nil {
			return "", "", fmt.Errorf("файл данных JSON не найден: %s", resolved)
		}
		dec := json.NewDecoder(strings.NewReader(string(rawBytes)))
		dec.UseNumber()
		var loaded any
		if err := dec.Decode(&loaded); err != nil {
			return "", "", fmt.Errorf("некорректный JSON в '%s': %w", resolved, err)
		}
		if obj, ok := loaded.(map[string]any); ok {
			for k, v := range obj {
				merged[k] = v
			}
		}
		sources = append(sources, filepath.Base(resolved))
	}

	if !strings.Contains(text, "{{") {
		return text, "", nil
	}

	codeSpans := findCodeSpans(text)
	inCode := func(pos int) bool {
		for _, sp := range codeSpans {
			if pos >= sp.start && pos < sp.end {
				return true
			}
		}
		return false
	}

	matches := interpRx.FindAllStringSubmatchIndex(text, -1)
	var active [][]int
	for _, m := range matches {
		if !inCode(m[0]) {
			active = append(active, m)
		}
	}
	if len(active) == 0 {
		return text, "", nil
	}
	if len(meta.Data) == 0 {
		return "", "", fmt.Errorf("найдена подстановка '%s', но в YAML frontmatter не указан ключ 'data:'", text[active[0][0]:active[0][1]])
	}

	var mathSpans []byteSpan
	for _, loc := range mathSpanRx.FindAllStringIndex(text, -1) {
		mathSpans = append(mathSpans, byteSpan{loc[0], loc[1]})
	}
	inMath := func(pos int) bool {
		for _, sp := range mathSpans {
			if pos >= sp.start && pos < sp.end {
				return true
			}
		}
		return false
	}

	var out strings.Builder
	out.Grow(len(text))
	last := 0
	count := 0
	for _, m := range active {
		out.WriteString(text[last:m[0]])
		key := text[m[2]:m[3]]
		spec := ""
		if m[4] >= 0 && m[5] >= 0 {
			spec = text[m[4]:m[5]]
		}
		val, ok := resolveJSONKey(merged, key)
		if !ok {
			return "", "", fmt.Errorf("ключ '{{%s}}' не найден в JSON данных (%s)", key, strings.Join(sources, ", "))
		}
		count++
		out.WriteString(formatInterpValue(val, spec, inMath(m[0])))
		last = m[1]
	}
	out.WriteString(text[last:])

	trace := ""
	if count > 0 {
		trace = fmt.Sprintf("TRACEABILITY: interpolated %d value(s) from %s", count, strings.Join(sources, ", "))
	}
	return out.String(), trace, nil
}
