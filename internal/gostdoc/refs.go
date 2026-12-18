package gostdoc

import (
	"fmt"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
)

var structuralH1Set = map[string]bool{
	"СОДЕРЖАНИЕ":                                                               true,
	"ОГЛАВЛЕНИЕ":                                                               true,
	"РЕФЕРАТ":                                                                  true,
	"АННОТАЦИЯ":                                                                true,
	"ТЕРМИНЫ И ОПРЕДЕЛЕНИЯ":                                                    true,
	"ПЕРЕЧЕНЬ СОКРАЩЕНИЙ И ОБОЗНАЧЕНИЙ":                                        true,
	"ПЕРЕЧЕНЬ СОКРАЩЕНИЙ И УСЛОВНЫХ ОБОЗНАЧЕНИЙ":                               true,
	"ПЕРЕЧЕНЬ СОКРАЩЕНИЙ, УСЛОВНЫХ ОБОЗНАЧЕНИЙ, СИМВОЛОВ, ЕДИНИЦ И ТЕРМИНОВ":   true,
	"ОПРЕДЕЛЕНИЯ, ОБОЗНАЧЕНИЯ И СОКРАЩЕНИЯ":                                    true,
	"ОБОЗНАЧЕНИЯ И СОКРАЩЕНИЯ":                                                 true,
	"СПИСОК СОКРАЩЕНИЙ":                                                        true,
	"ВВЕДЕНИЕ":                                                                 true,
	"ХОД РАБОТЫ":                                                               true,
	"ВЫВОДЫ":                                                                   true,
	"ВЫВОД":                                                                    true,
	"ЗАКЛЮЧЕНИЕ":                                                               true,
	"СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ":                                         true,
	"СПИСОК ЛИТЕРАТУРЫ":                                                        true,
	"СПИСОК ИСПОЛЬЗУЕМЫХ ИСТОЧНИКОВ":                                           true,
	"СПИСОК ИСПОЛНИТЕЛЕЙ":                                                      true,
}

type Counters struct {
	Sec    [4]int
	H2Root bool
	Fig    int
	Tbl    int
	Eq     int
	Lst    int
}

type RefRegistry struct {
	Eq  map[string]string
	Fig map[string]string
	Tbl map[string]string
	Sec map[string]string
	App map[string]string
	Bib map[string]string
	Lst map[string]string

	LblEq  map[string]string
	LblFig map[string]string
	LblTbl map[string]string
	LblSec map[string]string
	LblApp map[string]string
	LblBib map[string]string
	LblLst map[string]string

	NumLblEq  map[string]string
	NumLblFig map[string]string
	NumLblTbl map[string]string
	NumLblSec map[string]string
	NumLblApp map[string]string
	NumLblBib map[string]string
	NumLblLst map[string]string

	// HeadingLabels maps lowercase clean heading titles (with and without leading number)
	// to their hyperref label for Obsidian [[#Heading]] wikilinks.
	HeadingLabels map[string]string

	Footnotes     map[string]string
	Duplicates    []string
	HasBibHeading bool
	UID           int
}

func NewRefRegistry() *RefRegistry {
	return &RefRegistry{
		Eq:            make(map[string]string),
		Fig:           make(map[string]string),
		Tbl:           make(map[string]string),
		Sec:           make(map[string]string),
		App:           make(map[string]string),
		Bib:           make(map[string]string),
		Lst:           make(map[string]string),
		LblEq:         make(map[string]string),
		LblFig:        make(map[string]string),
		LblTbl:        make(map[string]string),
		LblSec:        make(map[string]string),
		LblApp:        make(map[string]string),
		LblBib:        make(map[string]string),
		LblLst:        make(map[string]string),
		NumLblEq:      make(map[string]string),
		NumLblFig:     make(map[string]string),
		NumLblTbl:     make(map[string]string),
		NumLblSec:     make(map[string]string),
		NumLblApp:     make(map[string]string),
		NumLblBib:     make(map[string]string),
		NumLblLst:     make(map[string]string),
		HeadingLabels: make(map[string]string),
		Footnotes:     make(map[string]string),
	}
}

func (r *RefRegistry) NextLabel(kind string) string {
	r.UID++
	return fmt.Sprintf("gost-ref-%s-%d", kind, r.UID)
}

