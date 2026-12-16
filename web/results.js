/* Result grid for the web UI: a real <table> with sticky header, typed cells, sort, filter, export. */
(function () {
  const NUMBER_TYPES = /^(u?int|tinyint|smallint|mediumint|bigint|serial|numeric|decimal|float|double|real|money|number)/i;

  function el(tag, attrs, text) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
    if (text !== undefined) e.textContent = text;
    return e;
  }

  /* Column kind from the driver type when known, else from the first non-null sample. */
  function classify(field, rows) {
    const type = (field.dataType || '').trim();
    if (NUMBER_TYPES.test(type)) return 'num';
    if (/^(bool|bit)/i.test(type)) return 'bool';
    if (/^(timestamp|datetime|date|time)/i.test(type)) return 'temporal';
    const sample = rows.map((r) => r[field.name]).find((v) => v !== null && v !== undefined);
    if (typeof sample === 'number') return 'num';
    if (typeof sample === 'boolean') return 'bool';
    if (typeof sample !== 'string' || type) return '';
    if (/^-?\d+(\.\d+)?$/.test(sample)) return 'num';
    if (/^\d{4}-\d{2}-\d{2}/.test(sample)) return 'temporal';
    return '';
  }

  const text = (v) => (v === null || v === undefined ? '' : typeof v === 'object' ? JSON.stringify(v) : String(v));

  function csv(fields, rows) {
    const q = (v) => (/[",\n\r]/.test(v) ? '"' + v.replace(/"/g, '""') + '"' : v);
    const lines = [fields.map((f) => q(f.name)).join(',')];
    for (const r of rows) lines.push(fields.map((f) => q(text(r[f.name]))).join(','));
    return lines.join('\r\n');
  }

  function buildTable(result, onToast) {
    const fields = result.fields;
    const rows = result.rows.slice();
    const kinds = fields.map((f) => classify(f, rows));
    const sort = { col: -1, dir: 1 };
    let filter = '';

    const wrap = el('div', { class: 'table-wrapper grid-query-wrapper', role: 'region', tabindex: '0' });
    const table = el('table', { class: 'grid' });
    const caption = el('caption', {}, `Query result, ${rows.length} rows`);
    const head = el('tr');
    head.appendChild(el('th', { class: 'rownum', scope: 'col' }, '#'));
    fields.forEach((f, i) => {
      const th = el('th', { scope: 'col', class: kinds[i] === 'num' ? 'num' : '', title: f.dataType || f.name });
      const btn = el('button', { type: 'button', class: 'ghost' }, f.name);
      btn.onclick = () => {
        sort.dir = sort.col === i ? -sort.dir : 1;
        sort.col = i;
        head.querySelectorAll('th').forEach((h, n) => h.setAttribute('aria-sort', n - 1 === i ? (sort.dir > 0 ? 'ascending' : 'descending') : 'none'));
        paint();
      };
      th.appendChild(btn);
      head.appendChild(th);
    });
    const body = el('tbody');
    table.append(caption, el('thead'), body);
    table.tHead.appendChild(head);
    wrap.appendChild(table);

    function visible() {
      let out = rows;
      if (filter) {
        const needle = filter.toLowerCase();
        out = out.filter((r) => fields.some((f) => text(r[f.name]).toLowerCase().includes(needle)));
      }
      if (sort.col >= 0) {
        const name = fields[sort.col].name, numeric = kinds[sort.col] === 'num';
        out = out.slice().sort((a, b) => {
          const x = a[name], y = b[name];
          if (x === null || x === undefined) return 1;
          if (y === null || y === undefined) return -1;
          return (numeric ? Number(x) - Number(y) : text(x).localeCompare(text(y), undefined, { numeric: true })) * sort.dir;
        });
      }
      return out;
    }

    function rowEl(r, n) {
      const tr = el('tr');
      tr.appendChild(el('td', { class: 'rownum' }, String(n)));
      fields.forEach((f, i) => {
        const v = r[f.name];
        if (v === null || v === undefined) { tr.appendChild(el('td', { class: 'null' }, 'NULL')); return; }
        const s = text(v);
        const td = el('td', { class: kinds[i] }, s);
        if (s.length > 40) td.title = s;
        tr.appendChild(td);
      });
      return tr;
    }

    function paint() {
      const shown = visible();
      body.replaceChildren(...shown.map((r, i) => rowEl(r, i + 1)));
      caption.textContent = `Query result, ${shown.length} of ${rows.length} rows`;
      api.onCount && api.onCount(shown.length, rows.length);
    }

    const api = {
      wrap, rows, fields,
      setFilter(v) { filter = v; paint(); },
      append(more) { rows.push(...more); paint(); },
      csv: () => csv(fields, visible()),
      onCount: null,
    };
    paint();
    return api;
  }

  /* Renders every statement result into `container`. opts: ms, emulatedBanner, page, loadMore, toast. */
  function render(container, data, opts) {
    container.replaceChildren();
    if (opts.emulatedBanner) {
      container.appendChild(el('div', { class: 'banner banner-warn', 'data-testid': 'result-emulated-banner' }, opts.emulatedBanner));
    }
    data.results.forEach((r, index) => {
      if (!r.fields.length) {
        const n = r.affectedRows;
        container.appendChild(el('div', { class: 'empty' }, n !== undefined && n !== null
          ? `${r.command || 'Statement'} OK: ${n} row${n === 1 ? '' : 's'} affected.` : `${r.command || 'Statement'} OK.`));
        return;
      }
      const grid = buildTable(r, opts.toast);
      const meta = el('div', { class: 'result-meta' });
      const count = el('span', { class: 'count' });
      const filter = el('input', { type: 'search', placeholder: 'Filter rows…', 'aria-label': 'Filter rows', size: '18' });
      const copy = el('button', { type: 'button' }, 'Copy CSV');
      const save = el('button', { type: 'button' }, 'Download CSV');
      grid.onCount = (shown, total) => { count.textContent = shown === total ? `${total} rows` : `${shown} / ${total} rows`; };
      grid.onCount(grid.rows.length, grid.rows.length);
      filter.oninput = () => grid.setFilter(filter.value);
      copy.onclick = async () => {
        try { await navigator.clipboard.writeText(grid.csv()); opts.toast('Copied as CSV', 'ok'); }
        catch (_) { opts.toast('Clipboard is not available in this browser context', 'error'); }
      };
      save.onclick = () => {
        const a = el('a', { href: URL.createObjectURL(new Blob([grid.csv()], { type: 'text/csv' })), download: 'result.csv' });
        a.click();
        URL.revokeObjectURL(a.href);
      };
      meta.append(count, el('span', {}, `${opts.ms} ms`));
      const limit = r.truncatedTo || (index === 0 && data.truncatedTo);
      if (limit) meta.appendChild(el('span', { class: 'pill bad', 'data-testid': 'truncated' }, `Limited to ${limit.toLocaleString()} rows by policy`));
      meta.append(filter, copy, save);
      container.append(meta, grid.wrap);
      if (index === 0 && data.page) attachPaging(container, grid, data, opts);
    });
  }

  /* A single SELECT comes back one page at a time; "Load more" fetches the next page. */
  function attachPaging(container, grid, data, opts) {
    const info = el('div', { 'data-testid': 'page-info', class: 'result-meta' });
    const more = el('button', { 'data-testid': 'load-more', type: 'button' }, 'Load more');
    let next = data.page.next, loaded = data.results[0].rows.length, limited = data.truncatedTo || 0;
    const show = () => {
      info.textContent = `Rows loaded: ${loaded} (page size ${data.page.cursor.pageSize})` + (next ? '' : limited ? `, row limit of ${limited.toLocaleString()} reached (policy)` : ', all rows loaded');
      more.hidden = !next;
    };
    more.onclick = async () => {
      more.disabled = true;
      try {
        const page = await opts.loadMore(next);
        grid.append(page.results[0].rows);
        loaded += page.results[0].rows.length;
        next = page.page && page.page.next;
        if (page.truncatedTo) limited = page.truncatedTo;
        show();
      } catch (e) { opts.toast(e.message, 'error'); }
      more.disabled = false;
    };
    show();
    const bar = el('div', { class: 'actions' });
    bar.append(info, more);
    container.appendChild(bar);
  }

  window.rustSqlResults = { render };
})();
