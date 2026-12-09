// List the TeX Live files the in-browser pdfTeX reads, so the page can
// prefetch and cache them (public/swiftlatex/manifest.json).
//
// Compiles reference documents made by tablr's own wasm build (both
// templates, landscape, long tables, rotation, symbols, ...) with the engine
// in headless Chrome against a running `tablr serve`, and records every
// /texlive/ request and whether the file exists. Usage:
//
//   tablr serve --port 8099 &
//   node scripts/build-latex-manifest.mjs http://localhost:8099
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const base = process.argv[2] ?? 'http://localhost:8080';
const chrome =
  process.env.CHROME ??
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : '/usr/bin/google-chrome');

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const wasm = await import(here('../src/wasm/tablr.js'));
wasm.initSync({ module: readFileSync(here('../src/wasm/tablr_bg.wasm')) });

// Reference tables touching everything that pulls in packages and fonts:
// every symbol and accented letter tablr writes, long text, a title and a
// caption, at every font size, for each template's base size. A static host
// (GitHub Pages) can serve only the files listed, so be thorough.
const symbols =
  '≥ ≤ ≠ ≈ ≡ ∼ − ∓ ∞ √ ∑ ∏ ∫ ∂ ∆ ∇ ∈ ∉ ⊂ ⊆ ∪ ∩ ∧ ∨ ∀ ∃ ∅ ∝ ′ ″ → ← ↔ ↑ ↓ ⇒ ⇐ ⇔ ✓ ✗ ★ · ∘ ' +
  'α β γ δ ε ζ η θ ι κ λ μ ν ξ π ρ σ τ υ φ χ ψ ω Γ Δ Θ Λ Ξ Π Σ Υ Φ Ψ Ω ' +
  '‘ ’ ‚ “ ” „ – — † ‡ • … ‰ ‹ › € ™ ' +
  [...Array(0x180 - 0xa1).keys()].map((i) => String.fromCodePoint(0xa1 + i)).filter((c) => c.trim()).join(' ') +
  ' & % $ # _ { } ~ ^ \\ < > |';
const long = 'a long description that wraps over several lines in the table '.repeat(3);
const quote = (t) => `"${t.replaceAll('"', '""')}"`;
let csv = 'ID,Status,Owner,Price,Description\n';
csv += `0,${quote(symbols)},Carla Díaz,"$1,234.50",${quote(symbols)}\n`;
for (let i = 1; i < 60; i++) {
  csv += `${i},Waiting on vendor,Carla Díaz,"$1,234.50",${long} x ≥ 3 ✓ α → é ü\n`;
}
const session = new wasm.Session(new TextEncoder().encode(csv), 'ref.csv');
const common = ['--title', 'Title ± ≥ ✓', '--caption', 'Caption ± α'];
const variants = [];
for (const template of [['--acm-format', 'sigconf'], ['--acm-format', 'acmsmall'], ['--template', 'article']]) {
  for (const size of ['tiny', 'scriptsize', 'footnotesize', 'small', 'normalsize', 'large']) {
    variants.push([...template, '--font-size', size, '--fit', 'none', ...common]);
  }
}
variants.push(
  ['--striped', '--latex-style', 'grid', ...common],
  ['--template', 'article', '--orientation', 'landscape', ...common],
  ['--orientation', 'landscape', '--fit', 'rotate', ...common],
  ['--fit', 'rotate', '--vertical-text', 'up', '--rotate-headers', 'on', ...common],
  ['--fit', 'split', ...common],
  ['--acm-format', 'manuscript', '-n', '5', ...common],
  ['-n', '5', '--fit', 'scale', '--latex-style', 'plain'],
);
const docs = variants.map(
  (v) => new TextDecoder().decode(session.latexForPdf(['-f', 'pdf', '--long-table-env', 'supertabular', ...v]).bytes),
);

