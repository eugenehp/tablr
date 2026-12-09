//! Typeset a table straight to PDF, without LaTeX.
//!
//! Used for the instant preview in the browser (and `--pdf-via native`). It
//! follows the same [`Layout`](crate::app::Layout) as the LaTeX path: the same
//! parts, font sizes, wrap widths, rotated headers, padding, orientation and
//! page breaks, set in the fonts the LaTeX templates use (Libertinus for ACM,
//! Latin Modern for article), so the preview matches the LaTeX PDF closely.
//! The `.tex` export is unaffected and remains the exact LaTeX.

use crate::fit;
use crate::render::{Align, LatexOptions, LatexStyle, RotateHeaders, Template, View};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};

/// Flate-compress a stream (page contents, fonts): PDFs of long tables are
/// mostly repeated text operators and shrink several times over.
fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}
use std::collections::BTreeMap;

const LIBERTINUS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/LibertinusSerif-Regular.otf"),
    include_bytes!("../assets/fonts/LibertinusSerif-Bold.otf"),
    include_bytes!("../assets/fonts/LibertinusSerif-Italic.otf"),
];
const LATIN_MODERN: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/lmroman10-regular.otf"),
    include_bytes!("../assets/fonts/lmroman10-bold.otf"),
    include_bytes!("../assets/fonts/lmroman10-italic.otf"),
];

/// Fallback fonts for characters the main fonts lack, by file name (as found
/// in TeX Live). Loaded on demand: the browser fetches only those a table needs.
pub const FALLBACKS: [&str; 5] = [
    // Symbols, arrows, math operators, Greek, Cyrillic, box drawing, dingbats.
    "DejaVuSans.ttf",
    // Emoji, in black and white.
    "NotoEmoji-Regular.ttf",
    // Japanese (kana and kanji).
    "ipaexm.ttf",
    // Chinese.
    "FandolSong-Regular.otf",
    // Korean.
    "UnBatang.ttf",
];

static REGISTERED: std::sync::Mutex<Vec<(&'static str, &'static [u8])>> =
    std::sync::Mutex::new(Vec::new());

/// Make a fallback font available (its bytes are kept for the process lifetime).
pub fn register_font(name: &str, data: Vec<u8>) {
    let Some(&known) = FALLBACKS.iter().find(|f| **f == name) else {
        return;
    };
    let mut reg = REGISTERED.lock().unwrap();
    if reg.iter().any(|(n, _)| *n == known) {
        return;
    }
    if ttf_parser::Face::parse(&data, 0).is_err() {
        return;
    }
    reg.push((known, Box::leak(data.into_boxed_slice())));
}

pub fn registered_fonts() -> Vec<&'static str> {
    REGISTERED.lock().unwrap().iter().map(|(n, _)| *n).collect()
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F)
}

/// The fallback a character would come from, judged by its script.
fn fallback_for(c: char, kana: bool) -> &'static str {
    match c as u32 {
        0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => "UnBatang.ttf",
        _ if is_kana(c) => "ipaexm.ttf",
        0x3000..=0x303F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF => {
            if kana {
                "ipaexm.ttf"
            } else {
                "FandolSong-Regular.otf"
            }
        }
        0x1F000..=0x1FAFF | 0xFE0F => "NotoEmoji-Regular.ttf",
        _ => "DejaVuSans.ttf",
    }
}

/// All text a layout will set (headers, cells, captions, title).
fn all_text<'a>(
    parts: &'a [(View, LatexOptions)],
    doc: &'a LatexOptions,
) -> impl Iterator<Item = &'a str> {
    parts
        .iter()
        .flat_map(|(v, o)| {
            v.headers
                .iter()
                .map(String::as_str)
                .chain(v.rows.iter().flatten().map(String::as_str))
                .chain(o.caption)
        })
        .chain(doc.title)
}

/// Fallback fonts this layout needs: characters the main fonts don't have.
pub fn needed_fonts(parts: &[(View, LatexOptions)], doc: &LatexOptions) -> Vec<&'static str> {
    let main = Font::new(if doc.template == Template::Article {
        LATIN_MODERN[0]
    } else {
        LIBERTINUS[0]
    });
    let kana = all_text(parts, doc).any(|t| t.chars().any(is_kana));
    let mut need: Vec<&'static str> = Vec::new();
    for t in all_text(parts, doc) {
        for c in t.chars() {
            if c.is_whitespace() || c.is_control() || main.has(c) {
                continue;
            }
            let f = fallback_for(c, kana);
            if !need.contains(&f) {
                need.push(f);
            }
        }
    }
    need.sort_by_key(|f| FALLBACKS.iter().position(|x| x == f));
    need
}

