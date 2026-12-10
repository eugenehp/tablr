use clap::ValueEnum;
use std::fmt::Write;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Align {
    #[value(alias = "l")]
    Left,
    #[value(alias = "r")]
    Right,
    #[value(alias = "c")]
    Center,
}

/// The final, fully formatted table handed to the renderers.
#[derive(Clone)]
pub struct View {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub aligns: Vec<Align>,
    /// LaTeX column widths (e.g. `4cm`), enabling wrapped `p{}` columns.
    pub widths: Vec<Option<String>>,
    /// Headers set vertically (chosen per column by the fitter).
    pub rotate: Vec<bool>,
    /// Lines of vertical text per cell, `[row][column]`, 0 for horizontal
    /// (chosen by the fitter); empty when none are vertical.
    pub rotate_cells: Vec<Vec<u8>>,
    /// Lines a header is broken onto (0/1: one line), chosen by the fitter.
    pub header_lines: Vec<u8>,
}

impl View {
    /// The same table with only these columns, in this order.
    pub fn project(&self, cols: &[usize]) -> View {
        View {
            headers: cols.iter().map(|&c| self.headers[c].clone()).collect(),
            rows: self
                .rows
                .iter()
                .map(|r| cols.iter().map(|&c| r[c].clone()).collect())
                .collect(),
            aligns: cols.iter().map(|&c| self.aligns[c]).collect(),
            widths: cols.iter().map(|&c| self.widths[c].clone()).collect(),
            rotate: cols.iter().map(|&c| self.rotate[c]).collect(),
            header_lines: if self.header_lines.is_empty() {
                Vec::new()
            } else {
                cols.iter().map(|&c| self.header_lines[c]).collect()
            },
            rotate_cells: self
                .rotate_cells
                .iter()
                .map(|row| cols.iter().map(|&c| row[c]).collect())
                .collect(),
        }
    }

    /// The same table with only these rows.
    pub fn rows_range(&self, rows: std::ops::Range<usize>) -> View {
        View {
            rows: self.rows[rows.clone()].to_vec(),
            rotate_cells: if self.rotate_cells.is_empty() {
                Vec::new()
            } else {
                self.rotate_cells[rows].to_vec()
            },
            ..self.clone()
        }
    }

    /// Cell `(row, column)` is set vertically.
    pub fn is_vertical(&self, row: usize, col: usize) -> bool {
        self.vertical_lines(row, col) > 0
    }

    /// Lines of vertical text in cell `(row, column)` (0: horizontal).
    pub fn vertical_lines(&self, row: usize, col: usize) -> usize {
        self.rotate_cells.get(row).map_or(0, |r| r[col] as usize)
    }

    /// The header of column `col` as the lines it is set on.
    pub fn header_text_lines(&self, col: usize) -> Vec<String> {
        let k = self.header_lines.get(col).copied().unwrap_or(1).max(1) as usize;
        crate::fit::split_vertical(&self.headers[col], k)
    }

    /// Column has vertical cells (and so gets tight padding).
    pub fn has_vertical(&self, col: usize) -> bool {
        self.rotate_cells.iter().any(|r| r[col] > 0)
    }
}

fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

fn pad(s: &str, w: usize, align: Align) -> String {
    let gap = w.saturating_sub(width(s));
    let (l, r) = match align {
        Align::Left => (0, gap),
        Align::Right => (gap, 0),
        Align::Center => (gap / 2, gap - gap / 2),
    };
    format!("{}{s}{}", " ".repeat(l), " ".repeat(r))
}

/// Truncate to a display width, appending an ellipsis when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if width(s) <= max || max == 0 {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    out
}

fn column_widths(headers: &[String], rows: &[Vec<String>], min: usize) -> Vec<usize> {
    let mut w: Vec<usize> = headers.iter().map(|h| width(h).max(min)).collect();
    for row in rows {
        for (i, c) in row.iter().enumerate() {
            w[i] = w[i].max(width(c));
        }
    }
    w
}

// ---------------------------------------------------------------- Markdown

pub struct MarkdownOptions<'a> {
    pub compact: bool,
    pub caption: Option<&'a str>,
    pub title: Option<&'a str>,
}

fn escape_md(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace("\r\n", "<br>")
        .replace('\n', "<br>")
}

pub fn markdown(v: &View, o: &MarkdownOptions) -> String {
    let headers: Vec<String> = v.headers.iter().map(|h| escape_md(h)).collect();
    let rows: Vec<Vec<String>> = v
        .rows
        .iter()
        .map(|r| r.iter().map(|c| escape_md(c)).collect())
        .collect();
    let widths = if o.compact {
        vec![3; headers.len()]
    } else {
        column_widths(&headers, &rows, 3)
    };

    let line = |cells: &[String]| -> String {
        let parts: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if o.compact {
                    c.clone()
                } else {
                    pad(c, widths[i], v.aligns[i])
                }
            })
            .collect();
        format!("| {} |\n", parts.join(" | "))
    };

    let mut out = String::new();
    if let Some(t) = o.title {
        writeln!(out, "# {t}\n").unwrap();
    }
    out.push_str(&line(&headers));
    let seps: Vec<String> = widths
        .iter()
        .zip(&v.aligns)
        .map(|(&w, a)| match a {
            Align::Left => format!(":{}", "-".repeat(w - 1)),
            Align::Right => format!("{}:", "-".repeat(w - 1)),
            Align::Center => format!(":{}:", "-".repeat(w - 2)),
        })
        .collect();
    writeln!(out, "| {} |", seps.join(" | ")).unwrap();
    for r in &rows {
        out.push_str(&line(r));
    }
    if let Some(c) = o.caption {
        // Pandoc table caption syntax.
        writeln!(out, "\nTable: {c}").unwrap();
    }
    out
}

// ---------------------------------------------------------------- Plain text

pub fn text(v: &View, ascii: bool) -> String {
    let w = column_widths(&v.headers, &v.rows, 1);
    let (h, vbar, tl, tm, tr, ml, mm, mr, bl, bm, br) = if ascii {
        ('-', '|', '+', '+', '+', '+', '+', '+', '+', '+', '+')
    } else {
        ('─', '│', '┌', '┬', '┐', '├', '┼', '┤', '└', '┴', '┘')
    };
    let rule = |l: char, m: char, r: char| -> String {
        let segs: Vec<String> = w.iter().map(|&n| h.to_string().repeat(n + 2)).collect();
        format!("{l}{}{r}\n", segs.join(&m.to_string()))
    };
    let line = |cells: &[String], header: bool| -> String {
        let parts: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let a = if header { Align::Center } else { v.aligns[i] };
                format!(" {} ", pad(c, w[i], a))
            })
            .collect();
        format!("{vbar}{}{vbar}\n", parts.join(&vbar.to_string()))
    };
    let mut out = rule(tl, tm, tr);
    out.push_str(&line(&v.headers, true));
    out.push_str(&rule(ml, mm, mr));
    for r in &v.rows {
        out.push_str(&line(r, false));
    }
    out.push_str(&rule(bl, bm, br));
    out
}

