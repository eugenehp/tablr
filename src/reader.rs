use crate::table::{Cell, Table, format_float, group_thousands};
use crate::values::Format;
use anyhow::{Context, Result, bail};
use calamine::{Data, ExcelDateTime, Reader, open_workbook_auto_from_rs};
use std::io::{Cursor, Read};
use std::path::Path;

pub struct LoadOptions {
    pub sheet: Option<String>,
    pub delimiter: Option<char>,
    pub no_header: bool,
    pub skip: usize,
    pub keep_empty: bool,
}

pub fn is_excel(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "xlsx" | "xlsm" | "xlsb" | "xls" | "xla" | "xlam" | "ods"
    )
}

pub fn list_sheets(path: &Path) -> Result<Vec<String>> {
    if !is_excel(path) {
        bail!("{} is not a spreadsheet file", path.display());
    }
    let buf = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    list_sheets_bytes(&buf)
}

/// Sheet names of a workbook held in memory (format detected from content).
pub fn list_sheets_bytes(buf: &[u8]) -> Result<Vec<String>> {
    let wb = open_workbook_auto_from_rs(Cursor::new(buf)).context("opening workbook")?;
    Ok(wb.sheet_names().to_vec())
}

pub fn load(path: &Path, opts: &LoadOptions) -> Result<Table> {
    let buf = if path.as_os_str() == "-" {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf)?;
        buf
    } else {
        std::fs::read(path).with_context(|| format!("reading {}", path.display()))?
    };
    load_bytes(&buf, path, opts)
}

/// Load a table from file contents; `name` (its file name) picks CSV vs spreadsheet.
pub fn load_bytes(buf: &[u8], name: &Path, opts: &LoadOptions) -> Result<Table> {
    let raw = if is_excel(name) {
        read_excel(buf, opts.sheet.as_deref())?
    } else {
        read_csv(buf, opts.delimiter, Some(name))?
    };
    Ok(build_table(raw, opts))
}

fn read_excel(buf: &[u8], sheet: Option<&str>) -> Result<Vec<Vec<Cell>>> {
    let mut wb = open_workbook_auto_from_rs(Cursor::new(buf)).context("opening workbook")?;
    let names = wb.sheet_names().to_vec();
    if names.is_empty() {
        bail!("workbook has no sheets");
    }
    let name = match sheet {
        None => names[0].clone(),
        Some(s) => {
            if let Some(n) = names.iter().find(|n| *n == s) {
                n.clone()
            } else if let Some(n) = names.iter().find(|n| n.eq_ignore_ascii_case(s)) {
                n.clone()
            } else if let Some(i) = s
                .parse::<usize>()
                .ok()
                .filter(|&i| i >= 1 && i <= names.len())
            {
                names[i - 1].clone()
            } else {
                bail!(
                    "sheet '{s}' not found. Available sheets: {}",
                    names.join(", ")
                );
            }
        }
    };
    let range = wb
        .worksheet_range(&name)
        .with_context(|| format!("reading sheet '{name}'"))?;
    // Number formats are only available for some file types (.xlsx); without
    // them numbers show as stored.
    let styles = wb.worksheet_style(&name).ok();
    let (r0, c0) = range.start().unwrap_or((0, 0));
    Ok(range
        .rows()
        .enumerate()
        .map(|(r, row)| {
            row.iter()
                .enumerate()
                .map(|(c, d)| {
                    let code = styles
                        .as_ref()
                        .and_then(|s| s.get((r0 + r as u32, c0 + c as u32)))
                        .and_then(|s| s.number_format.as_ref())
                        .map(|n| n.format_code.as_str());
                    cell_from_data(d, code)
                })
                .collect()
        })
        .collect())
}