/// Arabic letters U+0621..=U+064A: their first presentation form (isolated)
/// and how many forms follow it (2: joins on the right only, 4: both sides).
fn arabic_forms(c: char) -> Option<(u32, u8)> {
    const TABLE: [(u32, u8); 42] = [
        (0xFE80, 1),
        (0xFE81, 2),
        (0xFE83, 2),
        (0xFE85, 2),
        (0xFE87, 2),
        (0xFE89, 4),
        (0xFE8D, 2),
        (0xFE8F, 4),
        (0xFE93, 2),
        (0xFE95, 4),
        (0xFE99, 4),
        (0xFE9D, 4),
        (0xFEA1, 4),
        (0xFEA5, 4),
        (0xFEA9, 2),
        (0xFEAB, 2),
        (0xFEAD, 2),
        (0xFEAF, 2),
        (0xFEB1, 4),
        (0xFEB5, 4),
        (0xFEB9, 4),
        (0xFEBD, 4),
        (0xFEC1, 4),
        (0xFEC5, 4),
        (0xFEC9, 4),
        (0xFECD, 4),
        // U+063B..U+0640 have no forms here (tatweel joins but stays itself).
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0xFED1, 4),
        (0xFED5, 4),
        (0xFED9, 4),
        (0xFEDD, 4),
        (0xFEE1, 4),
        (0xFEE5, 4),
        (0xFEE9, 4),
        (0xFEED, 2),
        (0xFEEF, 2),
        (0xFEF1, 4),
    ];
    let i = (c as u32).checked_sub(0x0621)? as usize;
    TABLE.get(i).copied().filter(|(base, _)| *base != 0)
}

fn is_arabic_mark(c: char) -> bool {
    matches!(c as u32, 0x064B..=0x065F | 0x0670)
}

/// Contextual Arabic letter forms (isolated, final, initial, medial), so
/// letters join as they should. Logical order is kept.
fn shape_arabic(s: &str) -> String {
    if !s.chars().any(|c| arabic_forms(c).is_some()) {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let joins_left = |c: char| c == '\u{0640}' || arabic_forms(c).is_some_and(|(_, n)| n == 4);
    let joins_right = |c: char| c == '\u{0640}' || arabic_forms(c).is_some_and(|(_, n)| n >= 2);
    let neighbor = |i: usize, step: isize| -> Option<char> {
        let mut j = i as isize + step;
        while j >= 0 && (j as usize) < chars.len() {
            let c = chars[j as usize];
            if !is_arabic_mark(c) {
                return Some(c);
            }
            j += step;
        }
        None
    };
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let Some((base, n)) = arabic_forms(c) else {
                return c;
            };
            let prev = neighbor(i, -1).is_some_and(joins_left);
            let next = n == 4 && neighbor(i, 1).is_some_and(joins_right);
            let form = match (prev, next, n) {
                (_, _, 1) => 0,
                (true, true, 4) => 3,
                (false, true, 4) => 2,
                (true, _, _) => 1,
                _ => 0,
            };
            char::from_u32(base + form).unwrap_or(c)
        })
        .collect()
}

/// Reorder a line for display: right-to-left runs (Hebrew, Arabic) are
/// reversed into visual order, following the Unicode bidirectional algorithm.
fn visual(line: &str) -> String {
    if !line
        .chars()
        .any(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFEFC))
    {
        return line.to_string();
    }
    let info = unicode_bidi::BidiInfo::new(line, Some(unicode_bidi::Level::ltr()));
    info.paragraphs
        .iter()
        .map(|p| info.reorder_line(p, p.range.clone()).into_owned())
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Style {
    Regular = 0,
    Bold = 1,
    Italic = 2,
}

/// A font in use: its glyphs are remapped as they are drawn, and subset at the end.
struct Font {
    data: &'static [u8],
    face: ttf_parser::Face<'static>,
    units: f64,
    remapper: subsetter::GlyphRemapper,
    /// New glyph id -> (text it stands for, advance in font units).
    used: BTreeMap<u16, (char, u16)>,
}

impl Font {
    fn new(data: &'static [u8]) -> Font {
        let face = ttf_parser::Face::parse(data, 0).expect("bundled font parses");
        Font {
            units: face.units_per_em() as f64,
            data,
            face,
            remapper: subsetter::GlyphRemapper::new(),
            used: BTreeMap::new(),
        }
    }

    fn has(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some_and(|g| g.0 != 0)
    }

    fn glyph(&self, c: char) -> ttf_parser::GlyphId {
        self.face
            .glyph_index(c)
            .filter(|g| g.0 != 0)
            .or_else(|| self.face.glyph_index('?'))
            .unwrap_or(ttf_parser::GlyphId(0))
    }

    fn advance(&self, c: char) -> f64 {
        self.face.glyph_hor_advance(self.glyph(c)).unwrap_or(0) as f64 / self.units
    }