// ---------------------------------------------------------------- LaTeX

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum LatexStyle {
    /// Publication style rules (\toprule, \midrule, \bottomrule)
    Booktabs,
    /// Full grid with vertical and horizontal lines
    Grid,
    /// Single rule under the header only
    Plain,
}

/// Setting short cell text vertically (270°) to free width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellRotation {
    Off,
    /// Only when wrapping alone can't make the table fit (fit auto).
    Fallback,
    /// Wherever it lowers the table (fit rotate).
    Prefer,
}

/// Where a LaTeX fragment goes in the paper.
#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Placement {
    /// Where it is pasted, rows continuing in the next column and page
    Here,
    /// A floating table LaTeX places itself (top of a column, a page of floats, ...)
    Float,
}

/// The environment for tables that break across pages.
#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum LongTableEnv {
    /// longtable: the standard for papers
    Longtable,
    /// supertabular: used by the in-browser pdfTeX, whose longtable fails past two page breaks
    Supertabular,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum RotateHeaders {
    /// Rotate when headers are what makes the table too wide (with --fit auto)
    Auto,
    /// Always set header text vertically
    On,
    /// Never rotate headers
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum FontSize {
    Tiny,
    Scriptsize,
    Footnotesize,
    Small,
    Normalsize,
    Large,
}

impl FontSize {
    pub fn command(self) -> &'static str {
        match self {
            FontSize::Tiny => "\\tiny",
            FontSize::Scriptsize => "\\scriptsize",
            FontSize::Footnotesize => "\\footnotesize",
            FontSize::Small => "\\small",
            FontSize::Normalsize => "\\normalsize",
            FontSize::Large => "\\large",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum Template {
    /// ACM `acmart` class (built with `nonacm`: no copyright block or ACM reference format)
    Acm,
    /// Plain LaTeX `article` class
    Article,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum AcmFormat {
    /// Conference proceedings (two-column)
    Sigconf,
    /// SIGPLAN proceedings (two-column)
    Sigplan,
    /// Small journal format (one-column)
    Acmsmall,
    /// Large journal format (one-column)
    Acmlarge,
    /// ACM TOG journal (two-column)
    Acmtog,
    /// Single-column review manuscript
    Manuscript,
}

impl AcmFormat {
    pub fn name(self) -> &'static str {
        match self {
            AcmFormat::Sigconf => "sigconf",
            AcmFormat::Sigplan => "sigplan",
            AcmFormat::Acmsmall => "acmsmall",
            AcmFormat::Acmlarge => "acmlarge",
            AcmFormat::Acmtog => "acmtog",
            AcmFormat::Manuscript => "manuscript",
        }
    }

    pub fn two_column(self) -> bool {
        matches!(
            self,
            AcmFormat::Sigconf | AcmFormat::Sigplan | AcmFormat::Acmtog
        )
    }
}

#[derive(Clone)]
pub struct LatexOptions<'a> {
    pub template: Template,
    pub acm_format: AcmFormat,
    /// Span both columns (`table*`) in two-column layouts.
    pub wide: bool,
    pub style: LatexStyle,
    pub longtable: bool,
    /// Scale the table down to the line width when it is wider (not for longtables).
    pub scale: bool,
    pub striped: bool,
    pub font_size: Option<FontSize>,
    pub caption: Option<&'a str>,
    pub label: Option<&'a str>,
    pub title: Option<&'a str>,
    pub standalone: bool,
    /// Landscape: the page itself for standalone documents; a rotated table
    /// (`sidewaystable` / `pdflscape`) in fragments.
    pub landscape: bool,
    pub margin: &'a str,
    /// This table continues an earlier one (a column split): reuse its number
    /// and mark the caption "(continued)".
    pub continued: bool,
    /// A fragment placed where it stands instead of floating (a table whose
    /// rows continue in further tables, which must stay in order).
    pub inline: bool,
    pub placement: Placement,
    /// Space on each side of every column (`\\tabcolsep`), e.g. `3pt`.
    pub col_padding: Option<&'a str>,
    /// Row spacing factor (`\\arraystretch`), 1.0 = LaTeX default.
    pub row_padding: Option<f64>,
    /// Header text set vertically (`\\rotatebox{90}`); only `On` rotates here,
    /// the fitter turns `Auto` into `On` or `Off`.
    pub rotate_headers: RotateHeaders,
    pub long_env: LongTableEnv,
    pub rotate_cells: CellRotation,
    /// Vertical cell text reads bottom to top (+90°) instead of top to bottom.
    pub vertical_up: bool,
}

/// Symbols pdfTeX can't take as text, written as LaTeX commands every engine
/// understands (text mode via \ensuremath).
fn latex_symbol(c: char) -> Option<&'static str> {
    Some(match c {
        '≥' | '⩾' => r"\ensuremath{\geq}",
        '≤' | '⩽' => r"\ensuremath{\leq}",
        '≠' => r"\ensuremath{\neq}",
        '≈' => r"\ensuremath{\approx}",
        '≡' => r"\ensuremath{\equiv}",
        '∼' => r"\ensuremath{\sim}",
        '−' => r"\ensuremath{-}",
        '∓' => r"\ensuremath{\mp}",
        '∞' => r"\ensuremath{\infty}",
        '√' => r"\ensuremath{\surd}",
        '∑' => r"\ensuremath{\sum}",
        '∏' => r"\ensuremath{\prod}",
        '∫' => r"\ensuremath{\int}",
        '∂' => r"\ensuremath{\partial}",
        '∆' => r"\ensuremath{\Delta}",
        '∇' => r"\ensuremath{\nabla}",
        '∈' => r"\ensuremath{\in}",
        '∉' => r"\ensuremath{\notin}",
        '⊂' => r"\ensuremath{\subset}",
        '⊆' => r"\ensuremath{\subseteq}",
        '∪' => r"\ensuremath{\cup}",
        '∩' => r"\ensuremath{\cap}",
        '∧' => r"\ensuremath{\wedge}",
        '∨' => r"\ensuremath{\vee}",
        '∀' => r"\ensuremath{\forall}",
        '∃' => r"\ensuremath{\exists}",
        '∅' => r"\ensuremath{\emptyset}",
        '∝' => r"\ensuremath{\propto}",
        '′' => r"\ensuremath{'}",
        '″' => r"\ensuremath{''}",
        '→' => r"\ensuremath{\rightarrow}",
        '←' => r"\ensuremath{\leftarrow}",
        '↔' => r"\ensuremath{\leftrightarrow}",
        '↑' => r"\ensuremath{\uparrow}",
        '↓' => r"\ensuremath{\downarrow}",
        '⇒' => r"\ensuremath{\Rightarrow}",
        '⇐' => r"\ensuremath{\Leftarrow}",
        '⇔' => r"\ensuremath{\Leftrightarrow}",
        '✓' | '✔' | '☑' => r"\ensuremath{\checkmark}",
        '✗' | '✘' | '✕' | '✖' => r"\ensuremath{\times}",
        '★' | '☆' | '⭐' => r"\ensuremath{\star}",
        '·' | '⋅' => r"\ensuremath{\cdot}",
        '∘' => r"\ensuremath{\circ}",
        'α' => r"\ensuremath{\alpha}",
        'β' => r"\ensuremath{\beta}",
        'γ' => r"\ensuremath{\gamma}",
        'δ' => r"\ensuremath{\delta}",
        'ε' => r"\ensuremath{\varepsilon}",
        'ζ' => r"\ensuremath{\zeta}",
        'η' => r"\ensuremath{\eta}",
        'θ' => r"\ensuremath{\theta}",
        'ι' => r"\ensuremath{\iota}",
        'κ' => r"\ensuremath{\kappa}",
        'λ' => r"\ensuremath{\lambda}",
        'μ' => r"\ensuremath{\mu}",
        'ν' => r"\ensuremath{\nu}",
        'ξ' => r"\ensuremath{\xi}",
        'π' => r"\ensuremath{\pi}",
        'ρ' => r"\ensuremath{\rho}",
        'σ' | 'ς' => r"\ensuremath{\sigma}",
        'τ' => r"\ensuremath{\tau}",
        'υ' => r"\ensuremath{\upsilon}",
        'φ' => r"\ensuremath{\varphi}",
        'χ' => r"\ensuremath{\chi}",
        'ψ' => r"\ensuremath{\psi}",
        'ω' => r"\ensuremath{\omega}",
        'Γ' => r"\ensuremath{\Gamma}",
        'Δ' => r"\ensuremath{\Delta}",
        'Θ' => r"\ensuremath{\Theta}",
        'Λ' => r"\ensuremath{\Lambda}",
        'Ξ' => r"\ensuremath{\Xi}",
        'Π' => r"\ensuremath{\Pi}",
        'Σ' => r"\ensuremath{\Sigma}",
        'Υ' => r"\ensuremath{\Upsilon}",
        'Φ' => r"\ensuremath{\Phi}",
        'Ψ' => r"\ensuremath{\Psi}",
        'Ω' => r"\ensuremath{\Omega}",
        _ => return None,
    })
}

/// How a character reaches LaTeX.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    /// pdfTeX sets it directly (Latin, common punctuation).
    Text,
    /// Chinese, Japanese, Korean: xeCJK under XeLaTeX.
    Cjk,
    Emoji,
    /// Hebrew, Arabic: set right to left under XeLaTeX.
    Rtl,
    /// Anything else: a broad fallback font under XeLaTeX.
    Other,
}

