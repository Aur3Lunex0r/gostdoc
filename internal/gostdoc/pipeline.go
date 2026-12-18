package gostdoc

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// CompileResult holds the single-pass compilation output (XeLaTeX + lint warnings + trace message).
type CompileResult struct {
	Tex          string
	LintWarnings []string
	TraceMsg     string
}

// CompileMarkdown compiles raw Obsidian Markdown text in a single pass:
// frontmatter -> JSON interpolation -> Obsidian comment strip -> block AST -> refs -> lint -> XeLaTeX.
func CompileMarkdown(raw, baseDir string) (*CompileResult, error) {
	meta, body, fmOffset, err := ParseFrontmatter(raw)
	if err != nil {
		return nil, err
	}

	interpolated, traceMsg, err := InterpolateData(body, &meta, baseDir)
	if err != nil {
		return nil, err
	}

	cleaned := StripObsidianComments(interpolated)
	blocks := ParseBlocks(cleaned)

	// Automatically inject TOC if requested via frontmatter `toc: true` and not already present
	if meta.TOC != nil && *meta.TOC {
		hasToc := false
		for _, b := range blocks {
			if b.Kind == BlockToc {
				hasToc = true
				break
			}
		}
		if !hasToc {
			blocks = append([]Block{{Kind: BlockToc}}, blocks...)
		}
	}

	refs := NewRefRegistry()
	var counters Counters
	CollectRefs(blocks, refs, &counters, "")

	lintWarnings := LintParsed(&meta, cleaned, fmOffset, blocks, refs, baseDir)

	tex, err := RenderDocument(&meta, blocks, refs, baseDir, meta.HasTitlepage())
	if err != nil {
		return nil, err
	}

	return &CompileResult{
		Tex:          tex,
		LintWarnings: lintWarnings,
		TraceMsg:     traceMsg,
	}, nil
}

// CompileMarkdownFile reads an Obsidian `.md` file once, normalizes `--` -> `–` in place if needed,
// and compiles it in a single pass.
func CompileMarkdownFile(mdPath string, normalizeInPlace bool) (*CompileResult, error) {
	rawBytes, err := os.ReadFile(mdPath)
	if err != nil {
		return nil, fmt.Errorf("не удалось прочитать '%s': %w", mdPath, err)
	}
	raw := string(rawBytes)

	if normalizeInPlace {
		norm := NormalizeMDDoubleDashes(raw)
		if norm != raw {
			raw = norm
			_ = os.WriteFile(mdPath, []byte(norm), 0644)
		}
	}

	baseDir := filepath.Dir(mdPath)
	if baseDir == "" {
		baseDir = "."
	}
	return CompileMarkdown(raw, baseDir)
}

// StripFrontmatterHelper is not needed externally; keep clean helper for tests.
func GenerateLatexFromString(raw, baseDir string) (string, error) {
	res, err := CompileMarkdown(raw, baseDir)
	if err != nil {
		return "", err
	}
	return res.Tex, nil
}

var _ = strings.TrimSpace
