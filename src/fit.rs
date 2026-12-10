//! Make a LaTeX table fit the page.
//!
//! Column widths are estimated from the real font metrics (taken from the
//! TFM files of the fonts pdflatex uses), then the gentlest change that makes
//! the table fit is chosen: a smaller font, then wrapping long text columns
//! into `p{}` columns (numbers never wrap), then landscape (standalone
//! documents only), and only as a last resort scaling the whole table down.

use crate::render::{
    Align, CellRotation, FontSize, LatexOptions, LatexStyle, RotateHeaders, Template, View,
};
use clap::ValueEnum;
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum FitMode {
    /// Shrink the font, wrap text columns, or go landscape as needed
    Auto,
    /// Scale the whole table down to the text width when it is wider
    Scale,
    /// Like auto, and set short words/phrases vertically (270°) wherever that
    /// frees width without making any row taller
    Rotate,
    /// Keep the font size and split the columns into parts across pages,
    /// repeating the leading key columns in each part
    Split,
    /// Leave the table as it is
    None,
}

// LinLibertineT-tlf-t1.tfm, U+0020..=U+007E
const LIBERTINE: [u16; 95] = [
    250, 288, 336, 465, 465, 637, 705, 268, 298, 298, 369, 550, 220, 338, 220, 323, 465, 465, 465,
    465, 465, 465, 465, 465, 465, 465, 236, 236, 550, 550, 550, 435, 895, 695, 588, 646, 701, 557,
    485, 685, 730, 297, 322, 637, 528, 839, 699, 702, 541, 702, 587, 485, 597, 661, 652, 951, 660,
    575, 604, 356, 287, 356, 518, 486, 268, 457, 493, 428, 506, 447, 310, 500, 538, 271, 272, 512,
    264, 790, 542, 504, 519, 503, 372, 390, 316, 531, 497, 747, 490, 515, 424, 277, 205, 277, 449,
];
// LinLibertineT-tlf-t1.tfm, U+00C0..=U+00FF (T1 slots)
const LIBERTINE_LATIN1: [u16; 64] = [
    695, 695, 695, 695, 695, 695, 865, 646, 557, 557, 557, 557, 297, 297, 297, 297, 701, 699, 702,
    702, 702, 702, 702, 869, 702, 661, 661, 661, 667, 575, 527, 970, 457, 457, 457, 457, 457, 457,
    687, 428, 447, 447, 447, 447, 271, 271, 271, 271, 486, 542, 504, 504, 504, 504, 504, 778, 504,
    531, 531, 531, 531, 515, 502, 541,
];
// LinLibertineTB-tlf-t1.tfm, U+0020..=U+007E
const LIBERTINE_BOLD: [u16; 95] = [
    250, 266, 376, 514, 514, 637, 729, 253, 315, 315, 433, 537, 244, 358, 244, 316, 514, 514, 514,
    514, 514, 514, 514, 514, 514, 514, 256, 256, 512, 551, 512, 430, 988, 740, 654, 706, 734, 609,
    545, 732, 817, 367, 373, 736, 577, 899, 740, 730, 614, 730, 716, 504, 652, 732, 700, 1028, 718,
    624, 624, 397, 307, 397, 518, 486, 253, 506, 542, 456, 561, 489, 391, 521, 619, 322, 312, 613,
    325, 905, 616, 551, 581, 573, 428, 427, 358, 598, 529, 777, 561, 558, 452, 307, 220, 307, 473,
];
// LinLibertineTB-tlf-t1.tfm, U+00C0..=U+00FF (T1 slots)
const LIBERTINE_BOLD_LATIN1: [u16; 64] = [
    740, 740, 740, 740, 740, 740, 956, 706, 609, 609, 609, 609, 367, 367, 367, 367, 734, 740, 730,
    730, 730, 730, 730, 925, 730, 732, 732, 732, 732, 653, 616, 1008, 506, 506, 506, 506, 506, 506,
    715, 456, 489, 489, 489, 489, 322, 322, 322, 322, 559, 616, 551, 551, 551, 551, 551, 828, 567,
    598, 598, 598, 598, 558, 588, 615,
];
// ec-lmr10.tfm, U+0020..=U+007E
const LMODERN: [u16; 95] = [
    333, 278, 374, 833, 500, 833, 778, 278, 389, 389, 500, 778, 278, 333, 278, 500, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 500, 278, 278, 778, 778, 778, 472, 778, 750, 708, 722, 764, 681,
    653, 785, 750, 361, 514, 778, 625, 917, 750, 778, 681, 778, 736, 556, 722, 750, 750, 1028, 750,
    750, 611, 278, 500, 278, 556, 750, 278, 500, 556, 444, 556, 444, 306, 500, 556, 278, 306, 528,
    278, 833, 556, 500, 556, 528, 392, 394, 389, 556, 528, 722, 528, 528, 444, 500, 278, 500, 556,
];
// ec-lmr10.tfm, U+00C0..=U+00FF (T1 slots)
const LMODERN_LATIN1: [u16; 64] = [
    750, 750, 750, 750, 750, 750, 903, 722, 681, 681, 681, 681, 361, 361, 361, 361, 764, 750, 778,
    778, 778, 778, 778, 1014, 778, 750, 750, 750, 750, 750, 625, 1111, 500, 500, 500, 500, 500,
    500, 722, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 556, 500, 500, 500, 500, 500, 778,
    500, 556, 556, 556, 556, 528, 556, 500,
];
// ec-lmbx10.tfm, U+0020..=U+007E
const LMODERN_BOLD: [u16; 95] = [
    383, 350, 481, 958, 575, 958, 894, 319, 447, 447, 575, 894, 319, 383, 319, 575, 575, 575, 575,
    575, 575, 575, 575, 575, 575, 575, 319, 319, 894, 894, 894, 543, 894, 869, 818, 831, 882, 756,
    724, 904, 900, 436, 594, 901, 692, 1092, 900, 864, 786, 864, 863, 639, 800, 885, 869, 1189,
    869, 869, 703, 319, 575, 319, 556, 869, 319, 559, 639, 511, 639, 527, 351, 575, 639, 319, 351,
    607, 319, 958, 639, 575, 639, 607, 474, 454, 447, 639, 607, 831, 607, 607, 511, 575, 319, 575,
    556,
];
// ec-lmbx10.tfm, U+00C0..=U+00FF (T1 slots)
const LMODERN_BOLD_LATIN1: [u16; 64] = [
    869, 869, 869, 869, 869, 869, 1042, 831, 756, 756, 756, 756, 436, 436, 436, 436, 882, 900, 864,
    864, 864, 864, 864, 1169, 894, 885, 885, 885, 885, 869, 724, 1278, 559, 559, 559, 559, 559,
    559, 831, 511, 527, 527, 527, 527, 319, 319, 319, 319, 575, 639, 575, 575, 575, 575, 575, 894,
    575, 639, 639, 639, 639, 607, 639, 597,
];

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Libertine,
    LatinModern,
}