    /// Width of `s` in ems.
    fn width(&self, s: &str) -> f64 {
        s.chars().map(|c| self.advance(c)).sum()
    }

    /// Glyph ids for `s` (two bytes each, Identity-H), registering them for the subset.
    fn encode(&mut self, s: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(s.len() * 2);
        for c in s.chars() {
            let g = self.glyph(c);
            let new = self.remapper.remap(g.0);
            let adv = self.face.glyph_hor_advance(g).unwrap_or(0);
            self.used.entry(new).or_insert((c, adv));
            out.extend(new.to_be_bytes());
        }
        out
    }
}

/// The main regular/bold/italic fonts, then fallbacks for missing characters.
struct Fonts {
    fonts: Vec<Font>,
    /// Characters no font has (shown as '?').
    missing: Vec<char>,
}

impl Fonts {
    /// Which font sets `c` in `style`: the style's own font, else the first fallback that has it.
    fn pick(&self, style: Style, c: char) -> usize {
        let main = style as usize;
        if self.fonts[main].has(c) || c.is_whitespace() {
            return main;
        }
        (3..self.fonts.len())
            .find(|&i| self.fonts[i].has(c))
            .unwrap_or(main)
    }

    /// Split `text` into runs of one font each.
    fn runs(&self, style: Style, text: &str) -> Vec<(usize, String)> {
        let mut runs: Vec<(usize, String)> = Vec::new();
        for c in text.chars() {
            let f = self.pick(style, c);
            match runs.last_mut() {
                Some((g, s)) if *g == f => s.push(c),
                _ => runs.push((f, c.to_string())),
            }
        }
        runs
    }

    fn width(&self, style: Style, text: &str, size: f64) -> f64 {
        text.chars()
            .map(|c| self.fonts[self.pick(style, c)].advance(c))
            .sum::<f64>()
            * size
    }

    /// Encode a run for its font, noting characters nothing can set.
    fn encode(&mut self, font: usize, text: &str) -> Vec<u8> {
        for c in text.chars() {
            if !c.is_whitespace() && !self.fonts[font].has(c) && !self.missing.contains(&c) {
                self.missing.push(c);
            }
        }
        self.fonts[font].encode(text)
    }

    fn name(i: usize) -> Name<'static> {
        const NAMES: [&[u8]; 8] = [b"F0", b"F1", b"F2", b"F3", b"F4", b"F5", b"F6", b"F7"];
        Name(NAMES[i])
    }
}

/// Page-by-page drawing state.
struct Writer<'f> {
    fonts: &'f mut Fonts,
    pages: Vec<Content>,
    geo: fit::Geometry,
    /// Top-left of the text block.
    left: f64,
    top: f64,
    /// Current position: distance from the top of the text block.
    y: f64,
    page_numbers: bool,
    tables: usize,
}

impl Writer<'_> {
    fn content(&mut self) -> &mut Content {
        self.pages.last_mut().unwrap()
    }

    fn new_page(&mut self) {
        self.pages.push(Content::new());
        self.y = 0.0;
    }

    fn room(&self) -> f64 {
        self.geo.text_height - self.y
    }

    /// Draw text with its baseline at `baseline` below the text-block top, from `x`.
    fn text(&mut self, style: Style, size: f64, x: f64, baseline: f64, s: &str) {
        let page_y = self.geo.paper_height - self.top - baseline;
        self.show(style, size, [1.0, 0.0, 0.0, 1.0], x, page_y, s);
    }

    /// Text running top-to-bottom (270°) from `top`, its baseline a vertical line at `x`.
    fn text_down(&mut self, style: Style, size: f64, x: f64, top: f64, s: &str) {
        let page_y = self.geo.paper_height - self.top - top;
        self.show(style, size, [0.0, -1.0, 1.0, 0.0], x, page_y, s);
    }

    /// Text running bottom-to-top, its baseline a vertical line at `x`.
    fn text_up(&mut self, style: Style, size: f64, x: f64, bottom: f64, s: &str) {
        let page_y = self.geo.paper_height - self.top - bottom;
        self.show(style, size, [0.0, 1.0, -1.0, 0.0], x, page_y, s);
    }

    /// Show `s` along direction `m` (a rotation) from page point (x, y),
    /// switching fonts where a character needs a fallback.
    fn show(&mut self, style: Style, size: f64, m: [f32; 4], x: f64, y: f64, s: &str) {
        if s.is_empty() {
            return;
        }
        let s = visual(&shape_arabic(s));
        let runs = self.fonts.runs(style, &s);
        let mut advance = 0.0;
        for (font, run) in runs {
            let width = self.fonts.fonts[font].width(&run) * size;
            let glyphs = self.fonts.encode(font, &run);
            let (px, py) = (x + m[0] as f64 * advance, y + m[1] as f64 * advance);
            let c = self.pages.last_mut().unwrap();
            c.begin_text();
            c.set_font(Fonts::name(font), size as f32);
            c.set_text_matrix([m[0], m[1], m[2], m[3], px as f32, py as f32]);
            c.show(Str(&glyphs));
            c.end_text();
            advance += width;
        }
    }

    fn hline(&mut self, x0: f64, x1: f64, y: f64, width: f64) {
        let page_y = (self.geo.paper_height - self.top - y) as f32;
        let c = self.content();
        c.set_line_width(width as f32);
        c.move_to(x0 as f32, page_y);
        c.line_to(x1 as f32, page_y);
        c.stroke();
    }

    fn vline(&mut self, x: f64, y0: f64, y1: f64, width: f64) {
        let h = self.geo.paper_height - self.top;
        let c = self.content();
        c.set_line_width(width as f32);
        c.move_to(x as f32, (h - y0) as f32);
        c.line_to(x as f32, (h - y1) as f32);
        c.stroke();
    }

    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, gray: f32) {
        let page_y = self.geo.paper_height - self.top - y - h;
        let c = self.content();
        c.save_state();
        c.set_fill_gray(gray);
        c.rect(x as f32, page_y as f32, w as f32, h as f32);
        c.fill_nonzero();
        c.restore_state();
    }
}

