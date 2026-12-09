<script>
  /** @type {{ columns: any[], showWidth: boolean }} */
  let { columns = $bindable(), showWidth } = $props();

  const included = $derived(columns.filter((c) => c.include).length);
  let dragFrom = $state(null);

  /** Columns without a header keep it empty in the output; show their position here. */
  const label = (c) => c.name || `(column ${c.index + 1})`;

  function move(i, delta) {
    const j = i + delta;
    if (j < 0 || j >= columns.length) return;
    [columns[i], columns[j]] = [columns[j], columns[i]];
  }

  function drop(i) {
    if (dragFrom === null || dragFrom === i) return;
    const [c] = columns.splice(dragFrom, 1);
    columns.splice(i, 0, c);
    dragFrom = null;
  }

  function setAll(include) {
    for (const c of columns) c.include = include;
  }

  function resetOrder() {
    columns.sort((a, b) => a.index - b.index);
  }
</script>

<div class="toolbar">
  <span class="muted">{included} of {columns.length} shown · <span class="hint-drag">drag or</span> use the arrows to reorder</span>
  <span class="spacer"></span>
  <button class="link" onclick={() => setAll(true)}>All</button>
  <button class="link" onclick={() => setAll(false)}>None</button>
  <button class="link" onclick={resetOrder}>Original order</button>
</div>

<div class="columns">
  <div class="col-row head" class:with-width={showWidth}>
    <span></span><span>Column</span><span>Rename</span><span>Align</span><span title="Decimal places">Dec.</span>
    {#if showWidth}<span title="LaTeX wrap width, e.g. 4cm">Width</span>{/if}
    <span></span>
  </div>
  {#each columns as col, i (col.index)}
    <div
      class="col-row"
      class:with-width={showWidth}
      class:off={!col.include}
      class:dragging={dragFrom === i}
      draggable="true"
      ondragstart={() => (dragFrom = i)}
      ondragover={(e) => e.preventDefault()}
      ondrop={() => drop(i)}
      ondragend={() => (dragFrom = null)}
      role="listitem"
    >
      <input class="c-check" type="checkbox" bind:checked={col.include} aria-label="Show {label(col)}" />
      <span class="name c-name" title="{label(col)} · {col.kind} · {col.filled} filled · e.g. {col.example}">
        <span class="grip">⋮⋮</span>{#if col.name}{col.name}{:else}<i class="muted">{label(col)}</i>{/if}
        <span class="kind {col.kind}">{col.kind === 'number' ? '123' : col.kind === 'text' ? 'abc' : col.kind}</span>
      </span>
      <input class="c-rename" type="text" bind:value={col.rename} placeholder={col.name || 'rename'} aria-label="Rename" disabled={!col.include} />
      <select class="c-align" bind:value={col.align} aria-label="Alignment" disabled={!col.include}>
        <option value="auto">auto</option>
        <option value="l">left</option>
        <option value="c">center</option>
        <option value="r">right</option>
      </select>
      <input
        class="c-dec"
        type="number"
        inputmode="numeric"
        min="0"
        max="12"
        placeholder="dec."
        aria-label="Decimals"
        bind:value={col.decimals}
        disabled={!col.include || col.kind === 'text' || col.kind === 'empty'}
      />
      {#if showWidth}
        <input class="c-width" type="text" bind:value={col.width} placeholder="width" aria-label="LaTeX width" disabled={!col.include} />
      {/if}
      <span class="arrows c-arrows">
        <button class="icon" onclick={() => move(i, -1)} disabled={i === 0} aria-label="Move up">↑</button>
        <button class="icon" onclick={() => move(i, 1)} disabled={i === columns.length - 1} aria-label="Move down">↓</button>
      </span>
    </div>
  {/each}
</div>

<style>
  .columns {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .col-row {
    display: grid;
    grid-template-columns: 22px minmax(90px, 1.3fr) minmax(70px, 1fr) 72px 52px 50px;
    gap: 6px;
    align-items: center;
    padding: 3px 4px;
    border-radius: 6px;
  }
  .col-row.with-width {
    grid-template-columns: 22px minmax(90px, 1.3fr) minmax(70px, 1fr) 72px 52px 62px 50px;
  }
  .col-row:not(.head):hover {
    background: var(--hover);
  }
  .col-row.head {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .col-row.off .name {
    opacity: 0.45;
    text-decoration: line-through;
  }
  .col-row.dragging {
    opacity: 0.4;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: grab;
  }
  .grip {
    color: var(--muted);
    margin-right: 4px;
    font-size: 10px;
  }
  .kind {
    font-size: 10px;
    padding: 0 4px;
    border-radius: 4px;
    margin-left: 4px;
    background: var(--chip);
    color: var(--muted);
  }
  .kind.number {
    color: var(--accent);
  }
  .arrows {
    display: flex;
    gap: 2px;
  }
  input,
  select {
    min-width: 0;
    width: 100%;
  }
  .c-check {
    width: auto;
  }
  /* Phones: each column is a small card — name and order on top, settings below. */
  @media (pointer: coarse), (max-width: 760px) {
    .hint-drag {
      display: none;
    }
  }
  @media (max-width: 760px) {
    .col-row.head {
      display: none;
    }
    .col-row,
    .col-row.with-width {
      grid-template-columns: 28px minmax(0, 1fr) minmax(0, 1fr) 60px 60px;
      grid-template-areas:
        'check name name name arrows'
        'rename rename align dec dec';
      padding: 8px 6px;
      border-bottom: 1px solid var(--border);
      border-radius: 0;
      row-gap: 6px;
    }
    .col-row.with-width {
      grid-template-areas:
        'check name name name arrows'
        'rename rename align dec width';
    }
    .c-check {
      grid-area: check;
    }
    .c-name {
      grid-area: name;
      cursor: default;
    }
    .grip {
      display: none;
    }
    .c-rename {
      grid-area: rename;
    }
    .c-align {
      grid-area: align;
    }
    .c-dec {
      grid-area: dec;
    }
    .c-width {
      grid-area: width;
    }
    .c-arrows {
      grid-area: arrows;
      justify-content: flex-end;
      gap: 6px;
    }
  }
</style>
