// LaTeX assets for the in-browser pdfTeX, kept in IndexedDB so they download
// once: the TeX Live files the engine reads and its 14 MB format. (IndexedDB
// works over plain HTTP on a LAN, unlike service workers.) The engine's own
// code and wasm ride the HTTP cache. Everything is prefetched in the
// background shortly after the page opens.

import { asset } from './paths.js';

const DB = 'tablr-latex';
/** The engine's LaTeX format, as the engine asks for it. */
export const FORMAT_KEY = '10/swiftlatexpdftex.fmt';
const FILES = 'files'; // { key: "<format>/<name>", status, fileid, body }
const META = 'meta'; // { key: 'version', value }

let dbPromise = null;

function req(r) {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function db() {
  dbPromise ??= new Promise((resolve, reject) => {
    const open = indexedDB.open(DB, 1);
    open.onupgradeneeded = () => {
      open.result.createObjectStore(FILES, { keyPath: 'key' });
      open.result.createObjectStore(META, { keyPath: 'key' });
    };
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
  }).catch((e) => {
    dbPromise = null; // e.g. private browsing without storage
    throw e;
  });
  return dbPromise;
}

async function store(name, mode = 'readonly') {
  return (await db()).transaction(name, mode).objectStore(name);
}

/** Every cached file, for handing to the engine before a compile. */
export async function cachedFiles() {
  try {
    return await req((await store(FILES)).getAll());
  } catch {
    return [];
  }
}

/** Remember a file the engine fetched itself. */
export async function remember(entry) {
  try {
    await req((await store(FILES, 'readwrite')).put(entry));
  } catch {
    // Storage full or unavailable: the engine still works over the network.
  }
}

async function cachedKeys() {
  return new Set(await req((await store(FILES)).getAllKeys()));
}

/** Drop everything if the server's LaTeX assets changed (new TeX Live or format). */
async function checkVersion(version) {
  const meta = await store(META);
  const current = await req(meta.get('version'));
  if (current?.value === version) return;
  await req((await store(FILES, 'readwrite')).clear());
  await req((await store(META, 'readwrite')).put({ key: 'version', value: version }));
}

async function hasFormat() {
  try {
    const f = await req((await store(FILES)).get(FORMAT_KEY));
    return f?.status === 200 && f.body?.byteLength > 0;
  } catch {
    return false;
  }
}

let formatting = null;

/**
 * Make sure the engine's LaTeX format is cached. Hosts without a prebuilt one
 * (release binaries, GitHub Pages) get one built in this browser, once, from
 * the host's own TeX Live files, so it always matches them (~30 s).
 */
export function ensureFormat() {
  formatting ??= (async () => {
    if (await hasFormat()) return;
    try {
      const r = await fetch(asset(`texlive/pdftex/${FORMAT_KEY}`));
      if (r.ok) {
        await remember({ key: FORMAT_KEY, status: 200, fileid: 'swiftlatexpdftex.fmt', body: await r.arrayBuffer() });
        return;
      }
    } catch {
      // build it instead
    }
    report({ building: true });
    const { buildFormat } = await import('./pdftex.js');
    const fmt = await buildFormat();
    await remember({ key: FORMAT_KEY, status: 200, fileid: 'swiftlatexpdftex.fmt', body: fmt.buffer });
    report({ building: false });
  })().catch((e) => {
    formatting = null;
    report({ building: false });
    throw e;
  });
  return formatting;
}

/** Progress of the background download, for the UI: { done, total, ready }. */
let listeners = new Set();
let progress = { done: 0, total: 0, ready: false, building: false };
export function onProgress(fn) {
  listeners.add(fn);
  fn(progress);
  return () => listeners.delete(fn);
}
function report(p) {
  progress = { ...progress, ...p };
  for (const fn of listeners) fn(progress);
}

let started = null;

/**
 * Download the engine and every TeX Live file the manifest lists, if not
 * cached yet. Gentle: a few requests at a time, after the page has settled.
 */
export function prefetch(caps) {
  if (started || !caps?.latex_in_browser || typeof indexedDB === 'undefined') return started;
  started = (async () => {
    try {
      await checkVersion(caps.latex_assets_version ?? 'unversioned');
      // Ask the browser not to evict this when space runs low (best effort).
      navigator.storage?.persist?.().catch(() => {});

      // The engine's code and wasm: into the HTTP cache.
      await Promise.all(
        ['swiftlatex/latex-worker.js', 'swiftlatex/swiftlatexpdftex.js', 'swiftlatex/swiftlatexpdftex.wasm'].map(
          (u) => fetch(asset(u)).then((r) => r.arrayBuffer()).catch(() => {}),
        ),
      );

      const manifest = await fetch(asset('swiftlatex/manifest.json')).then((r) => (r.ok ? r.json() : { files: [] }));
      const have = await cachedKeys();
      const missing = manifest.files.filter((f) => !have.has(f.key));
      const total = manifest.files.length;
      report({ total, done: total - missing.length });

      // Known-missing files (pdfTeX probes for optional ones) cost nothing.
      for (const f of missing.filter((f) => f.status === 301)) {
        await remember({ key: f.key, status: 301, fileid: null, body: null });
        report({ done: progress.done + 1 });
      }
      const queue = missing.filter((f) => f.status !== 301);
      const worker = async () => {
        while (queue.length) {
          const f = queue.shift();
          try {
            const r = await fetch(asset(`texlive/pdftex/${f.key}`));
            if (r.ok) {
              // A static host sends no "fileid": the file name serves.
              const fileid = r.headers.get('fileid') || f.key.split('/').pop();
              await remember({ key: f.key, status: 200, fileid, body: await r.arrayBuffer() });
            }
          } catch {
            // Try again next visit.
          }
          report({ done: progress.done + 1 });
        }
      };
      await Promise.all([worker(), worker(), worker(), worker()]);
      // The format: the host's prebuilt one if it has it, else built here.
      await ensureFormat();
      report({ ready: true });
    } catch {
      report({ ready: false });
    }
  })();
  return started;
}
