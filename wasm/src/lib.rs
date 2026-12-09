//! tablr in the browser. The file never leaves the page: its bytes are held
//! by a [`Session`] and every conversion runs here, from the same CLI
//! arguments the command line takes.

use clap::Parser;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use tablr::app::{self, Cli, Format};
use tablr::{reader, table::Table};
use wasm_bindgen::prelude::*;

fn js_err(e: anyhow::Error) -> JsError {
    JsError::new(&format!("{e:#}"))
}

/// An opened file. Parsing a workbook is the slow part, so the parsed table is
/// kept for as long as the input options (sheet, delimiter, ...) stay the same.
#[wasm_bindgen]
pub struct Session {
    bytes: Vec<u8>,
    name: String,
    cache: RefCell<Option<(Vec<String>, Table)>>,
}

/// The arguments that change how the file is read.
fn input_key(cli: &Cli) -> Vec<String> {
    vec![
        format!("{:?}", cli.sheet),
        format!("{:?}", cli.delimiter),
        cli.no_header.to_string(),
        cli.skip.to_string(),
        cli.keep_empty.to_string(),
    ]
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>, name: String) -> Session {
        Session {
            bytes,
            name,
            cache: RefCell::new(None),
        }
    }

    /// Sheet names for spreadsheets, `undefined` for CSV.
    pub fn sheets(&self) -> Result<Option<Vec<String>>, JsError> {
        if !reader::is_excel(Path::new(&self.name)) {
            return Ok(None);
        }
        reader::list_sheets_bytes(&self.bytes)
            .map(Some)
            .map_err(js_err)
    }

    fn cli(&self, args: Vec<String>) -> Result<Cli, JsError> {
        let argv = ["tablr".to_string(), self.name.clone()]
            .into_iter()
            .chain(args);
        let mut cli =
            Cli::try_parse_from(argv).map_err(|e| JsError::new(&e.render().to_string()))?;
        cli.input = PathBuf::from(&self.name);
        cli.output = None;
        cli.keep_source = false;
        app::validate(&cli).map_err(js_err)?;
        Ok(cli)
    }

    fn table(&self, cli: &Cli) -> Result<Table, JsError> {
        let key = input_key(cli);
        if let Some((k, t)) = self.cache.borrow().as_ref()
            && *k == key
        {
            return Ok(t.clone());
        }
        let t = app::load_table_bytes(cli, &self.bytes).map_err(js_err)?;
        *self.cache.borrow_mut() = Some((key, t.clone()));
        Ok(t)
    }

    /// Rows and per-column summaries, as JSON: `{rows, columns: [{name, kind, filled, example}]}`.
    pub fn inspect(&self, args: Vec<String>) -> Result<String, JsError> {
        let cli = self.cli(args)?;
        let table = self.table(&cli)?;
        let columns: Vec<serde_json::Value> = app::column_info(&table)
            .into_iter()
            .map(|c| {
                serde_json::json!({
                    "name": c.name, "kind": c.kind, "filled": c.filled, "example": c.example,
                })
            })
            .collect();
        Ok(serde_json::json!({ "rows": table.rows.len(), "columns": columns }).to_string())
    }

    /// Convert with CLI arguments (`-f markdown`, `-c ...`, `--fit split`, ...).
    pub fn convert(&self, args: Vec<String>) -> Result<Output, JsError> {
        let cli = self.cli(args)?;
        let table = self.table(&cli)?;
        let out = app::convert(&cli, table).map_err(js_err)?;
        let (mime, ext) = match out.format {
            Format::Text | Format::Ascii => ("text/plain", "txt"),
            Format::Markdown => ("text/markdown", "md"),
            Format::Latex => ("application/x-latex", "tex"),
            Format::Html => ("text/html", "html"),
            Format::Csv => ("text/csv", "csv"),
            Format::Tsv => ("text/tab-separated-values", "tsv"),
            Format::Pdf => ("application/pdf", "pdf"),
        };
        let stem = Path::new(&self.name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("table");
        Ok(Output {
            bytes: out.bytes,
            mime: mime.into(),
            filename: format!("{stem}.{ext}"),
            fit_note: out.fit_note.unwrap_or_default(),
        })
    }

    /// Fallback font files the instant PDF needs for this table's characters
    /// (fetch them and pass them to [`register_font`] before converting).
    #[wasm_bindgen(js_name = neededFonts)]
    pub fn needed_fonts(&self, args: Vec<String>) -> Result<Vec<String>, JsError> {
        let cli = self.cli(args)?;
        let table = self.table(&cli)?;
        let view = app::prepare(&cli, table).map_err(js_err)?;
        let layout = app::layout(&view, &cli, true);
        let have = tablr::draw::registered_fonts();
        Ok(tablr::draw::needed_fonts(&layout.parts, &layout.doc)
            .into_iter()
            .filter(|f| !have.contains(f))
            .map(String::from)
            .collect())
    }

    /// The standalone LaTeX document a PDF is compiled from (for in-browser pdfTeX).
    #[wasm_bindgen(js_name = latexForPdf)]
    pub fn latex_for_pdf(&self, args: Vec<String>) -> Result<Output, JsError> {
        let cli = self.cli(args)?;
        let table = self.table(&cli)?;
        let view = app::prepare(&cli, table).map_err(js_err)?;
        let (tex, note) = app::latex_document(&view, &cli, true);
        Ok(Output {
            bytes: tex.into_bytes(),
            mime: "application/x-latex".into(),
            filename: "table.tex".into(),
            fit_note: note.unwrap_or_default(),
        })
    }
}

/// Make a fallback font (fetched from the server's TeX Live) available to the PDF writer.
#[wasm_bindgen(js_name = registerFont)]
pub fn register_font(name: String, bytes: Vec<u8>) {
    tablr::draw::register_font(&name, bytes);
}

/// A conversion result.
#[wasm_bindgen(getter_with_clone)]
pub struct Output {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub filename: String,
    #[wasm_bindgen(js_name = fitNote)]
    pub fit_note: String,
}
