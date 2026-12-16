/* Administration: per-connection query policies. Values are inserted as text. */
(function () {
  const { ipc, toast, el } = window.rustSql;

  async function showPolicies(container) {
    let servers, listing;
    try { [servers, listing] = await Promise.all([ipc('SERVERS_GET_ALL'), ipc('POLICY_LIST')]); }
    catch (e) { toast(e.message, 'error'); return; }
    const byId = new Map(listing.policies.map((p) => [p.connectionId, p]));
    const page = el('div', { class: 'page', 'data-testid': 'policies-view' });
    const dlg = el('dialog', { 'aria-labelledby': 'policy-dlg-title', closedby: 'any' });
    dlg.addEventListener('close', () => dlg.replaceChildren());
    container.replaceChildren(page);
    page.after(dlg);

    const summary = (p) => {
      if (!p) return null;
      const parts = [];
      if (p.readOnly) parts.push('Read-only');
      if (p.blockDestructive) parts.push('Destructive statements blocked');
      if (p.blockedStatements.length) parts.push('Blocked: ' + p.blockedStatements.join(', '));
      if (p.maxRows) parts.push(`Max ${p.maxRows.toLocaleString()} rows`);
      return parts;
    };

    function draw() {
      page.replaceChildren(
        el('h1', {}, 'Query policies'),
        el('p', { class: 'hint' }, 'Rules enforced on the server for every query on a connection. They apply to all accounts, administrators included, and every change is audited.'));
      if (!servers.length) { page.appendChild(el('div', { class: 'empty' }, 'No saved connections yet.')); return; }
      const table = el('table', { class: 'grid', 'data-testid': 'policies-table' });
      const head = el('tr');
      ['Connection', 'Engine', 'Policy', ''].forEach((h) => head.appendChild(el('th', { scope: 'col' }, h)));
      const body = el('tbody');
      for (const s of servers) {
        const p = byId.get(s.id);
        const parts = summary(p);
        const cell = el('td');
        if (parts) parts.forEach((t) => cell.appendChild(el('span', { class: 'pill ok policy-part' }, t)));
        else cell.appendChild(el('span', { class: 'null' }, 'No restrictions'));
        const edit = el('button', { type: 'button', 'aria-label': `Edit policy for ${s.name}` }, 'Edit');
        edit.onclick = () => openEdit(s, p);
        const actions = el('td'); actions.appendChild(edit);
        const name = el('td'); name.appendChild(el('strong', {}, s.name));
        const tr = el('tr', { 'data-testid': 'policy-row' });
        tr.append(name, el('td', {}, s.client || ''), cell, actions);
        body.appendChild(tr);
      }
      table.append(el('thead'), body);
      table.tHead.appendChild(head);
      const wrap = el('div', { class: 'table-wrapper', role: 'region', tabindex: '0', 'aria-label': 'Connection policies' });
      wrap.appendChild(table);
      page.appendChild(wrap);
    }

    function openEdit(server, current) {
      const p = current || { readOnly: false, blockDestructive: false, blockedStatements: [], maxRows: null };
      const err = el('div', { class: 'error-text', role: 'alert' });
      const check = (id, text, on, hint) => {
        const box = el('input', { type: 'checkbox', id });
        box.checked = on;
        const l = el('label', { class: 'checkline', for: id });
        l.append(box, ' ', el('span', {}, text));
        const w = el('div');
        w.appendChild(l);
        if (hint) w.appendChild(el('small', { class: 'hint' }, hint));
        return [w, box];
      };
      const [roWrap, ro] = check('pol-ro', 'Read-only', p.readOnly, 'Only statements recognised as read-only may run. Anything unrecognised is refused.');
      const [dWrap, destructive] = check('pol-destructive', 'Block destructive statements', p.blockDestructive, 'Refuses DELETE or UPDATE without WHERE, DROP TABLE, TRUNCATE, and statements that cannot be parsed.');
      const modes = el('fieldset', { class: 'group' });
      modes.append(el('legend', {}, 'Mode'), roWrap, dWrap);

      const types = el('fieldset', { class: 'group' });
      types.appendChild(el('legend', {}, 'Blocked statement types'));
      const grid = el('div', { class: 'type-grid' });
      const boxes = listing.statementTypes.map((t) => {
        const b = el('input', { type: 'checkbox', value: t });
        b.checked = p.blockedStatements.includes(t);
        const l = el('label', { class: 'checkline' });
        l.append(b, ' ', t.replace(/_/g, ' '));
        grid.appendChild(l);
        return b;
      });
      types.appendChild(grid);

      const rows = el('input', { id: 'pol-rows', type: 'number', min: '1', max: '10000000', step: '1', inputmode: 'numeric', placeholder: 'Unlimited' });
      if (p.maxRows) rows.value = String(p.maxRows);
      const limit = el('div', { class: 'field' });
      limit.append(el('label', { for: 'pol-rows' }, 'Maximum rows per query'), rows, el('small', { class: 'hint' }, 'Results are cut at this size and paging stops there. Leave empty for no limit.'));

      const save = el('button', { type: 'submit', class: 'primary' }, 'Save policy');
      const clear = el('button', { type: 'button' }, 'Remove all restrictions');
      const cancel = el('button', { type: 'button' }, 'Cancel');
      cancel.onclick = () => dlg.close();
      const row = el('div', { class: 'row' });
      row.append(clear, cancel, save);
      const form = el('form', { class: 'body' });
      form.append(el('h1', { id: 'policy-dlg-title' }, `Policy: ${server.name}`), modes, types, limit, err, row);

      async function submit(policy) {
        err.textContent = '';
        try {
          const saved = await ipc('POLICY_SET', Object.assign({ connectionId: server.id }, policy));
          if (saved.readOnly || saved.blockDestructive || saved.blockedStatements.length || saved.maxRows) byId.set(server.id, saved); else byId.delete(server.id);
          toast(`Policy saved for ${server.name}`, 'ok');
          dlg.close();
          draw();
        } catch (e) { err.textContent = e.message; }
      }
      form.onsubmit = (ev) => {
        ev.preventDefault();
        const n = rows.value.trim();
        submit({ readOnly: ro.checked, blockDestructive: destructive.checked,
          blockedStatements: boxes.filter((b) => b.checked).map((b) => b.value), maxRows: n ? Number(n) : null });
      };
      clear.onclick = () => submit({});
      dlg.replaceChildren(form);
      dlg.showModal();
    }
    draw();
  }

  window.rustSqlAdmin = Object.assign(window.rustSqlAdmin || {}, { showPolicies });
})();