/// Latin letters LaTeX's utf8 support (T1/TS1) doesn't define.
pub const PDFTEX_UNSET: &[char] = &['Ħ', 'ħ', 'ĸ', 'Ŀ', 'ŀ', 'ŉ', 'Ŧ', 'ŧ', 'ſ'];

fn script(c: char) -> Script {
    if PDFTEX_UNSET.contains(&c) {
        return Script::Other;
    }
    match c as u32 {
        0x00..=0x17F => Script::Text,
        0x2010..=0x203A | 0x20AC | 0x2122 => Script::Text,
        0x1100..=0x11FF
        | 0x2E80..=0x2FDF
        | 0x3000..=0x30FF
        | 0x3130..=0x318F
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFFEF => Script::Cjk,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F | 0x200D => Script::Emoji,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => Script::Rtl,
        _ => Script::Other,
    }
}

pub fn escape_latex(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let mut run_script = Script::Text;
    // Text pdfTeX can't set goes in \tablrcjk{..}, \tablremoji{..} or
    // \tablrother{..}: set by XeLaTeX, shown as '?' by pdfLaTeX (see `document`).
    let flush = |out: &mut String, run: &mut String, script: Script| {
        if run.is_empty() {
            return;
        }
        let cmd = match script {
            Script::Cjk => "tablrcjk",
            Script::Emoji => "tablremoji",
            Script::Rtl => "tablrrtl",
            _ => "tablrother",
        };
        if script == Script::Rtl {
            // XeTeX shapes each word right to left itself; the words of a
            // right-to-left run still need laying out last-to-first.
            let words: Vec<&str> = run.split(' ').rev().collect();
            out.push_str(&format!("\\{cmd}{{{}}}", words.join(" ")));
        } else {
            out.push_str(&format!("\\{cmd}{{{run}}}"));
        }
        run.clear();
    };
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        // Spaces between right-to-left words stay in the run, so the words
        // keep their right-to-left order.
        if c == ' '
            && run_script == Script::Rtl
            && !run.is_empty()
            && chars[i + 1..]
                .iter()
                .find(|c| **c != ' ')
                .is_some_and(|&n| script(n) == Script::Rtl)
        {
            run.push(c);
            continue;
        }
        if let Some(cmd) = latex_symbol(c) {
            flush(&mut out, &mut run, run_script);
            // The character itself under XeLaTeX, the command under pdfLaTeX.
            out.push_str(&format!("\\tablrsym{{{c}}}{{{cmd}}}"));
            continue;
        }
        let sc = script(c);
        if sc == Script::Other {
            // One at a time, so XeLaTeX can check each against the main font.
            flush(&mut out, &mut run, run_script);
            out.push_str(&format!("\\tablrother{{{c}}}"));
            continue;
        }
        if sc != Script::Text {
            if sc != run_script {
                flush(&mut out, &mut run, run_script);
                run_script = sc;
            }
            run.push(c);
            continue;
        }
        flush(&mut out, &mut run, run_script);
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '<' => out.push_str("\\textless{}"),
            '>' => out.push_str("\\textgreater{}"),
            '\n' => out.push(' '),
            // A soft hyphen is a hint for a layout engine LaTeX already is.
            '\r' | '\u{00ad}' => {}
            _ => out.push(c),
        }
    }
    flush(&mut out, &mut run, run_script);
    out
}

