/* Administration: accounts, roles, connection grants, sessions. Values are inserted as text. */
(function () {
  const { ipc, toast, el } = window.rustSql;
  const ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789-_';

  function generatePassword(length = 20) {
    const bytes = new Uint32Array(length);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (n) => ALPHABET[n % ALPHABET.length]).join('');
  }
  const when = (iso) => { const d = new Date(iso); return isNaN(d) ? iso : d.toLocaleDateString(undefined, { dateStyle: 'medium' }); };
  const label = (text, control) => { const w = el('div', { class: 'field' }); w.append(el('label', { for: control.id }, text), control); return w; };

  async function showUsers(container, meName) {
    const state = { users: [], servers: [], grants: [] };
    const page = el('div', { class: 'page', 'data-testid': 'users-view' });
    const dlg = el('dialog', { 'aria-labelledby': 'user-dlg-title', closedby: 'any' });
    container.replaceChildren(page);
    page.after(dlg);
    // Drop dialog contents on close so typed passwords never linger in the DOM.
    dlg.addEventListener('close', () => { dlg.dataset.user = ''; dlg.replaceChildren(); });

    async function reload() {
      [state.users, state.servers, state.grants] = await Promise.all([ipc('USERS_LIST'), ipc('SERVERS_GET_ALL'), ipc('GRANTS_LIST')]);
    }
    const grantsOf = (id) => state.grants.filter((g) => g.userId === id).map((g) => g.connectionId);
    const me = () => state.users.find((u) => u.username.toLowerCase() === (meName || '').toLowerCase());

    /* Runs an admin action, reports failures inline, and refreshes both the page and an open dialog. */
    async function act(fn, okMessage, errBox) {
      try {
        await fn();
        await reload();
        if (okMessage) toast(okMessage, 'ok');
        draw();
        return true;
      } catch (e) {
        if (errBox) errBox.textContent = e.message; else toast(e.message, 'error');
        return false;
      }
    }

    function draw() {
      const bar = el('div', { class: 'toolbar' });
      const add = el('button', { type: 'button', class: 'primary', 'data-testid': 'add-user' }, 'Add user');
      add.onclick = openCreate;
      bar.append(el('h1', {}, 'Users & access'), el('span', { class: 'spacer' }), add);

      const table = el('table', { class: 'grid', 'data-testid': 'users-table' });
      const head = el('tr');
      ['User', 'Role', 'Created', 'Connections', ''].forEach((h) => head.appendChild(el('th', { scope: 'col' }, h)));
      const body = el('tbody');
      for (const u of state.users) {
        const tr = el('tr', { 'data-testid': 'user-row' });
        const name = el('td');
        name.append(el('strong', {}, u.username));
        if (me() && me().id === u.id) name.append(' ', el('span', { class: 'pill' }, 'you'));
        const role = el('td'); role.appendChild(el('span', { class: 'pill ' + (u.isAdmin ? 'ok' : '') }, u.isAdmin ? 'Administrator' : 'User'));
        if (u.authProvider && u.authProvider !== 'local') role.append(' ', el('span', { class: 'pill', title: 'Signs in through the identity provider' }, 'SSO'));
        const manage = el('button', { type: 'button', 'aria-label': `Manage ${u.username}` }, 'Manage');
        manage.onclick = () => openManage(u.id);
        const actions = el('td'); actions.appendChild(manage);
        tr.append(name, role, el('td', {}, when(u.createdAt)),
          el('td', {}, u.isAdmin ? 'All (administrator)' : String(grantsOf(u.id).length)), actions);
        body.appendChild(tr);
      }
      table.append(el('thead'), body);
      table.tHead.appendChild(head);
      const wrap = el('div', { class: 'table-wrapper', role: 'region', tabindex: '0', 'aria-label': 'Accounts' });
      wrap.appendChild(table);

      page.replaceChildren(bar, wrap, matrix());
      if (dlg.open && dlg.dataset.user) renderManage(Number(dlg.dataset.user));
    }

    /* Users x connections: one checkbox per grant, applied immediately. */
    function matrix() {
      const section = el('section', { 'aria-labelledby': 'matrix-title' });
      section.appendChild(el('h2', { id: 'matrix-title' }, 'Connection access'));
      if (!state.servers.length) { section.appendChild(el('div', { class: 'empty' }, 'No saved connections yet.')); return section; }
      const table = el('table', { class: 'grid matrix', 'data-testid': 'access-matrix' });
      const head = el('tr');
      head.appendChild(el('th', { scope: 'col' }, 'User'));
      state.servers.forEach((s) => head.appendChild(el('th', { scope: 'col', title: s.id }, s.name)));
      const body = el('tbody');
      for (const u of state.users) {
        const tr = el('tr');
        tr.appendChild(el('th', { scope: 'row' }, u.username));
        const have = new Set(grantsOf(u.id));
        for (const s of state.servers) {
          const td = el('td', { class: 'center' });
          const box = el('input', { type: 'checkbox', 'aria-label': `${u.username} can use ${s.name}`, 'data-testid': 'grant-box' });
          box.checked = u.isAdmin || have.has(s.id);
          box.disabled = u.isAdmin;
          if (u.isAdmin) box.title = 'Administrators can use every connection';
          box.onchange = async () => {
            const ok = await act(() => ipc(box.checked ? 'GRANTS_ADD' : 'GRANTS_REMOVE', u.id, s.id));
            if (!ok) box.checked = !box.checked;
          };
          td.appendChild(box);
          tr.appendChild(td);
        }
        body.appendChild(tr);
      }
      table.append(el('thead'), body);
      table.tHead.appendChild(head);
      const wrap = el('div', { class: 'table-wrapper', role: 'region', tabindex: '0', 'aria-label': 'Connection access by user' });
      wrap.appendChild(table);
      section.appendChild(wrap);
      return section;
    }

    function passwordField(id, hint) {
      const input = el('input', { id, type: 'password', autocomplete: 'new-password', minlength: '12', 'aria-describedby': id + '-hint' });
      const gen = el('button', { type: 'button' }, 'Generate');
      const show = el('button', { type: 'button', 'aria-pressed': 'false' }, 'Show');
      const copy = el('button', { type: 'button' }, 'Copy');
      gen.onclick = () => { input.value = generatePassword(); input.type = 'text'; show.textContent = 'Hide'; show.setAttribute('aria-pressed', 'true'); };
      show.onclick = () => { const on = input.type === 'password'; input.type = on ? 'text' : 'password'; show.textContent = on ? 'Hide' : 'Show'; show.setAttribute('aria-pressed', String(on)); };
      copy.onclick = async () => { try { await navigator.clipboard.writeText(input.value); toast('Password copied', 'ok'); } catch (_) { toast('Clipboard is not available here', 'error'); } };
      const row = el('div', { class: 'inline' });
      row.append(input, gen, show, copy);
      const wrap = el('div', { class: 'field' });
      wrap.append(el('label', { for: id }, 'Password'), row, el('small', { id: id + '-hint', class: 'hint' }, hint || 'At least 12 characters.'));
      return { wrap, input };
    }

    function openCreate() {
      dlg.dataset.user = '';
      const err = el('div', { class: 'error-text', role: 'alert' });
      const name = el('input', { id: 'new-user-name', autocomplete: 'off', required: '', maxlength: '64', 'aria-describedby': 'new-user-hint' });
      const pw = passwordField('new-user-pass');
      const admin = el('input', { id: 'new-user-admin', type: 'checkbox' });
      const form = el('form', { class: 'body' });
      const lab = el('label', { class: 'checkline', for: 'new-user-admin' });
      lab.append(admin, ' Administrator (manages users, grants, connections, settings)');
      const cancel = el('button', { type: 'button' }, 'Cancel');
      cancel.onclick = () => dlg.close();
      const row = el('div', { class: 'row' });
      row.append(cancel, el('button', { type: 'submit', class: 'primary' }, 'Create user'));
      const nameField = label('Username', name);
      nameField.appendChild(el('small', { id: 'new-user-hint', class: 'hint' }, 'Letters, digits and . _ - @ (up to 64).'));
      form.append(el('h1', { id: 'user-dlg-title' }, 'Add user'), nameField, pw.wrap, lab, err, row);
      form.onsubmit = async (ev) => {
        ev.preventDefault();
        err.textContent = '';
        const ok = await act(() => ipc('USERS_CREATE', name.value.trim(), pw.input.value, admin.checked), `Created ${name.value.trim()}`, err);
        if (ok) dlg.close();
      };
      dlg.replaceChildren(form);
      dlg.showModal();
      name.focus();
    }

    function openManage(id) { dlg.dataset.user = String(id); renderManage(id); if (!dlg.open) dlg.showModal(); }

    function renderManage(id) {
      const u = state.users.find((x) => x.id === id);
      if (!u) { dlg.close(); return; }
      const self = me() && me().id === id;
      const err = el('div', { class: 'error-text', role: 'alert' });
      const box = el('div', { class: 'body' });
      box.appendChild(el('h1', { id: 'user-dlg-title' }, u.username));

      const role = el('fieldset', { class: 'group' });
      role.appendChild(el('legend', {}, 'Role'));
      const adminBox = el('input', { type: 'checkbox', id: 'manage-admin', 'data-testid': 'manage-admin' });
      adminBox.checked = u.isAdmin;
      adminBox.disabled = !!self;
      adminBox.onchange = async () => { if (!(await act(() => ipc('USERS_SET_ADMIN', id, adminBox.checked), `${u.username} is now ${adminBox.checked ? 'an administrator' : 'a regular user'}`, err))) adminBox.checked = !adminBox.checked; };
      const roleLabel = el('label', { class: 'checkline', for: 'manage-admin' });
      roleLabel.append(adminBox, ' Administrator');
      role.append(roleLabel, el('small', { class: 'hint' }, self ? 'You cannot change your own role. The last administrator can never be demoted.' : 'Administrators manage users, grants, connections and settings, and can use every connection.'));

      const access = el('fieldset', { class: 'group' });
      access.appendChild(el('legend', {}, 'Connection access'));
      if (u.isAdmin) access.appendChild(el('small', { class: 'hint' }, 'Administrators can use every connection.'));
      else if (!state.servers.length) access.appendChild(el('small', { class: 'hint' }, 'No saved connections yet.'));
      const have = new Set(grantsOf(id));
      for (const s of state.servers) {
        const c = el('input', { type: 'checkbox', 'data-testid': 'manage-grant' });
        c.checked = u.isAdmin || have.has(s.id);
        c.disabled = u.isAdmin;
        c.onchange = async () => { if (!(await act(() => ipc(c.checked ? 'GRANTS_ADD' : 'GRANTS_REMOVE', id, s.id), null, err))) c.checked = !c.checked; };
        const l = el('label', { class: 'checkline' });
        l.append(c, ` ${s.name}`, el('span', { class: 'addr' }, `  ${s.host || s.database || ''}`));
        access.appendChild(l);
      }

      const security = el('fieldset', { class: 'group' });
      security.appendChild(el('legend', {}, 'Security'));
      const sso = u.authProvider && u.authProvider !== 'local';
      const pw = passwordField('manage-pass', 'Setting a password signs the user out everywhere.');
      const setPw = el('button', { type: 'button' }, 'Set password');
      setPw.onclick = async () => { err.textContent = ''; if (await act(() => ipc('USERS_SET_PASSWORD', id, pw.input.value), `Password changed for ${u.username}; their sessions were ended`, err)) pw.input.value = ''; };
      const revoke = el('button', { type: 'button' }, 'Sign out everywhere');
      revoke.onclick = async () => { try { const r = await ipc('USERS_REVOKE_SESSIONS', id); toast(`Ended ${r.revoked} session${r.revoked === 1 ? '' : 's'} for ${u.username}`, 'ok'); } catch (e) { err.textContent = e.message; } };
      const sec = el('div', { class: 'actions' });
      if (sso) {
        sec.append(revoke);
        security.append(el('small', { class: 'hint' }, 'This account signs in through single sign-on and has no password.'), sec);
      } else {
        sec.append(setPw, revoke);
        security.append(pw.wrap, sec);
      }

      const danger = el('fieldset', { class: 'group danger' });
      danger.appendChild(el('legend', {}, 'Delete account'));
      if (self) danger.appendChild(el('small', { class: 'hint' }, 'You cannot delete the account you are signed in with.'));
      else {
        const confirm = el('input', { id: 'delete-confirm', autocomplete: 'off', 'aria-label': `Type ${u.username} to confirm deletion`, placeholder: `Type "${u.username}"` });
        const del = el('button', { type: 'button', class: 'danger-btn', disabled: '' }, 'Delete user');
        confirm.oninput = () => { del.disabled = confirm.value !== u.username; };
        del.onclick = async () => { if (await act(() => ipc('USERS_DELETE', id), `Deleted ${u.username}`, err)) dlg.close(); };
        const r = el('div', { class: 'inline' }); r.append(confirm, del);
        danger.append(el('small', { class: 'hint' }, 'Removes the account, its sessions and grants. Audit history is kept.'), r);
      }

      const close = el('button', { type: 'button', autofocus: '' }, 'Close');
      close.onclick = () => dlg.close();
      const row = el('div', { class: 'row' }); row.appendChild(close);
      box.append(role, access, security, danger, err, row);
      dlg.replaceChildren(box);
    }

    try { await reload(); } catch (e) { toast(e.message, 'error'); return; }
    draw();
  }

  window.rustSqlAdmin = Object.assign(window.rustSqlAdmin || {}, { showUsers });
})();
