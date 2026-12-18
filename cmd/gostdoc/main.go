package main

import (
	"fmt"
	"os"
	"strings"

	"gostdoc/internal/gostdoc"
)

const version = "2.0.0"

func printUsage() {
	fmt.Println("gostdoc — Obsidian Markdown -> ГОСТ 7.32–2017 PDF компилятор")
	fmt.Println()
	fmt.Println("Использование:")
	fmt.Println("  gostdoc <report.md>                 Собрать PDF рядом с исходным файлом")
	fmt.Println("  gostdoc <report.md> -o out.pdf      Указать путь к выходному PDF")
	fmt.Println("  gostdoc warmup [--clear]            Прогреть или очистить кэш XeLaTeX (.fmt)")
	fmt.Println()
	fmt.Println("Опции:")
	fmt.Println("  -o, --output <path>   Путь к выходному .pdf")
	fmt.Println("  --keep-tex            Сохранить промежуточный .tex рядом с PDF")
	fmt.Println("  --timings             Вывести время этапов сборки (или GOSTDOC_TIMINGS=1)")
	fmt.Println("  -v, --version         Показать версию")
	fmt.Println("  -h, --help            Показать справку")
}

func run(args []string) int {
	if len(args) == 0 {
		printUsage()
		return 2
	}

	if args[0] == "warmup" {
		clear := false
		for _, a := range args[1:] {
			switch a {
			case "--clear":
				clear = true
			case "-h", "--help":
				printUsage()
				return 0
			default:
				fmt.Fprintf(os.Stderr, "ERROR: Неизвестный аргумент для warmup: %s\n", a)
				return 2
			}
		}
		return gostdoc.RunWarmup(clear)
	}

	var inputPath string
	var opts gostdoc.BuildOptions

	for i := 0; i < len(args); i++ {
		a := args[i]
		switch {
		case a == "-h" || a == "--help":
			printUsage()
			return 0
		case a == "-v" || a == "--version":
			fmt.Printf("gostdoc %s\n", version)
			return 0
		case a == "--keep-tex":
			opts.KeepTex = true
		case a == "--timings":
			opts.Timings = true
		case a == "-o" || a == "--output":
			if i+1 >= len(args) {
				fmt.Fprintln(os.Stderr, "ERROR: Ожидается путь после -o/--output.")
				return 2
			}
			i++
			opts.Output = args[i]
		case strings.HasPrefix(a, "--output="):
			opts.Output = strings.TrimPrefix(a, "--output=")
		case strings.HasPrefix(a, "-o="):
			opts.Output = strings.TrimPrefix(a, "-o=")
		case strings.HasPrefix(a, "-"):
			fmt.Fprintf(os.Stderr, "ERROR: Неизвестная опция: %s\n", a)
			return 2
		default:
			if inputPath != "" {
				fmt.Fprintf(os.Stderr, "ERROR: Указано более одного входного файла: %s\n", a)
				return 2
			}
			inputPath = a
		}
	}

	if inputPath == "" {
		printUsage()
		return 2
	}

	return gostdoc.CompilePDF(inputPath, opts)
}

func main() {
	os.Exit(run(os.Args[1:]))
}
