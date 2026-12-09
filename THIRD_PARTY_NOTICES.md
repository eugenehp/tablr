# Third-party components

tablr is licensed under MIT OR Apache-2.0 (see `LICENSE-MIT`, `LICENSE-APACHE`).
It includes or loads the following components under their own licenses.

## Bundled

| Component | Where | License |
|---|---|---|
| [SwiftLaTeX](https://github.com/SwiftLaTeX/SwiftLaTeX) pdfTeX engine (`swiftlatexpdftex.js`, `.wasm`, `PdfTeXEngine.js`), release v20022022, unmodified | `web/public/swiftlatex/` | GNU AGPL-3.0 (`web/public/swiftlatex/LICENSE`); source at the link |
| Libertinus Serif (Regular, Bold, Italic) | `assets/fonts/`, embedded in instant PDFs | SIL Open Font License 1.1 (`assets/fonts/Libertinus-OFL.txt`) |
| Latin Modern Roman 10 (Regular, Bold, Italic) | `assets/fonts/`, embedded in instant PDFs | GUST Font License (`assets/fonts/LatinModern-GUST-FONT-LICENSE.txt`) |
| [PDF.js](https://github.com/mozilla/pdf.js) (`pdfjs-dist`) | web app bundle (phone PDF preview) | Apache-2.0 |
| [Svelte](https://svelte.dev) | web app bundle | MIT |
| Number recognition (`src/values.rs`), from [pdf2docx](https://github.com/eugenehp/pdf2docx) | source | MIT OR Apache-2.0 |
| Rust crates (calamine, clap, csv, regex, axum, tokio, pdf-writer, subsetter, ttf-parser, unicode-bidi, miniz_oxide, wasm-bindgen, …) | compiled in | MIT and/or Apache-2.0 (see each crate) |

The SwiftLaTeX engine runs as a separate program (a Web Worker) that tablr
starts through its own small wrapper (`web/public/swiftlatex/latex-worker.js`);
tablr does not modify it.

## Read at run time, not bundled

`tablr serve` hands the browser files from the local TeX Live installation, and
the GitHub Pages build copies those files into the site:

- TeX/LaTeX packages, classes and fonts read by pdfTeX (various free licenses,
  mostly LPPL, OFL, GUST, GPL with font exception; see TeX Live's own documentation).
- Fallback fonts for the instant PDF: DejaVu Sans (Bitstream Vera / public
  domain style license), Noto Emoji (OFL 1.1), IPAex Mincho (IPA Font License),
  FandolSong (GPL with font exception), UnBatang (GPL).

PDFs that tablr writes embed subsets of the fonts above, as their licenses allow.
