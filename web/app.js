/* Rust-SQL web UI: session, connections, workspace. Values are always inserted as text, never HTML. */
(function () {
  let csrfToken = null;
  let emulatedBanner = null;
  let isAdmin = false;
  const $ = (id) => document.getElementById(id);
  const SYSTEM_SCHEMAS = new Set(['pg_catalog', 'information_schema', 'pg_toast', 'mysql', 'performance_schema', 'sys', 'system', 'system_schema']);

  function el(tag, attrs, text) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
    if (text !== undefined) e.textContent = text;
    return e;
  }

  function toast(message, kind) {
    const t = el('div', { class: 'toast ' + (kind || '') }, message);
    $('toasts').appendChild(t);
    setTimeout(() => t.remove(), kind === 'error' ? 8000 : 3500);
  }
  const status = (s) => { $('status-bar').textContent = s; };

  async function post(path, body) {
    const headers = { 'Content-Type': 'application/json' };
    if (csrfToken) headers['X-CSRF-Token'] = csrfToken;
    const res = await fetch(path, { method: 'POST', credentials: 'same-origin', headers, body: JSON.stringify(body) });
    if (res.status === 401 && path !== '/api/login') showLogin('Your session ended. Sign in again.');
    return res.json();
  }

  async function ipc(event, ...args) {
    const json = await post('/api/ipc', { event, args });
    if (!json.ok) {
      const err = new Error(json.error || 'IPC Error');
      err.hostKeyChallenge = json.hostKeyChallenge || null;
      throw err;
    }
    return json.data;
  }
  window.rustSql = { ipc, post, toast, el };

  /* Modal confirmation built on <dialog>; resolves true only for the primary button. */
  function confirmDialog(title, body, okLabel) {
    const dlg = $('confirm-dialog');
    $('confirm-title').textContent = title;
    $('confirm-body').textContent = body;
    $('confirm-ok').textContent = okLabel || 'Continue';
    return new Promise((resolve) => {
      dlg.addEventListener('close', () => { const v = dlg.returnValue === 'ok'; dlg.returnValue = ''; resolve(v); }, { once: true });
      dlg.showModal();
    });
  }

  function setConnectionMode(info) {
    const secs = info && info.statementTimeoutSecs;
    $('timeout-label').textContent = info ? (secs ? `Timeout: ${secs}s` : 'Timeout: none') : '';
    emulatedBanner = info && info.mode === 'emulated' ? info.banner : null;
    $('emulated-banner').textContent = emulatedBanner || '';
    $('emulated-banner').hidden = !emulatedBanner;
  }

  function setSession(data) {
    csrfToken = data ? data.csrfToken : null;
    $('whoami').textContent = data ? data.username : '';
    $('logout-btn').hidden = !data;
    isAdmin = !!(data && data.isAdmin);
    $('admin-nav').hidden = !isAdmin;
  }

  const SSO_ERRORS = {
    state: 'The sign-in expired or was started in a different browser. Please try again.',
    denied: 'Sign-in was cancelled or refused by your identity provider.',
    idp: 'The identity provider could not be reached. Try again later or contact an administrator.',
    token: "Your identity provider's response could not be verified.",
    domain: 'Your email address is not allowed to use this server.',
    group: 'Your account is not in a group that may use this server.',
    account: 'Your account could not be set up. Contact an administrator.',
  };

  async function showLogin(message) {
    setSession(null);
    setConnectionMode(null);
    $('breadcrumb').textContent = 'Sign in';
    const form = el('form', { id: 'login-form', class: 'login' });
    const err = el('div', { id: 'login-error', class: 'error-text', role: 'alert' }, message || '');
    const field = (id, label, attrs) => {
      const wrap = el('div', { class: 'field' });
      wrap.append(el('label', { for: id }, label), el('input', Object.assign({ id, required: '' }, attrs)));
      return wrap;
    };
    form.append(el('h1', {}, 'Sign in to Rust-SQL'), err,
      field('login-user', 'Username', { autocomplete: 'username' }),
      field('login-pass', 'Password', { type: 'password', autocomplete: 'current-password' }),
      el('button', { class: 'primary', type: 'submit' }, 'Sign in'));
    form.onsubmit = async (ev) => {
      ev.preventDefault();
      const json = await post('/api/login', { username: $('login-user').value, password: $('login-pass').value });
      if (!json.ok) { err.textContent = json.error; return; }
      setSession(json.data);
      loadServers();
    };
    // Single sign-on and password policy come from the server; ask before showing the form.
    let cfg = { sso: { enabled: false }, passwordLogin: 'enabled' };
    try { cfg = await (await fetch('/api/auth-config')).json(); } catch (_) { /* keep the password form */ }
    const code = new URLSearchParams(location.search).get('sso_error');
    if (code) {
      err.textContent = SSO_ERRORS[code] || 'Single sign-on failed.';
      history.replaceState(null, '', location.pathname);
    }
    const parts = [form];
    if (cfg.passwordLogin === 'disabled') form.replaceChildren(el('h1', {}, 'Sign in to Rust-SQL'), err);
    else if (cfg.passwordLogin === 'admins') form.insertBefore(el('small', { class: 'hint' }, 'Password sign-in is for administrators only.'), err);
    if (cfg.sso.enabled) {
      const sso = el('a', { href: cfg.sso.loginUrl, class: 'button primary', 'data-testid': 'sso-button' }, cfg.sso.label);
      form.insertBefore(sso, cfg.passwordLogin === 'disabled' ? null : form.querySelector('.field'));
      if (cfg.passwordLogin !== 'disabled') form.insertBefore(el('small', { class: 'hint' }, 'or sign in with a password'), form.querySelector('.field'));
    }
    $('main-area').replaceChildren(...parts);
    const first = $('login-user') || document.querySelector('[data-testid=sso-button]');
    if (first) first.focus();
  }

  async function loadServers() {
    $('breadcrumb').textContent = isAdmin ? '' : 'Connections';
    markNav('nav-connections');
    setConnectionMode(null);
    let servers;
    try { servers = await ipc('SERVERS_GET_ALL'); } catch (e) { toast(e.message, 'error'); return; }
    const page = el('div', { class: 'page' });
    const list = el('div', { id: 'server-list', class: 'server-list' });
    const discoverBox = el('div', { id: 'discover-box', class: 'discover-box', hidden: '' });
    const head = el('div', { class: 'toolbar' });
    head.append(el('h1', {}, 'Connections'), el('span', { class: 'spacer' }));
    if (isAdmin) {
      const discover = el('button', { type: 'button', 'data-testid': 'discover-connections' }, 'Discover local');
      discover.onclick = async () => {
        discover.disabled = true; discover.textContent = 'Scanning…';
        try {
          const res = await ipc('SERVERS_DISCOVER');
          const found = res.discovered || [];
          if (!found.length) {
            discoverBox.hidden = true;
            discoverBox.replaceChildren();
            toast('No new running local databases found', '');
          } else {
            renderDiscovered(discoverBox, found);
          }
        } catch (e) { toast(e.message, 'error'); }
        discover.disabled = false; discover.textContent = 'Discover local';
      };
      const add = el('button', { type: 'button', class: 'primary', 'data-testid': 'add-connection' }, 'Add connection');
      add.onclick = () => window.rustSqlAdmin.openServerForm(null, loadServers);
      head.append(discover, add);
    }
    page.append(head, discoverBox, list);
    $('main-area').replaceChildren(page);
    if (!servers.length) list.appendChild(el('div', { class: 'empty' }, 'No saved connections have been shared with you.'));
    for (const srv of servers) {
      const meta = srv.host ? `${srv.host}:${srv.port || ''}` : (srv.socketPath || srv.database || '');
      const card = el('div', { class: 'server-card' });
      const btn = el('button', { class: 'primary', type: 'button', 'data-testid': 'connect-button' }, 'Connect');
      const info = el('div', { class: 'meta' });
      info.append(el('div', { class: 'name', 'data-testid': 'server-name' }, srv.name),
        el('div', { class: 'addr', 'data-testid': 'server-meta' }, meta));
      card.append(el('span', { class: 'engine-badge' }, srv.client || 'db'), info);
      if (isAdmin) {
        const edit = el('button', { type: 'button', 'aria-label': `Edit ${srv.name}`, 'data-testid': 'edit-connection' }, 'Edit');
        edit.onclick = () => window.rustSqlAdmin.openServerForm(srv, loadServers);
        card.appendChild(edit);
      }
      card.appendChild(btn);
      btn.onclick = async () => {
        btn.disabled = true; btn.textContent = 'Connecting…';
        try { await connectServer(srv); } catch (e) { toast(e.message, 'error'); }
        btn.disabled = false; btn.textContent = 'Connect';
      };
      list.appendChild(card);
    }
  }

  function renderDiscovered(box, found) {
    const header = el('div', { class: 'toolbar' });
    header.append(
      el('strong', {}, `${found.length} running local database${found.length === 1 ? '' : 's'} detected`),
      el('span', { class: 'spacer' }),
    );
    if (found.length > 1) {
      const allBtn = el('button', { type: 'button', class: 'primary', 'data-testid': 'preload-all' }, 'Preload all');
      allBtn.onclick = async () => {
        allBtn.disabled = true;
        try {
          const r = await ipc('SERVERS_PRELOAD', found);
          toast(`Preloaded ${(r.added || []).length} connection(s)`, 'ok');
          loadServers();
        } catch (e) { toast(e.message, 'error'); allBtn.disabled = false; }
      };
      header.appendChild(allBtn);
    }
    const dismiss = el('button', { type: 'button', class: 'ghost' }, 'Dismiss');
    dismiss.onclick = () => { box.hidden = true; box.replaceChildren(); };
    header.appendChild(dismiss);
    const items = el('div', { class: 'discover-items' });
    for (const item of found) {
      const row = el('div', { class: 'discover-item' });
      const label = `${item.name} (${item.host}:${item.port}${item.version ? ', ' + item.version : ''})`;
      const addBtn = el('button', { type: 'button', 'data-testid': 'preload-one' }, 'Add');
      addBtn.onclick = async () => {
        addBtn.disabled = true;
        try {
          await ipc('SERVERS_PRELOAD', [item]);
          toast(`Added ${item.name}`, 'ok');
          loadServers();
        } catch (e) { toast(e.message, 'error'); addBtn.disabled = false; }
      };
      row.append(el('span', { class: 'engine-badge' }, item.client), el('span', { class: 'meta' }, label), addBtn);
      items.appendChild(row);
    }
    box.replaceChildren(header, items);
    box.hidden = false;
  }

  // An unknown or 180-day-old SSH bastion key must be approved by the user before connecting.
  async function connectWithHostKeyCheck(srv, db) {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        return await ipc('DB_CONNECT', srv.id, db);
      } catch (err) {
        const ch = err.hostKeyChallenge;
        if (!ch || attempt > 0) throw err;
        const ok = await confirmDialog('Verify SSH host key', `${err.message}\n\nFingerprint: ${ch.fingerprintSha256}`, 'Trust and connect');
        if (!ok) throw err;
        await ipc('SSH_HOST_KEY_APPROVE', ch);
      }
    }
  }

  function renderTree(box, tables, db, filterText, showSystem) {
    const needle = filterText.toLowerCase();
    const groups = new Map();
    for (const t of tables) {
      const schema = t.schema || '';
      if (!showSystem && SYSTEM_SCHEMAS.has(schema.toLowerCase())) continue;
      if (needle && !t.name.toLowerCase().includes(needle)) continue;
      if (!groups.has(schema)) groups.set(schema, []);
      groups.get(schema).push(t);
    }
    box.replaceChildren();
    if (!groups.size) box.appendChild(el('li', { class: 'empty' }, 'No matching tables'));
    for (const [schema, items] of groups) {
      if (schema) box.appendChild(el('li', { class: 'group' }, `${schema} (${items.length})`));
      for (const t of items) {
        const li = el('li', { 'data-testid': 'db-item-Table' });
        const b = el('button', { type: 'button', title: t.schema ? `${t.schema}.${t.name}` : t.name }, t.name);
        b.onclick = async () => {
          try {
            const sql = await ipc('DB_GET_QUERY_SELECT_TOP', db, t.name);
            $('editor-box').value = sql;
            await runQuery(db, sql);
          } catch (e) { showQueryError(e.message); }
        };
        li.appendChild(b);
        box.appendChild(li);
      }
    }
  }

  async function connectServer(srv) {
    const db = srv.database || ':memory:';
    setConnectionMode(null);
    setConnectionMode(await connectWithHostKeyCheck(srv, db));
    const tables = await ipc('DB_LIST_TABLES', db);
    $('breadcrumb').textContent = `${srv.name} › ${db}`;
    markNav('');
    status(`Connected to ${srv.name}`);
    const tpl = document.createElement('div');
    tpl.className = 'workspace react-tabs__tab-panel react-tabs__tab-panel--selected';
    tpl.id = 'workspace';
    const side = el('aside', { class: 'sidebar', id: 'sidebar', 'aria-label': 'Objects' });
    const head = el('h2', { 'data-testid': 'db-header' }, db);
    const search = el('input', { type: 'search', placeholder: 'Filter tables…', 'aria-label': 'Filter tables' });
    const sysLine = el('label', { class: 'checkline' });
    const sys = el('input', { type: 'checkbox' });
    sysLine.append(sys, ' Show system schemas');
    const tree = el('ul', { class: 'tree', id: 'table-items' });
    side.append(head, search, sysLine, tree);
    const pane = el('section', { class: 'editor-pane', 'aria-label': 'Query' });
    const editorBox = el('div', { id: 'querybox1' });
    editorBox.appendChild(el('textarea', { id: 'editor-box', class: 'query-editor', 'data-testid': 'query-editor', spellcheck: 'false', 'aria-label': 'SQL query', placeholder: 'Write SQL here. Ctrl+Enter runs it.' }));
    const actions = el('div', { class: 'actions' });
    actions.append(
      el('input', { id: 'params-input', 'data-testid': 'query-params', 'aria-label': 'Query parameters as JSON', placeholder: 'Parameters as JSON, for example {"id": 5, "name": "x"}' }),
      el('button', { class: 'primary', id: 'exec-btn', type: 'button' }, 'Execute'));
    pane.append(editorBox, actions, el('div', { id: 'query-result' }));
    tpl.append(side, pane);
    $('main-area').replaceChildren(tpl);
    const redraw = () => renderTree(tree, tables, db, search.value, sys.checked);
    search.oninput = redraw; sys.onchange = redraw; redraw();

    const run = () => {
      const raw = $('params-input').value.trim();
      let params = null;
      try { params = raw ? JSON.parse(raw) : null; } catch (e) { showQueryError('Parameters must be a JSON object: ' + e.message); return; }
      runQuery(db, $('editor-box').value, params).catch((e) => showQueryError(e.message));
    };
    $('exec-btn').onclick = run;
    $('editor-box').addEventListener('keydown', (ev) => { if (ev.ctrlKey && ev.key === 'Enter') { ev.preventDefault(); run(); } });
    window.rustSqlEditor.attach(db, tables);
    showPolicyChip();
  }

  /* Tells the user which governance rules apply to this connection. */
  async function showPolicyChip() {
    try {
      const cur = await ipc('POLICY_CURRENT');
      if (!cur.policy) return;
      const chip = el('span', { class: 'pill ok policy-chip', 'data-testid': 'policy-chip', title: 'Set by an administrator and enforced on the server' }, 'Policy: ' + cur.summary);
      $('exec-btn').after(chip);
    } catch (_) { /* the chip is informational only */ }
  }

  function showQueryError(message) {
    status('Query failed');
    const box = el('div', { class: 'result-error', role: 'alert' }, message);
    $('query-result').replaceChildren(box);
  }

  async function runQuery(db, sql, params) {
    status('Running…');
    const started = performance.now();
    const data = await ipc('DB_EXECUTE_PAGED', db, sql, params || null, null);
    const ms = Math.round(performance.now() - started);
    status(`Done in ${ms} ms`);
    window.rustSqlResults.render($('query-result'), data, {
      ms, emulatedBanner, toast,
      loadMore: (cursor) => ipc('DB_EXECUTE_PAGED', db, sql, params || null, cursor),
    });
  }

  function markNav(id) {
    for (const b of document.querySelectorAll('#admin-nav button')) b.setAttribute('aria-current', String(b.id === id));
  }

  async function showAuditLog() {
    $('breadcrumb').textContent = '';
    markNav('nav-audit');
    setConnectionMode(null);
    await window.rustSqlAdmin.showAudit($('main-area'));
  }
  async function showUsers() {
    $('breadcrumb').textContent = '';
    markNav('nav-users');
    setConnectionMode(null);
    await window.rustSqlAdmin.showUsers($('main-area'), $('whoami').textContent);
  }
  async function showPolicies() {
    $('breadcrumb').textContent = '';
    markNav('nav-policies');
    setConnectionMode(null);
    await window.rustSqlAdmin.showPolicies($('main-area'));
  }
  $('nav-policies').onclick = showPolicies;
  $('nav-users').onclick = showUsers;
  $('nav-audit').onclick = showAuditLog;
  $('nav-connections').onclick = loadServers;

  /* Header controls. */
  $('logout-btn').onclick = async () => { await post('/api/logout', {}); showLogin('Signed out.'); };
  const themeSelect = $('theme-select'), density = $('density-toggle');
  const save = (k, v) => { try { v ? localStorage.setItem(k, v) : localStorage.removeItem(k); } catch (_) { /* ignore */ } };
  themeSelect.value = document.documentElement.dataset.theme || '';
  density.checked = document.documentElement.dataset.density === 'comfortable';
  themeSelect.onchange = () => {
    const v = themeSelect.value;
    if (v) document.documentElement.dataset.theme = v; else delete document.documentElement.dataset.theme;
    save('rust-sql-theme', v);
  };
  density.onchange = () => {
    const v = density.checked ? 'comfortable' : '';
    if (v) document.documentElement.dataset.density = v; else delete document.documentElement.dataset.density;
    save('rust-sql-density', v);
  };
  fetch('/api/health').then((r) => r.json()).then((h) => { $('version-label').textContent = `Rust-SQL v${h.version}`; }).catch(() => {});
  fetch('/api/session', { credentials: 'same-origin' }).then((r) => r.json()).then((json) => {
    if (json.ok) { setSession(json.data); loadServers(); } else { showLogin(''); }
  });
})();
