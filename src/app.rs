//! The conversion pipeline shared by the CLI, the server and the browser
//! (WebAssembly) build: arguments are the CLI's, parsed by the same clap
//! definition everywhere.

use crate::filter::{self, Filter};
use crate::fit;
#[cfg(not(target_arch = "wasm32"))]
use crate::pdf;
use crate::reader;
use crate::render::{self, AcmFormat, Align, FontSize, LatexStyle, Template, View};
use crate::table::{Cell, Table, parse_column_list, parse_sort, resolve_column, split_list};
use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Format {
    /// Boxed table for the terminal
    Text,
    /// Same as text, with ASCII borders
    Ascii,
    /// GitHub/pandoc pipe table
    #[value(alias = "md")]
    Markdown,
    #[value(alias = "tex")]
    Latex,
    Html,
    Csv,
    Tsv,
    Pdf,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Orientation {
    /// Portrait, turning a standalone page to landscape only if the table needs it
    Auto,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum VerticalText {
    /// 270°: reads top to bottom
    Down,
    /// +90°: reads bottom to top
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum PdfVia {
    /// tablr's own typesetter: instant, no TeX needed (the LaTeX export is unaffected)
    Native,
    /// Render LaTeX and compile it (best typography)
    Latex,
    /// Render Markdown and convert it with pandoc
    Markdown,
}

pub const AFTER_HELP: &str = "\
EXAMPLES:
  tablr sales.xlsx --list-sheets
  tablr sales.xlsx -s Q3 --info
  tablr data.csv -c Name,Region,Revenue -w 'Revenue>=1000' -w 'Region~^(EU|US)$' --sort Revenue:desc -n 20
  tablr data.csv -c 1-3,Total --align l,c,c --decimals 2 --thousands -o table.md
  tablr data.xlsx -c Name..Score --caption 'Results' --label tab:results -f latex
  tablr data.xlsx --title 'Q3 Report' --striped -o report.pdf
  tablr data.xlsx --template article --landscape --fit -o wide.pdf
  tablr data.csv --pdf-via markdown -o table.pdf

ALIGNMENT (-a/--align):
  auto (default: numbers right, text left), or a comma list where bare l/r/c
  apply to columns by position and NAME=l|r|c targets one column, e.g.
  'l,r,c'  or  'Price=r,Name=c'.

";

#[derive(Parser)]
#[command(
    name = "tablr",
    version,
    about = "Turn Excel/CSV tables into well-aligned Markdown, LaTeX (ACM), HTML, CSV or PDF",
    after_help = format!("{AFTER_HELP}{}", filter::SYNTAX_HELP)
)]
pub struct Cli {
    /// Input file: .csv/.tsv/.txt, or .xlsx/.xlsm/.xlsb/.xls/.ods. Use '-' for CSV on stdin
    pub input: PathBuf,

    // ---- input
    /// Sheet name or 1-based index (spreadsheets; default: first sheet)
    #[arg(short, long, help_heading = "Input")]
    pub sheet: Option<String>,
    /// List sheet names and exit
    #[arg(long, help_heading = "Input")]
    pub list_sheets: bool,
    /// Show columns with inferred types and exit
    #[arg(long, help_heading = "Input")]
    pub info: bool,
    /// CSV delimiter (default: sniffed from the first line)
    #[arg(short, long, help_heading = "Input")]
    pub delimiter: Option<char>,
    /// First row is data, not headers (headers are left empty; use #1, #2, ... to refer to columns)
    #[arg(long, help_heading = "Input")]
    pub no_header: bool,
    /// Skip this many rows before the header
    #[arg(long, default_value_t = 0, help_heading = "Input")]
    pub skip: usize,
    /// Keep rows where every cell is empty
    #[arg(long, help_heading = "Input")]
    pub keep_empty: bool,

    // ---- selection
    /// Columns to show, in order: names, 1-based indexes, ranges (2-5, Name..City). '\,' escapes a comma
    #[arg(short, long, help_heading = "Selection")]
    pub columns: Option<String>,
    /// Columns to hide
    #[arg(short = 'x', long, help_heading = "Selection")]
    pub exclude: Option<String>,
    /// Row filter, e.g. 'Age>=30', 'City=Boston', 'Name~^A' (repeatable; see --help)
    #[arg(
        short = 'w',
        long = "where",
        value_name = "EXPR",
        help_heading = "Selection"
    )]
    pub filters: Vec<String>,
    /// Keep rows matching ANY filter instead of all
    #[arg(long, help_heading = "Selection")]
    pub any: bool,
    /// Case-insensitive text filters and sorting
    #[arg(short, long, help_heading = "Selection")]
    pub ignore_case: bool,
    /// Sort keys, e.g. 'Region,Revenue:desc'
    #[arg(long, help_heading = "Selection")]
    pub sort: Option<String>,
    /// Skip this many rows (after filtering and sorting)
    #[arg(long, default_value_t = 0, help_heading = "Selection")]
    pub offset: usize,
    /// Show at most this many rows
    #[arg(short = 'n', long, help_heading = "Selection")]
    pub limit: Option<usize>,

    // ---- presentation
    /// Column alignment: auto, 'l,r,c' or 'Name=c,Price=r'
    #[arg(short, long, default_value = "auto", help_heading = "Presentation")]
    pub align: String,
    /// Rename columns, e.g. 'rev=Revenue (USD)' (repeatable)
    #[arg(long, value_name = "OLD=NEW", help_heading = "Presentation")]
    pub rename: Vec<String>,
    /// Decimal places for numbers: '2' for all numeric columns, or per column 'Price=2,Rate=1'
    #[arg(long, value_name = "SPEC", help_heading = "Presentation")]
    pub decimals: Option<String>,
    /// Group thousands in numbers (1,234,567)
    #[arg(long, help_heading = "Presentation")]
    pub thousands: bool,
    /// Text to show in empty cells
    #[arg(long, value_name = "TEXT", help_heading = "Presentation")]
    pub empty: Option<String>,
    /// Truncate cells longer than this many characters
    #[arg(long, value_name = "N", help_heading = "Presentation")]
    pub max_width: Option<usize>,
    /// Prepend a row-number column
    #[arg(long, help_heading = "Presentation")]
    pub row_numbers: bool,
    /// Swap rows and columns: each record becomes a column, headed by its first value
    #[arg(long, help_heading = "Presentation")]
    pub transpose: bool,

    // ---- output
    /// Output format (default: from --output extension, else text)
    #[arg(short, long, value_enum, help_heading = "Output")]
    pub format: Option<Format>,
    /// Output file (default: stdout). A .pdf extension produces a PDF
    #[arg(short, long, help_heading = "Output")]
    pub output: Option<PathBuf>,
    /// Document title (standalone LaTeX/HTML, PDF, Markdown heading)
    #[arg(long, help_heading = "Output")]
    pub title: Option<String>,
    /// Table caption
    #[arg(long, help_heading = "Output")]
    pub caption: Option<String>,
    /// Emit a complete document (LaTeX/HTML) instead of a fragment
    #[arg(long, help_heading = "Output")]
    pub standalone: bool,
    /// Markdown without padding (smaller diffs)
    #[arg(long, help_heading = "Output")]
    pub compact: bool,

    // ---- latex
    /// Document class for standalone LaTeX and PDF
    #[arg(long, value_enum, default_value = "acm", help_heading = "LaTeX / PDF")]
    pub template: Template,
    /// acmart format when --template acm
    #[arg(
        long,
        value_enum,
        default_value = "sigconf",
        help_heading = "LaTeX / PDF"
    )]
    pub acm_format: AcmFormat,
    /// Table rule style
    #[arg(
        long,
        value_enum,
        default_value = "booktabs",
        help_heading = "LaTeX / PDF"
    )]
    pub latex_style: LatexStyle,
    /// LaTeX label, e.g. tab:results
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub label: Option<String>,
    /// Use longtable (breaks across pages; automatic in documents over 40 rows)
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub longtable: bool,
    /// Where a LaTeX fragment goes: here (where pasted; long tables continue in the next column and page) or float
    #[arg(long, value_enum, default_value = "here", help_heading = "LaTeX / PDF")]
    pub placement: render::Placement,
    /// Span both columns (table*) in two-column layouts
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub wide: bool,
    /// Fit wide tables to the page: auto (rotated headers, wrapped text, vertical short text, smaller font, landscape), rotate (also set short text vertically wherever it saves room), split (columns into parts across pages), scale, or none
    #[arg(
        long,
        value_enum,
        default_value = "auto",
        num_args = 0..=1,
        default_missing_value = "scale",
        help_heading = "LaTeX / PDF"
    )]
    pub fit: fit::FitMode,
    /// Alternate row shading
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub striped: bool,
    /// Table font size
    #[arg(long, value_enum, help_heading = "LaTeX / PDF")]
    pub font_size: Option<FontSize>,
    /// Fixed wrapping width for a column, e.g. 'Notes=5cm' (repeatable)
    #[arg(long, value_name = "COL=WIDTH", help_heading = "LaTeX / PDF")]
    pub col_width: Vec<String>,
    /// Table orientation: auto (landscape pages only when a standalone table needs it), portrait, or landscape (fragments get a rotated sidewaystable)
    #[arg(long, value_enum, default_value = "auto", help_heading = "LaTeX / PDF")]
    pub orientation: Orientation,
    /// Same as --orientation landscape
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub landscape: bool,
    /// With --fit split: leading columns repeated in every part (e.g. the name column)
    #[arg(
        long,
        default_value_t = 1,
        value_name = "N",
        help_heading = "LaTeX / PDF"
    )]
    pub repeat_columns: usize,
    /// Space on each side of every column (LaTeX \\tabcolsep, HTML cell padding), e.g. 3pt; default 5pt (ACM) / 6pt (article)
    #[arg(long, value_name = "LEN", help_heading = "LaTeX / PDF")]
    pub col_padding: Option<String>,
    /// Row spacing factor (LaTeX \\arraystretch, HTML vertical padding), e.g. 1.3; default 1
    #[arg(long, value_name = "N", help_heading = "LaTeX / PDF")]
    pub row_padding: Option<f64>,
    /// Set header text vertically: off (default; long headers wrap onto lines instead), on, or auto (when headers make the table too wide)
    #[arg(long, value_enum, default_value = "off", help_heading = "LaTeX / PDF")]
    pub rotate_headers: render::RotateHeaders,
    /// Direction of vertical cell text (--fit rotate): down (270°, reads top to bottom) or up (+90°, reads bottom to top)
    #[arg(long, value_enum, default_value = "down", help_heading = "LaTeX / PDF")]
    pub vertical_text: VerticalText,
    /// Environment for tables that break across pages (the browser's pdfTeX uses supertabular)
    #[arg(long, value_enum, default_value = "longtable", hide = true)]
    pub long_table_env: render::LongTableEnv,
    /// Page margin (article template)
    #[arg(long, default_value = "2cm", help_heading = "LaTeX / PDF")]
    pub margin: String,
    /// How to produce PDFs
    #[arg(
        long,
        value_enum,
        default_value = "latex",
        help_heading = "LaTeX / PDF"
    )]
    pub pdf_via: PdfVia,
    /// LaTeX engine (default: first found of xelatex, lualatex, pdflatex, tectonic)
    #[arg(long, value_enum, help_heading = "LaTeX / PDF")]
    pub pdf_engine: Option<crate::engine::Engine>,
    /// Also write the intermediate .tex/.md next to the PDF
    #[arg(long, help_heading = "LaTeX / PDF")]
    pub keep_source: bool,
}