/// Turn cell content vertical. Down (270°, the default) reads top to bottom
/// from the top of the row; up (+90°) reads bottom to top, ending at the top.
fn vertical_text(inner: &str, up: bool) -> String {
    if up {
        // Raised so it stands in the row like the top-to-bottom version hangs.
        format!("\\raisebox{{\\dimexpr1.6ex-\\height\\relax}}{{\\rotatebox{{90}}{{{inner}}}}}")
    } else {
        format!("\\raisebox{{1.6ex}}{{\\rotatebox{{-90}}{{{inner}}}}}")
    }
}

/// Padding (pt, each side) of a column holding vertical text.
pub const VERTICAL_SEP_PT: f64 = 1.5;

/// One rendered table, without the document around it.
pub struct Body {
    pub tex: String,
    pub rotated_headers: bool,
    pub long: bool,
    pub scaled: bool,
    pub rotated: bool,
}

/// A single table: a complete document when `o.standalone`, else a fragment.
pub fn latex(v: &View, o: &LatexOptions) -> String {
    let b = latex_body(v, o);
    if o.standalone {
        document(&b.tex, b.long, o)
    } else {
        format!(
            "{}{}",
            fragment_header(&b.tex, std::slice::from_ref(&b), o),
            b.tex
        )
    }
}

/// A fragment set where it stands as a TeX \\halign, whose rows break across
/// columns and pages (two-column papers included) with only kernel commands.
/// Not for what needs a box around the whole table: scaling, rotation,
/// stripes, or spanning both columns.
pub fn flows(o: &LatexOptions) -> bool {
    !o.standalone
        && o.placement == Placement::Here
        && !o.landscape
        && !o.scale
        && !o.longtable
        && !o.striped
        && !(o.wide && o.template == Template::Acm && o.acm_format.two_column())
}

