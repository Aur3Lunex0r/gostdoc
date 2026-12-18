package gostdoc

import (
	"encoding/binary"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"unicode"
)

type BlockKind int

const (
	BlockToc BlockKind = iota
	BlockPageBreak
	BlockFootnoteDef
	BlockHeading
	BlockPara
	BlockWhere
	BlockList
	BlockCallout
	BlockQuote
	BlockCode
	BlockEquation
	BlockImage
	BlockTable
	BlockLandscape
	BlockAppendix
	BlockBib
)

type TaskState int

const (
	TaskNone TaskState = iota
	TaskUnchecked
	TaskChecked
)

type ListItem struct {
	Marker string
	Text   string
	Level  int
	Task   TaskState
}

type Block struct {
	Kind BlockKind

	// Common metadata
	ID    string
	Num   string
	Label string

	// FootnoteDef / Para / Code
	Text string

	// Heading / Callout / Appendix
	Level int
	Title string

	// Para
	IsWhere bool

	// Where / Bib
	Lines  []string
	Labels []string

	// List
	Items []ListItem

	// Callout
	CalloutType string

	// Code / Image / Table
	Lang        string
	Caption     string
	HasCaption  bool
	Target      string
	Width       string
	Explication string

	// Equation
	Expr string

	// Table
	Header string
	Sep    string
	Rows   []string

	// Appendix
	Letter string
	Status string

	// Recursive children (Landscape, Appendix, Callout, Quote)
	Blocks []Block
}

type ColAlign int

const (
	AlignLeft ColAlign = iota
	AlignCenter
	AlignRight
)

