// Build the in-browser pdfTeX engine's LaTeX format (swiftlatexpdftex.fmt).
//
// A format must be made by the same engine that loads it, so this runs the
// engine itself, in headless Chrome, against a running `tablr serve` (which
// provides the TeX Live files). Usage:
//
//   tablr serve --port 8099 &   # from a build that includes public/swiftlatex
//   node scripts/build-format.mjs http://localhost:8099
//
// Writes public/swiftlatex/swiftlatexpdftex.fmt; then rebuild (npm run build,
// cargo build) so the server can hand it out.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const base = process.argv[2] ?? 'http://localhost:8080';
const chrome =
  process.env.CHROME ??
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : '/usr/bin/google-chrome');

const browser = await puppeteer.launch({ executablePath: chrome, headless: 'new' });
try {
  const page = await browser.newPage();
  page.on('console', (m) => {
    if (m.type() === 'error') console.error('[page]', m.text());
  });
  await page.goto(base, { waitUntil: 'domcontentloaded' });
  const started = Date.now();
  const b64 = await page.evaluate(async () => {
    const w = new Worker('/swiftlatex/swiftlatexpdftex.js');
    await new Promise((resolve, reject) => {
      w.onmessage = (ev) => (ev.data?.result === 'ok' ? resolve() : reject(new Error('engine failed')));
    });
    w.postMessage({ cmd: 'settexliveurl', url: `${location.origin}/texlive/` });
    const r = await new Promise((resolve) => {
      w.onmessage = (ev) => ev.data?.cmd === 'compile' && resolve(ev.data);
      w.postMessage({ cmd: 'compileformat' });
    });
    if (r.result !== 'ok') throw new Error(`format build failed:\n${(r.log ?? '').slice(-3000)}`);
    const bytes = new Uint8Array(r.pdf);
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(s);
  });
  const out = fileURLToPath(new URL('../public/swiftlatex/swiftlatexpdftex.fmt', import.meta.url));
  const data = Buffer.from(b64, 'base64');
  writeFileSync(out, data);
  console.log(`wrote ${out} (${(data.length / 1e6).toFixed(1)} MB) in ${((Date.now() - started) / 1000).toFixed(1)} s`);
} finally {
  await browser.close();
}
