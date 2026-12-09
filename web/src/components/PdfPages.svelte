<script>
  // PDF pages drawn into canvases with pdf.js, for browsers whose built-in
  // viewer can't show a PDF in the page (iOS Safari shows only page one,
  // Android Chrome none). pdf.js is bundled and loaded only when needed; the
  // PDF never leaves the device.
  /** @type {{ blob: Blob }} */
  let { blob } = $props();

  const BATCH = 10;

  let container = $state();
  let pages = $state(0);
  let shown = $state(0);
  let failed = $state('');
  let doc = null;
  let task = null; // the pdf.js loading task, which owns the document
  let generation = 0;

  async function pdfjs() {
    const lib = await import('pdfjs-dist/legacy/build/pdf.min.mjs');
    const worker = await import('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url');
    lib.GlobalWorkerOptions.workerSrc = worker.default;
    return lib;
  }

  async function renderPages(from, to, gen) {
    const width = container.clientWidth - 16;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    for (let n = from; n <= to; n++) {
      if (gen !== generation) return;
      const page = await doc.getPage(n);
      const base = page.getViewport({ scale: 1 });
      const scale = width / base.width;
      const vp = page.getViewport({ scale: scale * ratio });
      const canvas = document.createElement('canvas');
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      canvas.style.width = `${Math.floor(vp.width / ratio)}px`;
      canvas.setAttribute('aria-label', `Page ${n}`);
      if (gen !== generation) return;
      container.appendChild(canvas);
      await page.render({ canvasContext: canvas.getContext('2d'), viewport: vp, canvas }).promise;
      shown = n;
    }
  }

  $effect(() => {
    const b = blob;
    const gen = ++generation;
    failed = '';
    pages = shown = 0;
    if (container) container.replaceChildren();
    (async () => {
      try {
        const lib = await pdfjs();
        const data = new Uint8Array(await b.arrayBuffer());
        const next = lib.getDocument({ data, isEvalSupported: false });
        const loaded = await next.promise;
        if (gen !== generation) return next.destroy();
        task?.destroy();
        task = next;
        doc = loaded;
        pages = doc.numPages;
        await renderPages(1, Math.min(BATCH, pages), gen);
      } catch (e) {
        if (gen === generation) failed = String(e?.message ?? e);
      }
    })();
  });

  function more() {
    renderPages(shown + 1, Math.min(shown + BATCH, pages), generation);
  }
</script>

<div class="pdf-pages">
  <div class="pages" bind:this={container}></div>
  {#if failed}
    <p class="error">Couldn't draw the PDF here ({failed}). Use Open or Download.</p>
  {:else if pages && shown < pages}
    <button class="more" onclick={more}>Show pages {shown + 1}–{Math.min(shown + BATCH, pages)} of {pages}</button>
  {/if}
</div>

<style>
  .pdf-pages {
    flex: 1;
    overflow: auto;
    -webkit-overflow-scrolling: touch;
    background: #525659;
    padding: 8px;
  }
  .pages {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  .pages :global(canvas) {
    background: #fff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.35);
    max-width: 100%;
    height: auto;
  }
  .more {
    display: block;
    margin: 12px auto;
  }
  .error {
    color: #fff;
  }
</style>