/// Load the table from file contents already in memory (the browser build).
pub fn load_table_bytes(cli: &Cli, bytes: &[u8]) -> Result<Table> {
    reader::load_bytes(bytes, &cli.input, &load_options(cli))
}

fn load_options(cli: &Cli) -> reader::LoadOptions {
    reader::LoadOptions {
        sheet: cli.sheet.clone(),
        delimiter: cli.delimiter,
        no_header: cli.no_header,
        skip: cli.skip,
        keep_empty: cli.keep_empty,
    }
}

pub fn load_table(cli: &Cli) -> Result<Table> {
    reader::load(
        &cli.input,
        &reader::LoadOptions {
            sheet: cli.sheet.clone(),
            delimiter: cli.delimiter,
            no_header: cli.no_header,
            skip: cli.skip,
            keep_empty: cli.keep_empty,
        },
    )
}

/// Values that reach LaTeX unescaped must be plain lengths and labels.
pub fn validate(cli: &Cli) -> Result<()> {
    let length = regex::Regex::new(
        r"^\d*\.?\d+\s*(cm|mm|in|pt|bp|em|ex|\\linewidth|\\textwidth|\\columnwidth)$",
    )
    .unwrap();
    if !length.is_match(cli.margin.trim()) {
        bail!(
            "--margin must be a length such as 2cm or 0.75in, got '{}'",
            cli.margin
        );
    }
    if let Some(p) = &cli.col_padding {
        // Relative widths (\\linewidth) make no sense for padding.
        if !length.is_match(p.trim()) || p.contains('\\') {
            bail!("--col-padding must be a length such as 3pt or 0.4em, got '{p}'");
        }
    }
    if let Some(r) = cli.row_padding
        && !(0.5..=4.0).contains(&r)
    {
        bail!("--row-padding must be between 0.5 and 4 (1 is LaTeX's default), got {r}");
    }
    for spec in &cli.col_width {
        if let Some((_, w)) = spec.rsplit_once('=')
            && !length.is_match(w.trim())
        {
            bail!("--col-width needs a length such as 4cm or 0.3\\linewidth, got '{w}'");
        }
    }
    if let Some(l) = &cli.label
        && !l
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":._-/".contains(c))
    {
        bail!("--label may only contain letters, digits and : . _ - /, got '{l}'");
    }
    Ok(())
}