/// Render one table (tabular or longtable, captioned, maybe rotated).
pub fn latex_body(v: &View, o: &LatexOptions) -> Body {
    let n = v.headers.len();
    // Whether a table needs to break across pages is decided from its
    // estimated height (see fit::table_height), not here.
    let use_long = o.longtable;
    let grid = o.style == LatexStyle::Grid;
    // Fragments are pasted into someone else's paper, so they use only what
    // acmart (or article with graphicx) has: wrapped columns are plain p{}
    // with the alignment inside each cell, and rows end in \tabularnewline.
    let frag = !o.standalone;
    let flow = flows(o);
    let eol = if flow {
        "\\cr"
    } else if frag {
        "\\tabularnewline"
    } else {
        "\\\\"
    };
    let ragged = |a: Align| match a {
        Align::Left => "\\raggedright",
        Align::Right => "\\raggedleft",
        Align::Center => "\\centering",
    };
    // Alignment for a cell of a wrapped column in a fragment.
    let cell_align = |c: usize, t: String| {
        if frag && v.widths[c].is_some() && !t.is_empty() {
            format!("{} {t}", ragged(v.aligns[c]))
        } else {
            t
        }
    };

    let specs: Vec<String> = v
        .aligns
        .iter()
        .zip(&v.widths)
        .map(|(a, w)| match w {
            Some(w) if frag => format!("p{{{w}}}"),
            Some(w) => format!(">{{{}\\arraybackslash}}p{{{w}}}", ragged(*a)),
            None => match a {
                Align::Left => "l",
                Align::Right => "r",
                Align::Center => "c",
            }
            .to_string(),
        })
        .collect();
    // Columns of vertical text need little padding: it is narrow and runs
    // along the row, so give the room to the other columns.
    let specs: Vec<String> = specs
        .into_iter()
        .enumerate()
        .map(|(c, spec)| {
            if v.has_vertical(c) {
                format!(
                    "@{{\\hspace{{{VERTICAL_SEP_PT}pt}}}}{spec}@{{\\hspace{{{VERTICAL_SEP_PT}pt}}}}"
                )
            } else {
                spec
            }
        })
        .collect();
    let colspec = if grid {
        format!("|{}|", specs.join("|"))
    } else {
        specs.join("")
    };

    let (top, mid, bottom, between) = match o.style {
        LatexStyle::Booktabs => ("\\toprule", "\\midrule", "\\bottomrule", ""),
        LatexStyle::Grid => ("\\hline", "\\hline", "\\hline", "\\hline"),
        LatexStyle::Plain => ("", "\\hline", "", ""),
    };
    // In a flowing table, rules are rows of leaders across the table's own
    // width (a \\noalign rule would span the whole line). No break around
    // them, except after rules between body rows.
    let flow_rule = |width: &str, above: &str, below: &str, keep_after: bool| {
        format!(
            "\\noalign{{\\nobreak{above}}}\\multispan{{{n}}}\\leaders\\hrule height{width}\\hfill\\cr\n{}",
            if keep_after || !below.is_empty() {
                format!("\\noalign{{\\nobreak{below}}}\n")
            } else {
                String::new()
            }
        )
    };
    let flow_rules = |kind: &str| -> String {
        match kind {
            "\\toprule" => flow_rule(
                "\\heavyrulewidth",
                "\\vskip\\abovetopsep",
                "\\vskip\\belowrulesep",
                true,
            ),
            "\\midrule" => flow_rule(
                "\\lightrulewidth",
                "\\vskip\\aboverulesep",
                "\\vskip\\belowrulesep",
                true,
            ),
            "\\bottomrule" => flow_rule(
                "\\heavyrulewidth",
                "\\vskip\\aboverulesep",
                "\\vskip\\belowbottomsep",
                true,
            ),
            "\\hline" => flow_rule("\\arrayrulewidth", "", "", true),
            _ => String::new(),
        }
    };
    let between_flow = if between.is_empty() {
        String::new()
    } else {
        flow_rule("\\arrayrulewidth", "", "", false)
    };
    let between = if flow {
        between_flow.trim_end()
    } else {
        between
    };
    let header_row = format!(
        "{} {eol}",
        v.headers
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let rotate = o.rotate_headers == RotateHeaders::On || v.rotate[i];
                let lines = v.header_text_lines(i);
                let h = if lines.len() > 1 && !rotate {
                    // Broken onto lines, bottom-aligned, in the column's alignment.
                    let a = match v.aligns[i] {
                        Align::Left => "l",
                        Align::Right => "r",
                        Align::Center => "c",
                    };
                    let rows: Vec<String> = lines
                        .iter()
                        .map(|l| format!("\\textbf{{{}}}", escape_latex(l)))
                        .collect();
                    return cell_align(
                        i,
                        format!(
                            "\\begin{{tabular}}[b]{{@{{}}{a}@{{}}}}{}\\end{{tabular}}",
                            rows.join("\\\\")
                        ),
                    );
                } else {
                    format!("\\textbf{{{}}}", escape_latex(h))
                };
                if rotate && !h.is_empty() {
                    // Reads bottom to top, standing on the header's baseline.
                    format!("\\rotatebox{{90}}{{{h}}}")
                } else {
                    cell_align(i, h)
                }
            })
            .collect::<Vec<_>>()
            .join(" & ")
    );
    let mut body = String::new();
    for (i, r) in v.rows.iter().enumerate() {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(c, text)| {
                let t = escape_latex(text);
                let k = v.vertical_lines(i, c);
                if k > 0 && !t.is_empty() {
                    // A phrase may take up to three lines, side by side once turned.
                    let lines = crate::fit::split_vertical(text, k);
                    let inner = if lines.len() == 1 {
                        t
                    } else {
                        let rows: Vec<String> = lines.iter().map(|l| escape_latex(l)).collect();
                        format!(
                            "\\begin{{tabular}}[b]{{@{{}}l@{{}}}}{}\\end{{tabular}}",
                            rows.join("\\\\")
                        )
                    };
                    vertical_text(&inner, o.vertical_up)
                } else {
                    cell_align(c, t)
                }
            })
            .collect();
        writeln!(body, "{} {eol}", cells.join(" & ")).unwrap();
        if !between.is_empty() && i + 1 < v.rows.len() {
            writeln!(body, "{between}").unwrap();
        }
    }
    let rule = |s: &str| {
        if s.is_empty() {
            String::new()
        } else {
            format!("{s}\n")
        }
    };

    // A continuation reuses the number of the table it continues.
    let back = if o.continued && o.caption.is_some() {
        "\\addtocounter{table}{-1}\n"
    } else {
        ""
    };
    let caption = o.caption.map(|c| {
        let c = escape_latex(c);
        if o.continued {
            format!("{c} (continued)")
        } else {
            c
        }
    });
    let label = o.label.filter(|_| !o.continued);
    // Fragments rotate the table itself; standalone documents turn the page.
    let rotated = o.landscape && !o.standalone;
    let mut floated = false;

    let mut t = String::new();
    if flow {
        t = flow_table(
            v,
            o,
            &header_row,
            &body,
            &flow_rules(top),
            &flow_rules(mid),
            &flow_rules(bottom),
        );
        let mut c = format!(
            "\\par\\addvspace{{\\intextsep}}\n\\begingroup\n{}",
            group_prefix(o)
        );
        if caption.is_some() || label.is_some() {
            // Kept with the first rows; \\caption works wherever \\@captype is set.
            c.push_str("\\noindent\\begin{minipage}{\\linewidth}\n\\expandafter\\def\\csname @captype\\endcsname{table}%\n");
            c.push_str(back);
            if let Some(cap) = &caption {
                writeln!(c, "\\caption{{{cap}}}").unwrap();
            }
            if let Some(l) = label {
                writeln!(c, "\\label{{{l}}}").unwrap();
            }
            c.push_str("\\end{minipage}\\par\\nobreak\n");
        }
        t = format!("{c}{t}\\endgroup\n\\par\\addvspace{{\\intextsep}}\n");
        floated = true;
    } else if use_long && o.long_env == LongTableEnv::Supertabular {
        // Same layout as the longtable below: first header, repeated header,
        // "continued" footer, closing rule.
        let head = format!("{}{header_row}\n{}", rule(top), rule(mid));
        writeln!(t, "\\tablefirsthead{{{head}}}").unwrap();
        writeln!(t, "\\tablehead{{{head}}}").unwrap();
        writeln!(
            t,
            "\\tabletail{{{}\\multicolumn{{{n}}}{{r}}{{\\emph{{continued on next page}}}} \\\\}}",
            rule(mid)
        )
        .unwrap();
        writeln!(t, "\\tablelasttail{{{}}}", rule(bottom)).unwrap();
        t.push_str(back);
        if let Some(c) = &caption {
            let lab = label.map(|l| format!("\\label{{{l}}}")).unwrap_or_default();
            writeln!(t, "\\topcaption{{{c}}}{lab}").unwrap();
        }
        writeln!(t, "\\begin{{center}}\n\\begin{{supertabular}}{{{colspec}}}").unwrap();
        t.push_str(&body);
        t.push_str("\\end{supertabular}\n\\end{center}\n");
    } else if use_long {
        t.push_str(back);
        writeln!(t, "\\begin{{longtable}}{{{colspec}}}").unwrap();
        if caption.is_some() || label.is_some() {
            let cap = caption.clone().unwrap_or_default();
            let lab = label.map(|l| format!("\\label{{{l}}}")).unwrap_or_default();
            writeln!(t, "\\caption{{{cap}}}{lab} \\\\").unwrap();
        }
        let head = format!("{}{header_row}\n{}", rule(top), rule(mid));
        write!(t, "{head}\\endfirsthead\n{head}\\endhead\n").unwrap();
        writeln!(
            t,
            "{}\\multicolumn{{{n}}}{{r}}{{\\emph{{continued on next page}}}} \\\\\n\\endfoot\n{}\\endlastfoot",
            rule(mid),
            rule(bottom)
        )
        .unwrap();
        t.push_str(&body);
        t.push_str("\\end{longtable}\n");
        if rotated {
            // pdflscape turns the pages the table runs over.
            t = format!("\\begin{{landscape}}\n{t}\\end{{landscape}}\n");
        }
    } else {
        writeln!(t, "\\begin{{tabular}}{{{colspec}}}").unwrap();
        write!(t, "{}{header_row}\n{}", rule(top), rule(mid)).unwrap();
        t.push_str(&body);
        t.push_str(&rule(bottom));
        t.push_str("\\end{tabular}\n");
        if o.scale && frag {
            // Shrunk to the line width only when wider (graphicx, no adjustbox).
            t = format!(
                "\\setbox0=\\hbox{{%\n{t}}}%\n\\ifdim\\wd0>\\linewidth\\resizebox{{\\linewidth}}{{!}}{{\\usebox0}}\\else\\usebox0\\fi\n"
            );
        } else if o.scale {
            t = format!("\\begin{{adjustbox}}{{max width=\\linewidth}}\n{t}\\end{{adjustbox}}\n");
        }
        if o.standalone {
            // The document holds nothing but tables, so place them where they
            // are instead of floating them (a float may drift to another page).
            let mut c = format!("\\begin{{center}}\n{back}");
            if let Some(cap) = &caption {
                writeln!(c, "\\captionof{{table}}{{{cap}}}").unwrap();
            }
            if let Some(l) = label {
                writeln!(c, "\\label{{{l}}}").unwrap();
            }
            t = format!("{c}{t}\\end{{center}}\n");
        } else if (o.inline || (frag && o.placement == Placement::Here))
            && !rotated
            && !(o.wide && o.template == Template::Acm && o.acm_format.two_column())
        {
            // Kept together and in order; moves to the next column or page
            // when it doesn't fit. \caption works wherever \@captype is set.
            let mut c = format!(
                "\\par\\noindent\\begin{{minipage}}{{\\linewidth}}\n\\centering\n{}{back}",
                group_prefix(o)
            );
            floated = true;
            if let Some(cap) = &caption {
                writeln!(
                    c,
                    "\\expandafter\\def\\csname @captype\\endcsname{{table}}%\n\\caption{{{cap}}}"
                )
                .unwrap();
            }
            if let Some(l) = label {
                writeln!(c, "\\label{{{l}}}").unwrap();
            }
            t = format!("{c}{t}\\end{{minipage}}\\par\n");
        } else if rotated {
            // A page of its own, turned with \rotatebox (graphicx) rather than
            // sidewaystable, which needs the rotating package.
            let two_col = o.template == Template::Acm && o.acm_format.two_column();
            let env = if o.wide || two_col { "table*" } else { "table" };
            let mut f = format!(
                "\\begin{{{env}}}[p]\n\\centering\n\\rotatebox{{90}}{{\\begin{{minipage}}{{\\textheight}}\n\\centering\n{}{back}",
                group_prefix(o)
            );
            floated = true;
            if let Some(c) = &caption {
                writeln!(f, "\\caption{{{c}}}").unwrap();
            }
            if let Some(l) = label {
                writeln!(f, "\\label{{{l}}}").unwrap();
            }
            t = format!("{f}{t}\\end{{minipage}}}}\n\\end{{{env}}}\n");
        } else if caption.is_some() || label.is_some() {
            let env = if o.wide { "table*" } else { "table" };
            let place = "[htbp]";
            // ACM style (and good practice generally): caption above the table.
            // Floats reset to \\normalsize, so size and striping go inside.
            let mut f = format!(
                "\\begin{{{env}}}{place}\n\\centering\n{}{back}",
                group_prefix(o)
            );
            floated = true;
            if let Some(c) = &caption {
                writeln!(f, "\\caption{{{c}}}").unwrap();
            }
            if let Some(l) = label {
                writeln!(f, "\\label{{{l}}}").unwrap();
            }
            t = format!("{f}{t}\\end{{{env}}}\n");
        }
    }

    Body {
        rotated_headers: o.rotate_headers == RotateHeaders::On
            || v.rotate.iter().any(|&r| r)
            || v.rotate_cells.iter().flatten().any(|&r| r > 0),
        tex: if floated { t } else { wrap_group(&t, o) },
        long: use_long,
        scaled: o.scale && !use_long,
        rotated,
    }
}

