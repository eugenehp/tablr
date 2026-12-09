// tablr in the browser: the file is read here and every conversion runs here
// (WebAssembly, in a Web Worker so the page stays responsive). Nothing is
// uploaded; the server only hands out static files, fallback fonts and (for
// "Compile with LaTeX") TeX Live files.

import { asset } from './paths.js';

/** A conversion taking longer than this, while newer ones wait, is abandoned. */
const STALE_MS = 4000;

let worker = null;
let nextId = 1;
const pending = new Map(); // id -> { resolve, reject }
let opened = null; // { bytes, name } of the current file, to restore a restarted worker
const fonts = new Map(); // name -> bytes, likewise

function start() {
  worker = new Worker(new URL('./tablr.worker.js', import.meta.url), { type: 'module' });
  worker.onmessage = (ev) => {
    const { id, result, error } = ev.data;
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    if (error !== undefined) p.reject(new Error(error));
    else p.resolve(result);
  };
  worker.onerror = (e) => {
    for (const p of pending.values()) p.reject(new Error(e.message || 'tablr failed to load'));
    pending.clear();
  };
}

function call(method, params = {}, transfer = []) {
  if (!worker) start();
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, method, params }, transfer);
  });
}

/** Restart the worker (abandoning whatever it is computing) with the same file and fonts. */
async function restart() {
  worker?.terminate();
  for (const p of pending.values()) p.reject(new Error('superseded'));
  pending.clear();
  worker = null;
  if (opened) await call('open', { bytes: opened.bytes.slice(), name: opened.name });
  for (const [name, bytes] of fonts) await call('registerFont', { name, bytes: bytes.slice() });
}

export function loadWasm() {
  if (!worker) start();
  return Promise.resolve();
}

/** Open a File: returns { name, sheets }. The bytes stay in this browser. */
export async function openFile(file) {
  const bytes = new Uint8Array(await file.arrayBuffer());
  opened = { bytes, name: file.name };
  const { sheets } = await call('open', { bytes: bytes.slice(), name: file.name });
  return { name: file.name, sheets };
}

/**
 * Run the latest request only. While one runs, newer requests replace each
 * other in the queue; if the running one is slow and something newer waits,
 * the worker is restarted so the newest settings win.
 */
let running = null; // { started }
let queued = null; // { method, params, resolve, reject }
let watchdog = null;

function pump() {
  if (running || !queued) return;
  const job = queued;
  queued = null;
  running = { started: performance.now() };
  call(job.method, job.params)
    .then(job.resolve, job.reject)
    .finally(() => {
      running = null;
      pump();
    });
}

export function latest(method, params) {
  return new Promise((resolve, reject) => {
    queued?.reject(new Error('superseded'));
    queued = { method, params, resolve, reject };
    if (running && performance.now() - running.started > STALE_MS) {
      running = null;
      restart().then(pump, pump);
      return;
    }
    clearTimeout(watchdog);
    watchdog = setTimeout(() => {
      if (running && queued && performance.now() - running.started > STALE_MS) {
        running = null;
        restart().then(pump, pump);
      }
    }, STALE_MS + 50);
    pump();
  });
}

const fetchedFonts = new Map(); // name -> Promise<void>

/**
 * Fetch the fallback fonts (symbols, emoji, CJK, ...) this table needs for the
 * instant PDF, once each. Only font files travel; the table stays here.
 */
export async function ensureFonts(args) {
  const need = await call('neededFonts', { args });
  await Promise.all(
    need.map((name) => {
      if (!fetchedFonts.has(name)) {
        fetchedFonts.set(
          name,
          fetch(asset(`fonts/${encodeURIComponent(name)}`))
            .then((r) => (r.ok ? r.arrayBuffer() : null))
            .then(async (buf) => {
              if (!buf) return;
              const bytes = new Uint8Array(buf);
              fonts.set(name, bytes);
              await call('registerFont', { name, bytes: bytes.slice() });
            })
            .catch(() => {}),
        );
      }
      return fetchedFonts.get(name);
    }),
  );
}

/** Characters pdfLaTeX can't set (tablr marks them in the LaTeX it writes). */
export function pdflatexGaps(tex) {
  return /\\tablr(cjk|emoji|rtl|other)\{/.test(tex);
}

/** Turn an error into a readable message. */
export function message(e) {
  return String(e?.message ?? e).replace(/^Error: /, '');
}

export const isSuperseded = (e) => message(e) === 'superseded';

/** Read the open file's columns (quick: the parsed table is cached in the worker). */
export function inspect(args) {
  return call('inspect', { args });
}