pub fn output_format(cli: &Cli) -> Format {
    cli.format
        .unwrap_or_else(|| infer_format(cli.output.as_deref()))
}

/// A rendered table, plus the LaTeX/Markdown a PDF was made from.
pub struct Converted {
    pub bytes: Vec<u8>,
    pub format: Format,
    pub source: Option<(String, &'static str)>,
    pub engine: Option<crate::engine::Engine>,
    /// What was changed to make a LaTeX table fit the page.
    pub fit_note: Option<String>,
}

/// Filter, sort, select and render a loaded table as the CLI options say.
pub fn convert(cli: &Cli, table: Table) -> Result<Converted> {
    let view = prepare(cli, table)?;
    render_view(cli, view)
}

/// Filter, sort, page, select, rename, transpose and format a table into the
/// view every renderer works from.
pub fn prepare(cli: &Cli, mut table: Table) -> Result<View> {
    let filters: Vec<Filter> = cli
        .filters
        .iter()
        .map(|f| Filter::parse(f, &table, cli.ignore_case))
        .collect::<Result<_>>()?;
    filter::apply(&mut table, &filters, cli.any);

    if let Some(s) = &cli.sort {
        let keys = parse_sort(&table.headers, s)?;
        table.sort_by(&keys, cli.ignore_case);
    }

    let end = cli
        .limit
        .map_or(usize::MAX, |n| cli.offset.saturating_add(n));
    table.rows = table
        .rows
        .drain(..)
        .enumerate()
        .filter(|(i, _)| *i >= cli.offset && *i < end)
        .map(|(_, r)| r)
        .collect();

    let mut cols: Vec<usize> = match &cli.columns {
        Some(spec) => parse_column_list(&table.headers, spec)?,
        None => (0..table.ncols()).collect(),
    };
    if let Some(spec) = &cli.exclude {
        let ex = parse_column_list(&table.headers, spec)?;
        cols.retain(|c| !ex.contains(c));
    }
    if cols.is_empty() {
        bail!("no columns selected");
    }
    table.select(&cols);

    for r in &cli.rename {
        let (old, new) = r
            .split_once('=')
            .with_context(|| format!("--rename expects OLD=NEW, got '{r}'"))?;
        let i = table.resolve_column(old)?;
        table.headers[i] = new.trim().to_string();
    }

    if cli.row_numbers {
        table.headers.insert(0, "#".into());
        for (i, r) in table.rows.iter_mut().enumerate() {
            let n = cli.offset + i + 1;
            r.insert(0, Cell::number(n as f64, n.to_string()));
        }
    }

    if cli.transpose {
        table = table.transpose();
    }

    build_view(&table, cli)
}

/// Render a prepared view in the requested format.
pub fn render_view(cli: &Cli, view: View) -> Result<Converted> {
    let format = output_format(cli);

    if format == Format::Pdf {
        #[cfg(not(target_arch = "wasm32"))]
        if cli.pdf_via != PdfVia::Native {
            return render_pdf(&view, cli);
        }
        return Ok(native_pdf(&view, cli));
    }

    let mut fit_note = None;
    let rendered = match format {
        Format::Text => render::text(&view, false),
        Format::Ascii => render::text(&view, true),
        Format::Markdown => render::markdown(&view, &markdown_options(cli)),
        Format::Latex => {
            let (tex, note) = latex_document(&view, cli, cli.standalone);
            fit_note = note;
            tex
        }
        Format::Html => render::html(
            &view,
            cli.caption.as_deref(),
            cli.title.as_deref(),
            cli.standalone,
            render::HtmlPadding {
                col: cli.col_padding.as_deref().map(str::trim),
                row: cli.row_padding,
                rotate_headers: cli.rotate_headers == render::RotateHeaders::On,
            },
        ),
        Format::Csv => render::csv(&view, b',')?,
        Format::Tsv => render::csv(&view, b'\t')?,
        Format::Pdf => unreachable!(),
    };
    Ok(Converted {
        bytes: rendered.into_bytes(),
        format,
        source: None,
        engine: None,
        fit_note,
    })
}

pub fn infer_format(output: Option<&Path>) -> Format {
    let ext = output
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "md" | "markdown" => Format::Markdown,
        "tex" | "latex" => Format::Latex,
        "html" | "htm" => Format::Html,
        "csv" => Format::Csv,
        "tsv" => Format::Tsv,
        "pdf" => Format::Pdf,
        _ => Format::Text,
    }
}