/// Width of a character in thousandths of an em.
fn char_width(c: char, face: Face, bold: bool) -> f64 {
    let (ascii, latin): (&[u16; 95], &[u16; 64]) = match (face, bold) {
        (Face::Libertine, false) => (&LIBERTINE, &LIBERTINE_LATIN1),
        (Face::Libertine, true) => (&LIBERTINE_BOLD, &LIBERTINE_BOLD_LATIN1),
        (Face::LatinModern, false) => (&LMODERN, &LMODERN_LATIN1),
        (Face::LatinModern, true) => (&LMODERN_BOLD, &LMODERN_BOLD_LATIN1),
    };
    let code = c as u32;
    match code {
        0x20..=0x7E => ascii[(code - 0x20) as usize] as f64,
        0xC0..=0xFF => latin[(code - 0xC0) as usize] as f64,
        // Wide (CJK) characters take a full em; anything else, a typical letter.
        _ if c.width() == Some(2) => 1000.0,
        _ => ascii[(b'n' - 0x20) as usize] as f64,
    }
}

/// Width of a string in ems.
fn text_em(s: &str, face: Face, bold: bool) -> f64 {
    s.chars().map(|c| char_width(c, face, bold)).sum::<f64>() / 1000.0
}

/// The text width (pt) and base font size (pt) a table is set in.
struct Page {
    width: f64,
    size: f64,
    tabcolsep: f64,
    face: Face,
}

const PT_PER: [(&str, f64); 6] = [
    ("cm", 28.4528),
    ("mm", 2.84528),
    ("in", 72.27),
    ("bp", 1.00375),
    ("pt", 1.0),
    ("em", 10.0),
];

/// A LaTeX length in points; `\linewidth`-style lengths are fractions of `line`.
pub fn length_pt(s: &str, line: f64) -> Option<f64> {
    let s = s.trim();
    for rel in ["\\linewidth", "\\textwidth", "\\columnwidth"] {
        if let Some(n) = s.strip_suffix(rel) {
            let n = n.trim();
            return Some(
                if n.is_empty() {
                    1.0
                } else {
                    n.parse::<f64>().ok()?
                } * line,
            );
        }
    }
    PT_PER
        .iter()
        .find_map(|(unit, k)| Some(s.strip_suffix(unit)?.trim().parse::<f64>().ok()? * k))
}

fn page(o: &LatexOptions, landscape: bool) -> Page {
    match o.template {
        Template::Acm => {
            use crate::render::AcmFormat::*;
            // Measured from acmart v2.16 (\textwidth, base font size).
            let (portrait, wide, size) = match o.acm_format {
                Sigconf => (506.295, 686.970, 9.0),
                Sigplan => (505.890, 686.565, 10.0),
                Acmsmall => (395.823, 630.700, 10.0),
                Acmlarge => (452.295, 632.970, 10.0),
                Acmtog => (510.295, 690.970, 9.0),
                Manuscript => (430.005, 556.477, 9.0),
            };
            // \textheight, which a rotated table (sidewaystable) runs along.
            let height = match o.acm_format {
                Sigconf => 626.0,
                Sigplan => 646.0,
                Acmsmall => 574.0,
                Acmlarge => 550.0,
                Acmtog => 615.0,
                Manuscript => 560.0,
            };
            let mut width = match (o.standalone, landscape) {
                (true, true) => wide,
                (false, true) => height,
                (_, false) => portrait,
            };
            // A fragment in a two-column paper gets one column unless it spans
            // both (rotated tables take the whole page).
            if !o.standalone && !landscape && !o.wide && o.acm_format.two_column() {
                width = (width - 24.0) / 2.0;
            }
            Page {
                width,
                size,
                tabcolsep: padding(o, 5.0),
                face: Face::Libertine,
            }
        }
        Template::Article => {
            // US letter (LaTeX's default paper), 11pt article.
            let paper = if landscape { 792.0 } else { 612.0 };
            let margin = length_pt(o.margin, paper).unwrap_or(56.9);
            Page {
                width: paper - 2.0 * margin,
                size: 11.0,
                tabcolsep: padding(o, 6.0),
                face: Face::LatinModern,
            }
        }
    }
}

/// `\\tabcolsep` in pt: the user's `--col-padding`, else the class default.
fn padding(o: &LatexOptions, default: f64) -> f64 {
    o.col_padding
        .and_then(|p| length_pt(p, 0.0))
        .unwrap_or(default)
}

fn scale(size: Option<FontSize>) -> f64 {
    match size {
        Some(FontSize::Tiny) => 0.5,
        Some(FontSize::Scriptsize) => 0.7,
        Some(FontSize::Footnotesize) => 0.8,
        Some(FontSize::Small) => 0.9,
        Some(FontSize::Large) => 1.2,
        Some(FontSize::Normalsize) | None => 1.0,
    }
}

/// Font sizes to try, from the requested one downwards.
fn sizes_from(start: Option<FontSize>, smallest: FontSize) -> Vec<Option<FontSize>> {
    let ladder = [
        None,
        Some(FontSize::Small),
        Some(FontSize::Footnotesize),
        Some(FontSize::Scriptsize),
    ];
    let start_scale = scale(start);
    let mut out = vec![start];
    out.extend(
        ladder
            .into_iter()
            .filter(|s| scale(*s) < start_scale && scale(*s) >= scale(Some(smallest))),
    );
    out
}

/// Page geometry of a standalone document, in pt.
pub struct Geometry {
    pub paper_width: f64,
    pub paper_height: f64,
    pub text_width: f64,
    pub text_height: f64,
    /// Body font size.
    pub size: f64,
    pub tabcolsep: f64,
    /// Latin Modern (article) rather than Libertine (ACM).
    pub latin_modern: bool,
}

/// The geometry the document template gives a standalone table.
pub fn geometry(o: &LatexOptions) -> Geometry {
    let pg = page(o, o.landscape);
    let (paper_width, paper_height) = if o.landscape {
        (792.0, 612.0)
    } else {
        (612.0, 792.0)
    };
    Geometry {
        paper_width,
        paper_height,
        text_width: pg.width,
        text_height: page_height(o),
        size: pg.size,
        tabcolsep: pg.tabcolsep,
        latin_modern: pg.face == Face::LatinModern,
    }
}