/// Greedy word wrap to `width` pt.
fn wrap(fonts: &Fonts, style: Style, size: f64, text: &str, width: Option<f64>) -> Vec<String> {
    let text = shape_arabic(&text.replace(['\n', '\r'], " "));
    let Some(width) = width else {
        return vec![text];
    };
    let space = fonts.width(style, " ", size);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0.0;
    for word in text.split_whitespace() {
        let w = fonts.width(style, word, size);
        if !line.is_empty() && used + space + w > width {
            lines.push(std::mem::take(&mut line));
            used = 0.0;
        }
        if !line.is_empty() {
            line.push(' ');
            used += space;
        }
        line.push_str(word);
        used += w;
    }
    lines.push(line);
    lines
}

/// One table part, measured and broken into lines.
struct Prepared {
    size: f64,
    line: f64,
    strut_height: f64,
    widths: Vec<f64>,
    aligns: Vec<Align>,
    rotated: Vec<bool>,
    /// Cells running vertically (top to bottom), `[row][column]`, and each
    /// row's longest vertical text (pt).
    vertical: Vec<Vec<bool>>,
    vertical_len: Vec<f64>,
    /// Padding per column (tight for columns of vertical text).
    seps: Vec<f64>,
    header: Vec<Vec<String>>,
    header_height: f64,
    rows: Vec<Vec<Vec<String>>>,
    scale: f64,
    width: f64,
}