/// Show a number the way its Excel number format would: currency, percent,
/// thousands separators and fixed decimals. Other formats show the raw value.
fn apply_number_format(v: f64, code: &str) -> Option<(String, Format)> {
    // The first section is for positive numbers; negatives get a minus sign.
    let section = code.split(';').next()?;
    // `plain` drops quoted literals and [..] blocks for analysis; `visible`
    // keeps quoted text, where a currency symbol may be written as "$".
    let mut plain = String::new();
    let mut visible = String::new();
    let (mut quoted, mut bracket) = (false, false);
    for ch in section.chars() {
        match ch {
            '"' => quoted = !quoted,
            '[' if !quoted => bracket = true,
            ']' if !quoted => bracket = false,
            _ if bracket => {}
            _ if quoted => visible.push(ch),
            _ => {
                plain.push(ch);
                visible.push(ch);
            }
        }
    }
    // `[$€-x-euro2]` names the symbol right after `[$`.
    let symbol = section
        .split_once("[$")
        .and_then(|(_, rest)| rest.chars().next())
        .filter(|c| !matches!(c, '-' | ']'))
        .or_else(|| {
            ['$', '€', '£', '¥']
                .into_iter()
                .find(|c| visible.contains(*c))
        });
    let percent = plain.contains('%');
    let grouped = plain.contains("#,#") || plain.contains("0,0");
    let decimals = plain
        .split_once('.')
        .map(|(_, frac)| frac.chars().take_while(|c| *c == '0' || *c == '#').count())
        .unwrap_or(0);
    if !percent && !grouped && symbol.is_none() && decimals == 0 {
        return None;
    }
    let shown = if percent { v * 100.0 } else { v };
    let mut body = format!("{:.*}", decimals, shown.abs());
    if grouped {
        body = group_thousands(&body);
    }
    let sign = if shown < 0.0 && body.chars().any(|c| ('1'..='9').contains(&c)) {
        "-"
    } else {
        ""
    };
    let places = decimals.min(9) as u8;
    Some(match (symbol, percent) {
        (_, true) => (format!("{sign}{body}%"), Format::Percent(places)),
        (Some(sym), false) => (format!("{sign}{sym}{body}"), Format::Money(places)),
        (None, false) if grouped => (format!("{sign}{body}"), Format::Grouped(places)),
        (None, false) => (format!("{sign}{body}"), Format::Fixed(places)),
    })
}

fn number_cell(v: f64, code: Option<&str>) -> Cell {
    match code.and_then(|c| apply_number_format(v, c)) {
        Some((text, fmt)) => Cell {
            text,
            num: Some(v),
            fmt: Some(fmt),
        },
        None => Cell::number(v, format_float(v)),
    }
}

fn cell_from_data(d: &Data, code: Option<&str>) -> Cell {
    match d {
        Data::Empty => Cell::default(),
        Data::String(s) => Cell::infer(s.clone()),
        Data::Int(i) => number_cell(*i as f64, code),
        Data::Float(f) => number_cell(*f, code),
        Data::Bool(b) => Cell::text(if *b { "TRUE" } else { "FALSE" }.into()),
        Data::DateTime(dt) => Cell::text(format_datetime(dt)),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Cell::text(s.clone()),
        Data::Error(e) => Cell::text(e.to_string()),
    }
}

fn format_datetime(dt: &ExcelDateTime) -> String {
    if dt.is_duration() {
        let secs = (dt.as_f64() * 86400.0).round() as i64;
        return format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60);
    }
    let Some(ndt) = dt.as_datetime() else {
        return format_float(dt.as_f64());
    };
    let v = dt.as_f64();
    if v.fract() == 0.0 {
        ndt.format("%Y-%m-%d").to_string()
    } else if v < 1.0 {
        ndt.format("%H:%M:%S").to_string()
    } else {
        ndt.format("%Y-%m-%d %H:%M:%S").to_string()
    }
}

fn decode(buf: &[u8]) -> String {
    let buf = buf.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(buf);
    match std::str::from_utf8(buf) {
        Ok(s) => s.to_string(),
        // Fall back to Latin-1, which is what most non-UTF-8 CSV exports are.
        Err(_) => buf.iter().map(|&b| b as char).collect(),
    }
}