/// Font scale of a size command relative to the body size.
pub fn size_scale(size: Option<FontSize>) -> f64 {
    scale(size)
}

/// Text height (pt) a table can use on one page.
fn page_height(o: &LatexOptions) -> f64 {
    let rotated_fragment = o.landscape && !o.standalone;
    match o.template {
        Template::Acm => {
            use crate::render::AcmFormat::*;
            // Measured from acmart v2.16: \textheight portrait / landscape, \textwidth.
            let (portrait, landscape, width) = match o.acm_format {
                Sigconf => (626.0, 450.0, 506.295),
                Sigplan => (646.0, 466.0, 505.890),
                Acmsmall => (574.0, 334.0, 395.823),
                Acmlarge => (550.0, 370.0, 452.295),
                Acmtog => (615.0, 439.0, 510.295),
                Manuscript => (560.0, 436.25, 430.005),
            };
            match (rotated_fragment, o.landscape) {
                // A rotated table runs across the page, so its height is the text width.
                (true, _) => width,
                (false, true) => landscape,
                (false, false) => portrait,
            }
        }
        Template::Article => {
            let (w, h) = if o.landscape && o.standalone {
                (792.0, 612.0)
            } else {
                (612.0, 792.0)
            };
            let margin = length_pt(o.margin, w).unwrap_or(56.9);
            if rotated_fragment {
                w - 2.0 * margin
            } else {
                h - 2.0 * margin
            }
        }
    }
}

/// Estimated height of a rendered table and the room one page offers, in pt.
/// Wrapped (`p{}`) cells count their lines; captions and titles add theirs.
pub fn table_height(v: &View, o: &LatexOptions, with_title: bool) -> (f64, f64) {
    let pg = page(o, o.landscape);
    let size = pg.size;
    let pt = size * scale(o.font_size);
    // \baselineskip / font size, measured: ~1.22, manuscript is looser.
    let leading = match (o.template, o.acm_format) {
        (Template::Acm, crate::render::AcmFormat::Manuscript) => 1.53,
        _ => 1.23,
    };
    // \\arraystretch scales each row's strut.
    let line = pt * leading * o.row_padding.unwrap_or(1.0);
    let widths: Vec<Option<f64>> = v
        .widths
        .iter()
        .map(|w| w.as_deref().and_then(|w| length_pt(w, pg.width)))
        .collect();
    let lines = |cells: &[String], bold: bool| -> f64 {
        cells
            .iter()
            .zip(&widths)
            .map(|(c, w)| match w {
                // Word breaks waste some of each line.
                Some(w) if *w > 0.0 => (text_em(c, pg.face, bold) * pt * 1.12 / w).ceil().max(1.0),
                _ => 1.0,
            })
            .fold(1.0, f64::max)
    };
    let rotated = |i: usize| o.rotate_headers == RotateHeaders::On || v.rotate[i];
    let mut height = if (0..v.headers.len()).any(rotated) {
        // A rotated header row is as tall as its longest rotated header.
        v.headers
            .iter()
            .enumerate()
            .map(|(i, h)| {
                if rotated(i) {
                    text_em(h, pg.face, true) * pt
                } else {
                    line
                }
            })
            .fold(line, f64::max)
    } else if !v.header_lines.is_empty() {
        v.header_lines
            .iter()
            .map(|&k| k.max(1) as f64)
            .fold(1.0, f64::max)
            * line
    } else {
        lines(&v.headers, true) * line
    };
    for (ri, r) in v.rows.iter().enumerate() {
        let vertical = r
            .iter()
            .enumerate()
            .filter(|(i, _)| v.is_vertical(ri, *i))
            .map(|(i, c)| vertical_len(c, v.vertical_lines(ri, i), pg.face, pt, line))
            .fold(0.0, f64::max);
        let horizontal: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if v.is_vertical(ri, i) {
                    String::new()
                } else {
                    c.clone()
                }
            })
            .collect();
        height += (lines(&horizontal, false) * line).max(vertical);
    }
    // Rules and their padding.
    height += 1.5 * line;
    if o.caption.is_some() {
        height += 2.5 * size * leading;
    }
    if with_title {
        height += 5.0 * size;
    }
    (height, page_height(o))
}

/// Group columns into parts that each fit the page at the current font size,
/// every part starting with the first `repeat` (key) columns. A column too
/// wide on its own still gets a part; the per-part fit then wraps it.
pub fn split_columns(v: &View, o: &LatexOptions, repeat: usize) -> Vec<Vec<usize>> {
    let n = v.headers.len();
    let pg = page(o, o.landscape);
    let rotate: Vec<bool> = (0..n)
        .map(|i| o.rotate_headers == RotateHeaders::On || v.rotate[i])
        .collect();
    let m = measure(v, pg.face, pg.width, &rotate);
    let pt = pg.size * scale(o.font_size);
    let sep = 2.0 * pg.tabcolsep;
    let col = |i: usize| m.fixed[i].unwrap_or(m.natural[i] * pt) + sep;
    let target = pg.width * SLACK;
    if (0..n).map(col).sum::<f64>() <= target {
        return vec![(0..n).collect()];
    }
    let keys: Vec<usize> = (0..repeat.min(n.saturating_sub(1))).collect();
    let base: f64 = keys.iter().map(|&i| col(i)).sum();
    let mut parts = Vec::new();
    let mut current = keys.clone();
    let mut used = base;
    for i in keys.len()..n {
        if current.len() > keys.len() && used + col(i) > target {
            parts.push(std::mem::replace(&mut current, keys.clone()));
            used = base;
        }
        current.push(i);
        used += col(i);
    }
    parts.push(current);
    parts
}

/// Safety margin for kerning, ligatures and metric differences between engines.
const SLACK: f64 = 0.97;

/// What was changed to make the table fit.
#[derive(Debug, Default)]
pub struct Plan {
    pub font_size: Option<FontSize>,
    /// Wrap widths in pt, for columns that wrap.
    pub widths: Vec<Option<f64>>,
    pub landscape: bool,
    /// Fall back to scaling the table down.
    pub scale: bool,
    /// How far it would be scaled (1.0 = not at all).
    pub scale_factor: f64,
    /// Columns whose header is set vertically.
    pub rotate_headers: Vec<bool>,
    /// Cells set vertically (short text in tall rows), `[row][column]`.
    pub rotate_cells: Vec<Vec<u8>>,
    /// Long headers break onto up to three lines rather than widen a column.
    pub header_wrap: bool,
    /// Lines each header is set on (computed from the final widths).
    pub header_lines: Vec<u8>,
    /// Human-readable summary, empty when nothing had to change.
    pub note: String,
}

