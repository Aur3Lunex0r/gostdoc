package gostdoc

import (
	"bytes"
	"fmt"
	"hash/fnv"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

var auxCacheFiles = []string{"document.aux", "document.toc", "document.out"}

type CachedFmt struct {
	Name     string
	Dir      string
	Tier     FmtTier
	Flavor   FmtFlavor
	Writable bool
}

type BuildOptions struct {
	Output  string
	KeepTex bool
	Timings bool
}

func fnv1a64Hex(data []byte) string {
	h := fnv.New64a()
	_, _ = h.Write(data)
	return fmt.Sprintf("%016x", h.Sum64())
}

func UserCacheRoot() string {
	if v := strings.TrimSpace(os.Getenv("GOSTDOC_CACHE_DIR")); v != "" {
		return v
	}
	if v := strings.TrimSpace(os.Getenv("XDG_CACHE_HOME")); v != "" {
		return filepath.Join(v, "gostdoc")
	}
	if home := strings.TrimSpace(os.Getenv("HOME")); home != "" {
		return filepath.Join(home, ".cache", "gostdoc")
	}
	return filepath.Join(os.TempDir(), "gostdoc-cache")
}

func portableRuntimeCandidates() []string {
	var cands []string
	if v := strings.TrimSpace(os.Getenv("GOSTDOC_RUNTIME_DIR")); v != "" {
		cands = append(cands, v)
	}
	if exe, err := os.Executable(); err == nil {
		exeDir := filepath.Dir(exe)
		parent := filepath.Dir(exeDir)
		cands = append(cands, parent)
		cands = append(cands, filepath.Join(parent, "share", "gostdoc", "runtime"))
	}
	if v := strings.TrimSpace(os.Getenv("XDG_DATA_HOME")); v != "" {
		cands = append(cands, filepath.Join(v, "gostdoc", "runtime"))
	}
	if home := strings.TrimSpace(os.Getenv("HOME")); home != "" {
		cands = append(cands, filepath.Join(home, ".local", "share", "gostdoc", "runtime"))
	}
	cands = append(cands, "/usr/local/share/gostdoc/runtime", "/opt/gostdoc/runtime")
	return cands
}

func ResolvePortableRuntimeDir() string {
	for _, dir := range portableRuntimeCandidates() {
		if isRegularFile(filepath.Join(dir, "bin", "xelatex")) ||
			(isRegularFile(filepath.Join(dir, "lib", "ld-linux.so")) &&
				isRegularFile(filepath.Join(dir, "libexec", "xelatex"))) {
			return dir
		}
	}
	return ""
}

func PortableDirectFontsDir(runtimeDir string) string {
	if runtimeDir == "" {
		return ""
	}
	direct := filepath.Join(runtimeDir, "fonts", "direct")
	if isRegularFile(filepath.Join(direct, "gost-main-regular.ttf")) &&
		isRegularFile(filepath.Join(direct, "gost-mono-regular.ttf")) {
		return direct
	}
	return ""
}

func withEnvOverride(base []string, overrides map[string]string) []string {
	out := make([]string, 0, len(base)+len(overrides))
	seen := make(map[string]bool, len(overrides))
	for _, kv := range base {
		eq := strings.IndexByte(kv, '=')
		if eq > 0 {
			k := kv[:eq]
			if v, ok := overrides[k]; ok {
				out = append(out, k+"="+v)
				seen[k] = true
				continue
			}
		}
		out = append(out, kv)
	}
	for k, v := range overrides {
		if !seen[k] {
			out = append(out, k+"="+v)
		}
	}
	return out
}

func buildXelatexCommand(runtimeDir string, args ...string) *exec.Cmd {
	if runtimeDir != "" {
		ld := filepath.Join(runtimeDir, "lib", "ld-linux.so")
		libDir := filepath.Join(runtimeDir, "lib")
		binDir := filepath.Join(runtimeDir, "bin")
		libexecBin := filepath.Join(runtimeDir, "libexec", "xelatex")
		if isRegularFile(ld) && isRegularFile(libexecBin) {
			fullArgs := append([]string{"--library-path", libDir, libexecBin}, args...)
			cmd := exec.Command(ld, fullArgs...)
			newPath := binDir
			if oldPath := os.Getenv("PATH"); oldPath != "" {
				newPath = binDir + string(os.PathListSeparator) + oldPath
			}
			envMap := map[string]string{
				"PATH":              newPath,
				"GOSTDOC_TEXMFROOT": filepath.Join(runtimeDir, "texmf"),
				"TEXMFCNF":          filepath.Join(runtimeDir, "texmf", "web2c"),
				"OSFONTDIR":         filepath.Join(runtimeDir, "fonts", "ttf"),
				"FONTCONFIG_FILE":   filepath.Join(runtimeDir, "fonts", "fonts.conf"),
				"FONTCONFIG_PATH":   filepath.Join(runtimeDir, "fonts"),
			}
			if os.Getenv("HOME") == "" {
				envMap["HOME"] = "/tmp"
			}
			cmd.Env = withEnvOverride(os.Environ(), envMap)
			return cmd
		}
		wrapper := filepath.Join(binDir, "xelatex")
		if isRegularFile(wrapper) {
			return exec.Command(wrapper, args...)
		}
	}
	return exec.Command("xelatex", args...)
}

func systemFmtDir(runtimeDir string) string {
	if v := strings.TrimSpace(os.Getenv("GOSTDOC_SYSTEM_FMT_DIR")); v != "" && isDirPath(v) {
		return v
	}
	if runtimeDir != "" {
		rtFmt := filepath.Join(runtimeDir, "fmt")
		if isDirPath(rtFmt) {
			return rtFmt
		}
	}
	if isDirPath("/opt/gostdoc-cache/fmt") {
		return "/opt/gostdoc-cache/fmt"
	}
	return ""
}

func engineFingerprint(runtimeDir string) string {
	if runtimeDir != "" {
		bin := filepath.Join(runtimeDir, "libexec", "xetex")
		if info, err := os.Stat(bin); err == nil {
			return fmt.Sprintf("portable:%s:%d:%d", bin, info.Size(), info.ModTime().Unix())
		}
	}
	return "system:xelatex"
}

func xelatexVersionSig(runtimeDir string) string {
	if runtimeDir != "" {
		baked := filepath.Join(runtimeDir, "fmt", "engine-sig.txt")
		if raw, err := os.ReadFile(baked); err == nil {
			if first := strings.TrimSpace(strings.SplitN(string(raw), "\n", 2)[0]); first != "" {
				return first
			}
		}
	}

	fp := engineFingerprint(runtimeDir)
	cacheFile := filepath.Join(UserCacheRoot(), "fmt", "engine-sig.cache")
	if raw, err := os.ReadFile(cacheFile); err == nil {
		lines := strings.Split(string(raw), "\n")
		if len(lines) >= 2 && lines[0] == fp && strings.TrimSpace(lines[1]) != "" {
			return strings.TrimSpace(lines[1])
		}
	}

	cmd := buildXelatexCommand(runtimeDir, "--version")
	out, err := cmd.Output()
	if err != nil {
		return ""
	}
	firstLine := strings.TrimSpace(strings.SplitN(string(out), "\n", 2)[0])
	if firstLine == "" {
		return ""
	}
	_ = os.MkdirAll(filepath.Dir(cacheFile), 0755)
	_ = os.WriteFile(cacheFile, []byte(fp+"\n"+firstLine+"\n"), 0644)
	return firstLine
}

func fmtKeyForTier(engineSig string, tier FmtTier, flavor FmtFlavor) string {
	payload := engineSig + "\n" + tier.ID() + "\n" + flavor.ID() + "\n" + tier.IniSource(flavor)
	return fmt.Sprintf("gostdoc-%s-%s-%s", tier.ID(), flavor.ID(), fnv1a64Hex([]byte(payload)))
}

func buildTexformatsEnv(dir string) string {
	sep := string(os.PathListSeparator)
	if existing := os.Getenv("TEXFORMATS"); existing != "" {
		return dir + sep + existing
	}
	return dir + sep
}

func tryBuildFmtTier(fmtDir, fmtName string, tier FmtTier, flavor FmtFlavor, runtimeDir, directFontsDir string) bool {
	if err := os.MkdirAll(fmtDir, 0755); err != nil {
		return false
	}
	tmpDir, err := os.MkdirTemp(fmtDir, ".tmp-fmt-*")
	if err != nil {
		return false
	}
	defer os.RemoveAll(tmpDir)

	if err := os.WriteFile(filepath.Join(tmpDir, "preamble.tex"), []byte(tier.IniSource(flavor)), 0644); err != nil {
		return false
	}

	initCmd := buildXelatexCommand(
		runtimeDir,
		"-ini", "-no-shell-escape", "-interaction=nonstopmode", "-halt-on-error",
		"-jobname="+fmtName, "&xelatex", "preamble.tex",
	)
	initCmd.Dir = tmpDir
	if err := initCmd.Run(); err != nil {
		return false
	}
	builtFmt := filepath.Join(tmpDir, fmtName+".fmt")
	if !isRegularFile(builtFmt) {
		return false
	}

	// Smoke-test freshly dumped format
	if err := os.WriteFile(filepath.Join(tmpDir, "smoke.tex"), []byte(tier.SmokeTestTex(flavor, directFontsDir)), 0644); err != nil {
		return false
	}
	smokeCmd := buildXelatexCommand(
		runtimeDir,
		"-no-shell-escape", "-interaction=nonstopmode", "-halt-on-error", "-no-pdf",
		"-fmt="+fmtName, "smoke.tex",
	)
	smokeCmd.Dir = tmpDir
	baseEnv := smokeCmd.Env
	if len(baseEnv) == 0 {
		baseEnv = os.Environ()
	}
	smokeCmd.Env = withEnvOverride(baseEnv, map[string]string{
		"TEXFORMATS": buildTexformatsEnv(tmpDir),
	})
	if err := smokeCmd.Run(); err != nil {
		return false
	}

	targetFmt := filepath.Join(fmtDir, fmtName+".fmt")
	if err := os.Rename(builtFmt, targetFmt); err != nil {
		if err2 := copyFile(builtFmt, targetFmt); err2 != nil {
			return false
		}
	}
	return true
}

func ensureXelatexFmt(flavor FmtFlavor, runtimeDir, directFontsDir string, verbose bool) *CachedFmt {
	engineSig := xelatexVersionSig(runtimeDir)
	if engineSig == "" {
		return nil
	}
	userFmtDir := filepath.Join(UserCacheRoot(), "fmt")
	sysFmtDir := systemFmtDir(runtimeDir)

	// 1. Fast path: existing .fmt in user cache or read-only runtime/system cache
	for _, tier := range AllFmtTiers() {
		name := fmtKeyForTier(engineSig, tier, flavor)
		if isRegularFile(filepath.Join(userFmtDir, name+".fmt")) {
			return &CachedFmt{Name: name, Dir: userFmtDir, Tier: tier, Flavor: flavor, Writable: true}
		}
		if sysFmtDir != "" && isRegularFile(filepath.Join(sysFmtDir, name+".fmt")) {
			return &CachedFmt{Name: name, Dir: sysFmtDir, Tier: tier, Flavor: flavor, Writable: false}
		}
	}

	// 2. Slow path (runs once per TeX Live / gostdoc version)
	for _, tier := range AllFmtTiers() {
		name := fmtKeyForTier(engineSig, tier, flavor)
		skipMarker := filepath.Join(userFmtDir, name+".skip")
		if isRegularFile(skipMarker) {
			continue
		}
		if verbose {
			fmt.Fprintf(os.Stderr, "Подготовка кэша XeLaTeX (%s-%s)...\n", tier.ID(), flavor.ID())
		}
		if tryBuildFmtTier(userFmtDir, name, tier, flavor, runtimeDir, directFontsDir) {
			return &CachedFmt{Name: name, Dir: userFmtDir, Tier: tier, Flavor: flavor, Writable: true}
		}
		_ = os.MkdirAll(userFmtDir, 0755)
		_ = os.WriteFile(skipMarker, []byte("skip\n"), 0644)
	}
	return nil
}

func auxCacheDirFor(mdPath string) string {
	return filepath.Join(UserCacheRoot(), "aux", fnv1a64Hex([]byte(mdPath)))
}

func seedAuxFromCache(auxDir, workDir string) bool {
	if !isDirPath(auxDir) {
		return false
	}
	copiedAny := false
	for _, name := range auxCacheFiles {
		src := filepath.Join(auxDir, name)
		if isRegularFile(src) && copyFile(src, filepath.Join(workDir, name)) == nil {
			copiedAny = true
		}
	}
	return copiedAny
}

func saveAuxToCache(workDir, auxDir string) {
	if err := os.MkdirAll(auxDir, 0755); err != nil {
		return
	}
	for _, name := range auxCacheFiles {
		src := filepath.Join(workDir, name)
		dst := filepath.Join(auxDir, name)
		if isRegularFile(src) {
			_ = copyFile(src, dst)
		} else {
			_ = os.Remove(dst)
		}
	}
}

func clearWorkAux(workDir string) {
	for _, name := range auxCacheFiles {
		_ = os.Remove(filepath.Join(workDir, name))
	}
}

func snapshotAuxState(workDir string) [][]byte {
	snap := make([][]byte, len(auxCacheFiles))
	for i, name := range auxCacheFiles {
		if data, err := os.ReadFile(filepath.Join(workDir, name)); err == nil {
			snap[i] = data
		}
	}
	return snap
}

func auxSnapshotsEqual(a, b [][]byte) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if (a[i] == nil) != (b[i] == nil) || !bytes.Equal(a[i], b[i]) {
			return false
		}
	}
	return true
}

