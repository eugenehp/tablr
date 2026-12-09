// Make dist/ a self-contained static site (for GitHub Pages and the like):
// copies, from a running `tablr serve`, the TeX Live files the in-browser
// LaTeX needs (per public/swiftlatex/manifest.json), the fallback fonts for
// the instant PDF, and the server's capabilities as capabilities.json.
// Run after `vite build`:
//
//   tablr serve --port 8099 &
//   node scripts/export-static.mjs http://localhost:8099
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const base = (process.argv[2] ?? 'http://localhost:8080').replace(/\/$/, '');
const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const FALLBACK_FONTS = ['DejaVuSans.ttf', 'NotoEmoji-Regular.ttf', 'ipaexm.ttf', 'FandolSong-Regular.otf', 'UnBatang.ttf'];

const caps = await fetch(`${base}/api/capabilities`).then((r) => r.json());
if (!caps.latex_in_browser) {
  console.error('the server has no TeX Live: nothing to export (the site still works without LaTeX)');
  process.exit(1);
}

function save(path, bytes) {
  const out = dist + path;
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, Buffer.from(bytes));
}

const manifest = JSON.parse(readFileSync(dist + 'swiftlatex/manifest.json', 'utf8'));
let files = 0;
let bytes = 0;
const queue = manifest.files.filter((f) => f.status === 200);
async function worker() {
  while (queue.length) {
    const f = queue.shift();
    const r = await fetch(`${base}/texlive/pdftex/${f.key}`);
    if (!r.ok) continue; // e.g. no prebuilt format: browsers build their own
    const body = await r.arrayBuffer();
    save(`texlive/pdftex/${f.key}`, body);
    files++;
    bytes += body.byteLength;
  }
}
await Promise.all(Array.from({ length: 8 }, worker));

let fonts = 0;
for (const name of FALLBACK_FONTS) {
  const r = await fetch(`${base}/fonts/${name}`);
  if (!r.ok) continue;
  const body = await r.arrayBuffer();
  save(`fonts/${name}`, body);
  fonts++;
  bytes += body.byteLength;
}

// Static hosts can't run the format build's helper endpoint; say so.
save('capabilities.json', new TextEncoder().encode(JSON.stringify({ ...caps, static: true }) + '\n'));
console.log(`exported ${files} TeX files and ${fonts} fonts (${(bytes / 1e6).toFixed(1)} MB) into ${dist}`);
