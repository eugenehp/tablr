# Changelog

## 0.1.0 — unreleased

First release.

- Read CSV/TSV and Excel/ODS (`.xlsx .xlsm .xlsb .xls .ods`), applying `.xlsx` number formats.
- Select, reorder, rename and transpose columns; filter, sort and page rows; format numbers.
- Output text, Markdown, LaTeX (ACM `acmart` or `article`), HTML, CSV, TSV and PDF.
- Fit tables to the page: wrapped headers and text, vertical short text (cell by cell, up to
  three lines, 270° or +90°), smaller fonts, landscape, rows continuing on the next page,
  columns split into parts, or scaling; padding and orientation controls.
- Readable symbols and scripts in every PDF path (font fallback, bidirectional text, XeLaTeX).
- PDFs via LaTeX (fast cached pdflatex, xelatex when needed), pandoc, or tablr's own typesetter.
- `tablr serve`: a web app that converts entirely in the browser (WebAssembly), with in-browser
  LaTeX cached in IndexedDB, a phone layout, and a static GitHub Pages build.
