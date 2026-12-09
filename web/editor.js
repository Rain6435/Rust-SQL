(function () {
  const MAX_IMPORT_BYTES = 16 * 1024 * 1024;

  async function call(path, event, ...args) {
    const json = await window.rustSql.post(path, { event, args });
    if (!json.ok) throw new Error(json.error || 'IPC Error');
    return json.data;
  }

  function el(tag, attrs, text) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
    if (text !== undefined) e.textContent = text;
    return e;
  }

  const codePoints = (s) => Array.from(s).length;

  function attachCompletion(db, editor) {
    const box = el('div', { 'data-testid': 'completion-list', role: 'listbox', class: 'completion-list', 'aria-label': 'Suggestions' });
    box.hidden = true;
    editor.after(box);
    let items = [], sel = 0, current = null, timer = null, seq = 0;

    const hide = () => { items = []; box.hidden = true; };
    function render() {
      box.replaceChildren();
      items.forEach((item, i) => {
        const row = el('div', { role: 'option', 'data-testid': 'completion-item', 'aria-selected': String(i === sel) });
        row.append(el('span', {}, item.label), el('span', { class: 'kind' }, item.kind));
        row.onmousedown = (ev) => { ev.preventDefault(); accept(i); };
        box.appendChild(row);
      });
      box.hidden = items.length === 0;
    }
    async function request(explicit) {
      const text = editor.value;
      const cursor = codePoints(text.slice(0, editor.selectionStart));
      const mine = ++seq;
      let data;
      try { data = await call('/api/ipc', 'DB_COMPLETE', db, text, cursor, explicit); } catch (e) { return; }
      if (mine !== seq || editor.value !== text) return;
      current = data; items = data.items; sel = 0; render();
    }
    function accept(i) {
      const item = items[i];
      if (!item || !current) return;
      const chars = Array.from(editor.value);
      const end = current.start + codePoints(current.prefix);
      const head = chars.slice(0, current.start).join('') + item.label;
      editor.value = head + chars.slice(end).join('');
      editor.setSelectionRange(head.length, head.length);
      hide();
      editor.focus();
    }
    editor.addEventListener('keydown', (ev) => {
      if (ev.ctrlKey && (ev.code === 'Space' || ev.key === ' ')) { ev.preventDefault(); request(true); return; }
      if (box.hidden) return;
      if (ev.key === 'ArrowDown') { sel = Math.min(sel + 1, items.length - 1); render(); }
      else if (ev.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); render(); }
      else if (ev.key === 'Tab') accept(sel);
      else if (ev.key === 'Escape') hide();
      else return;
      ev.preventDefault();
    });
    editor.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(() => request(false), 150); });
    editor.addEventListener('blur', () => setTimeout(hide, 150));
  }

  function attachImport(db, tables) {
    const open = el('button', { 'data-testid': 'import-button', type: 'button' }, 'Import…');
    document.getElementById('exec-btn').after(open);
    const dialog = el('dialog', { 'data-testid': 'import-panel', 'aria-labelledby': 'import-title', closedby: 'any' });
    const panel = el('div', { class: 'body' });
    dialog.appendChild(panel);
    document.body.appendChild(dialog);
    const file = el('input', { type: 'file', accept: '.csv,.tsv,.txt,.json,.jsonl,.ndjson', 'data-testid': 'import-file' });
    const table = el('select', { 'data-testid': 'import-table' });
    const SYSTEM = ['pg_catalog', 'information_schema', 'pg_toast', 'mysql', 'performance_schema', 'sys', 'system', 'system_schema'];
    tables.forEach((t, i) => {
      if (SYSTEM.includes((t.schema || '').toLowerCase())) return;
      table.appendChild(el('option', { value: String(i) }, t.schema ? `${t.schema}.${t.name}` : t.name));
    });
    const previewBtn = el('button', { type: 'button' }, 'Preview');
    const closeBtn = el('button', { type: 'button' }, 'Close');
    closeBtn.onclick = () => dialog.close();
    const msg = el('div', { 'data-testid': 'import-message', class: 'import-msg', role: 'status' });
    const area = el('div');
    const fileField = el('div', { class: 'field' }), tableField = el('div', { class: 'field' });
    fileField.append(el('label', { for: 'import-file' }, 'File (.csv, .tsv, .json, .jsonl)'), file);
    tableField.append(el('label', { for: 'import-table' }, 'Target table'), table);
    file.id = 'import-file'; table.id = 'import-table';
    const row = el('div', { class: 'row' });
    row.append(closeBtn, previewBtn);
    panel.append(el('h1', { id: 'import-title' }, `Import into ${db}`), fileField, tableField, msg, area, row);
    open.onclick = () => dialog.showModal();
    let upload = null;
    const say = (text, ok) => { msg.textContent = text; msg.className = 'import-msg ' + (ok ? 'ok' : 'bad'); };

    async function readFile() {
      const f = file.files[0];
      if (!f) throw new Error('Choose a file first');
      if (f.size > MAX_IMPORT_BYTES) throw new Error('Files over 16 MiB cannot be imported from the web UI; use --import on the server');
      return { name: f.name, text: await f.text() };
    }
    previewBtn.onclick = async () => {
      area.replaceChildren(); say('', true);
      const t = tables[Number(table.value)];
      try {
        upload = await readFile();
        const p = await call('/api/ipc/import', 'DB_IMPORT_PREVIEW', db, t.name, t.schema || null, upload.name, upload.text);
        showPreview(t, p);
      } catch (e) { say(e.message, false); }
    };

    function showPreview(t, p) {
      area.append(el('div', {}, `${p.rowCount} rows. Preview of the first ${p.preview.length}; pick a target column for each source column:`));
      const wrapper = el('div', { class: 'table-wrapper' }), grid = el('table', { class: 'grid' }), head = el('tr'), selects = [];
      p.columns.forEach((c, i) => {
        const th = el('th', { scope: 'col' }, c), s = el('select', { 'data-testid': 'import-map', 'aria-label': `Target column for ${c}` });
        s.appendChild(el('option', { value: '' }, '(skip)'));
        for (const tc of p.targetColumns) {
          const o = el('option', { value: tc }, tc);
          if (p.mapping[i] === tc) o.selected = true;
          s.appendChild(o);
        }
        th.append(el('br'), s); head.appendChild(th); selects.push(s);
      });
      grid.appendChild(head); wrapper.appendChild(grid);
      for (const row of p.preview) {
        const tr = el('tr');
        for (const v of row) tr.appendChild(el('td', v === null ? { class: 'null' } : {}, v === null ? 'NULL' : String(v)));
        grid.appendChild(tr);
      }
      const confirm = el('input', { type: 'checkbox', 'data-testid': 'import-confirm' });
      const label = el('label', {}, ` I confirm importing all ${p.rowCount} rows`);
      label.prepend(confirm);
      label.hidden = !p.requiresConfirmation;
      const run = el('button', { class: 'primary', 'data-testid': 'import-run' }, 'Import');
      const ready = () => { run.disabled = p.requiresConfirmation && !confirm.checked; };
      confirm.onchange = ready; ready();
      run.onclick = async () => {
        run.disabled = true;
        const mapping = selects.map((s) => s.value || null);
        try {
          const r = await call('/api/ipc/import', 'DB_IMPORT_RUN', db, t.name, t.schema || null, upload.name, upload.text, mapping, confirm.checked);
          area.replaceChildren();
          say(`Imported ${r.rowsInserted} rows into ${t.name}.`, true);
        } catch (e) { say(e.message, false); ready(); }
      };
      area.append(wrapper, label, run);
    }
  }

  function attachTabsAndReadOnly(editor) {
    if (!editor || document.getElementById('rust-sql-web-tabs')) return;
    const bar = el('div', { id: 'rust-sql-web-tabs', role: 'toolbar', 'aria-label': 'Query tabs' });
    let tabs = [{ id: 1, name: 'Query 1', sql: editor.value || '' }];
    let activeId = 1, nextId = 2;
    let readOnly = false;

    const roBtn = el('button', { type: 'button', 'data-testid': 'web-readonly-toggle', 'aria-pressed': 'false' }, 'Read-Only: OFF');
    roBtn.onclick = async () => {
      try {
        const res = await call('/api/ipc', 'WEB_SET_READ_ONLY', !readOnly);
        readOnly = !!(res && res.readOnly);
        roBtn.textContent = readOnly ? 'Read-Only: ON' : 'Read-Only: OFF';
        roBtn.setAttribute('aria-pressed', String(readOnly));
      } catch (e) { window.rustSql.toast(e.message, 'error'); }
    };

    function renderTabs() {
      bar.replaceChildren();
      tabs.forEach((t) => {
        const btn = el('button', { type: 'button', 'aria-current': String(t.id === activeId) }, t.name);
        btn.onclick = () => {
          const cur = tabs.find((x) => x.id === activeId);
          if (cur) cur.sql = editor.value;
          activeId = t.id;
          editor.value = t.sql;
          renderTabs();
        };
        bar.appendChild(btn);
        if (tabs.length > 1) {
          const close = el('button', { type: 'button', title: 'Close tab', 'aria-label': `Close ${t.name}`, class: 'ghost' }, '×');
          close.onclick = () => {
            tabs = tabs.filter((x) => x.id !== t.id);
            if (activeId === t.id) {
              activeId = tabs[0].id;
              editor.value = tabs[0].sql;
            }
            renderTabs();
          };
          bar.appendChild(close);
        }
      });
      const add = el('button', { type: 'button', 'data-testid': 'web-add-tab' }, '+ Tab');
      add.onclick = () => {
        const cur = tabs.find((x) => x.id === activeId);
        if (cur) cur.sql = editor.value;
        const t = { id: nextId++, name: `Query ${nextId - 1}`, sql: '' };
        tabs.push(t);
        activeId = t.id;
        editor.value = '';
        renderTabs();
      };
      bar.append(add, roBtn);
    }
    editor.before(bar);
    renderTabs();
  }

  window.rustSqlEditor = {
    attach(db, tables) {
      const editor = document.getElementById('editor-box');
      attachTabsAndReadOnly(editor);
      attachCompletion(db, editor);
      attachImport(db, tables);
    }
  };
})();