struct Measured {
    /// Natural content width of each column, in ems (bold header included).
    natural: Vec<f64>,
    /// Longest single word per column, in ems: narrower than this cannot wrap.
    longest_word: Vec<f64>,
    /// Column may wrap (text, no fixed width from the user).
    wrappable: Vec<bool>,
    /// Width fixed by the user (`--col-width`), in pt.
    fixed: Vec<Option<f64>>,
}

/// Width (em) a rotated header takes across its column: one line of text.
const ROTATED_HEADER_EM: f64 = 1.25;

/// Narrowest a header gets broken onto at most three lines (ems).
fn header_min(h: &str, face: Face) -> f64 {
    split_vertical(h, MAX_VERTICAL_LINES)
        .iter()
        .map(|l| text_em(l, face, true))
        .fold(0.0, f64::max)
}

fn measure(v: &View, face: Face, line: f64, rotated: &[bool]) -> Measured {
    measure_headers(v, &CellMetrics::new(v, face), face, line, rotated, false)
}

/// As [`measure`]; with `wrap_headers`, a header only needs its narrowest
/// width on up to three lines.
fn measure_headers(
    v: &View,
    cm: &CellMetrics,
    face: Face,
    line: f64,
    rotated: &[bool],
    wrap_headers: bool,
) -> Measured {
    let n = v.headers.len();
    let mut natural: Vec<f64> = v
        .headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if rotated[i] {
                ROTATED_HEADER_EM
            } else if wrap_headers {
                header_min(h, face)
            } else {
                text_em(h, face, true)
            }
        })
        .collect();
    let mut longest_word: Vec<f64> = v
        .headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if rotated[i] {
                return 0.0;
            }
            h.split_whitespace()
                .map(|w| text_em(w, face, true))
                .fold(0.0, f64::max)
        })
        .collect();
    for i in 0..n {
        natural[i] = natural[i].max(cm.col_cell[i]);
        longest_word[i] = longest_word[i].max(cm.col_word[i]);
    }
    let fixed: Vec<Option<f64>> = v
        .widths
        .iter()
        .map(|w| w.as_deref().and_then(|w| length_pt(w, line)))
        .collect();
    // Right-aligned columns are numbers in practice; they never wrap.
    let wrappable = (0..n)
        .map(|i| {
            fixed[i].is_none() && v.aligns[i] != Align::Right && natural[i] > longest_word[i] + 0.01
        })
        .collect();
    Measured {
        natural,
        longest_word,
        wrappable,
        fixed,
    }
}

/// Space taken by everything but the cell contents: padding and rules.
fn overhead(n: usize, sep: f64, style: LatexStyle) -> f64 {
    overhead_cols(&vec![sep; n], style)
}

/// As [`overhead`], with each column's own padding.
fn overhead_cols(seps: &[f64], style: LatexStyle) -> f64 {
    let rules = if style == LatexStyle::Grid {
        (seps.len() + 1) as f64 * 0.4
    } else {
        0.0
    };
    seps.iter().map(|s| 2.0 * s).sum::<f64>() + rules
}

/// Total table width (pt) at a font size, without wrapping.
fn natural_width(m: &Measured, pt: f64, sep: f64, style: LatexStyle) -> f64 {
    let cells: f64 = m
        .natural
        .iter()
        .zip(&m.fixed)
        .map(|(n, f)| f.unwrap_or(n * pt))
        .sum();
    cells + overhead(m.natural.len(), sep, style)
}

/// Wrap as few columns as possible, widest first: `avail` pt is the room for
/// every wrappable column; ones left unwrapped keep their natural width, and
/// the wrapped ones share the rest in proportion to their content (so rows
/// wrap to similar heights), none narrower than its longest word.
fn wrap_widths(m: &Measured, pt: f64, avail: f64) -> Option<Vec<Option<f64>>> {
    let mut cols: Vec<usize> = (0..m.natural.len()).filter(|&i| m.wrappable[i]).collect();
    cols.sort_by(|&a, &b| m.natural[b].total_cmp(&m.natural[a]));
    // A wrapped column narrower than ~4em reads badly; respect long words too.
    let min = |i: usize| (m.longest_word[i] * pt).max((4.0 * pt).min(m.natural[i] * pt));
    for k in 1..=cols.len() {
        let (wrap, keep) = cols.split_at(k);
        let mut left = avail - keep.iter().map(|&i| m.natural[i] * pt).sum::<f64>();
        if wrap.iter().map(|&i| min(i)).sum::<f64>() > left {
            continue;
        }
        let mut width = vec![None; m.natural.len()];
        let mut open: Vec<usize> = wrap.to_vec();
        while !open.is_empty() {
            let total: f64 = open.iter().map(|&i| m.natural[i]).sum();
            let (under, ok): (Vec<usize>, Vec<usize>) = open
                .iter()
                .partition(|&&i| left * m.natural[i] / total < min(i));
            if under.is_empty() {
                for &i in &ok {
                    width[i] = Some(left * m.natural[i] / total);
                }
                break;
            }
            for &i in &under {
                width[i] = Some(min(i));
                left -= min(i);
            }
            open = ok;
        }
        // A column given its natural width or more doesn't need to wrap.
        for &i in wrap {
            if width[i].is_some_and(|w| w >= m.natural[i] * pt - 0.01) {
                width[i] = None;
            }
        }
        return Some(width);
    }
    None
}

/// Columns whose header is clearly wider than their values: rotating those
/// headers narrows the table; the rest stay horizontal.
fn dominating_headers(v: &View, cm: &CellMetrics, face: Face) -> Vec<bool> {
    v.headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let content = cm.col_cell[i];
            text_em(h, face, true) > content * 1.3 + 0.5
        })
        .collect()
}

/// Lines of vertical text per cell, `[row][column]` (0: horizontal).
type Vertical = Vec<Vec<u8>>;

/// Most lines a vertical cell may take (e.g. one per word of a three-word phrase).
pub const MAX_VERTICAL_LINES: usize = 3;

/// Split `text` into at most `k` lines of balanced length (the longest line
/// as short as possible), breaking only between words.
pub fn split_vertical(text: &str, k: usize) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    split_words(&words, k, Face::Libertine)
        .into_iter()
        .map(|(a, b)| words[a..b].join(" "))
        .collect()
}