pub fn build_view(table: &Table, cli: &Cli) -> Result<View> {
    let mut decimals: Vec<Option<usize>> = vec![None; table.ncols()];
    if let Some(spec) = &cli.decimals {
        for item in split_list(spec) {
            let (col, n) = match item.rsplit_once('=') {
                Some((col, n)) => (Some(resolve_column(&table.headers, col)?), n),
                None => (None, item.as_str()),
            };
            let n: usize = n
                .trim()
                .parse()
                .with_context(|| format!("--decimals: '{n}' is not a number"))?;
            match col {
                Some(c) => decimals[c] = Some(n),
                None => decimals.iter_mut().for_each(|d| *d = Some(n)),
            }
        }
    }
    let first_data = usize::from(cli.row_numbers);
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(i, c)| {
                    let s = if c.is_empty() {
                        cli.empty.clone().unwrap_or_default()
                    } else if i < first_data {
                        c.text.clone()
                    } else {
                        c.formatted(decimals[i], cli.thousands)
                    };
                    match cli.max_width {
                        Some(w) => render::truncate(&s, w),
                        None => s,
                    }
                })
                .collect()
        })
        .collect();

    let mut aligns: Vec<Align> = (0..table.ncols())
        .map(|c| {
            if table.is_numeric_column(c) {
                Align::Right
            } else {
                Align::Left
            }
        })
        .collect();
    if cli.align.trim() != "auto" {
        let mut pos = 0;
        for item in split_list(&cli.align) {
            match item.rsplit_once('=') {
                Some((col, a)) => {
                    let i = resolve_column(&table.headers, col)?;
                    aligns[i] = parse_align(a)?;
                }
                None => {
                    if pos >= aligns.len() {
                        bail!(
                            "--align lists more columns than are selected ({})",
                            aligns.len()
                        );
                    }
                    if item != "auto" && item != "a" {
                        aligns[pos] = parse_align(&item)?;
                    }
                    pos += 1;
                }
            }
        }
    }

    let mut widths = vec![None; table.ncols()];
    for spec in &cli.col_width {
        let (col, w) = spec
            .rsplit_once('=')
            .with_context(|| format!("--col-width expects COL=WIDTH, got '{spec}'"))?;
        widths[resolve_column(&table.headers, col)?] = Some(w.trim().to_string());
    }

    Ok(View {
        rotate: vec![false; table.ncols()],
        rotate_cells: Vec::new(),
        header_lines: Vec::new(),
        headers: table.headers.clone(),
        rows,
        aligns,
        widths,
    })
}

