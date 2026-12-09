// pdfTeX in the browser (SwiftLaTeX's engine, unmodified, in a Web Worker).
// Loaded only when the user asks for "Compile with LaTeX". TeX Live files are
// read from the tablr server's /texlive/ endpoint; the table itself never
// leaves the page.

import { cachedFiles, remember, ensureFormat, FORMAT_KEY } from './latexcache.js';
import { asset } from './paths.js';

// tablr's wrapper, which loads the unmodified engine and serves TeX Live
// files from the IndexedDB cache.
const WORKER = asset('swiftlatex/latex-worker.js');

let engine = null; // Promise<Worker>
let engineHasFormat = false;

function load() {
  engine ??= new Promise((resolve, reject) => {
    const w = new Worker(WORKER);
    w.onmessage = (ev) => {
      if (ev.data?.result === 'ok') {
        w.onmessage = null;
        w.postMessage({ cmd: 'settexliveurl', url: asset('texlive/') });
        // Files the engine had to fetch itself: keep them for next time.
        w.addEventListener('message', (e) => {
          if (e.data?.cmd === 'tablr-learned') remember(e.data.entry);
        });
        resolve(w);
      } else {
        reject(new Error('pdfTeX engine failed to start'));
      }
    };
    w.onerror = (e) => reject(new Error(e.message || 'pdfTeX engine failed to load'));
  })
    .then(async (w) => {
      // Hand over every cached TeX Live file before the first compile.
      const files = await cachedFiles();
      await preload(w, files);
      engineHasFormat = files.some((f) => f.key === FORMAT_KEY);
      return w;
    })
    .catch((e) => {
      engine = null;
      throw e;
    });
  return engine;
}

/** Give the engine cached files; resolves once it has them. */
function preload(w, files) {
  if (!files.length) return Promise.resolve();
  return new Promise((resolve) => {
    const done = (e) => {
      if (e.data?.cmd !== 'tablr-preloaded') return;
      w.removeEventListener('message', done);
      resolve();
    };
    w.addEventListener('message', done);
    w.postMessage({ cmd: 'tablr-preload', files });
  });
}

/** Start the engine ahead of time (e.g. when the PDF tab opens). */
export function warmUp() {
  return load().catch(() => {});
}

/** One request at a time: the engine is a single worker. */
let queue = Promise.resolve();

function request(w, msg, transfer) {
  return new Promise((resolve) => {
    const onReply = (ev) => {
      if (ev.data?.cmd !== 'compile') return;
      w.removeEventListener('message', onReply);
      resolve(ev.data);
    };
    w.addEventListener('message', onReply);
    w.postMessage(msg, transfer ?? []);
  });
}

/**
 * Compile a standalone LaTeX document; resolves to { pdf: Uint8Array, log }.
 * The first compile downloads the engine (~2 MB) and the TeX files it needs.
 */
export function compile(tex) {
  const job = queue.then(async () => {
    await ensureFormat();
    const w = await load();
    // An engine started before the format was cached: hand it over now.
    if (!engineHasFormat) {
      const fmt = (await cachedFiles()).filter((f) => f.key === FORMAT_KEY);
      await preload(w, fmt);
      engineHasFormat = fmt.length > 0;
    }
    // A seeded page count avoids acmart's placeholder page in a single pass.
    w.postMessage({ cmd: 'writefile', url: 'main.aux', src: '\\relax\n\\newlabel{TotPages}{{1}{1}{}{page.1}{}}\n\\gdef \\@abspage@last{1}\n' });
    w.postMessage({ cmd: 'writefile', url: 'main.tex', src: tex });
    w.postMessage({ cmd: 'setmainfile', url: 'main.tex' });
    const r = await request(w, { cmd: 'compilelatex' });
    if (r.result !== 'ok') {
      const lines = (r.log ?? '').split('\n');
      // TeX's own error lines (starting with "!") and their context come first.
      const errors = lines.flatMap((l, i) => (l.startsWith('!') ? [lines.slice(i, i + 3).join('\n')] : []));
      const head = errors.length
        ? errors.slice(0, 3).join('\n\n')
        : `pdfTeX stopped without an error message (status ${r.status}).`;
      throw new Error(`LaTeX failed: ${head}\n\n— end of the log —\n${lines.slice(-15).join('\n')}`);
    }
    return { pdf: new Uint8Array(r.pdf), log: r.log };
  });
  queue = job.catch(() => {});
  return job;
}

/**
 * Build the engine's LaTeX format from the host's TeX Live (pdflatex.ini).
 * Runs in its own worker; the TeX files it reads are cached like any others.
 */
export async function buildFormat() {
  const w = new Worker(WORKER);
  try {
    await new Promise((resolve, reject) => {
      w.onmessage = (ev) => (ev.data?.result === 'ok' ? resolve() : reject(new Error('pdfTeX engine failed to start')));
      w.onerror = (e) => reject(new Error(e.message || 'pdfTeX engine failed to load'));
    });
    w.onmessage = null;
    w.postMessage({ cmd: 'settexliveurl', url: asset('texlive/') });
    w.addEventListener('message', (e) => {
      if (e.data?.cmd === 'tablr-learned') remember(e.data.entry);
    });
    const files = await cachedFiles();
    if (files.length) w.postMessage({ cmd: 'tablr-preload', files });
    const r = await request(w, { cmd: 'compileformat' });
    if (r.result !== 'ok' || !r.pdf) throw new Error(`building the LaTeX format failed:\n${(r.log ?? '').slice(-2000)}`);
    return new Uint8Array(r.pdf);
  } finally {
    w.terminate();
  }
}
