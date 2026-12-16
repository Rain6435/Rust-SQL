/* Administration: saved connections (add, edit, test, delete). Secrets are write-only. */
(function () {
  const { ipc, toast, el } = window.rustSql;
  const FILE_ENGINES = new Set(['sqlite']);
  let clientsCache = null;

  async function clients() {
    if (!clientsCache) clientsCache = await ipc('DB_GET_CLIENTS_SYNC');
    return clientsCache;
  }
  const field = (labelText, control, hint) => {
    const w = el('div', { class: 'field' });
    w.append(el('label', { for: control.id }, labelText), control);
    if (hint) w.appendChild(el('small', { class: 'hint' }, hint));
    return w;
  };
  const checkline = (id, text) => {
    const box = el('input', { type: 'checkbox', id });
    const l = el('label', { class: 'checkline', for: id });
    l.append(box, ' ', text);
    return [l, box];
  };

  /* Runs SERVERS_TEST and shows the outcome in `out`; offers the SSH host-key prompt when needed. */
  async function runTest(id, out) {
    out.className = 'import-msg'; out.textContent = 'Testing…';
    try {
      const r = await ipc('SERVERS_TEST', id);
      out.className = 'import-msg ok'; out.textContent = `Connected successfully in ${r.ms} ms`;
      return true;
    } catch (e) {
      out.className = 'import-msg bad'; out.textContent = e.message;
      const ch = e.hostKeyChallenge;
      if (ch && window.confirm(`${e.message}\n\nFingerprint: ${ch.fingerprintSha256}\n\nTrust this key?`)) {
        await ipc('SSH_HOST_KEY_APPROVE', ch);
        return runTest(id, out);
      }
      return false;
    }
  }

  async function openServerForm(existing, onChange) {
    let engines;
    try { engines = await clients(); } catch (e) { toast(e.message, 'error'); return; }
    const dlg = el('dialog', { 'aria-labelledby': 'srv-dlg-title', closedby: 'any' });
    dlg.addEventListener('close', () => { dlg.remove(); });
    document.body.appendChild(dlg);
    const s = existing || {};
    const err = el('div', { class: 'error-text', role: 'alert' });
    const out = el('div', { class: 'import-msg', role: 'status' });

    const name = el('input', { id: 'srv-name', required: '', value: s.name || '', autocomplete: 'off' });
    const engine = el('select', { id: 'srv-engine' });
    engines.forEach((c) => engine.appendChild(el('option', { value: c.key }, c.name)));
    engine.value = s.client || (engines[0] && engines[0].key);
    if (existing) engine.disabled = true;
    const host = el('input', { id: 'srv-host', value: s.host || '', autocomplete: 'off' });
    const port = el('input', { id: 'srv-port', type: 'number', min: '1', max: '65535', value: s.port || '' });
    const user = el('input', { id: 'srv-user', value: s.user || '', autocomplete: 'off' });
    const pass = el('input', { id: 'srv-pass', type: 'password', autocomplete: 'new-password', placeholder: s.hasPassword ? 'Saved (leave blank to keep)' : '' });
    const database = el('input', { id: 'srv-db', value: s.database || '', autocomplete: 'off' });
    const timeout = el('input', { id: 'srv-timeout', type: 'number', min: '0', value: s.statementTimeoutSecs || '' });
    const [clearL, clearPw] = checkline('srv-clearpw', 'Remove the saved password');
    const customSsl = s.ssl && typeof s.ssl === 'object';
    const [sslL, ssl] = checkline('srv-ssl', 'Use SSL/TLS');
    ssl.checked = customSsl ? true : !!(s.ssl && (s.ssl === true || s.ssl.enabled));
    ssl.disabled = customSsl;
    const [histL, noHistory] = checkline('srv-hist', 'Keep queries on this connection out of query history');
    noHistory.checked = !!s.excludeFromHistory;

    const netBox = el('div', { class: 'body' });
    const syncEngine = () => {
      const file = FILE_ENGINES.has(engine.value);
      netBox.hidden = file;
      database.previousSibling.textContent = file ? 'Database file path' : 'Default database';
      const info = engines.find((c) => c.key === engine.value);
      if (!existing && info && !port.dataset.touched) port.value = info.defaultPort || '';
    };
    port.oninput = () => { port.dataset.touched = '1'; };
    engine.onchange = syncEngine;
    const hostRow = el('div', { class: 'conn-grid' });
    hostRow.append(field('Host', host), field('Port', port));
    const authRow = el('div', { class: 'conn-grid' });
    authRow.append(field('User', user), field('Password', pass));
    netBox.append(hostRow, authRow);
    if (existing && s.hasPassword) netBox.appendChild(clearL);

    const notes = [];
    if (s.ssh) notes.push('SSH tunnel settings are kept as saved.');
    if (customSsl) notes.push('Custom TLS settings (certificates) are kept as saved.');
    if (!existing) notes.push('SSH tunnels and certificate-based TLS are configured in the desktop app or the configuration file.');

    const save = el('button', { type: 'submit', class: 'primary' }, existing ? 'Save changes' : 'Add connection');
    const cancel = el('button', { type: 'button' }, 'Cancel');
    cancel.onclick = () => dlg.close();
    const row = el('div', { class: 'row' });
    if (existing) { const test = el('button', { type: 'button' }, 'Test connection'); test.onclick = () => runTest(s.id, out); row.appendChild(test); }
    row.append(cancel, save);
    const form = el('form', { class: 'body' });
    form.append(el('h1', { id: 'srv-dlg-title' }, existing ? `Edit ${s.name}` : 'Add connection'),
      field('Name', name), field('Engine', engine, existing ? 'The engine of a saved connection cannot be changed.' : ''),
      netBox, field('Default database', database), field('Statement timeout (seconds)', timeout, 'Empty or 0 means no timeout.'), sslL, histL,
      ...notes.map((n) => el('small', { class: 'hint' }, n)), err, out, row);

    if (existing) {
      const danger = el('fieldset', { class: 'group danger' });
      danger.appendChild(el('legend', {}, 'Delete connection'));
      const confirm = el('input', { id: 'srv-del-confirm', autocomplete: 'off', 'aria-label': `Type ${s.name} to confirm deletion`, placeholder: `Type "${s.name}"` });
      const del = el('button', { type: 'button', class: 'danger-btn', disabled: '' }, 'Delete connection');
      confirm.oninput = () => { del.disabled = confirm.value !== s.name; };
      del.onclick = async () => {
        try { await ipc('SERVERS_REMOVE_BY_ID', s.id); toast(`Deleted ${s.name}`, 'ok'); dlg.close(); onChange(); } catch (e) { err.textContent = e.message; }
      };
      const r = el('div', { class: 'inline' }); r.append(confirm, del);
      danger.append(el('small', { class: 'hint' }, 'Removes the connection, every user grant and its query policy. Audit history is kept.'), r);
      form.appendChild(danger);
    }

    form.onsubmit = async (ev) => {
      ev.preventDefault(); err.textContent = ''; out.textContent = '';
      const payload = existing ? JSON.parse(JSON.stringify(s)) : {};
      for (const k of ['hasPassword', 'sshHasPassword', 'sshHasPrivateKey', 'sshHasPassphrase', 'sslHasKey']) delete payload[k];
      const file = FILE_ENGINES.has(engine.value);
      Object.assign(payload, {
        id: existing ? s.id : '', name: name.value.trim(), client: engine.value,
        host: file ? undefined : host.value.trim() || undefined,
        port: file || !port.value ? undefined : Number(port.value),
        user: file ? undefined : user.value.trim() || undefined,
        database: database.value.trim() || undefined,
        statementTimeoutSecs: timeout.value ? Number(timeout.value) : undefined,
        excludeFromHistory: noHistory.checked || undefined,
      });
      if (!customSsl) payload.ssl = ssl.checked;
      if (!file && pass.value) payload.password = pass.value;
      else if (existing && clearPw.checked) payload.password = '';
      try {
        const res = await ipc(existing ? 'SERVERS_UPDATE' : 'SERVERS_ADD', payload);
        const problems = Object.entries(res.validationErrors || {});
        if (problems.length || !res.data) { err.textContent = problems.map(([k, v]) => `${k}: ${v}`).join('; ') || 'The connection was not saved'; return; }
        toast(existing ? `Saved ${res.data.name}` : `Added ${res.data.name}`, 'ok');
        dlg.close(); onChange();
      } catch (e) { err.textContent = e.message; }
    };
    dlg.appendChild(form);
    syncEngine();
    dlg.showModal();
    name.focus();
  }

  window.rustSqlAdmin = Object.assign(window.rustSqlAdmin || {}, { openServerForm, testServer: runTest });
})();
