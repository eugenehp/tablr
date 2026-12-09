//! What a cell holds: a number if the text plainly is one, else the words.
//!
//! Vendored from pdf2docx (`src/xlsx/values.rs`, MIT OR Apache-2.0): that
//! module is private to the crate, and depending on pdf2docx would pull in
//! its whole PDF stack for one function.
//!
//! A page has no types. `1,234.50` is a string of glyphs on it, and so is
//! `(1,234.50)`, which an accountant reads as minus twelve hundred, and so is
//! `45%` and `$1,234` and `12.5pt`. A sheet that keeps them all as text is a
//! picture of a table rather than a table: nothing adds up, nothing sorts, and
//! the column of figures is a column of sentences.
//!
//! So a cell that looks like a number is written as one, with the way it was
//! printed kept as the cell's format, and everything else is written as text.
//! Where there is any doubt the text wins: a wrong number is worse than a right
//! string, because it will be added to something.

/// What a page's cell turns out to hold.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A number, and the format it was printed in.
    Number(f64, Format),
    Text(String),
}

/// How the page printed a number, so the sheet can print it the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Plain,
    /// Printed with this many decimal places and no grouping: `48.00`.
    Fixed(u8),
    /// Grouped by thousands, with this many decimal places.
    Grouped(u8),
    /// A percentage, with this many decimal places.
    Percent(u8),
    /// Money, with a leading symbol and this many decimal places.
    Money(u8),
}

/// Read a cell's text as a number where it plainly is one.
pub fn read(text: &str) -> Value {
    let raw = text.trim();
    if raw.is_empty() {
        return Value::Text(String::new());
    }
    if let Some(v) = number(raw) {
        return v;
    }
    Value::Text(raw.to_string())
}

fn number(raw: &str) -> Option<Value> {
    let mut s = raw;
    let mut negative = false;
    let mut money = false;
    let mut percent = false;

    // An accountant writes a negative in brackets, and a page that was set from
    // a spreadsheet in the first place is full of them.
    if let Some(inner) = s.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        negative = true;
        s = inner.trim();
    }
    if let Some(rest) = s.strip_prefix('-').or_else(|| s.strip_prefix('\u{2212}')) {
        negative = !negative;
        s = rest.trim_start();
    }
    for sym in ['$', '\u{a3}', '\u{20ac}', '\u{a5}'] {
        if let Some(rest) = s.strip_prefix(sym) {
            money = true;
            s = rest.trim_start();
            break;
        }
    }
    if let Some(rest) = s.strip_suffix('%') {
        percent = true;
        s = rest.trim_end();
    }
    if s.is_empty() {
        return None;
    }

    // Only digits, thousands separators and one point. A bare `1.2.3` is a
    // version, `12-14` is a range, and `1 234` may be two numbers with a space
    // between them — none of them is a quantity.
    let grouped = s.contains(',');
    let mut digits = String::with_capacity(s.len());
    let mut points = 0;
    for c in s.chars() {
        match c {
            '0'..='9' => digits.push(c),
            ',' => {}
            '.' => {
                points += 1;
                digits.push('.');
            }
            _ => return None,
        }
    }
    if points > 1 || digits.is_empty() || !digits.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // A grouped number groups by threes, or it is not grouped: `1,23` is not a
    // number a page would print, and `2,000,00` is a typo we should not read.
    if grouped && !groups_by_threes(s) {
        return None;
    }
    let mut value: f64 = digits.parse().ok()?;
    if negative {
        value = -value;
    }
    let places = digits
        .split_once('.')
        .map(|(_, frac)| frac.len().min(9) as u8)
        .unwrap_or(0);
    let format = match (money, percent, grouped, places) {
        (true, _, _, _) => Format::Money(places),
        (_, true, _, _) => Format::Percent(places),
        (_, _, true, _) => Format::Grouped(places),
        // A page that printed `48.00` meant the pence, and a sheet that shows
        // `48` for it has changed what the column says.
        (_, _, _, 1..) => Format::Fixed(places),
        _ => Format::Plain,
    };
    if percent {
        value /= 100.0;
    }
    Some(Value::Number(value, format))
}

fn groups_by_threes(s: &str) -> bool {
    let whole = s.split('.').next().unwrap_or(s);
    let mut parts = whole.split(',');
    let Some(first) = parts.next() else {
        return false;
    };
    if first.is_empty() || first.len() > 3 {
        return false;
    }
    parts.clone().count() > 0 && parts.all(|p| p.len() == 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(s: &str) -> Option<f64> {
        match read(s) {
            Value::Number(v, _) => Some(v),
            Value::Text(_) => None,
        }
    }

    #[test]
    fn reads_the_numbers_a_page_prints() {
        assert_eq!(num("42"), Some(42.0));
        assert_eq!(num("1,234.50"), Some(1234.5));
        assert_eq!(num("(1,234.50)"), Some(-1234.5));
        assert_eq!(num("-7"), Some(-7.0));
        assert_eq!(num("$1,234"), Some(1234.0));
        assert_eq!(num("45%"), Some(0.45));
        assert_eq!(num("0.5"), Some(0.5));
    }

    #[test]
    fn leaves_alone_what_is_not_a_quantity() {
        for s in [
            "1.2.3", "12-14", "1 234", "Q1", "2,00", "1,2345", "", "-", "n/a", "12pt",
        ] {
            assert_eq!(num(s), None, "{s:?} is not a number");
        }
    }

    #[test]
    fn keeps_the_way_it_was_printed() {
        assert_eq!(read("1,234.50"), Value::Number(1234.5, Format::Grouped(2)));
        assert_eq!(read("45%"), Value::Number(0.45, Format::Percent(0)));
        assert_eq!(read("$12"), Value::Number(12.0, Format::Money(0)));
        assert_eq!(read("7"), Value::Number(7.0, Format::Plain));
        assert_eq!(read("48.00"), Value::Number(48.0, Format::Fixed(2)));
    }
}
