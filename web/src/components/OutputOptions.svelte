<script>
  /** @type {{ format: string, out: any, caps: any }} */
  let { format, out = $bindable(), caps } = $props();

  const latexish = $derived(format === 'latex' || format === 'pdf');
  const documentish = $derived(['markdown', 'latex', 'html', 'pdf'].includes(format));
</script>

{#if documentish}
  <div class="grid2">
    <label>Title <input type="text" bind:value={out.title} placeholder="none" /></label>
    <label>Caption <input type="text" bind:value={out.caption} placeholder="none" /></label>
  </div>
{/if}

{#if format === 'markdown'}
  <label class="check"><input type="checkbox" bind:checked={out.compact} /> Compact (no padding)</label>
  <p class="hint">Captions use pandoc's <code>Table:</code> syntax.</p>
{/if}

{#if format === 'html' || format === 'latex'}
  <label class="check"><input type="checkbox" bind:checked={out.standalone} /> Complete document (not a fragment)</label>
{/if}

{#if latexish}
  <div class="grid2">
    <label
      >Template
      <select bind:value={out.template}>
        <option value="acm">ACM (acmart)</option>
        <option value="article">LaTeX article</option>
      </select>
    </label>
    {#if out.template === 'acm'}
      <label
        >ACM format
        <select bind:value={out.acmFormat}>
          <option value="sigconf">sigconf (2-col)</option>
          <option value="sigplan">sigplan (2-col)</option>
          <option value="acmtog">acmtog (2-col)</option>
          <option value="acmsmall">acmsmall</option>
          <option value="acmlarge">acmlarge</option>
          <option value="manuscript">manuscript</option>
        </select>
      </label>
    {:else}
      <label>Margin <input type="text" bind:value={out.margin} placeholder="2cm" /></label>
    {/if}
    <label
      >Rules
      <select bind:value={out.latexStyle}>
        <option value="booktabs">booktabs</option>
        <option value="grid">grid</option>
        <option value="plain">plain</option>
      </select>
    </label>
    <label
      >Font size
      <select bind:value={out.fontSize}>
        <option value="">default</option>
        <option value="tiny">tiny</option>
        <option value="scriptsize">scriptsize</option>
        <option value="footnotesize">footnotesize</option>
        <option value="small">small</option>
        <option value="normalsize">normalsize</option>
        <option value="large">large</option>
      </select>
    </label>
    <label>Label <input type="text" bind:value={out.label} placeholder="tab:results" /></label>
    {#if format === 'latex' && !out.standalone}
      <label
        title="Here: the table sits where you paste it and long tables continue in the next column and page. Float: LaTeX places it (top of a column, a page of floats)."
        >Placement
        <select bind:value={out.placement}>
          <option value="here">here (flows across columns/pages)</option>
          <option value="float">float (LaTeX places it)</option>
        </select>
      </label>
    {/if}
  </div>
  <div class="checks">
    <label class="check"><input type="checkbox" bind:checked={out.striped} /> Striped rows</label>
    <label class="check" title="Always use longtable (automatic when a table is taller than the page)"><input type="checkbox" bind:checked={out.longtable} /> Always break rows across pages</label>
    {#if format === 'latex'}
      <label class="check" title="table* — span both columns of a two-column paper"><input type="checkbox" bind:checked={out.wide} /> Span columns</label>
    {/if}
  </div>
  <p class="hint">
    Orientation, fitting and transpose are in the bar above the preview. Per-column wrap widths (e.g.
    <code>4cm</code>) are in the Columns section.
  </p>
{/if}

{#if format === 'pdf'}
  <p class="hint">
    <b>Instant</b> PDFs are typeset in your browser by tablr, in the same fonts and layout as the LaTeX
    template. <b>LaTeX</b> runs real pdfTeX in your browser (the first run downloads the engine).
  </p>
{/if}

<style>
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin-top: 8px;
  }
</style>