pub fn parse_align(s: &str) -> Result<Align> {
    Align::from_str(s.trim(), true)
        .map_err(|_| anyhow::anyhow!("invalid alignment '{s}' (use l, r, c, left, right, center)"))
}

pub fn markdown_options(cli: &Cli) -> render::MarkdownOptions<'_> {
    render::MarkdownOptions {
        compact: cli.compact,
        caption: cli.caption.as_deref(),
        title: cli.title.as_deref(),
    }
}

pub fn latex_options(cli: &Cli, standalone: bool) -> render::LatexOptions<'_> {
    render::LatexOptions {
        template: cli.template,
        acm_format: cli.acm_format,
        wide: cli.wide,
        style: cli.latex_style,
        longtable: cli.longtable,
        scale: cli.fit == fit::FitMode::Scale,
        striped: cli.striped,
        font_size: cli.font_size,
        caption: cli.caption.as_deref(),
        label: cli.label.as_deref(),
        title: cli.title.as_deref(),
        standalone,
        landscape: cli.landscape || cli.orientation == Orientation::Landscape,
        margin: &cli.margin,
        continued: false,
        inline: false,
        placement: cli.placement,
        col_padding: cli.col_padding.as_deref().map(str::trim),
        row_padding: cli.row_padding,
        // Auto is decided by the fitter; without fitting it means off.
        long_env: cli.long_table_env,
        vertical_up: cli.vertical_text == VerticalText::Up,
        rotate_cells: match cli.fit {
            fit::FitMode::Rotate => render::CellRotation::Prefer,
            fit::FitMode::Auto | fit::FitMode::Split => render::CellRotation::Fallback,
            _ => render::CellRotation::Off,
        },
        rotate_headers: match cli.rotate_headers {
            render::RotateHeaders::On => render::RotateHeaders::On,
            render::RotateHeaders::Off => render::RotateHeaders::Off,
            render::RotateHeaders::Auto
                if matches!(
                    cli.fit,
                    fit::FitMode::Auto | fit::FitMode::Split | fit::FitMode::Rotate
                ) =>
            {
                render::RotateHeaders::Auto
            }
            render::RotateHeaders::Auto => render::RotateHeaders::Off,
        },
    }
}

