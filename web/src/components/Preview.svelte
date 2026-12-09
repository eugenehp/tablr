<script>
  import PdfPages from './PdfPages.svelte';
  import { copyText } from '../lib/clipboard.js';

  /** @type {{ result: any, format: string, busy: boolean, error: string, caps: any, latexStarting: boolean, onrender: () => void, autoPdf: boolean, pdfVia: string, canvasPdf?: boolean, latexCache?: any }} */
  let {
    canvasPdf = false,
    latexCache = { done: 0, total: 0, ready: false },
    result,
    format,
    busy,
    error,
    caps,
    latexStarting,
    onrender,
    autoPdf = $bindable(),
    pdfVia = $bindable(),
  } = $props();

  let text = $state('');
  let url = $state('');
  let showSource = $state(false);
  let copied = $state(false);

  $effect(() => {
    const blob = result?.blob;
    text = '';
    if (!blob) {
      url = '';
      return;
    }
    const u = URL.createObjectURL(blob);
    url = u;
    if (result.format !== 'pdf') blob.text().then((t) => (text = t));
    return () => URL.revokeObjectURL(u);
  });

  async function copy() {
    copied = await copyText(text);
    setTimeout(() => (copied = false), 1200);
  }

  const stale = $derived(result && result.format !== format);
  const lines = $derived(text ? text.split('\n').length - 1 : 0);
</script>

<div class="preview-bar">
  {#if format === 'pdf'}
    <div class="segmented" role="radiogroup" aria-label="PDF typesetting">
      <button
        role="radio"
        aria-checked={pdfVia === 'native'}
        class:on={pdfVia === 'native'}
        title="Typeset by tablr in your browser: instant"
        onclick={() => (pdfVia = 'native')}>Instant</button
      >
      <button
        role="radio"
        aria-checked={pdfVia === 'latex'}
        class:on={pdfVia === 'latex'}
        disabled={caps && !caps.latex_in_browser}
        title={caps && !caps.latex_in_browser
          ? 'Needs the tablr server with TeX Live'
          : 'Real pdfTeX + the LaTeX template, running in your browser'}
        onclick={() => (pdfVia = 'latex')}>LaTeX</button
      >
    </div>
    <button class="primary" onclick={onrender} disabled={busy}>{busy ? 'Rendering…' : 'Render'}</button>
    <label class="check"><input type="checkbox" bind:checked={autoPdf} /> auto</label>
    {#if latexStarting}
      <span class="muted">Starting LaTeX in your browser…</span>
    {:else if caps?.latex_in_browser && latexCache.total}
      <span class="muted small" title="LaTeX files are kept in this browser (IndexedDB), so LaTeX PDFs need no downloads">
        {latexCache.building
          ? 'LaTeX: preparing (first time only, ~30 s)…'
          : latexCache.ready
            ? 'LaTeX ready offline ✓'
            : `LaTeX: caching ${Math.round((100 * latexCache.done) / latexCache.total)}%`}
      </span>
    {/if}
  {/if}
  {#if busy}<span class="spinner" aria-label="Working"></span>{/if}
  <span class="muted stats">
    {#if result && !stale}
      {result.filename}
      · {result.blob.size.toLocaleString()} bytes
      {#if result.engine}· {result.engine}{/if}
      {#if lines}· {lines} lines{/if}
      {#if result.fit}· <span class="fit" title="Changed to fit the page">{result.fit}</span>{/if}
      · {result.ms} ms
    {/if}
  </span>
  <span class="spacer"></span>
  {#if result && !stale}
    {#if result.format === 'html'}
      <button onclick={() => (showSource = !showSource)}>{showSource ? 'Rendered' : 'Source'}</button>
    {/if}
    {#if result.format !== 'pdf'}
      <button onclick={copy}>{copied ? 'Copied ✓' : 'Copy'}</button>
    {:else}
      <a class="button" href={url} target="_blank" rel="noopener">Open</a>
    {/if}
    <a class="button primary" href={url} download={result.filename}>Download</a>
  {/if}
</div>

{#if error}
  <pre class="error-box">{error}</pre>
{/if}

<div class="preview-body" class:dim={busy || stale}>
  {#if !result}
    <div class="empty">
      {#if format === 'pdf'}Press <b>Render PDF</b> to compile.{:else}Preview appears here.{/if}
    </div>
  {:else if result.format === 'pdf' && canvasPdf}
    <PdfPages blob={result.blob} />
  {:else if result.format === 'pdf'}
    <iframe title="PDF preview" src={url}></iframe>
  {:else if result.format === 'html' && !showSource}
    <iframe title="HTML preview" sandbox="" srcdoc={text}></iframe>
  {:else}
    <pre class="code">{text}</pre>
  {/if}
</div>

<style>
  .preview-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .fit {
    color: var(--accent);
  }
  .segmented {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: 7px;
    overflow: hidden;
  }
  .segmented button {
    border: 0;
    border-radius: 0;
    padding: 4px 12px;
  }
  .segmented button + button {
    border-left: 1px solid var(--border);
  }
  .segmented button.on {
    background: var(--accent);
    color: var(--accent-text);
  }
  @media (max-width: 760px) {
    .preview-bar {
      gap: 6px;
      padding: 8px 10px;
    }
    .stats {
      order: 10;
      flex-basis: 100%;
      font-size: 12px;
    }
  }
  .preview-body {
    flex: 1;
    min-height: 0;
    display: flex;
    transition: opacity 0.15s;
  }
  .preview-body.dim {
    opacity: 0.55;
  }
  .code {
    flex: 1;
    margin: 0;
    padding: 14px;
    overflow: auto;
    font: 12.5px/1.45 var(--mono);
    white-space: pre;
    tab-size: 8;
  }
  iframe {
    flex: 1;
    border: 0;
    background: #fff;
  }
  .empty {
    margin: auto;
    color: var(--muted);
  }
  .error-box {
    margin: 10px 14px 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--error-bg);
    color: var(--error);
    white-space: pre-wrap;
    font: 12px/1.4 var(--mono);
    max-height: 40%;
    overflow: auto;
  }
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
