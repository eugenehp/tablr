// tablr's wrapper around the SwiftLaTeX pdfTeX engine (loaded unmodified below).
//
// The engine reads TeX Live files with synchronous XMLHttpRequests to
// /texlive/pdftex/<format>/<name>. Before loading it, this swaps in an XHR
// that answers those requests from files the page keeps in IndexedDB (sent
// here with "tablr-preload"), so a compile needs no network. Files it doesn't
// have yet are fetched as usual and sent back ("tablr-learned") to be cached.
'use strict';

const preloaded = new Map(); // "<format>/<name>" -> { status, fileid, body: ArrayBuffer }
const TEXLIVE = '/texlive/pdftex/';

function keyOf(url) {
  const i = url.indexOf(TEXLIVE);
  return i < 0 ? null : decodeURIComponent(url.slice(i + TEXLIVE.length));
}

class CachedXHR extends XMLHttpRequest {
  open(method, url, async = true, ...rest) {
    this._key = !async && method === 'GET' ? keyOf(String(url)) : null;
    this._hit = this._key ? preloaded.get(this._key) : undefined;
    if (!this._hit) super.open(method, url, async, ...rest);
  }
  send(body) {
    if (this._hit) return; // answered from the cache
    super.send(body);
    if (!this._key) return;
    // Normalize what a static host (e.g. GitHub Pages) can't say the way
    // tablr's server does: a missing file is a 404 there, not the engine's
    // 301, and there is no "fileid" header (the file name serves).
    const status = super.status === 200 ? 200 : super.status === 404 || super.status === 301 ? 301 : super.status;
    const fileid = super.getResponseHeader('fileid') || this._key.split('/').pop();
    this._norm = { status, fileid };
    if (status === 200 || status === 301) {
      const entry = { key: this._key, status, fileid, body: status === 200 ? super.response.slice(0) : null };
      preloaded.set(this._key, entry);
      // Copied, not transferred: this worker keeps its own for the next compile.
      self.postMessage({ cmd: 'tablr-learned', entry });
    }
  }
  get status() {
    if (this._hit) return this._hit.status;
    return this._norm ? this._norm.status : super.status;
  }
  get response() {
    return this._hit ? this._hit.body : super.response;
  }
  getResponseHeader(name) {
    const fileid = name.toLowerCase() === 'fileid';
    if (this._hit) return fileid ? this._hit.fileid : null;
    if (this._norm && fileid) return this._norm.fileid;
    return super.getResponseHeader(name);
  }
  set responseType(v) {
    if (!this._hit) super.responseType = v;
  }
  get responseType() {
    return this._hit ? 'arraybuffer' : super.responseType;
  }
  set timeout(v) {
    if (!this._hit) super.timeout = v;
  }
  get timeout() {
    return this._hit ? 0 : super.timeout;
  }
}
self.XMLHttpRequest = CachedXHR;

importScripts('swiftlatexpdftex.js');

const engine = self.onmessage;
self.onmessage = (ev) => {
  if (ev.data?.cmd === 'tablr-preload') {
    for (const e of ev.data.files) preloaded.set(e.key, e);
    self.postMessage({ cmd: 'tablr-preloaded', count: preloaded.size });
    return;
  }
  engine.call(self, ev);
};
