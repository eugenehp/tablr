# tablr

[![CI](https://github.com/eugenehp/tablr/actions/workflows/ci.yml/badge.svg)](https://github.com/eugenehp/tablr/actions/workflows/ci.yml)
[![Pages](https://github.com/eugenehp/tablr/actions/workflows/pages.yml/badge.svg)](https://eugenehp.github.io/tablr/)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Turn Excel or CSV tables into well-aligned **Markdown, LaTeX (ACM `acmart` or `article`), HTML,
CSV or PDF**: pick, reorder and rename columns, filter and sort rows, format numbers, and let
tablr fit wide or long tables to the page (wrapped headers and text, vertical short text,
smaller fonts, landscape, splitting across pages) so nothing is clipped.

**Try it in your browser: <https://eugenehp.github.io/tablr/>** — your file never leaves the
page; everything, including LaTeX, runs locally in WebAssembly.

It comes as a command-line tool, a web app (`tablr serve`, phones included), and a static site.

## Install

- **Binaries:** download from [Releases](https://github.com/eugenehp/tablr/releases)
  (Linux x86_64/arm64, macOS Apple silicon/Intel, Windows). The web UI is built in.
- **From source:** `cargo install --git https://github.com/eugenehp/tablr tablr`
  (the web UI needs the extra build steps below).

PDF output through LaTeX uses a local TeX installation (TeX Live / MacTeX: pdflatex, xelatex,
lualatex or tectonic). Without one, `--pdf-via native` makes PDFs with tablr's own typesetter.

## Command line

```sh
tablr sales.xlsx --list-sheets
tablr sales.xlsx -s Q3 --info                      # columns, inferred types, examples
tablr sales.csv -c Rep,Units..Margin -w 'Revenue>=5000' --sort Revenue:desc -o table.md
tablr sales.csv -f latex --caption 'Q2' --label tab:q2   # booktabs table for your paper
tablr sales.xlsx --title 'Q2 Report' --striped -o report.pdf
tablr tasks.csv --fit rotate -o tasks.pdf          # vertical short text frees width
tablr wide.csv --fit split --repeat-columns 1 -o wide.pdf
tablr --help                                        # every option
```

### Input

- CSV/TSV (delimiter sniffed; UTF-8 with or without BOM, Latin-1 fallback), or `-` for stdin.
- `.xlsx .xlsm .xlsb .xls .ods`; pick a sheet with `-s NAME` or `-s 2`.
- `.xlsx` number formats are applied (`$#,##0.00` → `$14,400.00`, `0%` → `32%`).
- Numbers in text are recognised as written: `1,234.50`, `(1,234)`, `$12`, `45%`.
- Blank headers stay blank; refer to such columns as `#3`.

### Rows and columns

```sh
tablr sales.csv -c Rep,Units..Margin          # names, 1-based indexes, ranges (2-5, A..D)
tablr sales.csv -x Notes                       # exclude
tablr sales.csv -w 'Revenue>=5000' -w 'Region!=APAC' --sort Revenue:desc -n 10
tablr sales.csv -w 'Notes*=pilot' -w 'Margin<0' --any -i
tablr sales.csv --transpose                    # records become columns
```

Filters: `=` `!=` `>` `>=` `<` `<=` (numeric when both sides are numbers), `~` / `!~` regex,
`*=` contains, `^=` starts with, `$=` ends with; `COL=` matches empty cells.

Presentation: `-a l,r,c` or `-a Name=c` (alignment; default numbers right, text left),
`--decimals 2` or `--decimals Price=2`, `--thousands`, `--rename old=New`, `--row-numbers`,
`--empty "—"`, `--max-width 30`.

### Output

The format comes from `-f` or the `-o` extension: `text` (default), `ascii`, `md`, `latex`,
`html`, `csv`, `tsv`, `pdf`.

### LaTeX and PDF

- **Templates:** `--template acm` (default; `acmart` with `nonacm`, `--acm-format
  sigconf|sigplan|acmsmall|acmlarge|acmtog|manuscript`) or `--template article` (`--margin`).
  Fragments by default; `--standalone` for a complete document.
- **Fitting** (`--fit auto`, the default): widths and heights come from the real font metrics.
  Too wide: long headers break onto lines, then text columns wrap (numbers never do), short
  text turns vertical where rows are tall anyway, the font shrinks, and standalone documents
  turn landscape; if it would still need heavy scaling, the remaining columns continue on the
  next page. Too tall: rows continue on the next page (`longtable`), header repeated. tablr
  reports what it changed.
  - `--fit rotate` also sets short words/phrases vertically wherever that saves room (cell by
    cell, up to three lines; `--vertical-text down|up` for 270° or +90°).
  - `--fit split` keeps the font and splits columns into parts, repeating the first
    `--repeat-columns N` columns; `--fit scale` shrinks; `--fit none` leaves it alone.
- **Orientation:** `--orientation auto|portrait|landscape`. Documents turn the page; fragments
  rotate the table (`sidewaystable`, `pdflscape`).
- **Headers** stay horizontal (long ones wrap); `--rotate-headers auto|on` to set them vertically.
- **Padding:** `--col-padding 3pt` (`\tabcolsep`), `--row-padding 1.3` (`\arraystretch`).
- **Style:** `--latex-style booktabs|grid|plain`, `--striped`, `--font-size small`, `--wide`,
  `--col-width Notes=4cm`, `--caption`, `--label`, `--title`.
- **Symbols and scripts:** ≥ ≠ → ✓ ★ α … become LaTeX commands; Chinese, Japanese, Korean,
  emoji, Hebrew and Arabic are set by XeLaTeX (picked automatically).
- **PDF engines:** pdflatex from a cached precompiled preamble (~0.3–0.6 s), xelatex when the
  text needs it; `--pdf-engine`, `--keep-source`, `--pdf-via native|latex|markdown` (pandoc).

## Web app

```sh
tablr serve                 # http://0.0.0.0:8080, prints the LAN address
tablr serve --port 9000
```

Open the page, drop in a file, and adjust columns, rows, layout and format with a live
preview; it shows the equivalent `tablr` command. On phones it switches to one pane at a time.

- **Private:** the file is read and converted in the page (tablr compiled to WebAssembly, in a
  Web Worker). `tablr serve` only serves static files — it has no upload endpoint — plus,
  read-only, files from its local TeX Live: fallback fonts and TeX files for in-browser LaTeX.
- **Instant PDF:** typeset by tablr in milliseconds, in the template's fonts, following the
  same layout as LaTeX; fallback fonts (DejaVu, Noto Emoji, IPAex, Fandol, UnBatang) are
  fetched only when a table needs them.
- **LaTeX PDF:** real pdfTeX in the browser ([SwiftLaTeX](https://github.com/SwiftLaTeX/SwiftLaTeX)).
  After the page opens it quietly downloads the engine and the TeX files it needs into
  IndexedDB (and builds the LaTeX format there, once, if the host has none), so compiles take
  ~0.5 s without network. pdfLaTeX can't set CJK, emoji or right-to-left text; the page says
  so and the instant PDF shows them.

## GitHub Pages

`.github/workflows/pages.yml` deploys the web app as a static site on every push to `main`.
Enable it once: **Settings → Pages → Source: GitHub Actions**. The job also installs Ubuntu's
TeX Live, finds the files LaTeX reads by compiling reference documents, and copies them (with
the fallback fonts) into the site, so in-browser LaTeX works there too; if that step fails,
the site still deploys with instant PDFs and all text formats.

To build the same static site locally: build the web app (below), run `tablr serve --port
8099`, then in `web/`: `npm run build:latex-manifest -- http://localhost:8099`, `npm run
build`, `npm run export:static -- http://localhost:8099`, and serve `web/dist/` from any
static host (any sub-path works).

## Building from source

Requirements: Rust (1.88+), Node 20+, [wasm-pack](https://github.com/drager/wasm-pack) 0.13+.

```sh
cd web
npm install
npm run build:wasm      # tablr → WebAssembly (web/src/wasm)
npm run build           # the Svelte app → web/dist
cd ..
cargo build --release   # embeds web/dist into the binary
cargo test
```

Development: `tablr serve` in one terminal and `npm run dev` in `web/` (Vite on port 5173).

Optional: `npm run build:format -- http://localhost:8099` builds the in-browser engine's LaTeX
format ahead of time (otherwise each browser builds its own on first use, in ~5–30 s).
`npm run build:latex-manifest` refreshes the list of TeX files to prefetch after a TeX Live
update.

Layout: `src/` (library and CLI: reading, filtering, fitting, LaTeX/HTML/Markdown, PDF writer,
server), `wasm/` (WebAssembly bindings), `web/` (Svelte app), `tests/` (integration tests).

## License

tablr is licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option. Bundled and runtime third-party components — notably the AGPL-3.0 SwiftLaTeX engine
and the embedded fonts — keep their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