func isFormatError(stdout, stderr string) bool {
	check := func(s string) bool {
		return strings.Contains(s, "Fatal format file error") ||
			strings.Contains(s, "I'm stymied") ||
			strings.Contains(s, "I can't find the format file") ||
			strings.Contains(s, "Cannot find the format file")
	}
	return check(stdout) || check(stderr)
}

func copyFile(src, dst string) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()

	out, err := os.Create(dst)
	if err != nil {
		return err
	}
	defer out.Close()

	if _, err := io.Copy(out, in); err != nil {
		return err
	}
	return out.Close()
}

func runXelatexPass(runtimeDir, workDir, texFile string, fmtCfg *CachedFmt, draft bool) (string, string, int, error) {
	var args []string
	if fmtCfg != nil {
		args = append(args, "-fmt="+fmtCfg.Name)
	}
	args = append(args, "-no-shell-escape", "-interaction=nonstopmode", "-halt-on-error")
	if draft {
		args = append(args, "-no-pdf")
	} else {
		args = append(args, "-output-driver=xdvipdfmx -q -E -z 1")
	}
	args = append(args, "-output-directory", workDir, texFile)

	cmd := buildXelatexCommand(runtimeDir, args...)
	if fmtCfg != nil {
		baseEnv := cmd.Env
		if len(baseEnv) == 0 {
			baseEnv = os.Environ()
		}
		cmd.Env = withEnvOverride(baseEnv, map[string]string{
			"TEXFORMATS": buildTexformatsEnv(fmtCfg.Dir),
		})
	}

	var stdoutBuf, stderrBuf bytes.Buffer
	cmd.Stdout = &stdoutBuf
	cmd.Stderr = &stderrBuf

	err := cmd.Run()
	exitCode := 0
	if err != nil {
		if exitErr, ok := err.(*exec.ExitError); ok {
			exitCode = exitErr.ExitCode()
			return stdoutBuf.String(), stderrBuf.String(), exitCode, nil
		}
		return stdoutBuf.String(), stderrBuf.String(), 127, err
	}
	return stdoutBuf.String(), stderrBuf.String(), 0, nil
}