/// LaTeX options with the fit plan applied (font size, wrap widths, landscape).
pub fn fitted<'a>(
    view: &View,
    cli: &'a Cli,
    standalone: bool,
) -> (View, render::LatexOptions<'a>, Option<String>) {
    let mut opts = latex_options(cli, standalone);
    let mut view = view.clone();
    if !matches!(
        cli.fit,
        fit::FitMode::Auto | fit::FitMode::Split | fit::FitMode::Rotate
    ) {
        return (view, opts, None);
    }
    // Only a standalone document turns its page on its own.
    let may_turn = standalone && cli.orientation == Orientation::Auto && !cli.landscape;
    let mut plan = fit::plan(&view, &opts, may_turn);
    // A fragment too wide for one column of a two-column paper spans both
    // (table*) rather than shrinking or losing columns to further parts.
    if !standalone
        && plan.scale
        && !opts.wide
        && !opts.landscape
        && cli.fit != fit::FitMode::Split
        && opts.template == Template::Acm
        && opts.acm_format.two_column()
    {
        let mut wide = latex_options(cli, standalone);
        wide.wide = true;
        let wide_plan = fit::plan(&view, &wide, false);
        if !wide_plan.scale || wide_plan.scale_factor > plan.scale_factor {
            opts.wide = true;
            plan = wide_plan;
            plan.note = if plan.note.is_empty() {
                "spans both columns".to_string()
            } else {
                format!("spans both columns; {}", plan.note)
            };
        }
    }
    opts.font_size = plan.font_size;
    opts.landscape = plan.landscape;
    opts.scale = plan.scale;
    // The plan picks which headers to rotate; On (all) stays as asked.
    if opts.rotate_headers != render::RotateHeaders::On {
        opts.rotate_headers = render::RotateHeaders::Off;
        if !plan.rotate_headers.is_empty() {
            view.rotate = plan.rotate_headers.clone();
        }
    }
    if !plan.rotate_cells.is_empty() {
        view.rotate_cells = plan.rotate_cells.clone();
    }
    if !plan.header_lines.is_empty() {
        view.header_lines = plan.header_lines.clone();
    }
    for (w, p) in view.widths.iter_mut().zip(&plan.widths) {
        if let Some(pt) = p {
            *w = Some(format!("{pt:.1}pt"));
        }
    }
    let note = (!plan.note.is_empty()).then_some(plan.note);
    (view, opts, note)
}

/// Scaling below this is unreadable; auto-fit splits the columns instead.
pub const MIN_READABLE_SCALE: f64 = 0.8;

/// A fragment (pasted into a paper) keeps its columns together, spanning both
/// columns and scaling, unless that leaves the text illegibly small.
pub const MIN_FRAGMENT_SCALE: f64 = 0.3;

