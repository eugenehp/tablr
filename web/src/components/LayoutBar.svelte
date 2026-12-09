<script>
  /** @type {{ format: string, out: any, rows: any, mobile?: boolean }} */
  let { format, out = $bindable(), rows = $bindable(), mobile = false } = $props();
  // On phones the bar folds into one tappable line showing the current choices.
  let open = $state(false);
  const summary = $derived(
    [
      out.orientation !== 'auto' ? out.orientation : null,
      out.fit !== 'auto' ? `fit ${out.fit}` : null,
      rows.transpose ? 'transposed' : null,
      out.colPadding ? `${out.colPadding}pt pad` : null,
    ]
      .filter(Boolean)
      .join(' · ') || 'auto',
  );

  const latexish = $derived(format === 'latex' || format === 'pdf');
  const paddable = $derived(latexish || format === 'html');
  // In a LaTeX fragment, landscape rotates the table (sidewaystable / pdflscape);
  // in a document (PDF, standalone LaTeX) it turns the page (geometry).
  const rotatesTable = $derived(format === 'latex' && !out.standalone);

  const ORIENTATIONS = [
    ['auto', 'Auto', 'Portrait, turning to landscape only when a document needs it'],
    ['portrait', 'Portrait', 'Always portrait (vertical)'],
    ['landscape', 'Landscape', 'Landscape (horizontal)'],
  ];
</script>

{#if mobile}
  <button class="layout-toggle" aria-expanded={open} onclick={() => (open = !open)}>
    <span class="label">Layout</span> <span class="muted">{summary}</span>
    <span class="chev">{open ? '▴' : '▾'}</span>
  </button>
{/if}
<div class="layout-bar" class:folded={mobile && !open}>
  <div class="group" title={latexish ? '' : 'Orientation applies to LaTeX and PDF'}>
    <span class="label">Orientation</span>
    <div class="segmented" class:disabled={!latexish} role="radiogroup" aria-label="Orientation">
      {#each ORIENTATIONS as [value, label, hint]}
        <button
          role="radio"
          aria-checked={out.orientation === value}
          class:on={out.orientation === value}
          disabled={!latexish}
          title={value === 'landscape' && rotatesTable ? 'Rotated table (sidewaystable)' : hint}
          onclick={() => (out.orientation = value)}
        >
          {#if value === 'portrait'}<span class="page portrait"></span>{:else if value === 'landscape'}<span
              class="page landscape"
            ></span>{/if}
          {label}
        </button>
      {/each}
    </div>
  </div>

  <div class="group" title={latexish ? '' : 'Fitting applies to LaTeX and PDF'}>
    <span class="label">Fit</span>
    <select bind:value={out.fit} disabled={!latexish}>
      <option value="auto">auto (shrink, wrap, next page)</option>
      <option value="rotate">rotate short text (vertical words free width)</option>
      <option value="split">split columns across pages</option>
      <option value="scale">scale to width</option>
      <option value="none">off</option>
    </select>
    {#if out.fit === 'split' && latexish}
      <label class="small-input" title="Columns repeated at the start of every part">
        repeat <input type="number" min="0" bind:value={out.repeatColumns} /> col.
      </label>
    {/if}
  </div>

  <div class="group" title={paddable ? '' : 'Header rotation applies to LaTeX, PDF and HTML'}>
    <span class="label">Headers</span>
    <select bind:value={out.rotateHeaders} disabled={!paddable}>
      <option value="off">horizontal (long ones break onto lines)</option>
      <option value="auto">vertical when they're the widest part</option>
      <option value="on">always vertical</option>
    </select>
  </div>

  <div class="group" title={latexish ? 'Direction of vertical cell text (fit auto / rotate)' : 'Applies to LaTeX and PDF'}>
    <span class="label">Vertical text</span>
    <div class="segmented" class:disabled={!latexish} role="radiogroup" aria-label="Vertical text direction">
      <button role="radio" aria-checked={out.verticalText === 'down'} class:on={out.verticalText === 'down'} disabled={!latexish} title="270°: reads top to bottom" onclick={() => (out.verticalText = 'down')}>↓ 270°</button>
      <button role="radio" aria-checked={out.verticalText === 'up'} class:on={out.verticalText === 'up'} disabled={!latexish} title="+90°: reads bottom to top" onclick={() => (out.verticalText = 'up')}>↑ 90°</button>
    </div>
  </div>

  <div class="group" title={paddable ? '' : 'Padding applies to LaTeX, PDF and HTML'}>
    <span class="label">Padding</span>
    <label class="small-input" title="Space on each side of every column (\tabcolsep). Empty = template default (5pt ACM, 6pt article).">
      columns
      <input type="number" min="0" max="30" step="0.5" placeholder="auto" bind:value={out.colPadding} disabled={!paddable} /> pt
    </label>
    <label class="small-input" title="Row spacing factor (\arraystretch). Empty = 1.">
      rows ×
      <input type="number" min="0.5" max="4" step="0.1" placeholder="1.0" bind:value={out.rowPadding} disabled={!paddable} />
    </label>
  </div>

  <label class="check group" title="Swap rows and columns: each record becomes a column">
    <input type="checkbox" bind:checked={rows.transpose} /> Transpose
  </label>
</div>

<style>
  .layout-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: var(--bg);
    padding: 10px 14px;
    text-align: left;
  }
  .layout-toggle .chev {
    margin-left: auto;
  }
  .folded {
    display: none !important;
  }
  .layout-bar {
    display: flex;
    align-items: center;
    gap: 18px;
    flex-wrap: wrap;
    padding: 8px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
  }
  .group {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .label {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .segmented {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: 7px;
    overflow: hidden;
  }
  .segmented.disabled {
    opacity: 0.5;
  }
  .segmented button {
    border: 0;
    border-radius: 0;
    border-right: 1px solid var(--border);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
  }
  .segmented button:last-child {
    border-right: 0;
  }
  .segmented button.on {
    background: var(--accent);
    color: var(--accent-text);
  }
  .page {
    display: inline-block;
    border: 1.5px solid currentColor;
    border-radius: 1.5px;
  }
  .page.portrait {
    width: 9px;
    height: 12px;
  }
  .page.landscape {
    width: 13px;
    height: 9px;
  }
  .small-input {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .small-input input {
    width: 56px;
  }
</style>