func replaceExt(path, newExt string) string {
	ext := filepath.Ext(path)
	return strings.TrimSuffix(path, ext) + newExt
}

func printLatexFailure(pass, passes int, stdoutStr, stderrStr, texCode, outPDF string, keepTex bool) {
	fmt.Fprintf(os.Stderr, "ERROR: xelatex failed on pass %d/%d:\n", pass, passes)
	lines := strings.Split(stdoutStr, "\n")
	start := len(lines) - 40
	if start < 0 {
		start = 0
	}
	for _, ln := range lines[start:] {
		fmt.Fprintf(os.Stderr, "  %s\n", ln)
	}
	if strings.TrimSpace(stderrStr) != "" {
		fmt.Fprintln(os.Stderr, stderrStr)
	}
	if !keepTex {
		debugTex := replaceExt(outPDF, ".tex")
		_ = os.WriteFile(debugTex, []byte(texCode), 0644)
		fmt.Fprintf(os.Stderr, "Сохранён отладочный файл: %s\n", debugTex)
	}
}

// CompilePDF compiles an Obsidian Markdown file to a GOST 7.32 PDF via XeLaTeX.
func CompilePDF(inputPath string, opts BuildOptions) int {
	totalStart := time.Now()
	showTimings := opts.Timings
	if !showTimings {
		v := strings.ToLower(strings.TrimSpace(os.Getenv("GOSTDOC_TIMINGS")))
		showTimings = v == "1" || v == "true" || v == "yes"
	}

	mdPath, err := filepath.Abs(inputPath)
	if err != nil || !isRegularFile(mdPath) {
		fmt.Fprintf(os.Stderr, "ERROR: Файл не найден: %s\n", inputPath)
		return 2
	}
	if resolved, err := filepath.EvalSymlinks(mdPath); err == nil {
		mdPath = resolved
	}

	parseStart := time.Now()
	compiled, err := CompileMarkdownFile(mdPath, true)
	if err != nil {
		fmt.Fprintf(os.Stderr, "ERROR: %v\n", err)
		return 1
	}
	parseMs := time.Since(parseStart).Milliseconds()

	if compiled.TraceMsg != "" {
		fmt.Fprintln(os.Stderr, compiled.TraceMsg)
	}
	if len(compiled.LintWarnings) > 0 {
		for _, w := range compiled.LintWarnings {
			fmt.Fprintln(os.Stderr, w)
		}
		fmt.Fprintf(os.Stderr, "LINT WARNING: %d issue(s) (PDF build continues).\n", len(compiled.LintWarnings))
	}

	outPDF := replaceExt(mdPath, ".pdf")
	if strings.TrimSpace(opts.Output) != "" {
		if filepath.IsAbs(opts.Output) {
			outPDF = opts.Output
		} else if cwd, err := os.Getwd(); err == nil {
			outPDF = filepath.Join(cwd, opts.Output)
		} else {
			outPDF = opts.Output
		}
	}
	if err := os.MkdirAll(filepath.Dir(outPDF), 0755); err != nil {
		fmt.Fprintf(os.Stderr, "ERROR: Не удалось создать каталог '%s': %v\n", filepath.Dir(outPDF), err)
		return 1
	}

	if opts.KeepTex {
		keptTex := replaceExt(outPDF, ".tex")
		if err := os.WriteFile(keptTex, []byte(compiled.Tex), 0644); err != nil {
			fmt.Fprintf(os.Stderr, "WARNING: Не удалось сохранить '%s': %v\n", keptTex, err)
		}
	}

	workDir, err := os.MkdirTemp("", "gostdoc-build-*")
	if err != nil {
		fmt.Fprintf(os.Stderr, "ERROR: Не удалось создать временный каталог: %v\n", err)
		return 1
	}
	defer os.RemoveAll(workDir)

	tmpTex := filepath.Join(workDir, "document.tex")
	tmpPDF := filepath.Join(workDir, "document.pdf")

	runtimeDir := ResolvePortableRuntimeDir()
	directFontsDir := PortableDirectFontsDir(runtimeDir)
	flavor := FmtFlavorNoMath
	if TexHasMath(compiled.Tex) {
		flavor = FmtFlavorMath
	}

	fmtStart := time.Now()
	activeFmt := ensureXelatexFmt(flavor, runtimeDir, directFontsDir, false)
	fmtMs := time.Since(fmtStart).Milliseconds()

	writeCompileTex := func(fmtOpt *CachedFmt) error {
		if fmtOpt != nil {
			if body, ok := BodyFromFullTex(compiled.Tex); ok {
				fastTex := fmtOpt.Tier.RuntimeHeader(fmtOpt.Flavor, directFontsDir) + "\n" + body
				return os.WriteFile(tmpTex, []byte(fastTex), 0644)
			}
		}
		return os.WriteFile(tmpTex, []byte(compiled.Tex), 0644)
	}

	if err := writeCompileTex(activeFmt); err != nil {
		fmt.Fprintf(os.Stderr, "ERROR: Не удалось записать '%s': %v\n", tmpTex, err)
		return 1
	}

	auxDir := auxCacheDirFor(mdPath)
	seededFromCache := seedAuxFromCache(auxDir, workDir)
	staticMultipass := TexNeedsMultipass(compiled.Tex)

	const maxPasses = 2
	pass := 1
	retriedCleanAux := false
	retriedWithoutFmt := false
	var passTimings []string

	for pass <= maxPasses {
		isFinal := pass == maxPasses
		useDraft := !isFinal && !seededFromCache && staticMultipass
		var preAux [][]byte
		if !useDraft && !isFinal {
			preAux = snapshotAuxState(workDir)
		}

		passStart := time.Now()
		stdoutStr, stderrStr, exitCode, execErr := runXelatexPass(runtimeDir, workDir, tmpTex, activeFmt, useDraft)
		passMs := time.Since(passStart).Milliseconds()

		if execErr != nil {
			fmt.Fprintf(os.Stderr, "ERROR: Не удалось запустить 'xelatex': %v. Запустите `bash install.sh` для установки автономного комплекта.\n", execErr)
			return 127
		}

		if exitCode != 0 {
			// Self-heal 1: stale/incompatible .fmt -> remove and retry with standalone full .tex
			if activeFmt != nil && !retriedWithoutFmt && isFormatError(stdoutStr, stderrStr) {
				if activeFmt.Writable {
					_ = os.Remove(filepath.Join(activeFmt.Dir, activeFmt.Name+".fmt"))
				}
				activeFmt = nil
				retriedWithoutFmt = true
				if err := writeCompileTex(nil); err != nil {
					fmt.Fprintf(os.Stderr, "ERROR: Не удалось записать '%s': %v\n", tmpTex, err)
					return 1
				}
				clearWorkAux(workDir)
				seededFromCache = false
				pass = 1
				passTimings = nil
				continue
			}

			// Self-heal 2: stale cached .aux/.toc -> wipe and retry clean
			if seededFromCache && !retriedCleanAux {
				retriedCleanAux = true
				seededFromCache = false
				clearWorkAux(workDir)
				_ = os.RemoveAll(auxDir)
				pass = 1
				passTimings = nil
				continue
			}

			printLatexFailure(pass, maxPasses, stdoutStr, stderrStr, compiled.Tex, outPDF, opts.KeepTex)
			return exitCode
		}

		modeTag := "pdf"
		if useDraft {
			modeTag = "no-pdf"
		}
		passTimings = append(passTimings, fmt.Sprintf("pass%d(%s)=%dms", pass, modeTag, passMs))

		if preAux != nil {
			afterAux := snapshotAuxState(workDir)
			if auxSnapshotsEqual(preAux, afterAux) && !LogRequestsRerun(stdoutStr) && isRegularFile(tmpPDF) {
				break
			}
			seededFromCache = false
		}
		pass++
	}

	if !isRegularFile(tmpPDF) {
		fmt.Fprintln(os.Stderr, "ERROR: xelatex завершился без создания PDF.")
		return 1
	}

	saveAuxToCache(workDir, auxDir)

	if err := copyFile(tmpPDF, outPDF); err != nil {
		fmt.Fprintf(os.Stderr, "ERROR: Не удалось скопировать PDF в '%s': %v\n", outPDF, err)
		return 1
	}

	if showTimings {
		fmtLabel := "none"
		if activeFmt != nil {
			fmtLabel = activeFmt.Tier.ID() + "-" + activeFmt.Flavor.ID()
		}
		fontMode := "fontconfig"
		if directFontsDir != "" {
			fontMode = "direct"
		}
		fmt.Fprintf(os.Stderr,
			"TIMINGS: parse+lint+tex=%dms | fmt=%dms (%s, fonts=%s) | %s | total=%dms\n",
			parseMs, fmtMs, fmtLabel, fontMode, strings.Join(passTimings, " | "), time.Since(totalStart).Milliseconds(),
		)
	}

	fmt.Printf("PDF OK: %s\n", outPDF)
	return 0
}

