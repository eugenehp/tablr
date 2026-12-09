use crate::values::{self, Format, Value};
use anyhow::{Result, bail};
use std::cmp::Ordering;

/// A single cell: the display text plus a numeric value when the cell is a number.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub text: String,
    pub num: Option<f64>,
    /// How the number was written (`1,234.50`, `45%`, `$12`), used when re-formatting.
    pub fmt: Option<Format>,
}

impl Cell {
    /// Text cell whose numeric value is inferred (used for CSV and Excel strings).
    pub fn infer(text: String) -> Self {
        match values::read(&text) {
            Value::Number(n, fmt) => Cell {
                text,
                num: Some(n),
                fmt: Some(fmt),
            },
            Value::Text(_) => Cell::text(text),
        }
    }

    /// Text cell that is never treated as numeric (dates, booleans, errors).
    pub fn text(text: String) -> Self {
        Cell {
            text,
            num: None,
            fmt: None,
        }
    }

    pub fn number(num: f64, text: String) -> Self {
        Cell {
            text,
            num: Some(num),
            fmt: Some(Format::Plain),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Parse `42`, `1,234.50`, `(7)`, `$12`, `45%` (= 0.45); anything else is not a number.
pub fn parse_number(s: &str) -> Option<f64> {
    match values::read(s) {
        Value::Number(n, _) => Some(n),
        Value::Text(_) => None,
    }
}

/// Group the integer part of a plain decimal string by thousands.
pub fn group_thousands(s: &str) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = rest
        .split_once('.')
        .map_or((rest, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

impl Cell {
    /// Display text with numbers re-formatted to fixed decimals and/or thousands
    /// grouping, keeping percent and currency notation.
    pub fn formatted(&self, decimals: Option<usize>, thousands: bool) -> String {
        let Some(n) = self.num else {
            return self.text.clone();
        };
        if decimals.is_none() && !thousands {
            return self.text.clone();
        }
        let fmt = self.fmt.unwrap_or(Format::Plain);
        let shown = if matches!(fmt, Format::Percent(_)) {
            n * 100.0
        } else {
            n
        };
        let mut body = match decimals {
            Some(d) => format!("{shown:.d$}"),
            None => format_float(shown),
        };
        if thousands || matches!(fmt, Format::Grouped(_) | Format::Money(_)) {
            body = group_thousands(&body);
        }
        match fmt {
            Format::Percent(_) => format!("{body}%"),
            Format::Money(_) => {
                let sym = self
                    .text
                    .chars()
                    .find(|c| matches!(c, '$' | '£' | '€' | '¥'))
                    .unwrap_or('$');
                match body.strip_prefix('-') {
                    Some(b) => format!("-{sym}{b}"),
                    None => format!("{sym}{body}"),
                }
            }
            _ => body,
        }
    }
}

/// Format a float the way a spreadsheet would show it by default.
pub fn format_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{f:.0}")
    } else {
        format!("{f}")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn ncols(&self) -> usize {
        self.headers.len()
    }

    /// True when every non-empty cell in the column is numeric.
    pub fn is_numeric_column(&self, col: usize) -> bool {
        let mut any = false;
        for row in &self.rows {
            let c = &row[col];
            if c.is_empty() {
                continue;
            }
            if c.num.is_none() {
                return false;
            }
            any = true;
        }
        any
    }

    pub fn resolve_column(&self, spec: &str) -> Result<usize> {
        resolve_column(&self.headers, spec)
    }

    pub fn sort_by(&mut self, keys: &[(usize, bool)], ignore_case: bool) {
        self.rows.sort_by(|a, b| {
            for &(col, desc) in keys {
                let ord = compare_cells(&a[col], &b[col], ignore_case);
                // Empty cells always sort last, regardless of direction.
                let ord = match (a[col].is_empty(), b[col].is_empty()) {
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    _ if desc => ord.reverse(),
                    _ => ord,
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        });
    }

    /// Swap rows and columns. The first column's values head the new columns
    /// and the old headers become the first column, so a record reads down.
    pub fn transpose(&self) -> Table {
        let Some(first) = self.headers.first() else {
            return self.clone();
        };
        let mut headers = vec![first.clone()];
        headers.extend(self.rows.iter().map(|r| r[0].text.clone()));
        let rows = (1..self.ncols())
            .map(|c| {
                let mut row = vec![Cell::text(self.headers[c].clone())];
                row.extend(self.rows.iter().map(|r| r[c].clone()));
                row
            })
            .collect();
        Table { headers, rows }
    }

    /// Keep only the given columns, in the given order.
    pub fn select(&mut self, cols: &[usize]) {
        self.headers = cols.iter().map(|&c| self.headers[c].clone()).collect();
        for row in &mut self.rows {
            *row = cols.iter().map(|&c| row[c].clone()).collect();
        }
    }
}

/// Numbers compare numerically and sort before text; text compares lexically.
pub fn compare_cells(a: &Cell, b: &Cell, ignore_case: bool) -> Ordering {
    match (a.num, b.num) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) if ignore_case => a.text.to_lowercase().cmp(&b.text.to_lowercase()),
        (None, None) => a.text.cmp(&b.text),
    }
}

/// Resolve a column by exact name, case-insensitive name, or 1-based index (`3` or `#3`).
pub fn resolve_column(headers: &[String], spec: &str) -> Result<usize> {
    let s = spec.trim();
    if let Some(i) = headers.iter().position(|h| h == s) {
        return Ok(i);
    }
    let lower = s.to_lowercase();
    if let Some(i) = headers.iter().position(|h| h.to_lowercase() == lower) {
        return Ok(i);
    }
    let digits = s.strip_prefix('#').unwrap_or(s);
    if let Ok(n) = digits.parse::<usize>() {
        if n >= 1 && n <= headers.len() {
            return Ok(n - 1);
        }
        bail!("column index {n} out of range (1..={})", headers.len());
    }
    bail!(
        "unknown column '{s}'. Available columns: {}",
        headers
            .iter()
            .enumerate()
            .map(|(i, h)| if h.is_empty() {
                format!("#{} (no name)", i + 1)
            } else {
                format!("#{} {h}", i + 1)
            })
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Split a comma-separated list; `\,` escapes a literal comma.
pub fn split_list(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = spec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&',') => {
                cur.push(',');
                chars.next();
            }
            ',' => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parse a column list such as `Name,Age,3,5-7,City..Zip`.
pub fn parse_column_list(headers: &[String], spec: &str) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    for item in split_list(spec) {
        if let Ok(i) = resolve_column(headers, &item) {
            out.push(i);
            continue;
        }
        let range = item.split_once("..").or_else(|| {
            let (a, b) = item.split_once('-')?;
            (a.trim().parse::<usize>().is_ok() && b.trim().parse::<usize>().is_ok())
                .then_some((a, b))
        });
        match range {
            Some((a, b)) => {
                let a = resolve_column(headers, a)?;
                let b = resolve_column(headers, b)?;
                if a <= b {
                    out.extend(a..=b);
                } else {
                    out.extend((b..=a).rev());
                }
            }
            None => {
                resolve_column(headers, &item)?;
            }
        }
    }
    Ok(out)
}

/// Parse `Age:desc,Name` into (column, descending) pairs.
pub fn parse_sort(headers: &[String], spec: &str) -> Result<Vec<(usize, bool)>> {
    split_list(spec)
        .iter()
        .map(|item| {
            let (name, desc) = match item.rsplit_once(':') {
                Some((n, d)) if matches!(d.to_lowercase().as_str(), "desc" | "d") => (n, true),
                Some((n, a)) if matches!(a.to_lowercase().as_str(), "asc" | "a") => (n, false),
                _ => (item.as_str(), false),
            };
            Ok((resolve_column(headers, name)?, desc))
        })
        .collect()
}