fn prepare(fonts: &Fonts, v: &View, o: &LatexOptions, geo: &fit::Geometry) -> Prepared {
    let size = geo.size * fit::size_scale(o.font_size);
    let stretch = o.row_padding.unwrap_or(1.0);
    // \baselineskip; \arraystretch scales each row's strut.
    let leading = size * 1.22;
    let line = leading;
    let sep = geo.tabcolsep;
    let n = v.headers.len();
    let fixed: Vec<Option<f64>> = v
        .widths
        .iter()
        .map(|w| w.as_deref().and_then(|w| fit::length_pt(w, geo.text_width)))
        .collect();
    let rotated: Vec<bool> = (0..n)
        .map(|i| (o.rotate_headers == RotateHeaders::On || v.rotate[i]) && !v.headers[i].is_empty())
        .collect();
    let mut widths: Vec<f64> = (0..n)
        .map(|i| match fixed[i] {
            Some(w) => w,
            None if rotated[i] => size * 1.2,
            None => fonts.width(Style::Bold, &v.headers[i], size),
        })
        .collect();
    let vertical: Vec<Vec<bool>> = (0..v.rows.len())
        .map(|r| (0..n).map(|c| v.is_vertical(r, c)).collect())
        .collect();
    for (r, row) in v.rows.iter().enumerate() {
        for (i, c) in row.iter().enumerate() {
            if fixed[i].is_none() && !vertical[r][i] {
                widths[i] = widths[i].max(fonts.width(Style::Regular, &c.replace('\n', " "), size));
            }
        }
    }
    let seps: Vec<f64> = (0..n)
        .map(|c| {
            if v.has_vertical(c) {
                crate::render::VERTICAL_SEP_PT
            } else {
                sep
            }
        })
        .collect();
    for (i, w) in widths.iter_mut().enumerate() {
        if v.has_vertical(i) {
            // Each line of vertical text is one line pitch wide.
            let k = (0..v.rows.len())
                .map(|r| v.vertical_lines(r, i))
                .max()
                .unwrap_or(1)
                .max(1);
            *w = w.max(size * 1.22 * k as f64);
        }
    }
    let vertical_len: Vec<f64> = v
        .rows
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            cells
                .iter()
                .enumerate()
                .filter(|(i, _)| vertical[r][*i])
                .map(|(i, c)| {
                    crate::fit::split_vertical(c, v.vertical_lines(r, i))
                        .iter()
                        .map(|l| fonts.width(Style::Regular, l, size))
                        .fold(0.0, f64::max)
                        + 0.4 * line
                })
                .fold(0.0, f64::max)
        })
        .collect();
    let header: Vec<Vec<String>> = (0..n)
        .map(|i| {
            if rotated[i] {
                vec![v.headers[i].clone()]
            } else if v.header_lines.get(i).copied().unwrap_or(0) > 1 {
                // Broken onto lines by the fitter, as in the LaTeX.
                v.header_text_lines(i)
            } else {
                wrap(fonts, Style::Bold, size, &v.headers[i], fixed[i])
            }
        })
        .collect();
    let rotated_height = (0..n)
        .filter(|&i| rotated[i])
        .map(|i| fonts.width(Style::Bold, &v.headers[i], size))
        .fold(0.0, f64::max);
    let header_lines = header.iter().map(Vec::len).max().unwrap_or(1) as f64;
    let header_height = (header_lines * line * stretch).max(rotated_height + 0.3 * line);
    let rows = v
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(i, c)| wrap(fonts, Style::Regular, size, c, fixed[i]))
                .collect()
        })
        .collect();
    let rules = if o.style == LatexStyle::Grid {
        (n + 1) as f64 * 0.4
    } else {
        0.0
    };
    let width = widths
        .iter()
        .zip(&seps)
        .map(|(w, s)| w + 2.0 * s)
        .sum::<f64>()
        + rules;
    let scale = if o.scale && width > geo.text_width {
        geo.text_width / width
    } else {
        1.0
    };
    Prepared {
        size,
        line: line * stretch,
        strut_height: 0.7 * line * stretch,
        widths,
        aligns: v.aligns.clone(),
        rotated,
        vertical,
        vertical_len,
        seps,
        header,
        header_height,
        rows,
        scale,
        width,
    }
}

impl Prepared {
    fn row_height(&self, r: usize) -> f64 {
        let cells = &self.rows[r];
        let lines = cells
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.vertical[r][*i])
            .map(|(_, l)| l.len())
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        // First line gets the stretched strut; further lines of a wrapped cell
        // follow at the normal baselineskip, as in a LaTeX p{} column.
        (self.line + (lines - 1.0) * self.size * 1.22).max(self.vertical_len[r])
    }

    fn total_height(&self, caption: bool) -> f64 {
        let rules = 3.0 * self.size * 0.5;
        let body: f64 = (0..self.rows.len()).map(|r| self.row_height(r)).sum();
        let cap = if caption { 2.2 * self.size } else { 0.0 };
        (self.header_height + body + rules) * self.scale + cap
    }
}

const RULE_HEAVY: f64 = 0.8;
const RULE_LIGHT: f64 = 0.5;
const RULE_GRID: f64 = 0.4;