/// Balanced split of `words` into at most `k` lines: `(start, end)` word
/// ranges minimizing the longest line. Line widths come from prefix sums of
/// word widths, so this stays cheap.
fn split_words(words: &[&str], k: usize, face: Face) -> Vec<(usize, usize)> {
    let n = words.len();
    if n <= 1 || k <= 1 {
        return vec![(0, n)];
    }
    let k = k.min(n);
    let space = text_em(" ", face, false);
    let mut prefix = vec![0.0; n + 1];
    for (i, w) in words.iter().enumerate() {
        prefix[i + 1] = prefix[i] + text_em(w, face, false);
    }
    let width = |a: usize, b: usize| prefix[b] - prefix[a] + space * (b - a - 1) as f64;
    // best[i][j]: smallest longest line splitting words[..i] into j lines.
    let mut best = vec![vec![f64::INFINITY; k + 1]; n + 1];
    let mut cut = vec![vec![0usize; k + 1]; n + 1];
    best[0][0] = 0.0;
    for i in 1..=n {
        for j in 1..=k.min(i) {
            for p in (j - 1)..i {
                let cand = best[p][j - 1].max(width(p, i));
                if cand < best[i][j] {
                    best[i][j] = cand;
                    cut[i][j] = p;
                }
            }
        }
    }
    let mut out = Vec::with_capacity(k);
    let (mut i, mut j) = (n, k);
    while j > 0 {
        let p = cut[i][j];
        out.push((p, i));
        i = p;
        j -= 1;
    }
    out.reverse();
    out
}

/// Longest phrase (in words) that may be set vertically.
const MAX_VERTICAL_WORDS: usize = 6;

/// Every cell measured once: the fitter tries many layouts, and each would
/// otherwise measure all the text again.
struct CellMetrics {
    /// Width of each cell's text (ems), `[row][column]`.
    cell: Vec<Vec<f64>>,
    /// Longest word in each cell (ems).
    word: Vec<Vec<f64>>,
    /// Longest line of each short cell set vertically on 1, 2 or 3 lines
    /// (ems); infinite for cells too long to turn.
    vertical: Vec<Vec<[f64; MAX_VERTICAL_LINES]>>,
    /// Per column: widest cell, longest word.
    col_cell: Vec<f64>,
    col_word: Vec<f64>,
}

impl CellMetrics {
    fn new(v: &View, face: Face) -> CellMetrics {
        let n = v.headers.len();
        let mut cm = CellMetrics {
            cell: Vec::with_capacity(v.rows.len()),
            word: Vec::with_capacity(v.rows.len()),
            vertical: Vec::with_capacity(v.rows.len()),
            col_cell: vec![0.0; n],
            col_word: vec![0.0; n],
        };
        for row in &v.rows {
            let mut cells = Vec::with_capacity(n);
            let mut words = Vec::with_capacity(n);
            let mut vert = Vec::with_capacity(n);
            for (c, text) in row.iter().enumerate() {
                let ws: Vec<&str> = text.split_whitespace().collect();
                let widths: Vec<f64> = ws.iter().map(|w| text_em(w, face, false)).collect();
                let total = text_em(text, face, false);
                let longest = widths.iter().copied().fold(0.0, f64::max);
                let mut v3 = [f64::INFINITY; MAX_VERTICAL_LINES];
                if ws.len() <= MAX_VERTICAL_WORDS {
                    for (k, slot) in v3.iter_mut().enumerate() {
                        *slot = split_words(&ws, k + 1, face)
                            .iter()
                            .map(|&(a, b)| {
                                widths[a..b].iter().sum::<f64>()
                                    + text_em(" ", face, false) * (b - a).saturating_sub(1) as f64
                            })
                            .fold(0.0, f64::max);
                    }
                }
                cm.col_cell[c] = cm.col_cell[c].max(total);
                cm.col_word[c] = cm.col_word[c].max(longest);
                cells.push(total);
                words.push(longest);
                vert.push(v3);
            }
            cm.cell.push(cells);
            cm.word.push(words);
            cm.vertical.push(vert);
        }
        cm
    }
}
/// A layout candidate: wrap widths (pt) and the resulting row heights (pt,
/// counting only the horizontal cells).
struct Trial {
    widths: Vec<Option<f64>>,
    rows: Vec<f64>,
}

/// Lay the table out with these headers and cells set vertically. Columns
/// holding vertical cells take tight padding and are as wide as their widest
/// remaining horizontal cell (or one line of vertical text).
#[allow(clippy::too_many_arguments)]
fn try_layout(
    v: &View,
    cm: &CellMetrics,
    face: Face,
    line_width: f64,
    pt: f64,
    line: f64,
    target: f64,
    sep: f64,
    style: LatexStyle,
    rot_headers: &[bool],
    vertical: &Vertical,
) -> Option<Trial> {
    let n = v.headers.len();
    let mut m = measure_headers(v, cm, face, line_width, rot_headers, true);
    let has = |c: usize| vertical.iter().any(|r| r[c] > 0);
    let seps: Vec<f64> = (0..n)
        .map(|c| {
            if has(c) {
                crate::render::VERTICAL_SEP_PT
            } else {
                sep
            }
        })
        .collect();
    // A column holding vertical text is as narrow as one vertical line, its
    // header, or the longest word of a cell left horizontal; longer
    // horizontal cells wrap at that width rather than widen the column.
    let mut forced: Vec<Option<f64>> = vec![None; n];
    for c in (0..n).filter(|&c| has(c)) {
        // Headers stay horizontal; one over a vertical column wraps between
        // words rather than widen it.
        let (header, header_full) = if rot_headers[c] {
            (ROTATED_HEADER_EM, ROTATED_HEADER_EM)
        } else {
            let h = &v.headers[c];
            (header_min(h, face), text_em(h, face, true))
        };
        // Each line of vertical text is one line pitch wide.
        let stacked = vertical
            .iter()
            .map(|r| r[c] as f64 * ROTATED_HEADER_EM)
            .fold(ROTATED_HEADER_EM, f64::max);
        let (full, word) = (0..v.rows.len())
            .filter(|&r| vertical[r][c] == 0)
            .fold((header_full, 0.0f64), |(f, w), r| {
                (f.max(cm.cell[r][c]), w.max(cm.word[r][c]))
            });
        let width = header.max(stacked).max(word);
        m.natural[c] = width;
        m.wrappable[c] = false;
        if full > width + 0.01 {
            forced[c] = Some(width * pt);
        }
    }
    let cells: f64 = m
        .natural
        .iter()
        .zip(&m.fixed)
        .map(|(n, f)| f.unwrap_or(n * pt))
        .sum();
    let mut widths = if cells + overhead_cols(&seps, style) <= target {
        vec![None; n]
    } else {
        let fixed: f64 = (0..n)
            .filter(|&i| !m.wrappable[i])
            .map(|i| m.fixed[i].unwrap_or(m.natural[i] * pt))
            .sum();
        let avail = target - fixed - overhead_cols(&seps, style);
        wrap_widths(&m, pt, avail)?
    };
    for (w, f) in widths.iter_mut().zip(&forced) {
        if f.is_some() {
            *w = *f;
        }
    }
    let rows = (0..v.rows.len())
        .map(|r| {
            let lines = widths
                .iter()
                .enumerate()
                .map(|(c, w)| match w {
                    Some(w) if vertical[r][c] == 0 => {
                        (cm.cell[r][c] * pt * 1.12 / w).ceil().max(1.0)
                    }
                    _ => 1.0,
                })
                .fold(1.0, f64::max);
            lines * line
        })
        .collect();
    Some(Trial { widths, rows })
}

