//! tablr: Excel/CSV tables to Markdown, LaTeX, HTML, CSV and PDF.

pub mod app;
pub mod draw;
pub mod engine;
pub mod filter;
pub mod fit;
#[cfg(not(target_arch = "wasm32"))]
pub mod pdf;
pub mod reader;
pub mod render;
pub mod table;
pub mod values;