fn draw_part(w: &mut Writer, v: &View, o: &LatexOptions) {
    let p = prepare(w.fonts, v, o, &w.geo);
    let caption = o.caption.map(|c| {
        if o.continued {
            format!("{c} (continued)")
        } else {
            c.to_string()
        }
    });

    // A table that cannot break moves to the next page if it doesn't fit here.
    if !o.longtable && w.y > 0.0 && p.total_height(caption.is_some()) > w.room() {
        w.new_page();
    }

    if !o.continued {
        w.tables += 1;
    }
    let number = w.tables.max(1);
    if let Some(cap) = &caption {
        draw_caption(w, number, cap, p.size);
    }

    let s = p.scale;
    let x0 = w.left + (w.geo.text_width - p.width * s).max(0.0) / 2.0;
    let x1 = x0 + p.width * s;
    let ex = p.size * 0.43;
    let (top_rule, mid_rule, bottom_rule) = match o.style {
        LatexStyle::Booktabs => (Some(RULE_HEAVY), Some(RULE_LIGHT), Some(RULE_HEAVY)),
        LatexStyle::Grid => (Some(RULE_GRID), Some(RULE_GRID), Some(RULE_GRID)),
        LatexStyle::Plain => (None, Some(RULE_GRID), None),
    };
    // booktabs: \aboverulesep 0.4ex, \belowrulesep 0.65ex.
    let (above, below) = if o.style == LatexStyle::Booktabs {
        (0.4 * ex, 0.65 * ex)
    } else {
        (0.0, 0.0)
    };

    let col_x = |i: usize| -> f64 {
        let rules = if o.style == LatexStyle::Grid {
            0.4
        } else {
            0.0
        };
        x0 + s
            * ((0..i)
                .map(|k| p.widths[k] + 2.0 * p.seps[k] + rules)
                .sum::<f64>()
                + rules)
    };

    // Header (repeated after each page break of a long table).
    let draw_header = |w: &mut Writer| {
        let start = w.y;
        if let Some(t) = top_rule {
            w.hline(x1.min(x0), x1, w.y + t / 2.0, t);
            w.y += t + below;
        }
        let top = w.y;
        let h = p.header_height * s;
        for i in 0..p.widths.len() {
            let cx = col_x(i) + p.seps[i] * s;
            let cw = p.widths[i] * s;
            if p.rotated[i] {
                // Bottom-aligned, reading upwards, placed per column alignment.
                let fs = p.size * s;
                let x = match p.aligns[i] {
                    Align::Left => cx + 0.75 * fs,
                    Align::Right => cx + cw - 0.22 * fs,
                    Align::Center => cx + cw / 2.0 + 0.26 * fs,
                };
                w.text_up(
                    Style::Bold,
                    fs,
                    x,
                    top + h - 0.15 * p.line * s,
                    &v.headers[i],
                );
            } else {
                for (k, line) in p.header[i].iter().enumerate() {
                    let tw = w.fonts.width(Style::Bold, line, p.size) * s;
                    let x = align_x(p.aligns[i], cx, cw, tw);
                    // Multi-line headers sit at the bottom, like LaTeX's.
                    let lines = p.header[i].len() as f64;
                    let base = top + h
                        - (lines - 1.0 - k as f64) * p.size * 1.22 * s
                        - (p.line - p.strut_height) * s;
                    w.text(Style::Bold, p.size * s, x, base, line);
                }
            }
        }
        w.y = top + h;
        if let Some(t) = mid_rule {
            w.y += above;
            w.hline(x0, x1, w.y + t / 2.0, t);
            w.y += t + below;
        }
        start
    };

    let mut grid_top = draw_header(w);
    let footer = 1.6 * p.size;
    let last = p.rows.len().saturating_sub(1);
    for (r, cells) in p.rows.iter().enumerate() {
        let h = p.row_height(r) * s;
        let needs = h + if r == last { above + 1.0 } else { 0.0 };
        if o.longtable && needs > w.room() - footer && w.y > grid_top + p.header_height * s + 2.0 {
            // Break: close this page's grid, "continued" footer, header again.
            if o.style == LatexStyle::Grid {
                draw_verticals(w, &p, x0, x1, grid_top, w.y, &col_x);
            }
            if let Some(t) = mid_rule {
                w.y += above;
                w.hline(x0, x1, w.y + t / 2.0, t);
                w.y += t;
            }
            let note = "continued on next page";
            let fs = p.size * 0.9;
            let tw = w.fonts.width(Style::Italic, note, fs);
            let y = w.y + 1.3 * fs;
            w.text(Style::Italic, fs, x1 - tw, y, note);
            w.new_page();
            grid_top = draw_header(w);
        }
        if o.striped && r % 2 == 1 {
            w.fill(x0, w.y, x1 - x0, h, 0.88);
        }
        for (i, lines) in cells.iter().enumerate() {
            let cx = col_x(i) + p.seps[i] * s;
            let cw = p.widths[i] * s;
            if p.vertical[r][i] {
                let fs = p.size * s;
                let pitch = p.size * 1.22 * s;
                let text = lines.join(" ");
                let vlines = crate::fit::split_vertical(&text, v.vertical_lines(r, i));
                let k = vlines.len() as f64;
                // Placed like the column's other cells, k line pitches wide.
                let x0 = align_x(p.aligns[i], cx, cw, k * pitch);
                let top = w.y + 0.2 * p.line * s;
                for (j, l) in vlines.iter().enumerate() {
                    if o.vertical_up {
                        // +90°: reads bottom to top, ending at the top of the
                        // row; the first line is leftmost.
                        let len = w.fonts.width(Style::Regular, l, p.size) * s;
                        let x = x0 + j as f64 * pitch + 0.76 * fs;
                        w.text_up(Style::Regular, fs, x, top + len, l);
                    } else {
                        // 270°: reads top to bottom; the first line is rightmost.
                        let x = x0 + (k - 1.0 - j as f64) * pitch + 0.24 * fs;
                        w.text_down(Style::Regular, fs, x, top, l);
                    }
                }
                continue;
            }
            for (k, line) in lines.iter().enumerate() {
                let tw = w.fonts.width(Style::Regular, line, p.size) * s;
                let x = align_x(p.aligns[i], cx, cw, tw);
                let base = w.y + p.strut_height * s + k as f64 * p.size * 1.22 * s;
                w.text(Style::Regular, p.size * s, x, base, line);
            }
        }
        w.y += h;
        if o.style == LatexStyle::Grid && r != last {
            w.hline(x0, x1, w.y, RULE_GRID);
        }
    }
    if o.style == LatexStyle::Grid {
        draw_verticals(w, &p, x0, x1, grid_top, w.y, &col_x);
    }
    if let Some(t) = bottom_rule {
        w.y += above;
        w.hline(x0, x1, w.y + t / 2.0, t);
        w.y += t;
    }
}