/// The \\halign of a flowing table: centred, rows that break across columns
/// and pages, columns padded like tabular's (struts, \\tabcolsep, p{} boxes).
fn flow_table(
    v: &View,
    o: &LatexOptions,
    header_row: &str,
    body: &str,
    top: &str,
    mid: &str,
    bottom: &str,
) -> String {
    let n = v.headers.len();
    let grid = o.style == LatexStyle::Grid;
    let height = "\\arraystretch\\ht\\strutbox";
    let depth = "\\arraystretch\\dp\\strutbox";
    let strut = format!("\\vrule height{height} depth{depth} width0pt");
    let templates: Vec<String> = (0..n)
        .map(|c| {
            let pad = if v.has_vertical(c) {
                format!("\\hskip{VERTICAL_SEP_PT}pt")
            } else {
                "\\hskip\\tabcolsep".to_string()
            };
            let inner = match &v.widths[c] {
                // As tabular's p{}: a top-aligned paragraph box with struts.
                Some(w) => format!(
                    "\\vtop\\bgroup\\hsize={w}\\relax\\linewidth\\hsize\\csname @arrayparboxrestore\\endcsname\\everypar{{\\vrule height{height} width0pt\\everypar{{}}}}#\\ifhmode\\unskip\\vrule depth{depth} width0pt\\fi\\par\\egroup"
                ),
                None => match v.aligns[c] {
                    Align::Left => format!("{strut}#\\hfil"),
                    Align::Right => format!("\\hfil{strut}#"),
                    Align::Center => format!("\\hfil{strut}#\\hfil"),
                },
            };
            let rule = if grid { "\\vrule width\\arrayrulewidth" } else { "" };
            let left = if c == 0 { rule } else { "" };
            format!("{left}{pad}{inner}{pad}{rule}")
        })
        .collect();
    let mut t = String::new();
    // Rows touch, as in tabular; the space between them is where columns
    // and pages may break.
    t.push_str("\\baselineskip=0pt \\lineskip=0pt \\lineskiplimit=0pt\n");
    writeln!(
        t,
        "\\tabskip=0pt plus 1fil\n\\halign to\\linewidth{{\\tabskip=0pt\n{}\\tabskip=0pt plus 1fil\\cr",
        templates.join("&\n")
    )
    .unwrap();
    t.push_str(top);
    writeln!(t, "{header_row}").unwrap();
    t.push_str(mid);
    t.push_str(body);
    t.push_str(bottom);
    t.push_str("}\n");
    t
}