/// Length (pt) of a cell's text set vertically in `k` lines, with a little
/// room at the ends.
fn vertical_len(cell: &str, k: usize, face: Face, pt: f64, line: f64) -> f64 {
    split_vertical(cell, k)
        .iter()
        .map(|l| text_em(l, face, false))
        .fold(0.0, f64::max)
        * pt
        + 0.3 * line
}

/// Fewest lines (up to three) in which cell `(r, c)` fits a row `h` pt tall
/// when set vertically; `None` for cells too long to turn.
fn lines_needed(cm: &CellMetrics, r: usize, c: usize, h: f64, pt: f64, line: f64) -> Option<u8> {
    cm.vertical[r][c]
        .iter()
        .position(|&len| len * pt + 0.3 * line <= h)
        .map(|k| k as u8 + 1)
}

/// Re-fit every vertical cell to its row: more lines where it got too long,
/// fewer where they now suffice, horizontal again where nothing fits. True
/// when nothing had to change.
fn keep_fitting(
    cm: &CellMetrics,
    pt: f64,
    line: f64,
    vertical: &mut Vertical,
    rows: &[f64],
) -> bool {
    let mut settled = true;
    for (r, (vr, &h)) in vertical.iter_mut().zip(rows).enumerate() {
        for (c, k) in vr.iter_mut().enumerate() {
            if *k == 0 {
                continue;
            }
            let need = lines_needed(cm, r, c, h, pt, line).unwrap_or(0);
            if need != *k {
                *k = need;
                settled = false;
            }
        }
    }
    settled
}

/// Text columns worth setting vertically, biggest width gain first.
fn rotation_candidates(v: &View, cm: &CellMetrics, m: &Measured) -> Vec<usize> {
    let mut cands: Vec<(usize, f64)> = (0..v.headers.len())
        .filter(|&c| m.fixed[c].is_none() && v.aligns[c] != Align::Right)
        // Only columns with short phrases (the others can't turn anyway).
        .filter(|&c| {
            (0..v.rows.len()).any(|r| cm.vertical[r][c][MAX_VERTICAL_LINES - 1].is_finite())
        })
        .map(|c| (c, cm.col_cell[c]))
        .filter(|&(_, w)| w > 2.0 * ROTATED_HEADER_EM)
        .collect();
    cands.sort_by(|a, b| b.1.total_cmp(&a.1));
    cands.into_iter().map(|(c, _)| c).collect()
}

/// Set short text vertically, cell by cell, where rows are tall anyway, and
/// give its column tight padding. Every cell of a candidate column that is
/// worth turning and fits its row is tried; cells that stop fitting once the
/// freed width shortens the rows turn back, until the layout settles. With
/// `wrapped` (a layout that already fits) only changes that lower the table
/// are kept; without, rotate until the table fits. Returns the layout, which
/// headers are vertical and which cells.
#[allow(clippy::too_many_arguments)]
fn rotate_short_text(
    v: &View,
    cm: &CellMetrics,
    face: Face,
    line_width: f64,
    pt: f64,
    target: f64,
    sep: f64,
    style: LatexStyle,
    base_headers: &[bool],
    wrapped: Option<&Trial>,
) -> Option<(Trial, Vec<bool>, Vertical)> {
    let n = v.headers.len();
    let line = pt * 1.23;
    let m = measure_headers(v, cm, face, line_width, base_headers, false);
    let mut vertical: Vertical = vec![vec![0; n]; v.rows.len()];
    let mut best: Option<(Trial, Vec<bool>, Vertical)> = None;
    let mut best_height = wrapped.map_or(f64::INFINITY, |t| t.rows.iter().sum());
    // Headers stay as they are (horizontal unless asked otherwise).
    let headers_for = |_: &Vertical| -> Vec<bool> { base_headers.to_vec() };
    for c in rotation_candidates(v, cm, &m) {
        // Rows as currently laid out (none yet: assume every row can take it).
        let rows: Option<Vec<f64>> = best
            .as_ref()
            .map(|b| b.0.rows.clone())
            .or_else(|| wrapped.map(|t| t.rows.clone()));
        let mut trial = vertical.clone();
        for r in 0..v.rows.len() {
            let short = cm.vertical[r][c][MAX_VERTICAL_LINES - 1].is_finite();
            let k = match &rows {
                Some(h) => lines_needed(cm, r, c, h[r], pt, line).unwrap_or(0),
                None if short => 1,
                None => 0,
            };
            // Worth it only if the vertical lines are narrower than the text.
            let worth = cm.cell[r][c] > (k.max(1) as f64) * ROTATED_HEADER_EM * 1.2;
            trial[r][c] = if worth { k } else { 0 };
        }
        if trial.iter().all(|r| r[c] == 0) {
            continue;
        }
        // Lay out, turn back what no longer fits, repeat until it settles.
        let mut settled = None;
        for _ in 0..6 {
            let headers = headers_for(&trial);
            match try_layout(
                v, cm, face, line_width, pt, line, target, sep, style, &headers, &trial,
            ) {
                Some(t) => {
                    if keep_fitting(cm, pt, line, &mut trial, &t.rows) {
                        settled = Some((t, headers));
                        break;
                    }
                }
                None => break,
            }
        }
        match settled {
            Some((t, headers)) => {
                let h: f64 = t.rows.iter().sum();
                if h < best_height - 0.5 || (wrapped.is_none() && best.is_none()) {
                    best_height = h;
                    vertical = trial.clone();
                    best = Some((t, headers, trial));
                }
            }
            // Doesn't fit yet: keep it, more rotation may make room.
            None if wrapped.is_none() && best.is_none() => vertical = trial,
            None => {}
        }
    }
    best
}