fn sniff_delimiter(text: &str, path: Option<&Path>) -> u8 {
    let ext = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "tsv" || ext == "tab" {
        return b'\t';
    }
    let delimiters = *b",;\t|";
    let mut counts = [0; 4];
    let mut quoted = false;
    for byte in text
        .split_inclusive('\n')
        .skip_while(|line| line.trim().is_empty())
        .flat_map(str::bytes)
    {
        match byte {
            b'"' => quoted = !quoted,
            b'\r' | b'\n' if !quoted => break,
            _ if !quoted => {
                if let Some(i) = delimiters.iter().position(|&d| d == byte) {
                    counts[i] += 1;
                }
            }
            _ => {}
        }
    }
    delimiters
        .into_iter()
        .zip(counts)
        .max_by_key(|&(_, count)| count)
        .filter(|&(_, count)| count > 0)
        .map(|(delim, _)| delim)
        .unwrap_or(b',')
}

fn read_csv(buf: &[u8], delimiter: Option<char>, path: Option<&Path>) -> Result<Vec<Vec<Cell>>> {
    let text = decode(buf);
    let delim = match delimiter {
        Some(c) if c.is_ascii() => c as u8,
        Some(c) => bail!("delimiter must be an ASCII character, got '{c}'"),
        None => sniff_delimiter(&text, path),
    };
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delim)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.context("parsing CSV")?;
        rows.push(rec.iter().map(|f| Cell::infer(f.to_string())).collect());
    }
    Ok(rows)
}

fn build_table(raw: Vec<Vec<Cell>>, opts: &LoadOptions) -> Table {
    let mut rows: Vec<Vec<Cell>> = raw
        .into_iter()
        .skip(opts.skip)
        .filter(|r| opts.keep_empty || r.iter().any(|c| !c.is_empty()))
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    for r in &mut rows {
        r.resize(width, Cell::default());
    }

    let header_cells = if opts.no_header || rows.is_empty() {
        vec![Cell::default(); width]
    } else {
        rows.remove(0)
    };

    // Drop trailing columns that have neither a header nor any data
    // (common in Excel sheets with stray formatting).
    let mut ncols = width;
    while ncols > 0
        && header_cells[ncols - 1].is_empty()
        && rows.iter().all(|r| r[ncols - 1].is_empty())
    {
        ncols -= 1;
    }
    for r in &mut rows {
        r.truncate(ncols);
    }

    // A column without a name keeps an empty header; refer to it by position (#3).
    let mut headers: Vec<String> = Vec::with_capacity(ncols);
    for c in header_cells.iter().take(ncols) {
        let base = c.text.trim().replace(['\n', '\r'], " ");
        let mut name = base.clone();
        let mut n = 2;
        while !base.is_empty() && headers.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        headers.push(name);
    }
    Table { headers, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(v: f64, code: &str) -> Option<String> {
        apply_number_format(v, code).map(|(t, _)| t)
    }

    #[test]
    fn applies_excel_number_formats() {
        assert_eq!(shown(14400.0, "$#,##0.00").as_deref(), Some("$14,400.00"));
        assert_eq!(
            shown(-7200.0, "\"$\"#,##0;(\"$\"#,##0)").as_deref(),
            Some("-$7,200")
        );
        assert_eq!(shown(0.325, "0.0%").as_deref(), Some("32.5%"));
        assert_eq!(shown(-0.05, "0%").as_deref(), Some("-5%"));
        assert_eq!(shown(1234567.891, "#,##0").as_deref(), Some("1,234,568"));
        assert_eq!(shown(1.23456, "0.000").as_deref(), Some("1.235"));
        assert_eq!(
            shown(1200.0, "[$€-x-euro2] #,##0.00").as_deref(),
            Some("€1,200.00")
        );
        assert_eq!(
            shown(-0.0001, "0.00").as_deref(),
            Some("0.00"),
            "no '-0.00'"
        );
    }

    #[test]
    fn leaves_general_and_plain_formats_alone() {
        assert_eq!(shown(12.5, "General"), None);
        assert_eq!(shown(12.0, "0"), None);
        assert_eq!(shown(12.0, ""), None);
    }
}