/// What goes above a fragment so it compiles when pasted into a paper: the
/// symbol macros it uses (defined only if missing), and, as a comment, any
/// package the paper's class doesn't already load (none for acmart, unless
/// `--longtable` was asked for).
pub fn fragment_header(tex: &str, bodies: &[Body], o: &LatexOptions) -> String {
    let any = |f: fn(&Body) -> bool| bodies.iter().any(f);
    let acm = o.template == Template::Acm;
    let mut pkgs = Vec::new();
    if !acm && o.style == LatexStyle::Booktabs {
        pkgs.push("booktabs");
    }
    if any(|b| b.long) {
        pkgs.push("longtable");
    }
    if any(|b| b.rotated && b.long) {
        pkgs.push("pdflscape");
    }
    // \rotatebox and \resizebox; acmart loads graphicx.
    if !acm && any(|b| b.rotated_headers || b.scaled || b.rotated) {
        pkgs.push("graphicx");
    }
    if !acm && tex.contains("\\checkmark") {
        pkgs.push("amssymb");
    }
    let mut out = String::new();
    if !pkgs.is_empty() {
        writeln!(out, "% Requires: \\usepackage{{{}}}", pkgs.join(",")).unwrap();
    }
    if o.striped {
        out.push_str(if acm {
            "% Row stripes need \\PassOptionsToPackage{table}{xcolor} before \\documentclass\n"
        } else {
            "% Row stripes need \\usepackage[table]{xcolor}\n"
        });
    }
    // Symbols as LaTeX commands, which every engine sets; text pdfLaTeX
    // can't set (CJK, emoji, other scripts) as itself under XeLaTeX or
    // LuaLaTeX and as '?' under pdfLaTeX.
    let unicode = "\\ifdefined\\XeTeXrevision#1\\else\\ifdefined\\directlua#1\\else?\\fi\\fi";
    for (name, def) in [
        ("tablrsym", "[2]{#2}".to_string()),
        ("tablrother", format!("[1]{{{unicode}}}")),
        ("tablrcjk", format!("[1]{{{unicode}}}")),
        ("tablremoji", format!("[1]{{{unicode}}}")),
        ("tablrrtl", format!("[1]{{{unicode}}}")),
    ] {
        if tex.contains(&format!("\\{name}{{")) {
            writeln!(out, "\\providecommand{{\\{name}}}{def}").unwrap();
        }
    }
    out
}

fn group_prefix(o: &LatexOptions) -> String {
    let mut prefix = String::new();
    if let Some(p) = o.col_padding {
        writeln!(prefix, "\\setlength{{\\tabcolsep}}{{{p}}}").unwrap();
    }
    if let Some(r) = o.row_padding {
        writeln!(prefix, "\\renewcommand{{\\arraystretch}}{{{r}}}").unwrap();
    }
    if let Some(fs) = o.font_size {
        writeln!(prefix, "{}", fs.command()).unwrap();
    }
    if o.striped && !o.standalone {
        // \rowcolors exists only with xcolor's table option; without it the
        // table is simply unstriped.
        writeln!(
            prefix,
            "\\ifdefined\\rowcolors\\rowcolors{{2}}{{gray!12}}{{white}}\\fi"
        )
        .unwrap();
    } else if o.striped {
        writeln!(prefix, "\\rowcolors{{2}}{{gray!12}}{{white}}").unwrap();
    }
    prefix
}

/// Apply font size and row striping to a table, scoped to it.
pub fn wrap_group(t: &str, o: &LatexOptions) -> String {
    let prefix = group_prefix(o);
    if prefix.is_empty() {
        t.to_string()
    } else {
        format!("\\begingroup\n{prefix}{t}\\endgroup\n")
    }
}

/// Wrap a table body in a complete document for the chosen template.
///
/// `long` says the body is a longtable, which cannot live in a two-column
/// layout; such a page is switched to one column.
pub fn document(body: &str, long: bool, o: &LatexOptions) -> String {
    format!("{COMPAT}{}", document_inner(body, long, o))
}

/// Older pdfTeX builds (such as the in-browser engine, 1.40.23) lack
/// \partokencontext, which recent microtype (loaded by acmart) uses; define a
/// stand-in only where the primitive is missing.
const COMPAT: &str = "\\ifdefined\\partokencontext\\else\\newcount\\partokencontext\\fi\n";