/// Lines each header needs at its column's final width: the fewest (up to
/// three) whose longest line fits, breaking between words.
fn header_lines(p: &Plan, v: &View, o: &LatexOptions) -> Vec<u8> {
    let pg = page(o, p.landscape);
    let pt = pg.size * scale(p.font_size);
    (0..v.headers.len())
        .map(|c| {
            let h = &v.headers[c];
            if p.rotate_headers.get(c).copied().unwrap_or(false) || h.split_whitespace().count() < 2
            {
                return 1;
            }
            let content = v
                .rows
                .iter()
                .enumerate()
                .map(
                    |(r, row)| match p.rotate_cells.get(r).map_or(0, |vr| vr[c]) {
                        0 => text_em(&row[c], pg.face, false),
                        k => k as f64 * ROTATED_HEADER_EM,
                    },
                )
                .fold(0.0, f64::max);
            let col = match p.widths.get(c).copied().flatten() {
                Some(w) => w / pt,
                None => content.max(header_min(h, pg.face)),
            };
            (1..=MAX_VERTICAL_LINES)
                .find(|&k| {
                    split_vertical(h, k)
                        .iter()
                        .map(|l| text_em(l, pg.face, true))
                        .fold(0.0, f64::max)
                        <= col + 0.05
                })
                .unwrap_or(MAX_VERTICAL_LINES) as u8
        })
        .collect()
}

/// Decide how to make the table fit. `landscape_ok` lets a standalone
/// document switch to landscape when that is what it takes.
pub fn plan(v: &View, o: &LatexOptions, landscape_ok: bool) -> Plan {
    if v.headers.is_empty() {
        return Plan::default();
    }
    // Measure the text once; every layout tried below reuses it.
    let cm = CellMetrics::new(v, page(o, false).face);
    let orientations: Vec<bool> = if o.landscape {
        vec![true]
    } else if landscape_ok {
        vec![false, true]
    } else {
        vec![false]
    };

    for (pass, &landscape) in orientations.iter().enumerate() {
        let pg = page(o, landscape);
        let n = v.headers.len();
        let dominating = dominating_headers(v, &cm, pg.face);
        let rotations: Vec<Vec<bool>> = match o.rotate_headers {
            RotateHeaders::On => vec![vec![true; n]],
            RotateHeaders::Off => vec![vec![false; n]],
            RotateHeaders::Auto if dominating.iter().any(|&d| d) => {
                vec![vec![false; n], dominating]
            }
            RotateHeaders::Auto => vec![vec![false; n]],
        };
        // Cheapest first: as is, then long headers broken onto lines, then
        // (only when asked for) rotated headers.
        let mut variants: Vec<(Vec<bool>, bool)> =
            vec![(vec![false; n], false), (vec![false; n], true)];
        variants.extend(
            rotations
                .into_iter()
                .filter(|r| r.iter().any(|&x| x))
                .map(|r| (r, false)),
        );
        let measured: Vec<(Vec<bool>, bool, Measured)> = variants
            .into_iter()
            .map(|(r, wrap)| {
                let m = measure_headers(v, &cm, pg.face, pg.width, &r, wrap);
                (r, wrap, m)
            })
            .collect();
        let target = pg.width * SLACK;
        let last = pass + 1 == orientations.len();
        let smallest = if last {
            FontSize::Scriptsize
        } else {
            FontSize::Footnotesize
        };
        for size in sizes_from(o.font_size, smallest) {
            let pt = pg.size * scale(size);
            // Cheapest first: as is, rotated headers, wrapped text, both.
            for (rotated, wrap, m) in &measured {
                if natural_width(m, pt, pg.tabcolsep, o.style) <= target {
                    return finish(
                        Plan {
                            font_size: size,
                            widths: vec![None; v.headers.len()],
                            landscape,
                            rotate_headers: rotated.clone(),
                            header_wrap: *wrap,
                            ..Plan::default()
                        },
                        v,
                        o,
                        pg.width,
                    );
                }
            }
            for (rotated, wrap, m) in &measured {
                let fixed: f64 = (0..m.natural.len())
                    .filter(|&i| !m.wrappable[i])
                    .map(|i| m.fixed[i].unwrap_or(m.natural[i] * pt))
                    .sum();
                let avail = target - fixed - overhead(v.headers.len(), pg.tabcolsep, o.style);
                if let Some(widths) = wrap_widths(m, pt, avail) {
                    let mut plan = Plan {
                        font_size: size,
                        widths,
                        landscape,
                        rotate_headers: rotated.clone(),
                        header_wrap: *wrap,
                        ..Plan::default()
                    };
                    if o.rotate_cells == CellRotation::Prefer {
                        // Already fits; still give tall rows' width back to wrapped text.
                        let line = pt * 1.23;
                        let base = try_layout(
                            v,
                            &cm,
                            pg.face,
                            pg.width,
                            pt,
                            line,
                            target,
                            pg.tabcolsep,
                            o.style,
                            rotated,
                            &vec![vec![0; v.headers.len()]; v.rows.len()],
                        );
                        if let Some((t, headers, cells)) = rotate_short_text(
                            v,
                            &cm,
                            pg.face,
                            pg.width,
                            pt,
                            target,
                            pg.tabcolsep,
                            o.style,
                            rotated,
                            base.as_ref(),
                        ) {
                            plan.widths = t.widths;
                            plan.rotate_cells = cells;
                            plan.header_wrap = true;
                            plan.rotate_headers = headers;
                        }
                    }
                    return finish(plan, v, o, pg.width);
                }
            }
            // Wrapping alone can't make it fit: set short text vertically.
            if o.rotate_cells != CellRotation::Off {
                for (rotated, _, _) in &measured {
                    if let Some((t, headers, cells)) = rotate_short_text(
                        v,
                        &cm,
                        pg.face,
                        pg.width,
                        pt,
                        target,
                        pg.tabcolsep,
                        o.style,
                        rotated,
                        None,
                    ) {
                        return finish(
                            Plan {
                                font_size: size,
                                widths: t.widths,
                                landscape,
                                rotate_headers: headers,
                                rotate_cells: cells,
                                header_wrap: true,
                                ..Plan::default()
                            },
                            v,
                            o,
                            pg.width,
                        );
                    }
                }
            }
        }
    }
    // Nothing fits: take the smallest size tried and scale the rest of the way.
    let landscape = o.landscape || landscape_ok;
    let pg = page(o, landscape);
    let rotate = match o.rotate_headers {
        RotateHeaders::On => vec![true; v.headers.len()],
        RotateHeaders::Off => vec![false; v.headers.len()],
        RotateHeaders::Auto => dominating_headers(v, &cm, pg.face),
    };
    let m = measure_headers(v, &cm, pg.face, pg.width, &rotate, false);
    let size = *sizes_from(o.font_size, FontSize::Scriptsize)
        .last()
        .unwrap();
    let natural = natural_width(&m, pg.size * scale(size), pg.tabcolsep, o.style);
    let mut p = finish(
        Plan {
            font_size: size,
            widths: vec![None; v.headers.len()],
            landscape,
            scale: true,
            rotate_headers: rotate,
            header_wrap: true,
            ..Plan::default()
        },
        v,
        o,
        pg.width,
    );
    // Within the safety margin the scale box is only a guard; don't claim scaling.
    let pct = pg.width / natural * 100.0;
    p.scale_factor = (pct / 100.0).min(1.0);
    p.note = if pct >= 99.5 {
        p.note.replace("; scaled down", "")
    } else {
        p.note
            .replace("scaled down", &format!("scaled to {pct:.0}%"))
    };
    p
}