// RunWarmup pre-builds (or clears) the XeLaTeX .fmt cache (both NoMath and Math flavors).
func RunWarmup(clear bool) int {
	root := UserCacheRoot()
	if clear {
		if _, err := os.Stat(root); err == nil {
			if err := os.RemoveAll(root); err != nil {
				fmt.Fprintf(os.Stderr, "ERROR: Не удалось очистить кэш '%s': %v\n", root, err)
				return 1
			}
			fmt.Printf("CACHE CLEARED: %s\n", root)
		} else {
			fmt.Printf("CACHE EMPTY: %s\n", root)
		}
		return 0
	}

	runtimeDir := ResolvePortableRuntimeDir()
	directFontsDir := PortableDirectFontsDir(runtimeDir)
	okCount := 0

	for _, flavor := range []FmtFlavor{FmtFlavorNoMath, FmtFlavorMath} {
		started := time.Now()
		if cached := ensureXelatexFmt(flavor, runtimeDir, directFontsDir, true); cached != nil {
			fmt.Printf("FMT OK: %s (tier=%s-%s, %d ms, %s)\n",
				cached.Name, cached.Tier.ID(), cached.Flavor.ID(), time.Since(started).Milliseconds(), cached.Dir)
			okCount++
		} else {
			fmt.Fprintf(os.Stderr, "WARNING: Не удалось создать .fmt для режима %s (сборка PDF продолжит работать в обычном режиме).\n", flavor.ID())
		}
	}

	if okCount > 0 {
		return 0
	}
	return 1
}
