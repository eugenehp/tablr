<script>
  /** @type {{ columns: any[], filters: any[], sorts: any[], rows: any }} */
  let { columns, filters = $bindable(), sorts = $bindable(), rows = $bindable() } = $props();

  const OPS = [
    ['=', 'equals'],
    ['!=', 'not equal'],
    ['>', '>'],
    ['>=', '≥'],
    ['<', '<'],
    ['<=', '≤'],
    ['*=', 'contains'],
    ['^=', 'starts with'],
    ['$=', 'ends with'],
    ['~', 'matches regex'],
    ['!~', 'no regex match'],
  ];

  const byIndex = $derived([...columns].sort((a, b) => a.index - b.index));

  function addFilter() {
    filters.push({ col: byIndex[0]?.index ?? 0, op: '=', value: '' });
  }
  function addSort() {
    sorts.push({ col: byIndex[0]?.index ?? 0, desc: false });
  }
</script>

<h4>Filters</h4>
{#each filters as f, i}
  <div class="line">
    <select bind:value={f.col}>
      {#each byIndex as c}<option value={c.index}>{c.name || `(column ${c.index + 1})`}</option>{/each}
    </select>
    <select bind:value={f.op} class="op">
      {#each OPS as [op, label]}<option value={op}>{label}</option>{/each}
    </select>
    <input
      type="text"
      bind:value={f.value}
      placeholder={f.op === '=' ? '(empty)' : f.op === '!=' ? '(not empty)' : 'value'}
    />
    <button class="icon" onclick={() => filters.splice(i, 1)} aria-label="Remove filter">✕</button>
  </div>
{/each}
<div class="toolbar">
  <button onclick={addFilter} disabled={!columns.length}>+ Filter</button>
  {#if filters.length > 1}
    <label><input type="radio" bind:group={rows.any} value={false} /> match all</label>
    <label><input type="radio" bind:group={rows.any} value={true} /> match any</label>
  {/if}
  <label title="Case-insensitive text filters and sorting"><input type="checkbox" bind:checked={rows.ignoreCase} /> ignore case</label>
</div>
<p class="hint">Numbers compare numerically: <code>1,234</code>, <code>$12</code>, <code>45%</code> are all understood. Dates compare as text (YYYY-MM-DD).</p>

<h4>Sort</h4>
{#each sorts as k, i}
  <div class="line">
    <select bind:value={k.col}>
      {#each byIndex as c}<option value={c.index}>{c.name || `(column ${c.index + 1})`}</option>{/each}
    </select>
    <select bind:value={k.desc} class="op">
      <option value={false}>ascending</option>
      <option value={true}>descending</option>
    </select>
    <span></span>
    <button class="icon" onclick={() => sorts.splice(i, 1)} aria-label="Remove sort key">✕</button>
  </div>
{/each}
<div class="toolbar"><button onclick={addSort} disabled={!columns.length}>+ Sort key</button></div>

<h4>Rows &amp; numbers</h4>
<div class="grid2">
  <label>Skip first <input type="number" min="0" bind:value={rows.offset} /></label>
  <label>Show at most <input type="number" min="0" bind:value={rows.limit} placeholder="all" /></label>
  <label>Decimals (all numbers) <input type="number" min="0" max="12" bind:value={rows.decimals} placeholder="as written" /></label>
  <label>Empty cells show <input type="text" bind:value={rows.empty} placeholder="(blank)" /></label>
  <label>Truncate cells at <input type="number" min="1" bind:value={rows.maxWidth} placeholder="no limit" /></label>
  <span></span>
  <label class="check"><input type="checkbox" bind:checked={rows.thousands} /> Thousands separators</label>
  <label class="check"><input type="checkbox" bind:checked={rows.rowNumbers} /> Row numbers</label>

</div>

<style>
  .line {
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr) minmax(0, 1.2fr) 28px;
    gap: 6px;
    margin-bottom: 6px;
  }
  .line > * {
    min-width: 0;
  }
</style>