func (r *RefRegistry) LookupValue(kind, key string) (string, bool) {
	switch kind {
	case "eq":
		v, ok := r.Eq[key]
		return v, ok
	case "fig":
		v, ok := r.Fig[key]
		return v, ok
	case "tbl":
		v, ok := r.Tbl[key]
		return v, ok
	case "sec":
		v, ok := r.Sec[key]
		return v, ok
	case "app":
		v, ok := r.App[key]
		return v, ok
	case "bib":
		v, ok := r.Bib[key]
		return v, ok
	case "lst":
		v, ok := r.Lst[key]
		return v, ok
	default:
		return "", false
	}
}

func (r *RefRegistry) LookupLabel(kind, key string) (string, bool) {
	switch kind {
	case "eq":
		v, ok := r.LblEq[key]
		return v, ok
	case "fig":
		v, ok := r.LblFig[key]
		return v, ok
	case "tbl":
		v, ok := r.LblTbl[key]
		return v, ok
	case "sec":
		v, ok := r.LblSec[key]
		return v, ok
	case "app":
		v, ok := r.LblApp[key]
		return v, ok
	case "bib":
		v, ok := r.LblBib[key]
		return v, ok
	case "lst":
		v, ok := r.LblLst[key]
		return v, ok
	default:
		return "", false
	}
}

func (r *RefRegistry) LookupNumLabel(kind, num string) (string, bool) {
	switch kind {
	case "eq":
		if v, ok := r.NumLblEq[num]; ok {
			return v, true
		}
		v, ok := r.NumLblEq["("+num+")"]
		return v, ok
	case "fig":
		v, ok := r.NumLblFig[num]
		return v, ok
	case "tbl":
		v, ok := r.NumLblTbl[num]
		return v, ok
	case "sec":
		v, ok := r.NumLblSec[num]
		return v, ok
	case "app":
		if v, ok := r.NumLblApp[num]; ok {
			return v, true
		}
		v, ok := r.NumLblApp[strings.ToUpper(num)]
		return v, ok
	case "bib":
		v, ok := r.NumLblBib[num]
		return v, ok
	case "lst":
		v, ok := r.NumLblLst[num]
		return v, ok
	default:
		return "", false
	}
}

var (
	leadingNumRx = regexp.MustCompile(`^(?:[А-ЯЁA-Z]\.)?(\d+(?:\.\d+)*)(?:\s|$)`)
	stemIDRx     = regexp.MustCompile(`^[A-Za-z0-9_-]+$`)
	bibK1Rx      = regexp.MustCompile(`^\[@?([A-Za-z0-9_:-]+)\]\s*:?\s*(.+)$`)
	bibK2Rx      = regexp.MustCompile(`^(?:\d+\.\s+)?(.+?)\s*\{#([A-Za-z0-9_:-]+)\}\s*$`)
	bibK3Rx      = regexp.MustCompile(`^(?:\d+\.\s*)?\{#([A-Za-z0-9_:-]+)\}\s*(.+)$`)
	bibK4Rx      = regexp.MustCompile(`^(?:\d+\.\s+)?@([A-Za-z0-9_:-]+)\s*:\s*(.+)$`)
)

func IsStructuralH1(title string) bool {
	upper := strings.ToUpper(strings.TrimSpace(title))
	return structuralH1Set[upper] || strings.HasPrefix(upper, "ПРИЛОЖЕНИЕ")
}