/// The LaTeX for a table, fitted to the page. Wide tables are shrunk, wrapped
/// or turned; columns that still don't fit (or `--fit split`) continue in
/// further parts that repeat the key columns; rows that don't fit continue
/// on the next page (longtable). Nothing is clipped.
/// How a table is laid out: its parts (column splits), each fitted, and the
/// document options. LaTeX and the built-in PDF writer both follow this.
pub struct Layout<'a> {
    pub parts: Vec<(View, render::LatexOptions<'a>)>,
    pub doc: render::LatexOptions<'a>,
    pub notes: Vec<String>,
}

impl Layout<'_> {
    pub fn note(&self) -> Option<String> {
        (!self.notes.is_empty()).then(|| self.notes.join("; "))
    }
}

pub fn layout<'a>(view: &View, cli: &'a Cli, standalone: bool) -> Layout<'a> {
    let mut notes = Vec::new();
    let mut split = cli.fit == fit::FitMode::Split;
    let mut split_opts = latex_options(cli, standalone);
    if cli.fit == fit::FitMode::Auto {
        let (whole, opts, _) = fitted(view, cli, standalone);
        let too_tall = {
            let (h, page) = fit::table_height(&whole, &opts, standalone && cli.title.is_some());
            h > page
        };
        let factor = fit::plan(view, &opts, false).scale_factor;
        // A longtable can't be scaled at all, and a tiny table is unreadable:
        // put the columns that don't fit on the next page instead.
        // Fragments keep every column together (spanning both columns or
        // scaled); documents, with whole pages to fill, split instead.
        let unreadable = if standalone {
            too_tall || factor < MIN_READABLE_SCALE
        } else {
            factor < MIN_FRAGMENT_SCALE
        };
        if opts.scale && unreadable {
            split = true;
            split_opts.landscape = opts.landscape;
            split_opts.wide = opts.wide;
            split_opts.font_size = cli.font_size.or(Some(FontSize::Footnotesize));
        }
    }
    let groups = if split {
        fit::split_columns(view, &split_opts, cli.repeat_columns)
    } else {
        vec![(0..view.headers.len()).collect()]
    };
    if groups.len() > 1 {
        notes.push(format!("columns split into {} parts", groups.len()));
    }

    let mut parts = Vec::new();
    let mut doc_opts = latex_options(cli, standalone);
    for (i, cols) in groups.iter().enumerate() {
        let part = view.project(cols);
        let (part, mut opts, note) = fitted(&part, cli, standalone);
        if split {
            opts.landscape |= split_opts.landscape;
        }
        opts.continued = i > 0;
        let mut part_notes: Vec<String> = note.into_iter().collect();
        let (h, page) =
            fit::table_height(&part, &opts, i == 0 && standalone && cli.title.is_some());
        #[allow(clippy::single_range_in_vec_init)] // one run of rows
        let mut chunks = vec![0..part.rows.len()];
        if !opts.longtable && h > page * 0.95 {
            if render::flows(&opts) {
                // Set where it stands, its rows simply continue.
                part_notes.push("rows continue in the next column or page".into());
            } else if standalone {
                // Rows that don't fit continue on the next page.
                opts.longtable = true;
                part_notes.push("rows can continue on the next page".into());
            } else {
                // A fragment goes into someone else's paper, where longtable
                // may be missing (acmart) or impossible (two columns): the
                // rows continue in further tables instead.
                chunks = row_chunks(&part, &opts, page);
                part_notes.push(format!("rows continue over {} tables", chunks.len()));
            }
        }
        for n in part_notes {
            notes.push(if groups.len() > 1 {
                format!("part {}: {n}", i + 1)
            } else {
                n
            });
        }
        doc_opts.landscape |= opts.landscape;
        if chunks.len() == 1 {
            parts.push((part, opts));
        } else {
            for (k, rows) in chunks.into_iter().enumerate() {
                let mut o = opts.clone();
                o.continued = i > 0 || k > 0;
                o.inline = true;
                parts.push((part.rows_range(rows), o));
            }
        }
    }
    Layout {
        parts,
        doc: doc_opts,
        notes,
    }
}

/// Split a fragment's rows into runs that each fit a page (at least one row each).
fn row_chunks(v: &View, o: &render::LatexOptions, page: f64) -> Vec<std::ops::Range<usize>> {
    let n = v.rows.len();
    let fits =
        |r: std::ops::Range<usize>| fit::table_height(&v.rows_range(r), o, false).0 <= page * 0.92;
    let mut out = Vec::new();
    let mut start = 0;
    while start < n {
        // The longest run from `start` that fits.
        let (mut lo, mut hi) = (start + 1, n);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if fits(start..mid) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        out.push(start..lo);
        start = lo;
    }
    out
}

