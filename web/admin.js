/* Administrator views for the web UI. Currently: the audit log viewer. Values are inserted as text. */
(function () {
  const PAGE = 100;
  const { ipc, toast, el } = window.rustSql;

  const csvCell = (v) => { const s = v === null || v === undefined ? '' : String(v); return /[",\n\r]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
  const COLUMNS = [
    ['occurredAt', 'Time'], ['eventType', 'Event'], ['outcome', 'Outcome'], ['username', 'User'],
    ['sourceIp', 'IP'], ['connectionId', 'Connection'], ['statementType', 'Statement'], ['rowCount', 'Rows'], ['detail', 'Detail'],
  ];

  function field(label, control) {
    const wrap = el('div', { class: 'field' });
    wrap.append(el('label', { for: control.id }, label), control);
    return wrap;
  }
  function select(id, options, first) {
    const s = el('select', { id });
    s.appendChild(el('option', { value: '' }, first));
    for (const o of options) s.appendChild(el('option', { value: o }, o.replace(/_/g, ' ')));
    return s;
  }

  async function showAudit(container) {
    let kinds;
    try { kinds = await ipc('AUDIT_KINDS'); } catch (e) { toast(e.message, 'error'); return; }
    const page = el('div', { class: 'page', 'data-testid': 'audit-view' });
    const type = select('audit-type', kinds.eventTypes, 'All events');
    const outcome = select('audit-outcome', kinds.outcomes, 'Any outcome');
    const user = el('input', { id: 'audit-user', autocomplete: 'off', placeholder: 'Exact name' });
    const search = el('input', { id: 'audit-search', type: 'search', placeholder: 'Detail, user, IP, connection' });
    const since = el('input', { id: 'audit-since', type: 'datetime-local' });
    const until = el('input', { id: 'audit-until', type: 'datetime-local' });
    const apply = el('button', { type: 'submit', class: 'primary' }, 'Apply');
    const reset = el('button', { type: 'reset' }, 'Reset');
    const csv = el('button', { type: 'button' }, 'Export CSV');
    const form = el('form', { class: 'audit-filters', 'aria-label': 'Audit filters' });
    const actions = el('div', { class: 'actions' });
    actions.append(apply, reset, csv);
    form.append(field('Event', type), field('Outcome', outcome), field('User', user), field('Search', search),
      field('From', since), field('To', until), actions);

    const info = el('div', { class: 'result-meta', role: 'status', 'data-testid': 'audit-count' });
    const wrap = el('div', { class: 'table-wrapper', role: 'region', tabindex: '0', 'aria-label': 'Audit events' });
    const table = el('table', { class: 'grid audit' });
    const head = el('tr');
    COLUMNS.forEach(([, label]) => head.appendChild(el('th', { scope: 'col' }, label)));
    const body = el('tbody');
    table.append(el('caption', {}, 'Audit events, newest first'), el('thead'), body);
    table.tHead.appendChild(head);
    wrap.appendChild(table);
    const more = el('button', { type: 'button', 'data-testid': 'audit-more' }, 'Load older events');
    const dlg = el('dialog', { 'aria-labelledby': 'audit-dlg-title', closedby: 'any' });
    page.append(el('h1', {}, 'Audit log'), form, info, wrap, el('div', { class: 'actions' }, ''), dlg);
    page.lastElementChild.previousElementSibling.appendChild(more);
    container.replaceChildren(page);

    let rows = [], exhausted = false;
    const filter = () => {
      const f = {};
      if (type.value) f.eventType = type.value;
      if (outcome.value) f.outcome = outcome.value;
      if (user.value.trim()) f.username = user.value.trim();
      if (search.value.trim()) f.search = search.value.trim();
      if (since.value) f.since = new Date(since.value).toISOString();
      if (until.value) { const d = new Date(until.value); d.setSeconds(59, 999); f.until = d.toISOString(); }
      return f;
    };
    const fmt = (iso) => { const d = new Date(iso); return isNaN(d) ? iso : d.toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'medium' }); };

    function rowEl(r) {
      const tr = el('tr', { tabindex: '0', 'data-testid': 'audit-row' });
      for (const [key] of COLUMNS) {
        const v = r[key];
        let td;
        if (key === 'occurredAt') { td = el('td', { title: v }, fmt(v)); }
        else if (key === 'outcome') { td = el('td'); td.appendChild(el('span', { class: 'pill ' + (v === 'success' ? 'ok' : 'bad') }, v)); }
        else if (key === 'rowCount') { td = el('td', { class: 'num' }, v === null || v === undefined ? '' : String(v)); }
        else { td = el('td', v ? { title: String(v) } : { class: 'null' }, v === null || v === undefined || v === '' ? '—' : String(v)); }
        tr.appendChild(td);
      }
      const open = () => showDetail(r);
      tr.onclick = open;
      tr.onkeydown = (ev) => { if (ev.key === 'Enter') open(); };
      return tr;
    }

    function showDetail(r) {
      const dl = el('dl', { class: 'detail' });
      for (const [key, label] of COLUMNS) {
        dl.append(el('dt', {}, label), el('dd', {}, r[key] === null || r[key] === undefined || r[key] === '' ? '—' : String(r[key])));
      }
      const close = el('button', { type: 'button', autofocus: '' }, 'Close');
      close.onclick = () => dlg.close();
      dlg.replaceChildren(el('h1', { id: 'audit-dlg-title' }, `Event #${r.id}`), dl, el('div', { class: 'row' }, ''));
      dlg.lastElementChild.appendChild(close);
      dlg.showModal();
    }

    async function load(reset) {
      more.disabled = true;
      try {
        const f = filter();
        if (!reset && rows.length) f.beforeId = rows[rows.length - 1].id;
        const got = await ipc('AUDIT_LIST', PAGE, f);
        if (reset) { rows = []; body.replaceChildren(); }
        rows.push(...got);
        body.append(...got.map(rowEl));
        exhausted = got.length < PAGE;
        info.textContent = rows.length ? `${rows.length} event${rows.length === 1 ? '' : 's'} shown${exhausted ? ' (all matches)' : ''}` : 'No matching events';
      } catch (e) { toast(e.message, 'error'); }
      more.hidden = exhausted;
      more.disabled = false;
    }

    form.onsubmit = (ev) => { ev.preventDefault(); load(true); };
    form.onreset = () => setTimeout(() => load(true), 0);
    more.onclick = () => load(false);
    csv.onclick = () => {
      const text = [COLUMNS.map(([, l]) => l).join(',')].concat(rows.map((r) => COLUMNS.map(([k]) => csvCell(r[k])).join(','))).join('\r\n');
      const a = el('a', { href: URL.createObjectURL(new Blob([text], { type: 'text/csv' })), download: 'audit-log.csv' });
      a.click(); URL.revokeObjectURL(a.href);
    };
    await load(true);
  }

  window.rustSqlAdmin = Object.assign(window.rustSqlAdmin || {}, { showAudit });
})();