fn draw_verticals(
    w: &mut Writer,
    p: &Prepared,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    col_x: &dyn Fn(usize) -> f64,
) {
    for i in 0..p.widths.len() {
        let x = if i == 0 { x0 } else { col_x(i) - 0.2 };
        w.vline(x, y0, y1, RULE_GRID);
    }
    w.vline(x1, y0, y1, RULE_GRID);
}

fn align_x(a: Align, x: f64, w: f64, tw: f64) -> f64 {
    match a {
        Align::Left => x,
        Align::Right => x + w - tw,
        Align::Center => x + (w - tw) / 2.0,
    }
}

fn draw_caption(w: &mut Writer, number: usize, caption: &str, size: f64) {
    let label = format!("Table {number}: ");
    let lw = w.fonts.width(Style::Bold, &label, size);
    let cw = w.fonts.width(Style::Regular, caption, size);
    let x = w.left + (w.geo.text_width - lw - cw).max(0.0) / 2.0;
    let base = w.y + size;
    w.text(Style::Bold, size, x, base, &label);
    w.text(Style::Regular, size, x + lw, base, caption);
    w.y += 2.2 * size;
}

/// Typeset the parts as a complete PDF document. Also returns the characters
/// no available font could set (drawn as '?').
pub fn document(parts: &[(View, LatexOptions)], doc: &LatexOptions) -> (Vec<u8>, Vec<char>) {
    let geo = fit::geometry(doc);
    let latin_modern = doc.template == Template::Article;
    let data = if latin_modern {
        LATIN_MODERN
    } else {
        LIBERTINUS
    };
    let mut fonts = Fonts {
        fonts: data.into_iter().map(Font::new).collect(),
        missing: Vec::new(),
    };
    // Fallbacks in a fixed order (Japanese before Chinese when kana is present,
    // so shared kanji come from the Japanese font).
    let kana = all_text(parts, doc).any(|t| t.chars().any(is_kana));
    let mut fallbacks: Vec<(&str, &[u8])> = REGISTERED.lock().unwrap().clone();
    fallbacks.sort_by_key(|(n, _)| {
        let rank = FALLBACKS.iter().position(|f| f == n).unwrap_or(9);
        if !kana && *n == "ipaexm.ttf" { 9 } else { rank }
    });
    fonts
        .fonts
        .extend(fallbacks.into_iter().take(5).map(|(_, d)| Font::new(d)));
    let left = (geo.paper_width - geo.text_width) / 2.0;
    let top = (geo.paper_height - geo.text_height) / 2.0;
    let mut w = Writer {
        fonts: &mut fonts,
        pages: Vec::new(),
        left,
        top,
        y: 0.0,
        page_numbers: latin_modern,
        tables: 0,
        geo,
    };
    w.new_page();

    if let Some(title) = doc.title {
        let (size, centered) = if latin_modern {
            (w.geo.size * 1.44, false)
        } else {
            (w.geo.size * 2.4, true)
        };
        let tw = w.fonts.width(Style::Bold, title, size);
        let x = if centered {
            w.left + (w.geo.text_width - tw).max(0.0) / 2.0
        } else {
            w.left
        };
        w.text(Style::Bold, size, x, size, title);
        w.y += size * 2.2;
    }

    for (i, (v, o)) in parts.iter().enumerate() {
        if i > 0 {
            w.y += 12.0; // \bigskip
        }
        draw_part(&mut w, v, o);
    }

    if w.page_numbers {
        let total = w.pages.len();
        let size = w.geo.size;
        for n in 0..total {
            let label = (n + 1).to_string();
            let tw = w.fonts.width(Style::Regular, &label, size);
            let glyphs = w.fonts.encode(Style::Regular as usize, &label);
            let x = (w.geo.paper_width - tw) / 2.0;
            let c = &mut w.pages[n];
            c.begin_text();
            c.set_font(Fonts::name(Style::Regular as usize), size as f32);
            c.set_text_matrix([1.0, 0.0, 0.0, 1.0, x as f32, (top * 0.55) as f32]);
            c.show(Str(&glyphs));
            c.end_text();
        }
    }

    let pages = std::mem::take(&mut w.pages);
    let (paper_w, paper_h) = (w.geo.paper_width, w.geo.paper_height);
    let missing = std::mem::take(&mut fonts.missing);
    (
        write_pdf(pages, &mut fonts, paper_w, paper_h, doc.title),
        missing,
    )
}