fn finish(mut p: Plan, v: &View, o: &LatexOptions, width: f64) -> Plan {
    if p.header_wrap {
        p.header_lines = header_lines(&p, v, o);
    }
    let mut parts = Vec::new();
    if p.font_size != o.font_size
        && let Some(fs) = p.font_size
    {
        parts.push(format!("font {}", fs.command().trim_start_matches('\\')));
    }
    let wrapped: Vec<String> = p
        .widths
        .iter()
        .enumerate()
        .filter_map(|(i, w)| w.map(|w| format!("{} ({:.1}cm)", v.headers[i], w / 28.4528)))
        .collect();
    if !wrapped.is_empty() {
        parts.push(format!("wrapped {}", wrapped.join(", ")));
    }
    let vertical: Vec<String> = (0..v.headers.len())
        .filter_map(|c| {
            let count = p.rotate_cells.iter().filter(|r| r[c] > 0).count();
            match count {
                0 => None,
                n if n == v.rows.len() => Some(v.headers[c].clone()),
                n => Some(format!("{} ({n} of {})", v.headers[c], v.rows.len())),
            }
        })
        .collect();
    if !vertical.is_empty() {
        parts.push(format!("vertical text in {}", vertical.join(", ")));
    }
    if p.rotate_headers.iter().any(|&r| r) && o.rotate_headers == RotateHeaders::Auto {
        parts.push("rotated headers".into());
    }
    let broken: Vec<&str> = p
        .header_lines
        .iter()
        .enumerate()
        .filter(|(_, k)| **k > 1)
        .map(|(c, _)| v.headers[c].as_str())
        .collect();
    if !broken.is_empty() {
        parts.push(format!("headers on lines: {}", broken.join(", ")));
    }
    if p.landscape && !o.landscape {
        parts.push("landscape".into());
    }
    if p.scale {
        parts.push("scaled down".into());
    }
    if !parts.is_empty() {
        p.note = format!("fit to {:.0}pt: {}", width, parts.join("; "));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{AcmFormat, LatexStyle, Template};

    fn opts(standalone: bool) -> LatexOptions<'static> {
        LatexOptions {
            template: Template::Acm,
            acm_format: AcmFormat::Sigconf,
            wide: false,
            style: LatexStyle::Booktabs,
            longtable: false,
            scale: false,
            striped: false,
            font_size: None,
            caption: None,
            label: None,
            title: None,
            standalone,
            landscape: false,
            margin: "2cm",
            continued: false,
            inline: false,
            placement: crate::render::Placement::Float,
            col_padding: None,
            row_padding: None,
            rotate_headers: RotateHeaders::Auto,
            long_env: crate::render::LongTableEnv::Longtable,
            rotate_cells: CellRotation::Fallback,
            vertical_up: false,
        }
    }

    fn view(headers: &[&str], rows: &[&[&str]], aligns: &[Align]) -> View {
        View {
            headers: headers.iter().map(|s| s.to_string()).collect(),
            rows: rows
                .iter()
                .map(|r| r.iter().map(|s| s.to_string()).collect())
                .collect(),
            aligns: aligns.to_vec(),
            widths: vec![None; headers.len()],
            rotate: vec![false; headers.len()],
            rotate_cells: Vec::new(),
            header_lines: Vec::new(),
        }
    }

    #[test]
    fn a_table_that_fits_is_left_alone() {
        let v = view(
            &["Name", "Score"],
            &[&["Ada", "10"]],
            &[Align::Left, Align::Right],
        );
        let p = plan(&v, &opts(true), true);
        assert!(p.note.is_empty(), "{}", p.note);
        assert_eq!(p.font_size, None);
    }

    #[test]
    fn long_text_wraps_but_numbers_do_not() {
        let long = "a long note that keeps going and going ".repeat(6);
        let v = view(
            &["Name", "Amount", "Notes"],
            &[&["Ada", "1,234,567.00", &long]],
            &[Align::Left, Align::Right, Align::Left],
        );
        let p = plan(&v, &opts(true), true);
        assert!(p.widths[2].is_some(), "Notes should wrap: {p:?}");
        assert!(p.widths[1].is_none() && p.widths[0].is_none());
        assert!(!p.scale && !p.landscape);
    }

    #[test]
    fn many_numeric_columns_shrink_then_turn_landscape() {
        let headers: Vec<String> = (1..=24).map(|i| format!("Metric {i}")).collect();
        let h: Vec<&str> = headers.iter().map(String::as_str).collect();
        let row: Vec<&str> = vec!["123,456.78"; 24];
        let v = view(&h, &[&row], &[Align::Right; 24]);
        let p = plan(&v, &opts(true), true);
        assert!(p.landscape || p.scale, "{p:?}");
        assert!(p.font_size.is_some());
        // A fragment can't turn its page.
        let p = plan(&v, &opts(false), false);
        assert!(!p.landscape);
        assert!(p.scale);
    }

    #[test]
    fn metrics_are_real() {
        // Libertine digits are tabular (all one width) and 'm' is wider than 'i'.
        assert_eq!(
            text_em("0", Face::Libertine, false),
            text_em("8", Face::Libertine, false)
        );
        assert!(text_em("m", Face::Libertine, false) > text_em("i", Face::Libertine, false));
        assert_eq!(length_pt("2cm", 0.0).map(|v| v.round()), Some(57.0));
        assert_eq!(length_pt("0.5\\linewidth", 400.0), Some(200.0));
    }
}
