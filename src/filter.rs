use crate::table::{Cell, Table, parse_number};
use anyhow::{Context, Result, bail};
use regex::{Regex, RegexBuilder};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Match,
    NotMatch,
    Contains,
    StartsWith,
    EndsWith,
}

// Longer operators first so that `>=` wins over `>` at the same position.
const OPS: &[(&str, Op)] = &[
    ("!=", Op::Ne),
    (">=", Op::Ge),
    ("<=", Op::Le),
    ("==", Op::Eq),
    ("!~", Op::NotMatch),
    ("^=", Op::StartsWith),
    ("$=", Op::EndsWith),
    ("*=", Op::Contains),
    ("=", Op::Eq),
    (">", Op::Gt),
    ("<", Op::Lt),
    ("~", Op::Match),
];

pub const SYNTAX_HELP: &str = "\
FILTER SYNTAX (-w/--where, repeatable; combined with AND, or OR with --any):
  COL=VALUE   COL==VALUE   equal (numeric when both sides are numbers)
  COL!=VALUE               not equal          (COL!= means \"not empty\")
  COL>N  COL>=N  COL<N  COL<=N   comparison (numeric, else lexical)
  COL~REGEX   COL!~REGEX   regex match / no match
  COL*=TEXT                contains
  COL^=TEXT   COL$=TEXT    starts with / ends with
  COL is a column name or 1-based index (3 or #3). -i makes text ops case-insensitive.";

pub struct Filter {
    col: usize,
    op: Op,
    value: String,
    num: Option<f64>,
    re: Option<Regex>,
    ignore_case: bool,
}

impl Filter {
    pub fn parse(expr: &str, table: &Table, ignore_case: bool) -> Result<Filter> {
        let found = expr.char_indices().find_map(|(i, _)| {
            OPS.iter()
                .find(|(tok, _)| expr[i..].starts_with(tok))
                .map(|&(tok, op)| (i, tok, op))
        });
        let Some((pos, tok, op)) = found else {
            bail!("invalid filter '{expr}': no operator found\n\n{SYNTAX_HELP}");
        };
        let col_spec = expr[..pos].trim();
        if col_spec.is_empty() {
            bail!("invalid filter '{expr}': missing column name");
        }
        let col = table
            .resolve_column(col_spec)
            .with_context(|| format!("in filter '{expr}'"))?;
        let value = expr[pos + tok.len()..].trim().to_string();
        let re = match op {
            Op::Match | Op::NotMatch => Some(
                RegexBuilder::new(&value)
                    .case_insensitive(ignore_case)
                    .build()
                    .with_context(|| format!("invalid regex in filter '{expr}'"))?,
            ),
            _ => None,
        };
        let value = if ignore_case {
            value.to_lowercase()
        } else {
            value
        };
        Ok(Filter {
            col,
            op,
            num: parse_number(&value),
            value,
            re,
            ignore_case,
        })
    }

    pub fn matches(&self, row: &[Cell]) -> bool {
        let cell = &row[self.col];
        let text = cell.text.trim();
        let folded;
        let text = if self.ignore_case {
            folded = text.to_lowercase();
            folded.as_str()
        } else {
            text
        };
        match self.op {
            Op::Eq => self.equals(cell, text),
            Op::Ne => !self.equals(cell, text),
            Op::Gt | Op::Ge | Op::Lt | Op::Le => {
                if cell.is_empty() {
                    return false;
                }
                let ord = match (cell.num, self.num) {
                    (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
                    _ => text.cmp(self.value.as_str()),
                };
                match self.op {
                    Op::Gt => ord == Ordering::Greater,
                    Op::Ge => ord != Ordering::Less,
                    Op::Lt => ord == Ordering::Less,
                    _ => ord != Ordering::Greater,
                }
            }
            Op::Match => self.re.as_ref().unwrap().is_match(&cell.text),
            Op::NotMatch => !self.re.as_ref().unwrap().is_match(&cell.text),
            Op::Contains => text.contains(&self.value),
            Op::StartsWith => text.starts_with(&self.value),
            Op::EndsWith => text.ends_with(&self.value),
        }
    }

    fn equals(&self, cell: &Cell, text: &str) -> bool {
        match (cell.num, self.num) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
            _ => text == self.value,
        }
    }
}

pub fn apply(table: &mut Table, filters: &[Filter], any: bool) {
    if filters.is_empty() {
        return;
    }
    table.rows.retain(|row| {
        if any {
            filters.iter().any(|f| f.matches(row))
        } else {
            filters.iter().all(|f| f.matches(row))
        }
    });
}
