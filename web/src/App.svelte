<script>
  import { onMount, untrack } from 'svelte';
  import * as api from './lib/api.js';
  import { openFile, ensureFonts, pdflatexGaps, message, loadWasm, latest, inspect, isSuperseded } from './lib/engine.js';
  import * as pdftex from './lib/pdftex.js';
  import { prefetch as prefetchLatex, onProgress as onLatexProgress } from './lib/latexcache.js';
  import { buildArgs, inputArgs, shellQuote, EXTENSIONS } from './lib/args.js';
  import ColumnsEditor from './components/ColumnsEditor.svelte';
  import RowsEditor from './components/RowsEditor.svelte';
  import OutputOptions from './components/OutputOptions.svelte';
  import Preview from './components/Preview.svelte';
  import LayoutBar from './components/LayoutBar.svelte';
  import { copyText } from './lib/clipboard.js';

  const FORMATS = [
    ['text', 'Text'],
    ['markdown', 'Markdown'],
    ['latex', 'LaTeX'],
    ['html', 'HTML'],
    ['csv', 'CSV'],
    ['tsv', 'TSV'],
    ['pdf', 'PDF'],
  ];

  // Extensions plus MIME types: some mobile pickers grey out files otherwise.
  const ACCEPT = [
    '.csv,.tsv,.txt,.tab,.xlsx,.xlsm,.xlsb,.xls,.ods',
    'text/csv,text/tab-separated-values,text/plain',
    'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    'application/vnd.ms-excel,application/vnd.ms-excel.sheet.macroEnabled.12',
    'application/vnd.ms-excel.sheet.binary.macroEnabled.12,application/vnd.oasis.opendocument.spreadsheet',
  ].join(',');

  // Phones: one pane at a time (options or preview).
  const PHONE = '(max-width: 760px)';
  let mobile = $state(typeof matchMedia !== 'undefined' && matchMedia(PHONE).matches);
  let pane = $state('preview');
  // Draw PDFs ourselves where the browser can't show them in the page
  // (iOS Safari shows only page one, Android Chrome none).
  const coarse = typeof matchMedia !== 'undefined' && matchMedia('(pointer: coarse)').matches;
  const canvasPdf = $derived(mobile || coarse || navigator.pdfViewerEnabled === false);

  let caps = $state(null);
  let latexCache = $state({ done: 0, total: 0, ready: false });
  let file = $state(null); // { name, sheets }
  let uploading = $state(false);
  let dragging = $state(false);

  let input = $state({ sheet: '', delimiter: '', noHeader: false, skip: 0, keepEmpty: false });
  let info = $state(null); // { rows, columns }
  let inspectError = $state('');

  let columns = $state([]);
  let filters = $state([]);
  let sorts = $state([]);
  let rows = $state({
    any: false,
    ignoreCase: false,
    offset: 0,
    limit: null,
    decimals: null,
    thousands: false,
    empty: '',
    maxWidth: null,
    rowNumbers: false,
    transpose: false,
  });
  let format = $state('markdown');
  let out = $state({
    title: '',
    caption: '',
    label: '',
    compact: false,
    standalone: false,
    template: 'acm',
    acmFormat: 'sigconf',
    latexStyle: 'booktabs',
    fontSize: '',
    margin: '2cm',
    longtable: false,
    placement: 'here',
    wide: false,
    fit: 'auto',
    repeatColumns: 1,
    orientation: 'auto',
    colPadding: null,
    rowPadding: null,
    striped: false,
    pdfVia: 'native',
    pdfEngine: '',
    rotateHeaders: 'off',
    verticalText: 'down',
  });

  let result = $state(null);
  let busy = $state(false);
  let error = $state('');
  let autoPdf = $state(true);
  let copiedCmd = $state(false);

  // ---------------------------------------------------------------- sidebar

  const stored = (k, d) => {
    try {
      const v = localStorage.getItem(k);
      return v === null ? d : JSON.parse(v);
    } catch {
      return d;
    }
  };
  let sidebarWidth = $state(stored('tablr.sidebarWidth', 460));
  let sidebarOpen = $state(stored('tablr.sidebarOpen', true));
  let resizing = $state(false);

  $effect(() => {
    localStorage.setItem('tablr.sidebarWidth', JSON.stringify(sidebarWidth));
    localStorage.setItem('tablr.sidebarOpen', JSON.stringify(sidebarOpen));
  });

  function startResize(e) {
    e.preventDefault();
    resizing = true;
    const move = (ev) => {
      sidebarWidth = Math.round(Math.min(Math.max(ev.clientX, 280), window.innerWidth * 0.75));
    };
    const stop = () => {
      resizing = false;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  }

  function resizeKey(e) {
    const step = e.shiftKey ? 60 : 20;
    if (e.key === 'ArrowLeft') sidebarWidth = Math.max(280, sidebarWidth - step);
    if (e.key === 'ArrowRight') sidebarWidth = Math.min(window.innerWidth * 0.75, sidebarWidth + step);
  }

  onMount(async () => {
    const mq = matchMedia(PHONE);
    const onChange = () => (mobile = mq.matches);
    mq.addEventListener('change', onChange);
    loadWasm().catch((e) => (error = `Could not load tablr: ${message(e)}`));
    onLatexProgress((p) => (latexCache = p));
    try {
      caps = await api.capabilities();
      // Fetch and cache the LaTeX engine's files in the background, once the
      // page has settled, so "LaTeX" is quick (and works offline) later.
      const idle = window.requestIdleCallback ?? ((fn) => setTimeout(fn, 1500));
      idle(() => prefetchLatex(caps), { timeout: 4000 });
    } catch {
      // Static hosting without the tablr server: no fallback fonts or LaTeX.
      caps = { texlive: false, latex_in_browser: false };
    }
  });

  // ---------------------------------------------------------------- upload

  async function onFile(f) {
    if (!f) return;
    uploading = true;
    error = inspectError = '';
    try {
      const opened = await openFile(f);
      result = null;
      info = null;
      columns = [];
      filters = [];
      sorts = [];
      input = { sheet: opened.sheets?.[0] ?? '', delimiter: '', noHeader: false, skip: 0, keepEmpty: false };
      file = { name: opened.name, sheets: opened.sheets, opened: Date.now() };
    } catch (e) {
      error = `Could not read ${f.name}: ${message(e)}`;
    } finally {
      uploading = false;
    }
  }


  function onDrop(e) {
    e.preventDefault();
    dragging = false;
    onFile(e.dataTransfer?.files?.[0]);
  }

  // ---------------------------------------------------------------- inspect

  const inputKey = $derived(file ? JSON.stringify([file.opened, inputArgs(input)]) : '');

  let inspectToken = 0;
  $effect(() => {
    if (!inputKey) return;
    const token = ++inspectToken;
    inspect(inputArgs(input))
      .then((res) => {
        if (token !== inspectToken) return;
        inspectError = '';
        info = res;
        untrack(() => mergeColumns(res.columns));
      })
      .catch((e) => {
        if (token !== inspectToken || isSuperseded(e)) return;
        inspectError = message(e);
        info = null;
        columns = [];
      });
  });

  /** Rebuild the column list after (re)reading, keeping per-column settings by name. */
  function mergeColumns(fresh) {
    // Columns are matched by name; unnamed ones (empty header) by position.
    const key = (c, i) => c.name || `#${i}`;
    const freshKeys = fresh.map(key);
    const oldKeys = columns.map((c) => key(c, c.index));
    // Per-column settings carry over only when the same columns come back
    // (e.g. after changing skip rows), not when switching to another sheet.
    const sameColumns = freshKeys.length === oldKeys.length && freshKeys.every((k) => oldKeys.includes(k));
    const old = new Map(sameColumns ? columns.map((c) => [key(c, c.index), c]) : []);
    const keyOfIndex = (i) => {
      const c = columns.find((c) => c.index === i);
      return c ? key(c, c.index) : undefined;
    };
    const filterKeys = filters.map((f) => keyOfIndex(f.col));
    const sortKeys = sorts.map((k) => keyOfIndex(k.col));
    let next = fresh.map((c, index) => {
      const prev = old.get(key(c, index));
      return {
        index,
        name: c.name,
        kind: c.kind,
        filled: c.filled,
        example: c.example,
        include: prev?.include ?? true,
        rename: prev?.rename ?? '',
        align: prev?.align ?? 'auto',
        decimals: prev?.decimals ?? null,
        width: prev?.width ?? '',
      };
    });
    // Keep a custom order if the same columns came back.
    if (sameColumns) {
      next.sort((a, b) => oldKeys.indexOf(key(a, a.index)) - oldKeys.indexOf(key(b, b.index)));
    }
    const indexOf = (k) => (k === undefined ? undefined : freshKeys.indexOf(k) >= 0 ? freshKeys.indexOf(k) : undefined);
    filters = filters.map((f, i) => ({ ...f, col: indexOf(filterKeys[i]) })).filter((f) => f.col !== undefined);
    sorts = sorts.map((k, i) => ({ ...k, col: indexOf(sortKeys[i]) })).filter((k) => k.col !== undefined);
    columns = next;
  }

  // ---------------------------------------------------------------- convert

  const args = $derived(
    file && columns.length ? buildArgs({ input, columns, filters, sorts, rows, format, out }) : null,
  );
  const argsKey = $derived(args ? JSON.stringify(args) : '');

  // Start pdfTeX as soon as LaTeX is chosen for PDFs, ahead of the compile.
  $effect(() => {
    if (format === 'pdf' && out.pdfVia === 'latex' && caps?.latex_in_browser) pdftex.warmUp();
  });

  let renderToken = 0;
  let latexStarting = $state(false);
  let pdftexWarm = false;

  async function render() {
    if (!args || !file) return;
    const token = ++renderToken;
    busy = true;
    const started = performance.now();
    const fmt = format;
    const a = $state.snapshot(args);
    const stem = file.name.replace(/\.[^.]+$/, '');
    try {
      let r;
      if (fmt === 'pdf' && out.pdfVia === 'latex') {
        // Real LaTeX: pdfTeX compiled to WebAssembly, in this browser.
        // This pdfTeX build's longtable fails past two page breaks; supertabular works.
        const src = await latest('latexForPdf', { args: [...a, '--long-table-env', 'supertabular'] });
        const tex = src.tex;
        latexStarting = !pdftexWarm;
        const { pdf } = await pdftex.compile(tex);
        pdftexWarm = true;
        const notes = [src.fitNote];
        if (pdflatexGaps(tex)) {
          notes.push('some characters need XeLaTeX and show as ? here (the Instant PDF shows them)');
        }
        r = {
          blob: new Blob([pdf], { type: 'application/pdf' }),
          filename: `${stem}.pdf`,
          fit: notes.filter(Boolean).join('; '),
          engine: 'pdfTeX in browser',
        };
      } else {
        if (fmt === 'pdf') await ensureFonts(a);
        const o = await latest('convert', { args: a });
        r = {
          blob: new Blob([o.bytes], { type: o.mime }),
          filename: o.filename,
          fit: o.fitNote,
          engine: fmt === 'pdf' ? 'tablr' : null,
        };
      }
      if (token !== renderToken) return;
      result = { ...r, format: fmt, ms: Math.round(performance.now() - started) };
      error = '';
    } catch (e) {
      if (token === renderToken && !isSuperseded(e)) error = message(e);
    } finally {
      if (token === renderToken) {
        busy = false;
        latexStarting = false;
      }
    }
  }


  $effect(() => {
    if (!argsKey) return;
    if (format === 'pdf' && !untrack(() => autoPdf)) return;
    const t = setTimeout(render, format === 'pdf' && out.pdfVia === 'latex' ? 500 : 120);
    return () => clearTimeout(t);
  });

  const command = $derived.by(() => {
    if (!file || !args) return '';
    const parts = ['tablr', shellQuote(file.name), ...args.map(shellQuote)];
    if (format === 'pdf') {
      const stem = file.name.replace(/\.[^.]+$/, '');
      parts.push('-o', shellQuote(`${stem}.${EXTENSIONS.pdf}`));
    }
    return parts.join(' ');
  });

  async function copyCommand() {
    copiedCmd = await copyText(command);
    setTimeout(() => (copiedCmd = false), 1200);
  }
</script>

<svelte:window
  ondragover={(e) => {
    e.preventDefault();
    dragging = true;
  }}
  ondragleave={(e) => {
    if (!e.relatedTarget) dragging = false;
  }}
  ondrop={onDrop}
/>

<div class="app" class:dragging>
  <header>
    {#if file && !mobile}
      <button
        class="icon sidebar-toggle"
        onclick={() => (sidebarOpen = !sidebarOpen)}
        title={sidebarOpen ? 'Hide options (more room for the preview)' : 'Show options'}
        aria-label={sidebarOpen ? 'Hide sidebar' : 'Show sidebar'}
        aria-pressed={sidebarOpen}
      >
        <svg viewBox="0 0 20 16" width="18" height="14" aria-hidden="true"
          ><rect x="1" y="1" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.6" /><rect
            x="1"
            y="1"
            width="6"
            height="14"
            rx="1"
            fill={sidebarOpen ? 'currentColor' : 'none'}
            stroke="currentColor"
            stroke-width="1.6"
          /></svg
        >
      </button>
    {/if}
    <div class="brand"><img src="./favicon.svg" alt="" /> tablr</div>
    {#if file}
      <span class="file" title={file.name}>{file.name}</span>
      {#if info}<span class="muted dims">{info.rows.toLocaleString()} × {info.columns.length}</span>{/if}
    {/if}
    <span class="spacer"></span>
    <label class="button">
      {uploading ? 'Reading…' : file ? (mobile ? 'Open' : 'Open another file') : 'Open file'}
      <input
        type="file"
        accept={ACCEPT}
        hidden
        onchange={(e) => onFile(e.currentTarget.files?.[0])}
      />
    </label>
    {#if caps && !mobile}<span class="muted small">v{caps.version}</span>{/if}
  </header>

  {#if file && mobile}
    <nav class="pane-switch" aria-label="View">
      <button class:active={pane === 'options'} aria-pressed={pane === 'options'} onclick={() => (pane = 'options')}
        >Options</button
      >
      <button class:active={pane === 'preview'} aria-pressed={pane === 'preview'} onclick={() => (pane = 'preview')}
        >Preview{busy ? ' …' : ''}</button
      >
    </nav>
  {/if}

  {#if !file}
    <main class="welcome">
      <label class="dropzone">
        <input
          type="file"
          accept={ACCEPT}
          hidden
          onchange={(e) => onFile(e.currentTarget.files?.[0])}
        />
        <div class="big">{uploading ? 'Reading…' : mobile ? 'Choose an Excel or CSV file' : 'Drop an Excel or CSV file here'}</div>
        <div class="muted">{mobile ? 'tap here' : 'or click to choose'} · .xlsx .xls .xlsb .ods .csv .tsv</div>
        <div class="private">🔒 Your file stays in this browser: it is read and converted here, never uploaded.</div>
      </label>
      {#if error}<p class="error">{error}</p>{/if}
      <p class="muted small">
        Then pick columns, filter and sort rows, set alignment, and export Markdown, LaTeX (ACM), HTML, CSV or PDF.
      </p>
    </main>
  {:else}
    <main
      class="workspace"
      class:mobile
      class:show-options={mobile && pane === 'options'}
      class:show-preview={mobile && pane === 'preview'}
      class:collapsed={!sidebarOpen && !mobile}
      class:resizing
      style="--sidebar: {sidebarWidth}px"
    >
      <aside hidden={!sidebarOpen && !mobile}>
        <details open>
          <summary>Source</summary>
          <div class="grid2">
            {#if file.sheets}
              <label
                >Sheet
                <select bind:value={input.sheet}>
                  {#each file.sheets as s}<option value={s}>{s}</option>{/each}
                </select>
              </label>
            {:else}
              <label
                >Delimiter
                <select bind:value={input.delimiter}>
                  <option value="">auto-detect</option>
                  <option value=",">comma ,</option>
                  <option value=";">semicolon ;</option>
                  <option value="\t">tab</option>
                  <option value="|">pipe |</option>
                </select>
              </label>
            {/if}
            <label>Skip rows above header <input type="number" min="0" bind:value={input.skip} /></label>
            <label class="check"><input type="checkbox" bind:checked={input.noHeader} /> First row is data</label>
            <label class="check"><input type="checkbox" bind:checked={input.keepEmpty} /> Keep empty rows</label>
          </div>
          {#if inspectError}<p class="error">{inspectError}</p>{/if}
        </details>

        <details open>
          <summary>Columns</summary>
          {#if columns.length}
            <ColumnsEditor bind:columns showWidth={format === 'latex' || format === 'pdf'} />
            {#if rows.transpose}
              <p class="hint">Transposed: per-column rename and selection apply; alignment, decimals and widths are left automatic.</p>
            {/if}
          {:else}
            <p class="muted">Reading…</p>
          {/if}
        </details>

        <details open>
          <summary>Rows</summary>
          <RowsEditor {columns} bind:filters bind:sorts bind:rows />
        </details>

        <details open>
          <summary>{FORMATS.find(([f]) => f === format)?.[1]} options</summary>
          <OutputOptions {format} bind:out {caps} />
          {#if !['markdown', 'latex', 'html', 'pdf'].includes(format)}
            <p class="muted">No extra options for this format.</p>
          {/if}
        </details>
      </aside>
      {#if sidebarOpen && !mobile}
        <!-- A focusable separator is the WAI-ARIA "window splitter" pattern. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize sidebar"
          aria-valuenow={sidebarWidth}
          tabindex="0"
          title="Drag to resize · double-click to reset"
          onpointerdown={startResize}
          ondblclick={() => (sidebarWidth = 460)}
          onkeydown={resizeKey}
        ></div>
      {/if}

      <section class="output">
        <nav class="tabs">
          {#each FORMATS as [f, label]}
            <button class:active={format === f} onclick={() => (format = f)}>{label}</button>
          {/each}
        </nav>
        <LayoutBar {format} {mobile} bind:out bind:rows />
        <Preview
          {canvasPdf}
          {result}
          {format}
          {busy}
          {error}
          {caps}
          {latexStarting}
          {latexCache}
          onrender={render}
          bind:autoPdf
          bind:pdfVia={out.pdfVia}
        />
        {#if command}
          <div class="command">
            <span class="muted small">CLI</span>
            <code>{command}</code>
            <button onclick={copyCommand}>{copiedCmd ? 'Copied ✓' : 'Copy'}</button>
          </div>
        {/if}
      </section>
    </main>
  {/if}
</div>