/// A PDF typeset by tablr itself (see [`crate::draw`]), following [`layout`].
pub fn native_pdf(view: &View, cli: &Cli) -> Converted {
    let layout = layout(view, cli, true);
    // Natively, fallback fonts come straight from TeX Live; the browser
    // registers the ones it fetched before converting.
    #[cfg(not(target_arch = "wasm32"))]
    for name in crate::draw::needed_fonts(&layout.parts, &layout.doc) {
        if let Some(data) = crate::pdf::tex_file(name) {
            crate::draw::register_font(name, data);
        }
    }
    let (bytes, missing) = crate::draw::document(&layout.parts, &layout.doc);
    let mut notes = layout.notes.clone();
    if !missing.is_empty() {
        notes.push(format!(
            "no font has {} (shown as ?)",
            missing.iter().collect::<String>()
        ));
    }
    Converted {
        bytes,
        format: Format::Pdf,
        source: None,
        engine: None,
        fit_note: (!notes.is_empty()).then(|| notes.join("; ")),
    }
}

/// The LaTeX for a table (see [`layout`]): a document when `standalone`.
pub fn latex_document(view: &View, cli: &Cli, standalone: bool) -> (String, Option<String>) {
    let layout = layout(view, cli, standalone);
    let bodies: Vec<render::Body> = layout
        .parts
        .iter()
        .map(|(v, o)| render::latex_body(v, o))
        .collect();
    let doc_opts = &layout.doc;
    // Parts follow each other; a part that doesn't fit the rest of a page moves on.
    let tex = bodies
        .iter()
        .map(|b| b.tex.as_str())
        .collect::<Vec<_>>()
        .join("\n\\bigskip\n");
    let tex = if standalone {
        let one_column = bodies.len() > 1 || bodies.iter().any(|b| b.long);
        render::document(&tex, one_column, doc_opts)
    } else {
        format!("{}{tex}", render::fragment_header(&tex, &bodies, doc_opts))
    };
    (tex, layout.note())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render_pdf(view: &View, cli: &Cli) -> Result<Converted> {
    let (_, opts, mut fit_note) = fitted(view, cli, true);
    let (source, ext, tex) = match cli.pdf_via {
        PdfVia::Native => unreachable!("handled by native_pdf"),
        PdfVia::Latex => {
            let (tex, note) = latex_document(view, cli, true);
            fit_note = note;
            (tex.clone(), "tex", tex)
        }
        PdfVia::Markdown => {
            // pandoc sizes the columns itself; take only font size and
            // orientation from the plan. The title goes in the wrapper.
            let md = render::markdown(
                view,
                &render::MarkdownOptions {
                    title: None,
                    ..markdown_options(cli)
                },
            );
            let body = render::wrap_group(&pdf::markdown_to_latex(&md)?, &opts);
            let tex = render::document(&body, true, &opts);
            (md, "md", tex)
        }
    };
    let (bytes, engine) = pdf::latex_to_pdf(&tex, cli.pdf_engine)?;
    Ok(Converted {
        bytes,
        format: Format::Pdf,
        source: Some((source, ext)),
        engine: Some(engine),
        fit_note,
    })
}

/// Per-column summary: name, inferred type, non-empty count, first value.
pub struct ColumnInfo {
    pub name: String,
    pub kind: &'static str,
    pub filled: usize,
    pub example: String,
}

pub fn column_info(table: &Table) -> Vec<ColumnInfo> {
    table
        .headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let filled: Vec<&Cell> = table
                .rows
                .iter()
                .map(|r| &r[i])
                .filter(|c| !c.is_empty())
                .collect();
            let numeric = filled.iter().filter(|c| c.num.is_some()).count();
            let kind = match (filled.len(), numeric) {
                (0, _) => "empty",
                (n, m) if n == m => "number",
                (_, 0) => "text",
                _ => "mixed",
            };
            ColumnInfo {
                name: h.clone(),
                kind,
                filled: filled.len(),
                example: filled
                    .first()
                    .map(|c| render::truncate(&c.text, 30))
                    .unwrap_or_default(),
            }
        })
        .collect()
}