fn write_pdf(
    pages: Vec<Content>,
    fonts: &mut Fonts,
    width: f64,
    height: f64,
    title: Option<&str>,
) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let mut next = 1;
    let mut alloc = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let catalog = alloc();
    let tree = alloc();
    let info = alloc();
    let font_refs: Vec<Ref> = (0..fonts.fonts.len()).map(|_| alloc()).collect();
    let page_refs: Vec<(Ref, Ref)> = pages.iter().map(|_| (alloc(), alloc())).collect();

    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_refs.iter().map(|(p, _)| *p))
        .count(page_refs.len() as i32);
    let mut doc_info = pdf.document_info(info);
    doc_info.producer(pdf_writer::TextStr("tablr"));
    if let Some(t) = title {
        doc_info.title(pdf_writer::TextStr(t));
    }
    doc_info.finish();

    for (content, (page_ref, content_ref)) in pages.into_iter().zip(&page_refs) {
        let mut page = pdf.page(*page_ref);
        page.media_box(Rect::new(0.0, 0.0, width as f32, height as f32));
        page.parent(tree);
        page.contents(*content_ref);
        let mut res = page.resources();
        let mut fs = res.fonts();
        for (i, r) in font_refs.iter().enumerate() {
            fs.pair(Fonts::name(i), *r);
        }
        fs.finish();
        res.finish();
        page.finish();
        pdf.stream(*content_ref, &deflate(&content.finish()))
            .filter(Filter::FlateDecode);
    }

    for (i, type0) in font_refs.into_iter().enumerate() {
        let font = &fonts.fonts[i];
        let cid = alloc();
        let descriptor = alloc();
        let file = alloc();
        let cmap_ref = alloc();
        const BASES: [&[u8]; 8] = [
            b"TABLRA+Regular",
            b"TABLRB+Bold",
            b"TABLRC+Italic",
            b"TABLRD+Fallback",
            b"TABLRE+Fallback",
            b"TABLRF+Fallback",
            b"TABLRG+Fallback",
            b"TABLRH+Fallback",
        ];
        let base = Name(BASES[i]);

        let system = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        pdf.type0_font(type0)
            .base_font(base)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid)
            .to_unicode(cmap_ref);

        let scale = 1000.0 / font.units;
        // CFF outlines (.otf) are CIDFontType0; TrueType (.ttf) CIDFontType2.
        let cff = font.face.tables().cff.is_some();
        let mut cid_font = pdf.cid_font(cid);
        cid_font
            .subtype(if cff {
                CidFontType::Type0
            } else {
                CidFontType::Type2
            })
            .base_font(base)
            .system_info(system)
            .font_descriptor(descriptor)
            .default_width(0.0);
        if !cff {
            cid_font.cid_to_gid_map_predefined(Name(b"Identity"));
        }
        {
            let mut widths = cid_font.widths();
            for (gid, (_, adv)) in &font.used {
                widths.consecutive(*gid, [(*adv as f64 * scale) as f32]);
            }
        }
        cid_font.finish();

        let bbox = font.face.global_bounding_box();
        let mut flags = FontFlags::SERIF | FontFlags::NON_SYMBOLIC;
        if i == 2 {
            flags |= FontFlags::ITALIC;
        }
        let mut fd = pdf.font_descriptor(descriptor);
        fd.name(base)
            .flags(flags)
            .bbox(Rect::new(
                (bbox.x_min as f64 * scale) as f32,
                (bbox.y_min as f64 * scale) as f32,
                (bbox.x_max as f64 * scale) as f32,
                (bbox.y_max as f64 * scale) as f32,
            ))
            .italic_angle(font.face.italic_angle())
            .ascent((font.face.ascender() as f64 * scale) as f32)
            .descent((font.face.descender() as f64 * scale) as f32)
            .cap_height((font.face.capital_height().unwrap_or(700) as f64 * scale) as f32)
            .stem_v(80.0);
        if cff {
            fd.font_file3(file);
        } else {
            fd.font_file2(file);
        }
        fd.finish();

        let subset =
            subsetter::subset(font.data, 0, &font.remapper).unwrap_or_else(|_| font.data.to_vec());
        let packed = deflate(&subset);
        let mut stream = pdf.stream(file, &packed);
        stream.filter(Filter::FlateDecode);
        if cff {
            stream.pair(Name(b"Subtype"), Name(b"OpenType"));
        }
        stream.finish();

        let mut cmap = UnicodeCmap::new(Name(b"Custom"), system);
        for (gid, (c, _)) in &font.used {
            cmap.pair(*gid, *c);
        }
        pdf.cmap(cmap_ref, &cmap.finish());
    }

    pdf.finish()
}