fn document_inner(body: &str, long: bool, o: &LatexOptions) -> String {
    // Packages pandoc's LaTeX writer relies on, harmless otherwise.
    const SUPPORT: &str = r#"\usepackage{iftex}
% Text pdfTeX can't set (CJK, emoji, other scripts): XeLaTeX sets it with
% fallback fonts from TeX Live; pdfLaTeX shows '?' (tablr says so).
\ifXeTeX
  \usepackage{fontspec}
  \IfFileExists{xeCJK.sty}{%
    \usepackage{xeCJK}%
    \xeCJKDeclareSubCJKBlock{Kana}{"3040 -> "30FF, "31F0 -> "31FF}%
    \xeCJKDeclareSubCJKBlock{Hangul}{"1100 -> "11FF, "3130 -> "318F, "AC00 -> "D7AF}%
    \setCJKmainfont[Kana=ipaexm.ttf, Hangul=UnBatang.ttf]{FandolSong-Regular.otf}%
  }{}
  \newfontfamily\tablremojifont{NotoEmoji-Regular.ttf}
  \newfontfamily\tablrotherfont{DejaVuSans.ttf}
  \newcommand{\tablrcjk}[1]{#1}
  \newcommand{\tablremoji}[1]{{\tablremojifont #1}}
  % The main font when it has the glyph (e.g. Cyrillic, Greek), else DejaVu.
  \newcommand{\tablrother}[1]{\iffontchar\font`#1 #1\else{\tablrotherfont #1}\fi}
  \newcommand{\tablrsym}[2]{\iffontchar\font`#1 #1\else{\tablrotherfont #1}\fi}
  % Right-to-left runs (words already in visual order), in one font so
  % Arabic letters join.
  \newcommand{\tablrrtl}[1]{{\tablrotherfont #1}}
\else
  \newcommand{\tablrrtl}[1]{?}
  \newcommand{\tablrcjk}[1]{?}
  \newcommand{\tablremoji}[1]{?}
  \newcommand{\tablrother}[1]{?}
  \newcommand{\tablrsym}[2]{#2}
\fi
\usepackage{array,longtable,supertabular,adjustbox,calc,graphicx,rotating,pdflscape}
% Name the PDF producer, so hyperxmp (loaded by acmart) needn't parse the
% engine banner, which the in-browser pdfTeX words differently.
\makeatletter\def\@pdfproducer{tablr}\makeatother
\providecommand{\tightlist}{\setlength{\itemsep}{0pt}\setlength{\parskip}{0pt}}
\providecommand{\pandocbounded}[1]{#1}
\ifcsname c@none\endcsname\else\newcounter{none}\fi % pandoc: \def\LTcaptype{none}
\setlength{\LTpre}{0pt}
\setlength{\LTpost}{0pt}
% Set long tables as one chunk so column widths are final in the first pass.
\setcounter{LTchunksize}{2000}
"#;
    match o.template {
        Template::Acm => {
            let landscape = if o.landscape {
                "\\geometry{landscape}\n"
            } else {
                ""
            };
            let title = o
                .title
                .map(|t| {
                    format!(
                        "{{\\centering\\Huge\\sffamily\\bfseries {}\\par}}\n\\vspace{{2em}}\n",
                        escape_latex(t)
                    )
                })
                .unwrap_or_default();
            let content = match (o.acm_format.two_column(), long) {
                // Spanning header: title and table across both columns, on page one.
                (true, false) => format!("\\twocolumn[{{%\n{title}{body}}}]\n"),
                (true, true) => format!("\\onecolumn\n{title}{body}"),
                _ => format!("{title}{body}"),
            };
            format!(
                r"% ACM acmart template. For camera-ready, drop `nonacm` and add \acmConference, \setcopyright, etc.
\PassOptionsToPackage{{table}}{{xcolor}}
\documentclass[{fmt},nonacm]{{acmart}}
{landscape}{SUPPORT}\settopmatter{{printfolios=false}}
\begin{{document}}
% Running heads on later pages read \shorttitle, which \title sets. It is
% set here rather than in the preamble so the preamble stays the same
% across documents (tablr caches a compiled preamble per layout).
\title{{{short}}}
{content}\end{{document}}
",
                fmt = o.acm_format.name(),
                short = o.title.map(escape_latex).unwrap_or_default()
            )
        }
        Template::Article => {
            let geometry = if o.landscape {
                format!("margin={},landscape", o.margin)
            } else {
                format!("margin={}", o.margin)
            };
            let title = o
                .title
                .map(|t| format!("\\section*{{{}}}\n", escape_latex(t)))
                .unwrap_or_default();
            format!(
                r"\documentclass[11pt]{{article}}
\usepackage{{iftex}}
\ifPDFTeX
  \usepackage[T1]{{fontenc}}
  \usepackage[utf8]{{inputenc}}
  \usepackage{{lmodern}}
\else
  \usepackage{{fontspec}}
\fi
\usepackage[{geometry}]{{geometry}}
\usepackage{{amssymb,booktabs,caption}}
\usepackage[table]{{xcolor}}
{SUPPORT}\begin{{document}}
{title}{body}\end{{document}}
"
            )
        }
    }
}

// ---------------------------------------------------------------- HTML

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "<br>")
}

/// Cell padding for HTML: a CSS length per side, and a row spacing factor.
#[derive(Default, Clone, Copy)]
pub struct HtmlPadding<'a> {
    pub col: Option<&'a str>,
    pub row: Option<f64>,
    /// Header text set vertically.
    pub rotate_headers: bool,
}

pub fn html(
    v: &View,
    caption: Option<&str>,
    title: Option<&str>,
    standalone: bool,
    padding: HtmlPadding,
) -> String {
    // LaTeX lengths (pt, cm, mm, in, em, ex) are valid CSS too.
    let pad = match (padding.col, padding.row) {
        (None, None) => String::new(),
        (col, row) => format!(
            ";padding:{:.2}em {}",
            0.35 * row.unwrap_or(1.0),
            col.unwrap_or(".75rem")
        ),
    };
    let align = |a: Align| match a {
        Align::Left => "left",
        Align::Right => "right",
        Align::Center => "center",
    };
    let mut t = String::from("<table>\n");
    if let Some(c) = caption {
        writeln!(t, "  <caption>{}</caption>", escape_html(c)).unwrap();
    }
    let vpad = if padding.rotate_headers {
        ";vertical-align:bottom"
    } else {
        ""
    };
    t.push_str("  <thead>\n    <tr>");
    for (hi, (h, a)) in v.headers.iter().zip(&v.aligns).enumerate() {
        write!(
            t,
            "<th style=\"text-align:{}{pad}{vpad}\">{}</th>",
            align(*a),
            if padding.rotate_headers {
                format!(
                    "<span style=\"writing-mode:vertical-rl;transform:rotate(180deg);white-space:nowrap\">{}</span>",
                    escape_html(h)
                )
            } else {
                v.header_text_lines(hi)
                    .iter()
                    .map(|l| escape_html(l))
                    .collect::<Vec<_>>()
                    .join("<br>")
            }
        )
        .unwrap();
    }
    t.push_str("</tr>\n  </thead>\n  <tbody>\n");
    for (row, r) in v.rows.iter().enumerate() {
        t.push_str("    <tr>");
        for (i, (c, a)) in r.iter().zip(&v.aligns).enumerate() {
            write!(
                t,
                "<td style=\"text-align:{}{pad}\">{}</td>",
                align(*a),
                if v.is_vertical(row, i) {
                    let lines: Vec<String> =
                        crate::fit::split_vertical(c, v.vertical_lines(row, i))
                            .iter()
                            .map(|l| escape_html(l))
                            .collect();
                    format!(
                        "<span style=\"writing-mode:vertical-rl;white-space:nowrap\">{}</span>",
                        lines.join("<br>")
                    )
                } else {
                    escape_html(c)
                }
            )
            .unwrap();
        }
        t.push_str("</tr>\n");
    }
    t.push_str("  </tbody>\n</table>\n");
    if !standalone {
        return t;
    }
    let title_html = title.map(escape_html).unwrap_or_default();
    let h1 = if title.is_some() {
        format!("<h1>{title_html}</h1>\n")
    } else {
        String::new()
    };
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title_html}</title>\n<style>
body {{ font-family: -apple-system, system-ui, sans-serif; margin: 2rem; }}
table {{ border-collapse: collapse; font-variant-numeric: tabular-nums; }}
th, td {{ padding: .35rem .75rem; border-bottom: 1px solid #ddd; }}
thead th {{ border-bottom: 2px solid #333; }}
tbody tr:nth-child(even) {{ background: #f6f6f6; }}
caption {{ caption-side: top; font-weight: 600; padding-bottom: .5rem; }}
</style>\n</head>\n<body>\n{h1}{t}</body>\n</html>\n"
    )
}

// ---------------------------------------------------------------- CSV

pub fn csv(v: &View, delimiter: u8) -> anyhow::Result<String> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    w.write_record(&v.headers)?;
    for r in &v.rows {
        w.write_record(r)?;
    }
    Ok(String::from_utf8(w.into_inner()?)?)
}
