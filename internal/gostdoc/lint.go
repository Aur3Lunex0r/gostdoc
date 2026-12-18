package gostdoc

import (
	"fmt"
	"regexp"
	"strings"
	"unicode"
)

var (
	forbiddenAppLetters = map[rune]bool{
		'Ё': true, 'З': true, 'Й': true, 'О': true, 'Ч': true,
		'Ъ': true, 'Ы': true, 'Ь': true, 'I': true, 'O': true,
	}
	forbiddenListLetters = map[rune]bool{
		'ё': true, 'з': true, 'й': true, 'о': true,
		'ч': true, 'ъ': true, 'ы': true, 'ь': true,
	}

	lintRefExplicitRx  = regexp.MustCompile(`@(eq|fig|tbl|sec|app|lst):([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	lintBibRefRx       = regexp.MustCompile(`\[(@[^\]]+)\]`)
	lintBibKeyRx       = regexp.MustCompile(`@([A-Za-z0-9_:-]+)`)
	lintFnRefRx        = regexp.MustCompile(`\[\^([A-Za-z0-9_-]+)\]`)
	lintFnDefPrefixRx  = regexp.MustCompile(`^\[\^[A-Za-z0-9_-]+\]:`)
	lintCodeInlineRx   = regexp.MustCompile("``[^\\n]+?``|`[^`\\n]+`")
	lintMathInlineRx   = regexp.MustCompile(`\$[^$\n]+\$`)
	lintDivOpenRx      = regexp.MustCompile(`^:::[A-Za-z0-9_-]+`)
	lintSingleEqRx     = regexp.MustCompile(`^\$\$(.+?)\$\$\s*(?:\{#eq:[^}]+\})?\s*$`)
	lintMultiEqEndRx   = regexp.MustCompile(`^.*?\$\$\s*(?:\{#eq:[A-Za-z0-9_:-]+\})?\s*$`)
	lintDoubleEqParRx  = regexp.MustCompile(`\(\((?:[А-ЯЁA-Z]\.)?\d+(?:\.\d+)?\)\)`)
	lintPlaceholderRx  = regexp.MustCompile(`(?i)\[(?:Место для вставки[^\]]*|ВСТАВКА\s+[^\]]*|ЗАДАСТ ПОЛЬЗОВАТЕЛЬ[^\]]*|ПРОБЕЛ В ИСТОЧНИКАХ[^\]]*|Вид работы|Номер работы|НАИМЕНОВАНИЕ ТЕМЫ[^\]]*|значения фиксируются[^\]]*|со стенда выписываются[^\]]*)\]`)
	lintWhereColonRx   = regexp.MustCompile(`^(?:[Гг]де)\s*:`)
	lintWhereCapRx     = regexp.MustCompile("^Где[\\s\u00A0]")
)

// LintParsed runs structural / build-integrity checks on an already-parsed document
// (zero duplicate file reads or re-parsing).
func LintParsed(meta *Frontmatter, cleanedBody string, fmOffset int, blocks []Block, refs *RefRegistry, baseDir string) []string {
	var warnings []string

	// 1. Unclosed fences, math blocks, and ::: containers
	checkDelimiters(cleanedBody, fmOffset, &warnings)

	// 2. Duplicate explicit anchor IDs
	reportedDups := make(map[string]bool)
	for _, dup := range refs.Duplicates {
		if !reportedDups[dup] {
			reportedDups[dup] = true
			warnings = append(warnings, fmt.Sprintf("[DUP] Дублирующийся якорь '%s'.", dup))
		}
	}

	// 3. Frontmatter placeholders, image paths, GOST structural rules, cross-reference targets
	reported := make(map[string]bool)
	for _, field := range []string{
		meta.Work, meta.Title, meta.DisciplineText(), meta.School,
		meta.Department, meta.Teacher, meta.City,
	} {
		if field != "" {
			checkPlaceholders(field, &warnings, reported)
		}
	}
	for _, st := range meta.StudentsList() {
		checkPlaceholders(st, &warnings, reported)
	}
	for _, gr := range meta.GroupsList(0) {
		checkPlaceholders(gr, &warnings, reported)
	}

	checkLintBlocks(blocks, refs, baseDir, &warnings, reported)
	return warnings
}

func checkDelimiters(body string, fmOffset int, warnings *[]string) {
	var fenceChar byte
	fenceLen := 0
	fenceLine := 0
	divCodeStart := 0
	inMathBlk := 0
	type divEntry struct {
		tag  string
		line int
	}
	var divStack []divEntry

	for idx0, line := range strings.Split(body, "\n") {
		lineNo := fmOffset + idx0 + 1
		st := strings.TrimSpace(line)

		if fenceLen > 0 {
			run := countLeadingByte(st, fenceChar)
			if run >= fenceLen && strings.TrimSpace(st[run:]) == "" {
				fenceLen = 0
			}
			continue
		}
		if divCodeStart > 0 {
			if st == ":::" {
				divCodeStart = 0
			}
			continue
		}

		if strings.HasPrefix(st, "```") {
			fenceChar = '`'
			fenceLen = countLeadingByte(st, '`')
			fenceLine = lineNo
			continue
		}
		if strings.HasPrefix(st, "~~~") {
			fenceChar = '~'
			fenceLen = countLeadingByte(st, '~')
			fenceLine = lineNo
			continue
		}
		if strings.HasPrefix(st, ":::code") {
			divCodeStart = lineNo
			continue
		}

		if inMathBlk > 0 {
			if strings.HasPrefix(st, "$$") || lintMultiEqEndRx.MatchString(st) {
				inMathBlk = 0
			}
			continue
		}
		if strings.HasPrefix(st, "$$") {
			m := lintSingleEqRx.FindStringSubmatch(st)
			if m == nil || strings.Contains(m[1], "$$") {
				inMathBlk = lineNo
			}
			continue
		}

		if lintDivOpenRx.MatchString(st) {
			fields := strings.Fields(st)
			tag := ":::"
			if len(fields) > 0 {
				tag = fields[0]
			}
			divStack = append(divStack, divEntry{tag, lineNo})
		} else if st == ":::" {
			if len(divStack) == 0 {
				*warnings = append(*warnings, fmt.Sprintf("[Line %d] Лишнее закрывающее ':::' без открывающего контейнера.", lineNo))
			} else {
				divStack = divStack[:len(divStack)-1]
			}
		}
	}

	if fenceLen > 0 {
		*warnings = append(*warnings, fmt.Sprintf("[Line %d] Незакрытый блок кода '%s'.", fenceLine, strings.Repeat(string(fenceChar), fenceLen)))
	}
	if divCodeStart > 0 {
		*warnings = append(*warnings, fmt.Sprintf("[Line %d] Незакрытый блок кода ':::code'.", divCodeStart))
	}
	if inMathBlk > 0 {
		*warnings = append(*warnings, fmt.Sprintf("[Line %d] Незакрытый блок формулы '$$'.", inMathBlk))
	}
	for _, d := range divStack {
		*warnings = append(*warnings, fmt.Sprintf("[Line %d] Незакрытый контейнер '%s' (отсутствует ':::').", d.line, d.tag))
	}
}

func checkPlaceholders(text string, warnings *[]string, reported map[string]bool) {
	for _, stub := range lintPlaceholderRx.FindAllString(text, -1) {
		key := "ph:" + stub
		if !reported[key] {
			reported[key] = true
			*warnings = append(*warnings, fmt.Sprintf("[PLACEHOLDER] Обнаружена незаполненная заглушка шаблона: '%s'.", stub))
		}
	}
}

func checkInlineRefs(text string, refs *RefRegistry, warnings *[]string, reported map[string]bool) {
	noCode := lintCodeInlineRx.ReplaceAllString(text, " ")
	cleaned := lintMathInlineRx.ReplaceAllString(noCode, " ")
	cleaned = lintFnDefPrefixRx.ReplaceAllString(cleaned, " ")

	checkPlaceholders(cleaned, warnings, reported)

	for _, tok := range lintDoubleEqParRx.FindAllString(cleaned, -1) {
		key := "eqp:" + tok
		if !reported[key] {
			reported[key] = true
			*warnings = append(*warnings, fmt.Sprintf("[EQREF] Двойные скобки в ссылке на формулу '%s' (используйте одиночные скобки, например '(1)').", tok))
		}
	}

	for _, m := range lintRefExplicitRx.FindAllStringSubmatch(cleaned, -1) {
		kind, key := m[1], m[2]
		if _, ok := refs.LookupValue(kind, key); !ok {
			tag := fmt.Sprintf("@%s:%s", kind, key)
			if !reported[tag] {
				reported[tag] = true
				*warnings = append(*warnings, fmt.Sprintf("[REF] Не найден якорь '%s'.", tag))
			}
		}
	}

	for _, m := range lintBibRefRx.FindAllStringSubmatch(cleaned, -1) {
		for _, km := range lintBibKeyRx.FindAllStringSubmatch(m[1], -1) {
			key := km[1]
			if _, ok := refs.Bib[key]; !ok {
				tag := "[@" + key + "]"
				if !reported[tag] {
					reported[tag] = true
					*warnings = append(*warnings, fmt.Sprintf("[BIB] Источник '%s' не найден в блоке ':::bib'.", tag))
				}
			}
		}
	}

	for _, m := range lintFnRefRx.FindAllStringSubmatch(cleaned, -1) {
		fnID := m[1]
		if _, ok := refs.Footnotes[fnID]; !ok {
			tag := "[^" + fnID + "]"
			if !reported[tag] {
				reported[tag] = true
				*warnings = append(*warnings, fmt.Sprintf("[FOOTNOTE] Не найдено определение сноски '%s: ...'.", tag))
			}
		}
	}
}

func checkWhereLine(line string, warnings *[]string, reported map[string]bool) {
	st := strings.TrimSpace(line)
	if lintWhereColonRx.MatchString(st) {
		if !reported["where:colon"] {
			reported["where:colon"] = true
			*warnings = append(*warnings, "[WHERE] По ГОСТ 7.32–2017 (п. 6.8.2) после слова «где» в экспликации формулы двоеточие не ставится.")
		}
	} else if lintWhereCapRx.MatchString(st) {
		if !reported["where:cap"] {
			reported["where:cap"] = true
			*warnings = append(*warnings, "[WHERE] По ГОСТ 7.32–2017 (п. 6.8.2) экспликация формулы начинается со строчного слова «где» без абзацного отступа.")
		}
	}
}

func checkLintBlocks(blocks []Block, refs *RefRegistry, baseDir string, warnings *[]string, reported map[string]bool) {
	prevWasEq := false
	for _, blk := range blocks {
		switch blk.Kind {
		case BlockHeading:
			checkInlineRefs(blk.Title, refs, warnings, reported)
			prevWasEq = false
		case BlockFootnoteDef:
			checkInlineRefs(blk.Text, refs, warnings, reported)
		case BlockEquation:
			prevWasEq = true
		case BlockPara:
			if prevWasEq || lintWhereColonRx.MatchString(strings.TrimSpace(blk.Text)) {
				checkWhereLine(blk.Text, warnings, reported)
			}
			checkInlineRefs(blk.Text, refs, warnings, reported)
			prevWasEq = false
		case BlockWhere:
			if len(blk.Lines) > 0 {
				checkWhereLine(blk.Lines[0], warnings, reported)
			}
			for _, ln := range blk.Lines {
				checkInlineRefs(ln, refs, warnings, reported)
			}
			prevWasEq = false
		case BlockList:
			for _, item := range blk.Items {
				if strings.HasSuffix(item.Marker, ")") {
					stem := strings.TrimSuffix(item.Marker, ")")
					runes := []rune(stem)
					if len(runes) == 1 {
						lower := unicode.ToLower(runes[0])
						if forbiddenListLetters[lower] {
							key := "list:" + string(lower)
							if !reported[key] {
								reported[key] = true
								*warnings = append(*warnings, fmt.Sprintf("[LIST] Запрещённая буква перечисления '%s)' по ГОСТ 7.32–2017 п. 6.4.6 (исключены ё, з, й, о, ч, ъ, ы, ь).", stem))
							}
						}
					}
				}
				checkInlineRefs(item.Text, refs, warnings, reported)
			}
			prevWasEq = false
		case BlockTable:
			if blk.HasCaption {
				checkInlineRefs(blk.Caption, refs, warnings, reported)
			}
			checkInlineRefs(blk.Header, refs, warnings, reported)
			for _, r := range blk.Rows {
				checkInlineRefs(r, refs, warnings, reported)
			}
			prevWasEq = false
		case BlockCode:
			if blk.HasCaption {
				checkInlineRefs(blk.Caption, refs, warnings, reported)
			}
			prevWasEq = false
		case BlockImage:
			if _, err := FindObsidianImage(blk.Target, baseDir); err != nil {
				*warnings = append(*warnings, fmt.Sprintf("[IMAGE] %v", err))
			}
			checkInlineRefs(blk.Caption, refs, warnings, reported)
			if blk.Explication != "" {
				checkInlineRefs(blk.Explication, refs, warnings, reported)
			}
			prevWasEq = false
		case BlockLandscape, BlockCallout, BlockQuote:
			if blk.Kind == BlockCallout && blk.Title != "" {
				checkInlineRefs(blk.Title, refs, warnings, reported)
			}
			checkLintBlocks(blk.Blocks, refs, baseDir, warnings, reported)
			prevWasEq = false
		case BlockAppendix:
			runes := []rune(blk.Letter)
			if len(runes) == 1 && forbiddenAppLetters[unicode.ToUpper(runes[0])] {
				*warnings = append(*warnings, fmt.Sprintf("[APPENDIX] Запрещённая буква приложения '%s' по ГОСТ 7.32–2017 п. 6.17.4 (исключены Ё, З, Й, О, Ч, Ъ, Ы, Ь и латинские I, O).", blk.Letter))
			}
			checkLintBlocks(blk.Blocks, refs, baseDir, warnings, reported)
			prevWasEq = false
		default:
			prevWasEq = false
		}
	}
}
