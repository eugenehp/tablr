// Turn the UI state into tablr CLI arguments. The server parses these with the
// CLI's own parser, so the web UI and the command line stay in lockstep.

// A column name that survives the CLI's list/filter syntax unquoted.
const SAFE = /^[\p{L}_][\p{L}\p{N} _.()%/&'-]*$/u;

function safeName(name) {
  return SAFE.test(name) && !name.includes('..') && name.trim() === name;
}

/** Refer to an original column: by name when unambiguous, else by 1-based index. */
export function sourceRef(columns, index) {
  const name = columns.find((c) => c.index === index)?.name ?? '';
  const unique = columns.filter((c) => c.name === name).length === 1;
  return safeName(name) && unique ? name : `#${index + 1}`;
}

/** Escape a column reference for comma-separated lists. */
const listItem = (ref) => ref.replaceAll(',', '\\,');

/** Arguments that affect how the file is read (also used for inspection). */
export function inputArgs(input) {
  const a = [];
  if (input.sheet) a.push('-s', input.sheet);
  if (input.delimiter) a.push('-d', input.delimiter === '\\t' ? '\t' : input.delimiter);
  if (input.noHeader) a.push('--no-header');
  if (+input.skip > 0) a.push('--skip', String(+input.skip));
  if (input.keepEmpty) a.push('--keep-empty');
  return a;
}

export function buildArgs(s) {
  const a = inputArgs(s.input);
  const cols = s.columns;
  const selected = cols.filter((c) => c.include);

  // ---- rows
  for (const f of s.filters) {
    if (f.col == null || f.col === '') continue;
    const needsValue = !['=', '!='].includes(f.op);
    if (needsValue && f.value === '') continue;
    a.push('-w', `${sourceRef(cols, +f.col)}${f.op}${f.value}`);
  }
  if (s.rows.any && s.filters.length > 1) a.push('--any');
  if (s.rows.ignoreCase) a.push('-i');
  const sorts = s.sorts.filter((k) => k.col !== '' && k.col != null);
  if (sorts.length) {
    a.push('--sort', sorts.map((k) => listItem(sourceRef(cols, +k.col)) + (k.desc ? ':desc' : '')).join(','));
  }
  if (+s.rows.offset > 0) a.push('--offset', String(+s.rows.offset));
  if (s.rows.limit !== '' && s.rows.limit != null) a.push('-n', String(+s.rows.limit));

  // ---- columns (omit -c when showing everything in the original order)
  const identity = selected.length === cols.length && selected.every((c, i) => c.index === i);
  if (!identity && selected.length) {
    a.push('-c', selected.map((c) => listItem(sourceRef(cols, c.index))).join(','));
  }

  // References after selection: final header names when safe, else position.
  const shift = s.rows.rowNumbers ? 1 : 0;
  const finals = selected.map((c) => c.rename.trim() || c.name);
  const postRef = (k) => {
    const name = finals[k];
    const unique = finals.filter((n) => n === name).length === 1 && name !== '#';
    return listItem(safeName(name) && unique ? name : `#${k + 1 + shift}`);
  };

  selected.forEach((c, k) => {
    const to = c.rename.trim();
    if (!to || to === c.name) return;
    // Renames resolve against the selected headers; position is always exact.
    a.push('--rename', `#${k + 1}=${to}`);
  });
  if (s.rows.rowNumbers) a.push('--row-numbers');
  // Per-column settings name the original columns, which a transpose replaces.
  const perColumn = !s.rows.transpose;
  if (s.rows.transpose) a.push('--transpose');

  const aligns = !perColumn ? [] : selected.flatMap((c, k) => (c.align !== 'auto' ? [`${postRef(k)}=${c.align}`] : []));
  if (aligns.length) a.push('-a', aligns.join(','));

  const decimals = [];
  if (s.rows.decimals !== '' && s.rows.decimals != null) decimals.push(String(+s.rows.decimals));
  if (perColumn) selected.forEach((c, k) => {
    if (c.decimals !== '' && c.decimals != null) decimals.push(`${postRef(k)}=${+c.decimals}`);
  });
  if (decimals.length) a.push('--decimals', decimals.join(','));
  if (s.rows.thousands) a.push('--thousands');
  if (s.rows.empty) a.push('--empty', s.rows.empty);
  if (s.rows.maxWidth !== '' && s.rows.maxWidth != null) a.push('--max-width', String(+s.rows.maxWidth));

  // ---- output
  const o = s.out;
  const f = s.format;
  a.push('-f', f);
  const latexish = f === 'latex' || f === 'pdf';
  if (o.title && f !== 'csv' && f !== 'tsv' && f !== 'text' && f !== 'ascii') a.push('--title', o.title);
  if (o.caption && ['markdown', 'latex', 'html', 'pdf'].includes(f)) a.push('--caption', o.caption);
  if (f === 'markdown' && o.compact) a.push('--compact');
  if ((f === 'latex' || f === 'html') && o.standalone) a.push('--standalone');
  if (latexish) {
    if (o.template !== 'acm') a.push('--template', o.template);
    if (o.template === 'acm' && o.acmFormat !== 'sigconf') a.push('--acm-format', o.acmFormat);
    if (o.latexStyle !== 'booktabs') a.push('--latex-style', o.latexStyle);
    if (o.label) a.push('--label', o.label);
    if (f === 'latex' && !o.standalone && o.placement === 'float') a.push('--placement', 'float');
    for (const flag of ['longtable', 'wide', 'striped']) if (o[flag]) a.push(`--${flag}`);
    if (o.fit !== 'auto') a.push('--fit', o.fit);
    if (o.fit === 'split' && +o.repeatColumns !== 1) a.push('--repeat-columns', String(+o.repeatColumns || 0));
    if (o.orientation !== 'auto') a.push('--orientation', o.orientation);
    if (o.verticalText === 'up') a.push('--vertical-text', 'up');
    if (o.fontSize) a.push('--font-size', o.fontSize);
    if (o.template === 'article' && o.margin && o.margin !== '2cm') a.push('--margin', o.margin);
    if (perColumn) selected.forEach((c, k) => {
      if (c.width.trim()) a.push('--col-width', `${postRef(k)}=${c.width.trim()}`);
    });
  }
  if ((latexish || f === 'html') && o.rotateHeaders && o.rotateHeaders !== 'off') {
    a.push('--rotate-headers', o.rotateHeaders);
  }
  if (latexish || f === 'html') {
    const set = (v) => v !== '' && v != null && !Number.isNaN(+v);
    if (set(o.colPadding)) a.push('--col-padding', `${+o.colPadding}pt`);
    if (set(o.rowPadding) && +o.rowPadding !== 1) a.push('--row-padding', String(+o.rowPadding));
  }
  if (f === 'pdf') {
    if (o.pdfVia !== 'latex') a.push('--pdf-via', o.pdfVia);
  }
  return a;
}

/** POSIX-shell quoting for the "equivalent command" display. */
export function shellQuote(arg) {
  if (arg === '') return "''";
  if (/^[\w@%+=:,./-]+$/.test(arg)) return arg;
  if (arg === '\t') return "$'\\t'";
  return `'${arg.replaceAll("'", `'\\''`)}'`;
}

export const EXTENSIONS = {
  text: 'txt',
  ascii: 'txt',
  markdown: 'md',
  latex: 'tex',
  html: 'html',
  csv: 'csv',
  tsv: 'tsv',
  pdf: 'pdf',
};