var (
	fnDefRx      = regexp.MustCompile(`^\[\^([A-Za-z0-9_-]+)\]:\s*(.*)$`)
	fenceOpenRx  = regexp.MustCompile("^(`{3,}|~{3,})([A-Za-z0-9_+-]*)(?:\\s*\\{([^}]*)\\})?\\s*$")
	divOpenRx    = regexp.MustCompile(`^:::([A-Za-z0-9_-]+)(.*)$`)
	appIDEndRx   = regexp.MustCompile(`\s*\{#app:([A-Za-z0-9_:-]+)\}\s*$`)
	appArgRx     = regexp.MustCompile(`^([А-ЯЁа-яёA-Za-z0-9]+)(?:\s+\(([^)]+)\))?(?:\s+(.*))?$`)
	eqSingleRx   = regexp.MustCompile(`^\$\$(.+?)\$\$\s*(?:\{#eq:([A-Za-z0-9_:-]+)\})?\s*$`)
	eqMultiEndRx = regexp.MustCompile(`^(.*?)\$\$\s*(?:\{#eq:([A-Za-z0-9_:-]+)\})?\s*$`)
	headingRx    = regexp.MustCompile(`^(#{1,6})\s+(.+?)(?:\s*\{#([A-Za-z0-9_:-]+)\})?\s*$`)
	wikiImgRx    = regexp.MustCompile(`^!\[\[([^\]]+)\]\](?:\s*\{([^}]*)\})?\s*$`)
	mdImgRx      = regexp.MustCompile(`^!\[([^\]]*)\]\(((?:[^()\n]|\([^()\n]*\))+)\)(?:\s*\{([^}]*)\})?\s*$`)
	widthOnlyRx  = regexp.MustCompile(`(?i)^\d+(?:\.\d+)?(?:cm|mm|px|pt|in)?(?:\s*[x×]\s*\d+(?:\.\d+)?(?:cm|mm|px|pt|in)?)?$`)
	figIDAttrRx  = regexp.MustCompile(`#fig:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	figIDEndRx   = regexp.MustCompile(`\s*\{#fig:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)\}\s*$`)
	widthAttrRx  = regexp.MustCompile(`width\s*=\s*([^\s}]+)`)
	explAttrRx   = regexp.MustCompile(`(?:explication|legend)\s*=\s*"([^"]+)"`)
	tcapPlainRx  = regexp.MustCompile(`^(?:Таблица\s+[А-ЯЁA-Z0-9.]+\s*(?:—|–|--|-)\s*)(.+?)(?:\s*\{#tbl:([A-Za-z0-9_:-]+)\})?\s*$`)
	tcapColonRx  = regexp.MustCompile(`^:\s+(.+?)(?:\s*\{#tbl:([A-Za-z0-9_:-]+)\})?\s*$`)
	lcapPlainRx  = regexp.MustCompile(`^(?:Листинг\s+[А-ЯЁA-Z0-9.]+\s*(?:—|–|--|-)\s*)(.+?)(?:\s*\{#lst:([A-Za-z0-9_:-]+)\})?\s*$`)
	lcapColonRx  = regexp.MustCompile(`^:\s+(.+?)\s*\{#lst:([A-Za-z0-9_:-]+)\}\s*$`)
	lstIDAttrRx  = regexp.MustCompile(`#lst:([A-Za-z0-9_-]+(?::[A-Za-z0-9_-]+)*)`)
	lstCapAttrRx = regexp.MustCompile(`caption\s*=\s*"([^"]+)"`)
	tblSepLineRx = regexp.MustCompile(`^\|?[\s:|\-]+\|[\s:|\-]*$`)
	listItemRx   = regexp.MustCompile(`(?i)^(?:([-*+–])\s+|(\d+[.)]|[а-яёa-z]\))\s+)(.+)$`)
	taskPrefixRx = regexp.MustCompile(`^\[([ xX])\]\s+(.*)$`)
	noteParaRx   = regexp.MustCompile(`(?i)^Примечание\s*(?::|—|–|--|-)\s*(.+)$`)
	calloutHdrRx = regexp.MustCompile(`^\[!([A-Za-z0-9_-]+)\][+-]?(?:\s+(.*))?$`)
	hrRuleRx     = regexp.MustCompile(`^(?:[-*_]\s*){3,}$`)
	widthDimRx   = regexp.MustCompile(`(?i)^([\d.]+)\s*(cm|mm|px|pt|in)?$`)
)

func parseCodeAttrs(attrs string) (string, string) {
	var id, capStr string
	if m := lstIDAttrRx.FindStringSubmatch(attrs); m != nil {
		id = m[1]
	}
	if m := lstCapAttrRx.FindStringSubmatch(attrs); m != nil {
		capStr = strings.TrimRight(strings.TrimSpace(m[1]), ".")
	}
	return id, capStr
}

func splitCodeDivArg(arg string) (string, string, string) {
	trimmed := strings.TrimSpace(arg)
	open := strings.IndexByte(trimmed, '{')
	closeIdx := strings.LastIndexByte(trimmed, '}')
	if open >= 0 && closeIdx > open {
		lang := strings.TrimSpace(trimmed[:open])
		id, capStr := parseCodeAttrs(trimmed[open+1 : closeIdx])
		return lang, id, capStr
	}
	return trimmed, "", ""
}

func isTableSepLine(s string) bool {
	return strings.ContainsRune(s, '-') && tblSepLineRx.MatchString(s)
}

func expandTabs(line string, tabSize int) string {
	if !strings.ContainsRune(line, '\t') {
		return line
	}
	var out strings.Builder
	out.Grow(len(line) + 8)
	col := 0
	for _, ch := range line {
		if ch == '\t' {
			spaces := tabSize - (col % tabSize)
			for k := 0; k < spaces; k++ {
				out.WriteByte(' ')
			}
			col += spaces
		} else {
			out.WriteRune(ch)
			col++
		}
	}
	return out.String()
}

func trimMDLine(line string) string {
	s := strings.TrimSpace(line)
	s = strings.Trim(s, "\uFEFF\u200B\u2060")
	return strings.TrimSpace(s)
}

func isHorizontalRule(st string) bool {
	if len(st) < 3 || !hrRuleRx.MatchString(st) {
		return false
	}
	var ch rune
	count := 0
	for _, r := range st {
		if r == ' ' || r == '\t' {
			continue
		}
		if ch == 0 {
			ch = r
		} else if r != ch {
			return false
		}
		count++
	}
	return count >= 3
}

func stripQuotePrefix(line string) (string, bool) {
	trimmedLeft := strings.TrimLeft(line, " \t")
	if !strings.HasPrefix(trimmedLeft, ">") {
		return "", false
	}
	rest := trimmedLeft[1:]
	if strings.HasPrefix(rest, " ") {
		rest = rest[1:]
	}
	return rest, true
}

// ParseBlocks parses Obsidian / GOST-MD body text into structured AST blocks.
func ParseBlocks(body string) []Block {
	rawLines := strings.Split(strings.ReplaceAll(body, "\r\n", "\n"), "\n")
	n := len(rawLines)
	var blocks []Block

	for i := 0; i < n; {
		ln := rawLines[i]
		st := trimMDLine(ln)

		if st == "" {
			i++
			continue
		}

		// Footnote definition: [^id]: text (supports indented multi-line continuation)
		if m := fnDefRx.FindStringSubmatch(st); m != nil {
			fnID := m[1]
			var parts []string
			if first := strings.TrimSpace(m[2]); first != "" {
				parts = append(parts, first)
			}
			i++
			for i < n {
				nxt := rawLines[i]
				if strings.HasPrefix(nxt, "  ") || strings.HasPrefix(nxt, "\t") {
					t := trimMDLine(nxt)
					if t != "" {
						parts = append(parts, t)
					}
					i++
					continue
				}
				break
			}
			blocks = append(blocks, Block{
				Kind: BlockFootnoteDef,
				ID:   fnID,
				Text: strings.Join(parts, " "),
			})
			continue
		}

		// Explicit TOC directive
		if st == "[[TOC]]" || st == "<!-- TOC -->" || st == "<!--TOC-->" {
			blocks = append(blocks, Block{Kind: BlockToc})
			i++
			continue
		}

		// Explicit pagebreak directive
		if st == "[[PAGEBREAK]]" || st == "<!-- PAGEBREAK -->" || st == "<!--PAGEBREAK-->" {
			blocks = append(blocks, Block{Kind: BlockPageBreak})
			i++
			continue
		}

		// Standalone horizontal rules (---, ***, ___) are cleanly omitted in GOST layout
		if isHorizontalRule(st) {
			i++
			continue
		}

		// Obsidian callouts (> [!type] Title) and standard blockquotes (> ...)
		if firstInner, ok := stripQuotePrefix(ln); ok {
			var qLines []string
			qLines = append(qLines, firstInner)
			i++
			for i < n {
				if inner, ok2 := stripQuotePrefix(rawLines[i]); ok2 {
					qLines = append(qLines, inner)
					i++
				} else {
					break
				}
			}
			firstTrim := strings.TrimSpace(qLines[0])
			if cm := calloutHdrRx.FindStringSubmatch(firstTrim); cm != nil {
				cType := strings.ToLower(cm[1])
				cTitle := strings.TrimSpace(cm[2])
				if cTitle == "" {
					cTitle = CalloutDefaultLabel(cType)
				}
				innerText := strings.Join(qLines[1:], "\n")
				blocks = append(blocks, Block{
					Kind:        BlockCallout,
					CalloutType: cType,
					Title:       cTitle,
					Blocks:      ParseBlocks(innerText),
				})
			} else {
				innerText := strings.Join(qLines, "\n")
				blocks = append(blocks, Block{
					Kind:   BlockQuote,
					Blocks: ParseBlocks(innerText),
				})
			}
			continue
		}

		// Optional listing caption directly before code block
		pendingLstCaption := ""
		pendingLstHasCap := false
		pendingLstID := ""
		var lc []string
		if m := lcapPlainRx.FindStringSubmatch(st); m != nil {
			lc = m
		} else if m := lcapColonRx.FindStringSubmatch(st); m != nil {
			lc = m
		}
		if lc != nil {
			j := i + 1
			for j < n && trimMDLine(rawLines[j]) == "" {
				j++
			}
			if j < n {
				nextSt := trimMDLine(rawLines[j])
				isNextCode := fenceOpenRx.MatchString(nextSt)
				if !isNextCode {
					if dm := divOpenRx.FindStringSubmatch(nextSt); dm != nil && strings.EqualFold(dm[1], "code") {
						isNextCode = true
					}
				}
				if isNextCode {
					pendingLstCaption = strings.TrimRight(strings.TrimSpace(lc[1]), ".")
					pendingLstHasCap = true
					pendingLstID = lc[2]
					i = j
					st = trimMDLine(rawLines[i])
				}
			}
		}

		// Fenced code blocks ```lang or ~~~lang
		if m := fenceOpenRx.FindStringSubmatch(st); m != nil {
			fenceStr := m[1]
			fenceChar := fenceStr[0]
			fenceLen := len(fenceStr)
			lang := m[2]
			attrID, attrCap := "", ""
			if m[3] != "" {
				attrID, attrCap = parseCodeAttrs(m[3])
			}
			i++
			var codeLines []string
			for i < n {
				curSt := strings.TrimSpace(rawLines[i])
				run := countLeadingByte(curSt, fenceChar)
				if run >= fenceLen && strings.TrimSpace(curSt[run:]) == "" {
					i++
					break
				}
				codeLines = append(codeLines, rawLines[i])
				i++
			}
			capStr := pendingLstCaption
			hasCap := pendingLstHasCap
			if !hasCap && attrCap != "" {
				capStr = attrCap
				hasCap = true
			}
			idStr := pendingLstID
			if idStr == "" {
				idStr = attrID
			}
			blocks = append(blocks, Block{
				Kind:       BlockCode,
				Lang:       lang,
				Text:       strings.Join(codeLines, "\n"),
				Caption:    capStr,
				HasCaption: hasCap,
				ID:         idStr,
			})
			continue
		}

		// Containers :::kind ... :::
		if m := divOpenRx.FindStringSubmatch(st); m != nil {
			kind := strings.ToLower(m[1])
			arg := strings.TrimSpace(m[2])
			i++
			var innerLines []string
			depth := 1
			for i < n {
				curSt := strings.TrimSpace(rawLines[i])
				if divOpenRx.MatchString(curSt) {
					depth++
				} else if curSt == ":::" {
					depth--
					if depth == 0 {
						i++
						break
					}
				}
				innerLines = append(innerLines, rawLines[i])
				i++
			}
			innerText := strings.Join(innerLines, "\n")
			switch kind {
			case "code":
				codeLang, attrID, attrCap := splitCodeDivArg(arg)
				capStr := pendingLstCaption
				hasCap := pendingLstHasCap
				if !hasCap && attrCap != "" {
					capStr = attrCap
					hasCap = true
				}
				idStr := pendingLstID
				if idStr == "" {
					idStr = attrID
				}
				codeBody := innerText

				// Support wrapped syntax inside :::code: optional `: Caption {#lst:...}` / `Листинг N – ...`
				// followed by a fenced ```lang ... ``` block.
				scanIdx := 0
				for scanIdx < len(innerLines) && trimMDLine(innerLines[scanIdx]) == "" {
					scanIdx++
				}
				innerCap, innerHasCap, innerID := "", false, ""
				if scanIdx < len(innerLines) {
					firstSt := trimMDLine(innerLines[scanIdx])
					var ilc []string
					if lm := lcapPlainRx.FindStringSubmatch(firstSt); lm != nil {
						ilc = lm
					} else if lm := lcapColonRx.FindStringSubmatch(firstSt); lm != nil {
						ilc = lm
					}
					if ilc != nil {
						innerCap = strings.TrimRight(strings.TrimSpace(ilc[1]), ".")
						innerHasCap = true
						innerID = ilc[2]
						scanIdx++
						for scanIdx < len(innerLines) && trimMDLine(innerLines[scanIdx]) == "" {
							scanIdx++
						}
					}
				}
				if scanIdx < len(innerLines) {
					if fm := fenceOpenRx.FindStringSubmatch(trimMDLine(innerLines[scanIdx])); fm != nil {
						fChar := fm[1][0]
						fLen := len(fm[1])
						if codeLang == "" {
							codeLang = fm[2]
						}
						if fm[3] != "" {
							fID, fCap := parseCodeAttrs(fm[3])
							if innerID == "" {
								innerID = fID
							}
							if !innerHasCap && fCap != "" {
								innerCap = fCap
								innerHasCap = true
							}
						}
						var unwrapped []string
						for k := scanIdx + 1; k < len(innerLines); k++ {
							curSt := strings.TrimSpace(innerLines[k])
							run := countLeadingByte(curSt, fChar)
							if run >= fLen && strings.TrimSpace(curSt[run:]) == "" {
								break
							}
							unwrapped = append(unwrapped, innerLines[k])
						}
						codeBody = strings.Join(unwrapped, "\n")
						if !hasCap && innerHasCap {
							capStr = innerCap
							hasCap = true
						}
						if idStr == "" && innerID != "" {
							idStr = innerID
						}
					}
				}

				blocks = append(blocks, Block{
					Kind:       BlockCode,
					Lang:       codeLang,
					Text:       codeBody,
					Caption:    capStr,
					HasCaption: hasCap,
					ID:         idStr,
				})
			case "where":
				var wl []string
				for _, x := range innerLines {
					if tx := strings.TrimSpace(x); tx != "" {
						wl = append(wl, tx)
					}
				}
				blocks = append(blocks, Block{Kind: BlockWhere, Lines: wl})
			case "landscape":
				blocks = append(blocks, Block{Kind: BlockLandscape, Blocks: ParseBlocks(innerText)})
			case "appendix":
				cleanArg := arg
				appID := ""
				if loc := appIDEndRx.FindStringSubmatchIndex(arg); loc != nil {
					cleanArg = strings.TrimSpace(arg[:loc[0]])
					appID = arg[loc[2]:loc[3]]
				}
				letter, status, title := "А", "", cleanArg
				if am := appArgRx.FindStringSubmatch(cleanArg); am != nil {
					letter = strings.ToUpper(am[1])
					status = strings.TrimSpace(am[2])
					title = strings.TrimSpace(am[3])
				}
				blocks = append(blocks, Block{
					Kind:   BlockAppendix,
					Letter: letter,
					Status: status,
					Title:  title,
					ID:     appID,
					Blocks: ParseBlocks(innerText),
				})
			case "bib":
				var bl []string
				for _, x := range innerLines {
					if tx := strings.TrimSpace(x); tx != "" {
						bl = append(bl, tx)
					}
				}
				blocks = append(blocks, Block{Kind: BlockBib, Lines: bl})
			default:
				blocks = append(blocks, ParseBlocks(innerText)...)
			}
			continue
		}

		// Display equations: $$ ... $$ {#eq:id}
		if strings.HasPrefix(st, "$$") {
			var expr, eqID string
			if sm := eqSingleRx.FindStringSubmatch(st); sm != nil && !strings.Contains(sm[1], "$$") {
				expr = strings.TrimSpace(sm[1])
				eqID = sm[2]
				i++
			} else {
				var eqLines []string
				if tail := strings.TrimSpace(st[2:]); tail != "" {
					eqLines = append(eqLines, tail)
				}
				i++
				for i < n {
					curSt := strings.TrimSpace(rawLines[i])
					if em := eqMultiEndRx.FindStringSubmatch(curSt); em != nil {
						if before := strings.TrimSpace(em[1]); before != "" {
							eqLines = append(eqLines, before)
						}
						eqID = em[2]
						i++
						break
					}
					if curSt != "" {
						eqLines = append(eqLines, rawLines[i])
					}
					i++
				}
				expr = strings.TrimSpace(strings.Join(eqLines, "\n"))
			}
			blocks = append(blocks, Block{
				Kind: BlockEquation,
				Expr: expr,
				ID:   eqID,
			})
			continue
		}

		// Headings # .. ######
		if m := headingRx.FindStringSubmatch(st); m != nil {
			level := len(m[1])
			title := strings.TrimRight(strings.TrimSpace(m[2]), ".")
			idStr := m[3]
			idStr = strings.TrimPrefix(idStr, "sec:")
			blocks = append(blocks, Block{
				Kind:  BlockHeading,
				Level: level,
				Title: title,
				ID:    idStr,
			})
			i++
			continue
		}

		// Obsidian wiki-image: ![[path|caption|width]]{#fig:id}
		if m := wikiImgRx.FindStringSubmatch(st); m != nil {
			rawParts := strings.Split(m[1], "|")
			parts := make([]string, len(rawParts))
			for idx, p := range rawParts {
				parts[idx] = strings.TrimSpace(p)
			}
			target := DecodeLocalImageTarget(parts[0])
			caption := ""
			width := ""
			if len(parts) == 2 {
				if widthOnlyRx.MatchString(parts[1]) {
					width = parts[1]
				} else {
					caption = parts[1]
				}
			} else if len(parts) >= 3 {
				caption = parts[1]
				width = parts[2]
			}

			figID := ""
			explication := ""
			if attrs := m[2]; attrs != "" {
				if fm := figIDAttrRx.FindStringSubmatch(attrs); fm != nil {
					figID = fm[1]
				}
				if em := explAttrRx.FindStringSubmatch(attrs); em != nil {
					explication = strings.TrimSpace(em[1])
				}
				if width == "" {
					if wm := widthAttrRx.FindStringSubmatch(attrs); wm != nil {
						width = wm[1]
					}
				}
			}
			if figID == "" && caption != "" {
				if loc := figIDEndRx.FindStringSubmatchIndex(caption); loc != nil {
					figID = caption[loc[2]:loc[3]]
					caption = strings.TrimSpace(caption[:loc[0]])
				}
			}
			blocks = append(blocks, Block{
				Kind:        BlockImage,
				Target:      target,
				Caption:     strings.TrimRight(caption, "."),
				Width:       width,
				Explication: explication,
				ID:          figID,
			})
			i++
			continue
		}

		// Standard Markdown image: ![caption|width](path){#fig:id width=14cm explication="..."}
		if m := mdImgRx.FindStringSubmatch(st); m != nil {
			rawCap := strings.TrimSpace(m[1])
			target := DecodeLocalImageTarget(m[2])
			attrs := m[3]
			width := ""
			caption := rawCap
			// Obsidian also allows ![alt|500](img.png) or ![alt|500x300](img.png)
			if pipeIdx := strings.LastIndexByte(rawCap, '|'); pipeIdx >= 0 {
				candW := strings.TrimSpace(rawCap[pipeIdx+1:])
				if widthOnlyRx.MatchString(candW) {
					width = candW
					caption = strings.TrimSpace(rawCap[:pipeIdx])
				}
			}
			figID := ""
			explication := ""
			if attrs != "" {
				if fm := figIDAttrRx.FindStringSubmatch(attrs); fm != nil {
					figID = fm[1]
				}
				if wm := widthAttrRx.FindStringSubmatch(attrs); wm != nil {
					width = wm[1]
				}
				if em := explAttrRx.FindStringSubmatch(attrs); em != nil {
					explication = strings.TrimSpace(em[1])
				}
			}
			blocks = append(blocks, Block{
				Kind:        BlockImage,
				Target:      target,
				Caption:     strings.TrimRight(caption, "."),
				Width:       width,
				Explication: explication,
				ID:          figID,
			})
			i++
			continue
		}

		// Optional table caption directly before table
		pendingTblCap := ""
		pendingTblHasCap := false
		pendingTblID := ""
		var tc []string
		if m := tcapPlainRx.FindStringSubmatch(st); m != nil {
			tc = m
		} else if m := tcapColonRx.FindStringSubmatch(st); m != nil {
			tc = m
		}
		if tc != nil {
			j := i + 1
			for j < n && strings.TrimSpace(rawLines[j]) == "" {
				j++
			}
			if j+1 < n && strings.ContainsRune(rawLines[j], '|') && isTableSepLine(strings.TrimSpace(rawLines[j+1])) {
				pendingTblCap = strings.TrimRight(strings.TrimSpace(tc[1]), ".")
				pendingTblHasCap = true
				pendingTblID = tc[2]
				i = j
				st = strings.TrimSpace(rawLines[i])
			}
		}

		// Markdown table
		if strings.ContainsRune(st, '|') && i+1 < n && isTableSepLine(strings.TrimSpace(rawLines[i+1])) {
			header := st
			sep := strings.TrimSpace(rawLines[i+1])
			i += 2
			var rows []string
			for i < n {
				rowSt := strings.TrimSpace(rawLines[i])
				isOther := strings.HasPrefix(rowSt, "#") ||
					strings.HasPrefix(rowSt, "$$") ||
					strings.HasPrefix(rowSt, "```") ||
					strings.HasPrefix(rowSt, "~~~") ||
					strings.HasPrefix(rowSt, ":::") ||
					strings.HasPrefix(rowSt, "![") ||
					strings.HasPrefix(rowSt, ">")
				if strings.ContainsRune(rowSt, '|') && !isOther {
					rows = append(rows, rowSt)
					i++
				} else {
					break
				}
			}
			// Optional caption right after table (`: Caption {#tbl:id}`)
			if !pendingTblHasCap {
				k := i
				for k < n && trimMDLine(rawLines[k]) == "" {
					k++
				}
				if k < n {
					nxt := trimMDLine(rawLines[k])
					if post := tcapColonRx.FindStringSubmatch(nxt); post != nil {
						pendingTblCap = strings.TrimRight(strings.TrimSpace(post[1]), ".")
						pendingTblHasCap = true
						pendingTblID = post[2]
						i = k + 1
					}
				}
			}
			blocks = append(blocks, Block{
				Kind:       BlockTable,
				Header:     header,
				Sep:        sep,
				Rows:       rows,
				Caption:    pendingTblCap,
				HasCaption: pendingTblHasCap,
				ID:         pendingTblID,
			})
			continue
		}

		// Lists (-, *, +, –, 1., 1), а)) with task checkboxes and indentation nesting
		if listItemRx.MatchString(st) {
			var items []ListItem
			for i < n {
				expanded := expandTabs(rawLines[i], 4)
				cst := strings.TrimSpace(expanded)
				m := listItemRx.FindStringSubmatch(cst)
				if m == nil {
					break
				}
				leadSpaces := len(expanded) - len(strings.TrimLeft(expanded, " "))
				level := leadSpaces / 2
				if level > 3 {
					level = 3
				}
				itemText := strings.TrimSpace(m[3])
				task := TaskNone
				var marker string
				if m[1] != "" {
					marker = "–"
					if tm := taskPrefixRx.FindStringSubmatch(itemText); tm != nil {
						if tm[1] == " " {
							task = TaskUnchecked
						} else {
							task = TaskChecked
						}
						itemText = strings.TrimSpace(tm[2])
					}
				} else {
					rawM := m[2]
					if strings.HasSuffix(rawM, ".") {
						// GOST 7.32-2017 p. 6.4.6: numeric list markers use ')' instead of '.'
						marker = strings.TrimSuffix(rawM, ".") + ")"
					} else {
						marker = rawM
					}
				}
				items = append(items, ListItem{
					Marker: marker,
					Text:   itemText,
					Level:  level,
					Task:   task,
				})
				i++
			}
			blocks = append(blocks, Block{Kind: BlockList, Items: items})
			continue
		}

		// Normalize single GOST note: "Примечание: текст" / "Примечание - текст" -> "Примечание – Текст"
		paraText := st
		if nm := noteParaRx.FindStringSubmatch(st); nm != nil {
			bodyText := strings.TrimSpace(nm[1])
			paraText = "Примечание – " + CapFirst(bodyText)
		}

		prevIsWhereCont := false
		if len(blocks) > 0 {
			lastBlk := blocks[len(blocks)-1]
			if lastBlk.Kind == BlockPara && lastBlk.IsWhere && strings.HasSuffix(strings.TrimSpace(lastBlk.Text), ";") {
				prevIsWhereCont = true
			}
		}
		isWhere := strings.HasPrefix(paraText, "где ") || strings.HasPrefix(paraText, "где\u00A0") || prevIsWhereCont
		blocks = append(blocks, Block{
			Kind:    BlockPara,
			Text:    paraText,
			IsWhere: isWhere,
		})
		i++
	}

	return blocks
}

// SplitMDRow splits a Markdown table row by `|`, ignoring pipes inside `$...$`, `` `...` ``, and escaped `\|`.
func SplitMDRow(rowLine string) []string {
	s := strings.TrimSpace(rowLine)
	s = strings.TrimPrefix(s, "|")
	if strings.HasSuffix(s, "|") && !strings.HasSuffix(s, `\|`) {
		s = s[:len(s)-1]
	}

	chars := []rune(s)
	n := len(chars)
	var cells []string
	var buf strings.Builder
	inCode := false
	inMath := false

	for i := 0; i < n; {
		ch := chars[i]
		if ch == '\\' && i+1 < n && chars[i+1] == '|' {
			buf.WriteRune('|')
			i += 2
			continue
		}
		if ch == '`' && !inMath {
			inCode = !inCode
			buf.WriteRune(ch)
			i++
			continue
		}
		if ch == '$' && !inCode {
			inMath = !inMath
			buf.WriteRune(ch)
			i++
			continue
		}
		if ch == '|' && !inCode && !inMath {
			cells = append(cells, strings.TrimSpace(buf.String()))
			buf.Reset()
			i++
			continue
		}
		buf.WriteRune(ch)
		i++
	}
	cells = append(cells, strings.TrimSpace(buf.String()))
	return cells
}

// ParseAlignments extracts column alignments from a Markdown table separator row.
func ParseAlignments(sepLine string, ncols int) []ColAlign {
	cells := SplitMDRow(sepLine)
	out := make([]ColAlign, 0, ncols)
	for i := 0; i < len(cells) && i < ncols; i++ {
		t := strings.TrimSpace(cells[i])
		if strings.HasPrefix(t, ":") && strings.HasSuffix(t, ":") {
			out = append(out, AlignCenter)
		} else if strings.HasSuffix(t, ":") {
			out = append(out, AlignRight)
		} else {
			out = append(out, AlignLeft)
		}
	}
	for len(out) < ncols {
		out = append(out, AlignLeft)
	}
	return out
}

// Vault file lookup cache for O(1) Obsidian image resolution.
var (
	vaultCacheMu sync.Mutex
	vaultCache   = make(map[string]map[string]string)
)

func isSkippedVaultDir(name string) bool {
	switch name {
	case ".git", ".obsidian", ".trash", "node_modules", "target", "dist", ".venv", "__pycache__":
		return true
	default:
		return false
	}
}

func lookupInVaultCached(root, fname string) (string, bool) {
	vaultCacheMu.Lock()
	defer vaultCacheMu.Unlock()

	idx, ok := vaultCache[root]
	if !ok {
		idx = make(map[string]string)
		_ = filepath.WalkDir(root, func(p string, d fs.DirEntry, err error) error {
			if err != nil {
				return nil
			}
			if d.IsDir() {
				if p != root && isSkippedVaultDir(d.Name()) {
					return filepath.SkipDir
				}
				return nil
			}
			base := d.Name()
			if _, exists := idx[base]; !exists {
				idx[base] = p
			}
			return nil
		})
		vaultCache[root] = idx
	}
	p, found := idx[fname]
	if !found {
		return "", false
	}
	if abs, err := filepath.Abs(p); err == nil {
		return abs, true
	}
	return p, true
}

func isRegularFile(path string) bool {
	info, err := os.Stat(path)
	return err == nil && !info.IsDir()
}

func isDirPath(path string) bool {
	info, err := os.Stat(path)
	return err == nil && info.IsDir()
}

// FindObsidianImage resolves an Obsidian or Markdown image path relative to mdDir,
// common asset directories, parent asset directories, and upward `.obsidian` vault root.
func FindObsidianImage(target, mdDir string) (string, error) {
	tClean := strings.TrimSpace(DecodeLocalImageTarget(target))
	if tClean == "" {
		return "", fmt.Errorf("пустой путь к изображению")
	}
	if filepath.IsAbs(tClean) && isRegularFile(tClean) {
		return tClean, nil
	}

	fname := filepath.Base(tClean)
	searchDirs := []string{
		mdDir,
		filepath.Join(mdDir, "img"),
		filepath.Join(mdDir, "images"),
		filepath.Join(mdDir, "assets"),
		filepath.Join(mdDir, "report_assets"),
		filepath.Join(mdDir, "attachments"),
	}
	parent := filepath.Dir(mdDir)
	if parent != "" && parent != mdDir {
		searchDirs = append(searchDirs,
			filepath.Join(parent, "img"),
			filepath.Join(parent, "images"),
			filepath.Join(parent, "attachments"),
		)
	}

	for _, sd := range searchDirs {
		cand := filepath.Join(sd, tClean)
		if isRegularFile(cand) {
			if abs, err := filepath.Abs(cand); err == nil {
				return abs, nil
			}
			return cand, nil
		}
		if isDirPath(sd) && fname != "" && fname != "." {
			candName := filepath.Join(sd, fname)
			if isRegularFile(candName) {
				if abs, err := filepath.Abs(candName); err == nil {
					return abs, nil
				}
				return candName, nil
			}
		}
	}

	// Walk upward to Obsidian vault root (.obsidian/)
	absDir, err := filepath.Abs(mdDir)
	if err != nil {
		absDir = mdDir
	}
	cur := absDir
	for {
		if isDirPath(filepath.Join(cur, ".obsidian")) {
			if found, ok := lookupInVaultCached(cur, fname); ok {
				return found, nil
			}
			break
		}
		next := filepath.Dir(cur)
		if next == cur {
			break
		}
		cur = next
	}

	return "", fmt.Errorf("изображение '%s' не найдено относительно '%s'", target, mdDir)
}

// GetImageSizeCM reads PNG or JPEG dimensions from the first 64 KiB (assuming 96 DPI -> cm).
func GetImageSizeCM(imgPath string) (float64, float64, bool) {
	f, err := os.Open(imgPath)
	if err != nil {
		return 0, 0, false
	}
	defer f.Close()

	buf := make([]byte, 65536)
	n, err := io.ReadFull(f, buf)
	if err != nil && err != io.EOF && err != io.ErrUnexpectedEOF {
		return 0, 0, false
	}
	data := buf[:n]

	// PNG signature
	if len(data) >= 24 && string(data[:8]) == "\x89PNG\r\n\x1a\n" {
		w := float64(binary.BigEndian.Uint32(data[16:20]))
		h := float64(binary.BigEndian.Uint32(data[20:24]))
		if w > 0 && h > 0 {
			return w * 2.54 / 96.0, h * 2.54 / 96.0, true
		}
	}

	// JPEG signature
	if len(data) >= 4 && data[0] == 0xFF && data[1] == 0xD8 {
		i := 2
		for i+1 < len(data) {
			if data[i] != 0xFF {
				break
			}
			for i < len(data) && data[i] == 0xFF {
				i++
			}
			if i >= len(data) {
				break
			}
			marker := data[i]
			i++
			if marker == 0x01 || (marker >= 0xD0 && marker <= 0xD8) {
				continue
			}
			if marker == 0xD9 || marker == 0xDA {
				break
			}
			if i+2 > len(data) {
				break
			}
			segLen := int(binary.BigEndian.Uint16(data[i : i+2]))
			if segLen < 2 || i+segLen > len(data) {
				break
			}
			if (marker == 0xC0 || marker == 0xC1 || marker == 0xC2) && i+7 <= len(data) {
				h := float64(binary.BigEndian.Uint16(data[i+3 : i+5]))
				w := float64(binary.BigEndian.Uint16(data[i+5 : i+7]))
				if w > 0 && h > 0 {
					return w * 2.54 / 96.0, h * 2.54 / 96.0, true
				}
			}
			i += segLen
		}
	}

	return 0, 0, false
}

func parseSingleDimCM(s string) (float64, bool) {
	s = strings.TrimSpace(s)
	if s == "" {
		return 0, false
	}
	m := widthDimRx.FindStringSubmatch(s)
	if m == nil {
		return 0, false
	}
	val, err := strconv.ParseFloat(m[1], 64)
	if err != nil || val <= 0 {
		return 0, false
	}
	switch strings.ToLower(m[2]) {
	case "cm":
		return val, true
	case "mm":
		return val / 10.0, true
	case "pt":
		return val * 2.54 / 72.0, true
	case "in":
		return val * 2.54, true
	case "px", "":
		return val * 2.54 / 96.0, true
	default:
		return 0, false
	}
}

// ParseWidthHeightCM parses Obsidian image size specs: "500", "14cm", "140mm", "500x300", "12cmx8cm".
func ParseWidthHeightCM(spec string) (wCM float64, hasW bool, hCM float64, hasH bool) {
	s := strings.TrimSpace(spec)
	if s == "" {
		return 0, false, 0, false
	}
	// Check for WxH syntax
	sepIdx := strings.IndexAny(s, "xX×")
	if sepIdx > 0 && sepIdx < len(s)-1 {
		left := s[:sepIdx]
		right := s[sepIdx+1:]
		if strings.HasPrefix(right, "×") {
			right = strings.TrimPrefix(right, "×")
		}
		if w, okW := parseSingleDimCM(left); okW {
			if h, okH := parseSingleDimCM(right); okH {
				return w, true, h, true
			}
		}
	}
	if w, okW := parseSingleDimCM(s); okW {
		return w, true, 0, false
	}
	return 0, false, 0, false
}

// CapFirst capitalizes the first Unicode letter of s.
func CapFirst(s string) string {
	for i, r := range s {
		return string(unicode.ToUpper(r)) + s[i+len(string(r)):]
	}
	return ""
}
