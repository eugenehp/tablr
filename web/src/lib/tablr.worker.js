// tablr (WebAssembly) in a Web Worker, so a big table never freezes the page.
// It holds the open file and answers the page's requests.
import init, { Session, registerFont } from '../wasm/tablr.js';

const ready = init();
let session = null;

const handlers = {
  open({ bytes, name }) {
    session?.free();
    session = new Session(bytes, name);
    return { sheets: session.sheets() ?? null };
  },
  inspect({ args }) {
    return JSON.parse(session.inspect(args));
  },
  convert({ args }) {
    const o = session.convert(args);
    const out = { bytes: o.bytes, mime: o.mime, filename: o.filename, fitNote: o.fitNote };
    o.free();
    return out;
  },
  latexForPdf({ args }) {
    const o = session.latexForPdf(args);
    const out = { tex: new TextDecoder().decode(o.bytes), fitNote: o.fitNote };
    o.free();
    return out;
  },
  neededFonts({ args }) {
    return session.neededFonts(args);
  },
  registerFont({ name, bytes }) {
    registerFont(name, bytes);
    return true;
  },
};

self.onmessage = async (ev) => {
  const { id, method, params } = ev.data;
  try {
    await ready;
    const result = handlers[method](params);
    const transfer = result?.bytes instanceof Uint8Array ? [result.bytes.buffer] : [];
    self.postMessage({ id, result }, transfer);
  } catch (e) {
    self.postMessage({ id, error: String(e?.message ?? e).replace(/^Error: /, '') });
  }
};