// CollectRefs walks parsed blocks to assign section, figure, table, listing, equation,
// appendix, and bibliography numbers and hyperref labels.
func CollectRefs(blocks []Block, refs *RefRegistry, counters *Counters, appPrefix string) {
	for i := range blocks {
		blk := &blocks[i]
		switch blk.Kind {
		case BlockHeading:
			lvl := blk.Level
			trimmed := strings.TrimSpace(blk.Title)
			origTitle := trimmed
			upper := strings.ToUpper(trimmed)
			isStruct := lvl == 1 && IsStructuralH1(trimmed)

			numFull := ""
			if m := leadingNumRx.FindStringSubmatch(trimmed); m != nil {
				numFull = strings.TrimSpace(m[0])
			}

			if isStruct {
				if upper == "ХОД РАБОТЫ" && counters.Sec[0] == 0 {
					counters.H2Root = true
				}
			} else if m := leadingNumRx.FindStringSubmatch(trimmed); m != nil {
				partStrs := strings.Split(m[1], ".")
				var parts []int
				for _, ps := range partStrs {
					if v, err := strconv.Atoi(ps); err == nil {
						parts = append(parts, v)
					}
				}
				if lvl == 1 {
					counters.H2Root = false
				} else if lvl == 2 && len(parts) == 1 && counters.Sec[0] == 0 {
					counters.H2Root = true
				}
				for k := 0; k < 4; k++ {
					if k < len(parts) {
						counters.Sec[k] = parts[k]
					} else {
						counters.Sec[k] = 0
					}
				}
			} else {
				if lvl == 1 {
					counters.H2Root = false
				}
				effDepth := lvl - 1
				if counters.H2Root && lvl >= 2 {
					effDepth = lvl - 2
				}
				if effDepth < 0 {
					effDepth = 0
				}
				if effDepth > 3 {
					effDepth = 3
				}
				counters.Sec[effDepth]++
				for k := effDepth + 1; k < 4; k++ {
					counters.Sec[k] = 0
				}
				for k := 0; k < effDepth; k++ {
					if counters.Sec[k] == 0 {
						counters.Sec[k] = 1
					}
				}
				numParts := make([]string, effDepth+1)
				for k := 0; k <= effDepth; k++ {
					numParts[k] = strconv.Itoa(counters.Sec[k])
				}
				numStr := strings.Join(numParts, ".")
				if appPrefix != "" {
					numStr = appPrefix + "." + numStr
				}
				blk.Title = numStr + " " + trimmed
				numFull = numStr
			}

			// Assign label for every heading so [[#Heading]] wikilinks always have a target
			lbl := refs.NextLabel("sec")
			blk.Label = lbl
			secKey := numFull
			if secKey == "" {
				secKey = blk.Title
			}
			if blk.ID != "" {
				if _, exists := refs.Sec[blk.ID]; exists {
					refs.Duplicates = append(refs.Duplicates, "@sec:"+blk.ID)
				}
				refs.Sec[blk.ID] = secKey
				refs.LblSec[blk.ID] = lbl
			}
			if numFull != "" {
				if _, exists := refs.NumLblSec[numFull]; !exists {
					refs.NumLblSec[numFull] = lbl
				}
			}
			// Register heading titles for Obsidian [[#Heading]] internal links
			lowOrig := strings.ToLower(origTitle)
			if _, exists := refs.HeadingLabels[lowOrig]; !exists {
				refs.HeadingLabels[lowOrig] = lbl
			}
			lowFull := strings.ToLower(strings.TrimSpace(blk.Title))
			if _, exists := refs.HeadingLabels[lowFull]; !exists {
				refs.HeadingLabels[lowFull] = lbl
			}

			if lvl == 1 && strings.Contains(upper, "СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ") {
				refs.HasBibHeading = true
			}

		case BlockImage:
			counters.Fig++
			nStr := strconv.Itoa(counters.Fig)
			if appPrefix != "" {
				nStr = fmt.Sprintf("%s.%d", appPrefix, counters.Fig)
			}
			blk.Num = nStr
			lbl := refs.NextLabel("fig")
			blk.Label = lbl
			refs.NumLblFig[nStr] = lbl
			if blk.ID != "" {
				if _, exists := refs.Fig[blk.ID]; exists {
					refs.Duplicates = append(refs.Duplicates, "@fig:"+blk.ID)
				}
				refs.Fig[blk.ID] = nStr
				refs.LblFig[blk.ID] = lbl
			}
			base := filepath.Base(blk.Target)
			ext := filepath.Ext(base)
			stem := strings.TrimSuffix(base, ext)
			if stem != "" && stemIDRx.MatchString(stem) {
				if _, exists := refs.Fig[stem]; !exists {
					refs.Fig[stem] = nStr
				}
				if _, exists := refs.LblFig[stem]; !exists {
					refs.LblFig[stem] = lbl
				}
			}

		case BlockTable:
			if blk.HasCaption {
				counters.Tbl++
				nStr := strconv.Itoa(counters.Tbl)
				if appPrefix != "" {
					nStr = fmt.Sprintf("%s.%d", appPrefix, counters.Tbl)
				}
				blk.Num = nStr
				lbl := refs.NextLabel("tbl")
				blk.Label = lbl
				refs.NumLblTbl[nStr] = lbl
				if blk.ID != "" {
					if _, exists := refs.Tbl[blk.ID]; exists {
						refs.Duplicates = append(refs.Duplicates, "@tbl:"+blk.ID)
					}
					refs.Tbl[blk.ID] = nStr
					refs.LblTbl[blk.ID] = lbl
				}
			}

		case BlockCode:
			if blk.HasCaption || blk.ID != "" {
				counters.Lst++
				nStr := strconv.Itoa(counters.Lst)
				if appPrefix != "" {
					nStr = fmt.Sprintf("%s.%d", appPrefix, counters.Lst)
				}
				blk.Num = nStr
				lbl := refs.NextLabel("lst")
				blk.Label = lbl
				refs.NumLblLst[nStr] = lbl
				if blk.ID != "" {
					if _, exists := refs.Lst[blk.ID]; exists {
						refs.Duplicates = append(refs.Duplicates, "@lst:"+blk.ID)
					}
					refs.Lst[blk.ID] = nStr
					refs.LblLst[blk.ID] = lbl
				}
			}

		case BlockEquation:
			if blk.ID != "" {
				counters.Eq++
				bare := strconv.Itoa(counters.Eq)
				if appPrefix != "" {
					bare = fmt.Sprintf("%s.%d", appPrefix, counters.Eq)
				}
				paren := "(" + bare + ")"
				blk.Num = bare
				lbl := refs.NextLabel("eq")
				blk.Label = lbl
				if _, exists := refs.Eq[blk.ID]; exists {
					refs.Duplicates = append(refs.Duplicates, "@eq:"+blk.ID)
				}
				refs.Eq[blk.ID] = paren
				refs.LblEq[blk.ID] = lbl
				refs.NumLblEq[paren] = lbl
				refs.NumLblEq[bare] = lbl
			}

		case BlockLandscape, BlockCallout, BlockQuote:
			CollectRefs(blk.Blocks, refs, counters, appPrefix)

		case BlockAppendix:
			lbl := refs.NextLabel("app")
			blk.Label = lbl
			refs.NumLblApp[blk.Letter] = lbl
			if blk.ID != "" {
				if _, exists := refs.App[blk.ID]; exists {
					refs.Duplicates = append(refs.Duplicates, "@app:"+blk.ID)
				}
				refs.App[blk.ID] = blk.Letter
				refs.LblApp[blk.ID] = lbl
			}
			appCounters := Counters{H2Root: true}
			CollectRefs(blk.Blocks, refs, &appCounters, blk.Letter)

		case BlockFootnoteDef:
			if _, exists := refs.Footnotes[blk.ID]; exists {
				refs.Duplicates = append(refs.Duplicates, "[^"+blk.ID+"]")
			}
			refs.Footnotes[blk.ID] = blk.Text

		case BlockBib:
			blk.Labels = make([]string, 0, len(blk.Lines))
			for idx0, ln := range blk.Lines {
				idxStr := strconv.Itoa(idx0 + 1)
				lbl := refs.NextLabel("bib")
				blk.Labels = append(blk.Labels, lbl)
				if _, exists := refs.NumLblBib[idxStr]; !exists {
					refs.NumLblBib[idxStr] = lbl
				}
				bibKey := ""
				if m := bibK1Rx.FindStringSubmatch(ln); m != nil {
					bibKey = m[1]
				} else if m := bibK4Rx.FindStringSubmatch(ln); m != nil {
					bibKey = m[1]
				} else if m := bibK3Rx.FindStringSubmatch(ln); m != nil {
					bibKey = m[1]
				} else if m := bibK2Rx.FindStringSubmatch(ln); m != nil {
					bibKey = m[2]
				}
				if bibKey != "" {
					if _, exists := refs.Bib[bibKey]; exists {
						refs.Duplicates = append(refs.Duplicates, "[@"+bibKey+"]")
					}
					refs.Bib[bibKey] = idxStr
					refs.LblBib[bibKey] = lbl
				}
			}
		}
	}
}