const browser = await puppeteer.launch({ executablePath: chrome, headless: 'new' });
const files = new Map(); // key -> status
let failed = 0;
try {
  const page = await browser.newPage();
  page.on('response', (r) => {
    const m = /\/texlive\/pdftex\/(.+)$/.exec(r.url());
    if (m && (r.status() === 200 || r.status() === 301)) files.set(decodeURIComponent(m[1]), r.status());
  });
  await page.goto(base, { waitUntil: 'domcontentloaded' });
  // Browsers without a prebuilt format build one from pdflatex.ini: list
  // what that reads too, so static hosts can serve it.
  const built = await page.evaluate(async () => {
    // Kept for the reference compiles below (the server may have none).
    const w = await new Promise((resolve, reject) => {
      const w = new Worker('/swiftlatex/swiftlatexpdftex.js');
      w.onmessage = (ev) => (ev.data?.result === 'ok' ? resolve(w) : reject(new Error('engine')));
    });
    w.postMessage({ cmd: 'settexliveurl', url: `${location.origin}/texlive/` });
    const r = await new Promise((resolve) => {
      w.onmessage = (ev) => ev.data?.cmd === 'compile' && resolve(ev.data);
      w.postMessage({ cmd: 'compileformat' });
    });
    w.terminate();
    if (r.result === 'ok') window.__fmt = r.pdf;
    return r.result === 'ok';
  });
  console.log(`format build: ${built ? 'ok' : 'FAILED'} (${files.size} files)`);
  for (const [i, tex] of docs.entries()) {
    const ok = await page.evaluate(async (tex) => {
      // tablr's wrapper, with only the format handed over: every TeX file is
      // still fetched (and so recorded).
      const w = await new Promise((resolve, reject) => {
        const w = new Worker('/swiftlatex/latex-worker.js');
        w.onmessage = (ev) => (ev.data?.result === 'ok' ? resolve(w) : reject(new Error('engine')));
      });
      w.postMessage({ cmd: 'settexliveurl', url: `${location.origin}/texlive/` });
      if (window.__fmt) {
        w.postMessage({
          cmd: 'tablr-preload',
          files: [{ key: '10/swiftlatexpdftex.fmt', status: 200, fileid: 'swiftlatexpdftex.fmt', body: window.__fmt.slice(0) }],
        });
      }
      // As the app does: a seeded page count (see src/lib/pdftex.js).
      w.postMessage({ cmd: 'writefile', url: 'main.aux', src: '\\relax\n\\newlabel{TotPages}{{1}{1}{}{page.1}{}}\n\\gdef \\@abspage@last{1}\n' });
      w.postMessage({ cmd: 'writefile', url: 'main.tex', src: tex });
      w.postMessage({ cmd: 'setmainfile', url: 'main.tex' });
      const r = await new Promise((resolve) => {
        w.onmessage = (ev) => ev.data?.cmd === 'compile' && resolve(ev.data);
        w.postMessage({ cmd: 'compilelatex' });
      });
      w.terminate();
      if (r.result === 'ok') return { ok: true };
      // The TeX error (lines starting with "!") and its context, for the log.
      const lines = (r.log ?? '').split('\n');
      const errors = lines.flatMap((l, i) => (l.startsWith('!') ? [lines.slice(i, i + 4).join('\n')] : []));
      return { ok: false, error: errors.slice(0, 2).join('\n') || lines.slice(-15).join('\n') };
    }, tex);
    console.log(`reference ${i + 1}/${docs.length}: ${ok.ok ? 'ok' : 'FAILED'} (${files.size} files so far)`);
    if (!ok.ok) {
      console.log(ok.error);
      failed++;
    }
  }
} finally {
  await browser.close();
}

files.set('10/swiftlatexpdftex.fmt', 200);
const list = [...files].map(([key, status]) => ({ key, status })).sort((a, b) => a.key.localeCompare(b.key));
const out = here('../public/swiftlatex/manifest.json');
writeFileSync(out, JSON.stringify({ files: list }, null, 0) + '\n');
const found = list.filter((f) => f.status === 200).length;
console.log(`wrote ${out}: ${found} files, ${list.length - found} known-missing`);
if (failed) {
  console.error(`${failed} reference document(s) failed to compile: this TeX Live lacks packages tablr needs`);
  process.exit(1);
}
