import { icon } from './icons.js';

// Inside Tauri we talk to Rust; in a plain browser (design previews) a fake backend is used.
const invoke = window.__TAURI__
  ? window.__TAURI__.core.invoke
  : (await import('./mock.js')).invoke;

const REVEAL_MS = 10_000;
const IDLE_LOCK_MS = 10 * 60_000;

const state = {
  data: null,
  view: { type: 'globals' },
  query: '',
  revealed: new Map(), // key -> timeout id
};

const $ = (sel, root = document) => root.querySelector(sel);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const keyOf = (project, name) => `${project ?? ''}::${name}`;
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;

function hydrateIcons(root = document) {
  root.querySelectorAll('[data-icon]').forEach((el) => {
    if (!el.firstChild) el.innerHTML = icon(el.dataset.icon);
  });
}

// ---------- toasts and dialogs ----------

function toast(message, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind === 'err' ? 'err' : ''}`;
  el.innerHTML = `<span>${esc(message)}</span>`;
  $('#toasts').append(el);
  setTimeout(() => el.remove(), kind === 'err' ? 6000 : 3200);
}

async function call(cmd, args, { quiet = false } = {}) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    if (!quiet) toast(String(e), 'err');
    throw e;
  }
}

function confirmDialog({ title, body, confirm = 'Confirm', danger = false }) {
  return new Promise((resolve) => {
    const dlg = $('#dialog');
    dlg.innerHTML = `
      <div class="dialog-box">
        <h2>${esc(title)}</h2>
        <p>${esc(body)}</p>
        <div class="btns">
          <button class="btn btn-ghost" data-a="no" type="button">Cancel</button>
          <button class="btn ${danger ? 'btn-danger' : 'btn-primary'}" data-a="yes" type="button">${esc(confirm)}</button>
        </div>
      </div>`;
    dlg.hidden = false;
    const done = (v) => { dlg.hidden = true; dlg.innerHTML = ''; document.removeEventListener('keydown', onKey, true); resolve(v); };
    const onKey = (e) => { if (e.key === 'Escape') { e.stopPropagation(); done(false); } };
    document.addEventListener('keydown', onKey, true);
    dlg.onclick = (e) => {
      const a = e.target.closest('[data-a]')?.dataset.a;
      if (a) done(a === 'yes');
      else if (e.target === dlg) done(false);
    };
    $('[data-a="yes"]', dlg).focus();
  });
}

// ---------- lock / unlock ----------

async function unlock() {
  const btn = $('#unlock-btn');
  const status = $('#lock-status');
  btn.disabled = true;
  status.className = 'lock-status';
  status.textContent = 'Waiting for Windows Hello…';
  try {
    const outcome = await invoke('unlock');
    if (outcome === 'verified' || outcome === 'unavailable') {
      await refresh();
      $('#lock').hidden = true;
      $('#app').hidden = false;
      status.textContent = '';
      if (outcome === 'unavailable') toast('Windows Hello is not set up. The vault is still protected by your Windows account.');
      $('#search').focus();
    } else {
      status.textContent = outcome === 'canceled' ? 'Canceled. Try again when ready.' : 'Verification failed.';
      status.className = 'lock-status err';
    }
  } catch (e) {
    status.textContent = String(e);
    status.className = 'lock-status err';
  } finally {
    btn.disabled = false;
  }
}

async function lock() {
  await invoke('lock');
  state.data = null;
  state.revealed.forEach(clearTimeout);
  state.revealed.clear();
  closeDrawer();
  $('#main').innerHTML = '';
  $('#app').hidden = true;
  $('#lock').hidden = false;
  $('#lock-status').textContent = '';
  $('#unlock-btn').focus();
}

let idleTimer;
function resetIdle() {
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => { if (state.data) lock(); }, IDLE_LOCK_MS);
}

// ---------- data ----------

// key -> updated for every row, used to spot what an outside change added or edited.
const stamps = (d) => new Map([
  ...d.globals.map((g) => [keyOf(null, g.name), g.updated]),
  ...d.projects.flatMap((p) => p.vars.map((v) => [keyOf(p.name, v.name), v.updated])),
]);

// live: called when the vault file changed on disk (CLI, Claude, or our own save).
async function refresh({ live = false } = {}) {
  const next = await call('get_state', undefined, { quiet: live });
  if (live && (!state.data || JSON.stringify(next) === JSON.stringify(state.data))) return;
  const before = live ? stamps(state.data) : null;
  const oldProjects = live ? new Set(state.data.projects.map((p) => p.name)) : null;
  if (live) {
    state.revealed.forEach(clearTimeout);
    state.revealed.clear();
  }
  state.data = next;
  if (state.view.type === 'project' && !findProject(state.view.name)) state.view = { type: 'globals' };
  renderSidebar();
  renderMain();
  if (!live) return;
  const touched = new Set(next.projects.filter((p) => !oldProjects.has(p.name)).map((p) => p.name));
  for (const [k, updated] of stamps(next)) {
    if (before.get(k) === updated) continue;
    flash(document.querySelector(`.row[data-key="${CSS.escape(k)}"]`));
    const project = k.slice(0, k.indexOf('::'));
    if (project) touched.add(project);
  }
  // Also light up projects not on screen, so a change made elsewhere is noticed.
  touched.forEach((name) => flash(document.querySelector(`.nav-item[data-name="${CSS.escape(name)}"]`)));
}

function flash(el) {
  if (!el) return;
  el.classList.add('flash');
  setTimeout(() => el.classList.remove('flash'), 2400);
}

const findProject = (name) => state.data.projects.find((p) => p.name.toLowerCase() === name.toLowerCase());

// ---------- sidebar ----------

function renderSidebar() {
  const { globals, projects } = state.data;
  $('#count-globals').textContent = globals.length || '';
  const list = $('#project-list');
  list.innerHTML = projects.length
    ? projects.map((p) => `
        <button class="nav-item" data-view="project" data-name="${esc(p.name)}" type="button" title="${esc(p.paths.join('\n'))}">
          <span class="nav-label">${esc(p.name)}</span>
          ${p.vars.some(isPending) ? '<span class="waiting" role="img" aria-label="Waiting for a value" title="Waiting for a value"></span>' : ''}
          <span class="count">${p.vars.length || ''}</span>
        </button>`).join('')
    : '<p class="empty-note">No projects yet.</p>';
  markActive();
}

function markActive() {
  document.querySelectorAll('.nav .nav-item').forEach((el) => {
    const v = state.view;
    const on = !state.query && (
      (v.type === 'globals' && el.dataset.view === 'globals') ||
      (v.type === 'project' && el.dataset.view === 'project' && el.dataset.name === v.name));
    el.classList.toggle('active', on);
  });
}

// ---------- rows ----------

// A masked value is drawn as a key. The cuts come from the variable NAME, never from the value, so the
// drawing says nothing about the secret. Only its length shows: one cut per two characters.
const CUT = 6;
const BOW = 'M7 0a7 7 0 1 0 0 14a7 7 0 0 0 0-14Zm-1.5 4.6a2.4 2.4 0 1 1 0 4.8a2.4 2.4 0 0 1 0-4.8Z';
function keyShape(name, length) {
  const n = Math.max(2, Math.min(Math.ceil(length / 2), 26));
  let h = 2166136261;
  let depth = 0;
  let d = 'M12 3H18';
  for (let i = 0; i < n; i++) {
    h = Math.imul(h ^ name.charCodeAt(i % name.length) ^ i, 16777619) >>> 0;
    // Never the same depth twice in a row: a flat stretch would read as a bar, not a key.
    depth = (depth + 1 + ((h >>> 13) % 3)) % 4;
    const x = 18 + i * CUT;
    d += `L${x + 2} ${3 + depth * 1.6}H${x + 4}L${x + CUT} 3`;
  }
  const w = 18 + n * CUT + 5;
  return `<svg class="key" role="img" aria-label="hidden value, ${length} characters" width="${w}" height="14" viewBox="0 0 ${w} 14"><title>${length} characters</title><path fill-rule="evenodd" d="${BOW}"/><path d="${d}L${w} 7L${w - 4} 11H12Z"/></svg>`;
}

const rel = new Intl.RelativeTimeFormat('en', { numeric: 'auto', style: 'narrow' });
// shortcut: the text is computed at render time only, so it ages until the next re-render.
function ago(ts) {
  const s = ts - Date.now() / 1000;
  for (const [unit, n] of [['year', 31536000], ['month', 2592000], ['day', 86400], ['hour', 3600], ['minute', 60]]) {
    if (Math.abs(s) >= n) return rel.format(Math.round(s / n), unit);
  }
  return 'just now';
}

const isPending = (x) => x.length === 0 && !x.broken;
// Rows waiting for a value go first; sort is stable, so the rest keeps its order.
const pendingFirst = (list) => [...list].sort((a, b) => isPending(b) - isPending(a));

function row({ project, name, length, note, tags, refGlobal, broken, usedBy, updated }) {
  const k = keyOf(project, name);
  // Declared without a value (by Claude or `wallenv need`): waiting for the user.
  const pending = length === 0 && !broken;
  const about = [
    refGlobal ? `<span class="ref ${broken ? 'broken' : ''}">${broken ? 'Missing global' : 'Uses'} <b>${esc(refGlobal)}</b></span>` : '',
    note ? `<span class="note">${esc(note)}</span>` : '',
    tags?.length ? `<span class="tags">${esc(tags.join(', '))}</span>` : '',
  ].filter(Boolean).join('');
  const full = [note, tags?.length && `Tags: ${tags.join(', ')}`, usedBy?.length && `Used by ${usedBy.join(', ')}`].filter(Boolean).join('\n');
  return `
    <div class="row" data-key="${esc(k)}" data-project="${esc(project ?? '')}" data-name="${esc(name)}">
      <div class="name" title="${esc(name)}">${esc(name)}</div>
      <div class="c-value">${pending
        ? '<button class="needs" data-act="edit" type="button">Add value</button>'
        : keyShape(name, length)}</div>
      <div class="c-note" title="${esc(full)}">${about}</div>
      <div class="c-end">
        ${updated ? `<span class="when" title="${esc(new Date(updated * 1000).toLocaleString())}">${esc(ago(updated))}</span>` : ''}
        <div class="c-actions">${pending ? '' : `
          <button class="icon-btn" data-act="reveal" title="Reveal for 10 s" aria-label="Reveal ${esc(name)}" type="button">${icon('eye')}</button>
          <button class="icon-btn" data-act="copy" title="Copy (clipboard clears in 30 s)" aria-label="Copy ${esc(name)}" type="button">${icon('copy')}</button>`}
          <button class="icon-btn" data-act="edit" title="Edit" aria-label="Edit ${esc(name)}" type="button">${icon('pencil')}</button>
        </div>
      </div>
    </div>`;
}

const globalRow = (g) => row({ project: null, name: g.name, length: g.length, note: g.note, tags: g.tags, usedBy: g.used_by, updated: g.updated });
const varRow = (p, v) => row({ project: p.name, name: v.name, length: v.length, note: v.note, refGlobal: v.global, broken: v.broken, updated: v.updated });

// ---------- views ----------

const pendingNotice = (n) => n
  ? `<p class="pending-note">${n === 1 ? '1 variable needs' : `${n} variables need`} a value. Programs run without ${n === 1 ? 'it' : 'them'} until you add ${n === 1 ? 'it' : 'them'}.</p>`
  : '';

function renderMain() {
  const main = $('#main');
  if (state.query) main.innerHTML = searchView();
  else if (state.view.type === 'project') main.innerHTML = projectView(findProject(state.view.name));
  else main.innerHTML = globalsView();
  hydrateIcons(main);
  markActive();
}

function globalsView() {
  const { globals } = state.data;
  const head = `
    <div class="view-head">
      <h1 class="view-title">Globals</h1>
      <div class="view-actions">${globals.length ? `
        <button class="btn btn-ghost" data-act="import" type="button">Import .env</button>
        <button class="btn btn-primary" data-act="new-var" type="button">Add variable</button>` : ''}
      </div>
    </div>
    <p class="view-sub">Available in every folder and project.</p>
    ${pendingNotice(globals.filter((g) => g.length === 0).length)}`;
  if (!globals.length) {
    return `<div class="view">${head}
      <div class="empty">
        <h3>No globals yet</h3>
        <p>Add the keys you reuse everywhere, like <code>MAPS_API_KEY</code>, or bring in an existing .env file.</p>
        <div class="btns">
          <button class="btn btn-primary" data-act="new-var" type="button">Add variable</button>
          <button class="btn btn-ghost" data-act="import" type="button">Import .env</button>
        </div>
      </div></div>`;
  }
  return `<div class="view">${head}<div class="ledger">${pendingFirst(globals).map(globalRow).join('')}</div></div>`;
}

function projectView(p) {
  const empty = !p.vars.length;
  const head = `
    <div class="view-head">
      <h1 class="view-title" title="${esc(p.name)}">${esc(p.name)}</h1>
      <button class="icon-btn" data-act="edit-project" title="Rename or delete project" aria-label="Edit project" type="button">${icon('pencil')}</button>
      <div class="view-actions">
        ${empty ? '' : `<button class="btn btn-ghost" data-act="import" type="button">Import .env</button>
        <button class="btn btn-ghost" data-act="envfile" type="button" title="Write a real .env file (only for tools that need one)">Generate .env</button>
        <button class="btn btn-primary" data-act="new-var" type="button">Add variable</button>`}
      </div>
    </div>
    ${p.note ? `<p class="view-sub">${esc(p.note)}</p>` : ''}
    ${pendingNotice(p.vars.filter((v) => v.length === 0 && !v.broken).length)}
    <div class="paths">
      ${p.paths.map((path) => `<span class="path" title="${esc(path)}"><span>${esc(path)}</span><button class="icon-btn" data-act="unlink" data-path="${esc(path)}" aria-label="Unlink folder" title="Unlink" type="button">${icon('x', 13)}</button></span>`).join('')}
      <button class="path path-add" data-act="link" type="button">Link folder</button>
    </div>`;
  if (!p.vars.length) {
    return `<div class="view">${head}
      <div class="empty">
        <h3>No project variables yet</h3>
        <p>All ${state.data.globals.length} globals are already injected here. Add variables only this project uses, or reuse a global under another name.</p>
        <div class="btns">
          <button class="btn btn-primary" data-act="new-var" type="button">Add variable</button>
          <button class="btn btn-ghost" data-act="import" type="button">Import .env</button>
        </div>
      </div></div>`;
  }
  return `<div class="view">${head}<div class="ledger">${pendingFirst(p.vars).map((v) => varRow(p, v)).join('')}</div></div>`;
}

function searchView() {
  const q = state.query.toLowerCase();
  const hit = (...fields) => fields.flat().some((f) => f && String(f).toLowerCase().includes(q));
  const globals = state.data.globals.filter((g) => hit(g.name, g.note, g.tags));
  const groups = state.data.projects
    .map((p) => ({ p, vars: hit(p.name) ? p.vars : p.vars.filter((v) => hit(v.name, v.note, v.global)), match: hit(p.name) }))
    .filter((g) => g.vars.length || g.match);
  const parts = [];
  if (globals.length) {
    parts.push(`<section class="ledger-group"><h2>Globals <small>${globals.length}</small></h2><div class="ledger">${globals.map(globalRow).join('')}</div></section>`);
  }
  for (const { p, vars } of groups) {
    parts.push(`<section class="ledger-group"><h2><button class="goto" data-act="goto" data-name="${esc(p.name)}" type="button" title="Open project">${esc(p.name)}</button><small>${vars.length}</small></h2>
      <div class="ledger">${vars.map((v) => varRow(p, v)).join('')}</div></section>`);
  }
  return `<div class="view">
    <div class="view-head"><h1 class="view-title"><span class="q">Results for</span> ${esc(state.query)}</h1></div>
    ${parts.length ? parts.join('') : `<div class="empty"><h3>No matches</h3><p>No variable, note, tag or project matches “${esc(state.query)}”.</p></div>`}
  </div>`;
}

// ---------- reveal / copy ----------

const CHARSET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789+/=_-';

function scramble(el, value) {
  if (reduceMotion) { el.textContent = value; return; }
  const start = performance.now();
  const dur = 350;
  const shown = value.slice(0, 64);
  const frame = (t) => {
    const p = Math.min((t - start) / dur, 1);
    const fixed = Math.floor(p * shown.length);
    let out = shown.slice(0, fixed);
    for (let j = fixed; j < shown.length; j++) out += CHARSET[(Math.random() * CHARSET.length) | 0];
    el.textContent = p < 1 ? out : value;
    if (p < 1 && el.isConnected) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

async function reveal(rowEl) {
  const k = rowEl.dataset.key;
  const cell = $('.c-value', rowEl);
  const btn = $('[data-act="reveal"]', rowEl);
  if (state.revealed.has(k)) return hide(rowEl);
  const project = rowEl.dataset.project || null;
  const value = await call('reveal', { project, name: rowEl.dataset.name });
  cell.innerHTML = '<span class="plain"></span>';
  const plain = $('.plain', cell);
  plain.title = value;
  scramble(plain, value);
  btn.innerHTML = icon('eyeOff');
  rowEl.classList.add('open');
  state.revealed.set(k, setTimeout(() => hide(rowEl), REVEAL_MS));
}

function hide(rowEl) {
  const k = rowEl.dataset.key;
  clearTimeout(state.revealed.get(k));
  state.revealed.delete(k);
  const live = document.querySelector(`.row[data-key="${CSS.escape(k)}"]`);
  if (!live) return;
  const plain = $('.plain', live);
  if (plain) $('.c-value', live).innerHTML = keyShape(live.dataset.name, plain.title.length);
  const btn = $('[data-act="reveal"]', live);
  btn.innerHTML = icon('eye');
  live.classList.remove('open');
}

async function copy(rowEl) {
  const secs = await call('copy_value', { project: rowEl.dataset.project || null, name: rowEl.dataset.name });
  toast(`${rowEl.dataset.name} copied. Clipboard clears in ${secs} s.`);
}

// ---------- drawer ----------

function openDrawer(html, onSubmit) {
  const drawer = $('#drawer');
  drawer.innerHTML = html;
  hydrateIcons(drawer);
  drawer.hidden = false;
  $('#scrim').hidden = false;
  const form = $('form', drawer);
  if (form && onSubmit) {
    // Enter makes a new line in notes, so Ctrl+Enter submits from any field.
    form.addEventListener('keydown', (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); form.requestSubmit(); }
    });
    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submit = $('[type="submit"]', form);
      submit.disabled = true;
      $('.form-error', drawer)?.remove();
      try {
        await onSubmit(form);
      } catch (err) {
        // Form problems stay next to the form instead of a toast that disappears.
        const box = document.createElement('p');
        box.className = 'form-error';
        box.setAttribute('role', 'alert');
        box.innerHTML = `${icon('warning')}<span>${esc(err)}</span>`;
        $('.drawer-body', drawer).prepend(box);
      } finally {
        submit.disabled = false;
      }
    });
  }
  ($('[autofocus]', drawer) || $('input, textarea, button', drawer))?.focus();
}

function closeDrawer() {
  $('#drawer').hidden = true;
  $('#drawer').innerHTML = '';
  $('#scrim').hidden = true;
}

const drawerShell = (title, body, foot) => `
  <form autocomplete="off">
    <div class="drawer-head"><h2>${esc(title)}</h2><button class="icon-btn" data-act="close" type="button" aria-label="Close">${icon('x')}</button></div>
    <div class="drawer-body">${body}</div>
    <div class="drawer-foot">${foot}</div>
  </form>`;

const normalizeName = (s) => s.toUpperCase().replace(/[\s-]+/g, '_').replace(/[^A-Z0-9_]/g, '');

function valueField(editing) {
  return `
    <div class="field">
      <label for="f-value">Value</label>
      <div class="value-wrap">
        <textarea id="f-value" name="value" class="textarea mono masked" rows="3" spellcheck="false" ${editing ? 'placeholder="Leave empty to keep the current value"' : 'required'}></textarea>
        <button class="icon-btn" data-act="toggle-mask" type="button" aria-label="Show value" title="Show while typing">${icon('eye')}</button>
      </div>
    </div>`;
}

function editVar({ project = null, name = null } = {}) {
  const editing = name !== null;
  const g = !project && editing ? state.data.globals.find((x) => x.name === name) : null;
  const p = project ? findProject(project) : null;
  const v = p && editing ? p.vars.find((x) => x.name === name) : null;
  const kind = v?.kind ?? 'value';
  const globalsOptions = state.data.globals.map((x) => `<option value="${esc(x.name)}" ${v?.global === x.name ? 'selected' : ''}>${esc(x.name)}</option>`).join('');

  const body = `
    <div class="field">
      <label for="f-name">Name</label>
      <input id="f-name" name="name" class="input mono" value="${esc(name ?? '')}" required autofocus spellcheck="false" placeholder="MAPS_API_KEY">
      <span class="hint">${project ? `Only for ${esc(project)}.` : 'Global: available in every project.'}</span>
    </div>
    ${project ? `
      <div class="field">
        <span class="label">Source</span>
        <div class="seg" role="radiogroup">
          <button type="button" data-kind="value" class="${kind === 'value' ? 'on' : ''}">Own value</button>
          <button type="button" data-kind="ref" class="${kind === 'ref' ? 'on' : ''}" ${state.data.globals.length ? '' : 'disabled'}>Use a global</button>
        </div>
        <input type="hidden" name="kind" value="${kind}">
      </div>
      <div class="field" data-for="ref" ${kind === 'ref' ? '' : 'hidden'}>
        <label for="f-global">Global</label>
        <select id="f-global" name="global" class="select mono">${globalsOptions}</select>
        <span class="hint">Programs read that global's value under the name above.</span>
      </div>
      <div data-for="value" ${kind === 'value' ? '' : 'hidden'}>${valueField(editing && kind === 'value' && v?.length > 0)}</div>
    ` : valueField(editing && g?.length > 0)}
    <div class="field">
      <label for="f-note">Note</label>
      <textarea id="f-note" name="note" class="textarea note-input" rows="1" placeholder="What it is, where it came from">${esc((g ?? v)?.note ?? '')}</textarea>
    </div>
    ${project ? '' : `
      <div class="field">
        <label for="f-tags">Tags</label>
        <input id="f-tags" name="tags" class="input" value="${esc(g?.tags?.join(', ') ?? '')}" placeholder="ai, supabase, personal">
      </div>`}`;
  const foot = `
    ${editing ? '<button class="btn btn-danger" data-act="delete" type="button">Delete</button>' : ''}
    <span class="spacer"></span>
    <button class="btn btn-ghost" data-act="close" type="button">Cancel</button>
    <button class="btn btn-primary" type="submit">${editing ? 'Save' : 'Add'}</button>`;

  const isPending = editing && (g ?? v)?.length === 0 && !v?.broken;
  const title = isPending ? 'Add the value' : editing ? 'Edit variable' : project ? 'New variable' : 'New global';
  openDrawer(drawerShell(title, body, foot), async (form) => {
    const f = new FormData(form);
    const value = f.get('value') || null;
    if (project) {
      await call('save_var', { input: {
        project, original: name, name: f.get('name'), kind: f.get('kind'),
        value, global: f.get('global') || null, note: f.get('note') || '',
      } }, { quiet: true });
    } else {
      await call('save_global', { input: {
        original: name, name: f.get('name'), value, note: f.get('note') || '',
        tags: String(f.get('tags') || '').split(',').map((t) => t.trim()).filter(Boolean),
      } }, { quiet: true });
    }
    closeDrawer();
    toast(`${f.get('name')} saved.`);
    await refresh();
  });

  const drawer = $('#drawer');
  if (isPending) $('#f-value', drawer)?.focus();
  $('#f-name', drawer).addEventListener('input', (e) => {
    const pos = e.target.selectionStart;
    e.target.value = normalizeName(e.target.value);
    e.target.setSelectionRange(pos, pos);
  });
  drawer.querySelectorAll('.seg button').forEach((b) => b.addEventListener('click', () => {
    drawer.querySelectorAll('.seg button').forEach((x) => x.classList.toggle('on', x === b));
    $('[name="kind"]', drawer).value = b.dataset.kind;
    drawer.querySelectorAll('[data-for]').forEach((x) => { x.hidden = x.dataset.for !== b.dataset.kind; });
    const val = $('#f-value', drawer);
    if (val) val.required = b.dataset.kind === 'value' && !(editing && kind === 'value');
  }));
  $('[data-act="delete"]', drawer)?.addEventListener('click', async () => {
    const ok = await confirmDialog({
      title: `Delete ${name}?`,
      body: project ? `It will no longer be injected in ${project}.` : 'It disappears from every project that uses it. This cannot be undone.',
      confirm: 'Delete', danger: true,
    });
    if (!ok) return;
    if (project) await call('delete_var', { project, name });
    else await call('delete_global', { name });
    closeDrawer();
    toast(`${name} deleted.`);
    await refresh();
  });
}

function editProject(name = null) {
  const p = name ? findProject(name) : null;
  const body = `
    ${p ? '' : `
      <div class="field">
        <label for="f-ppath">Folder</label>
        <div class="with-btn">
          <input id="f-ppath" name="path" class="input mono" placeholder="C:\\Users\\you\\projects\\my-app" spellcheck="false" autofocus>
          <button class="btn" data-act="pick-folder" type="button">Browse…</button>
        </div>
        <span class="hint">Optional. Paste a path or browse; <code>wallenv run</code> inside it picks this project.</span>
      </div>`}
    <div class="field">
      <label for="f-pname">Name</label>
      <input id="f-pname" name="name" class="input" value="${esc(p?.name ?? '')}" ${p ? 'required autofocus' : ''} placeholder="${p ? 'my-app' : 'Defaults to the folder name'}">
    </div>
    <div class="field">
      <label for="f-pnote">Note</label>
      <textarea id="f-pnote" name="note" class="textarea note-input" rows="1" placeholder="Optional">${esc(p?.note ?? '')}</textarea>
    </div>`;
  const foot = `
    ${p ? '<button class="btn btn-danger" data-act="delete" type="button">Delete project</button>' : ''}
    <span class="spacer"></span>
    <button class="btn btn-ghost" data-act="close" type="button">Cancel</button>
    <button class="btn btn-primary" type="submit">${p ? 'Save' : 'Create'}</button>`;
  openDrawer(drawerShell(p ? 'Edit project' : 'New project', body, foot), async (form) => {
    const f = new FormData(form);
    const newName = await call('save_project', {
      original: name, name: String(f.get('name') || '').trim(), note: f.get('note') || '', path: f.get('path') || null,
    }, { quiet: true });
    closeDrawer();
    if (!name) toast(f.get('path') ? `Created ${newName} and linked its folder.` : `Created ${newName}.`);
    state.view = { type: 'project', name: newName };
    state.query = '';
    $('#search').value = '';
    await refresh();
  });
  const drawer = $('#drawer');
  const pathInput = $('#f-ppath', drawer);
  const nameInput = $('#f-pname', drawer);
  // Suggest the folder name until the user types a name of their own.
  const suggest = () => {
    if (!pathInput || nameInput.dataset.touched) return;
    const parts = pathInput.value.trim().replace(/^"|"$/g, '').split(/[\\/]+/).filter(Boolean);
    const last = parts[parts.length - 1] ?? '';
    nameInput.value = last.endsWith(':') ? '' : last;
  };
  nameInput.addEventListener('input', () => { nameInput.dataset.touched = nameInput.value ? '1' : ''; });
  pathInput?.addEventListener('input', suggest);
  $('[data-act="pick-folder"]', drawer)?.addEventListener('click', async () => {
    const picked = await call('pick_folder');
    if (picked) { pathInput.value = picked; suggest(); }
  });
  $('[data-act="delete"]', drawer)?.addEventListener('click', async () => {
    const ok = await confirmDialog({
      title: `Delete ${name}?`,
      body: `Its ${p.vars.length} variable(s) and folder links are removed. Globals are not touched.`,
      confirm: 'Delete project', danger: true,
    });
    if (!ok) return;
    await call('delete_project', { name });
    closeDrawer();
    state.view = { type: 'globals' };
    toast(`${name} deleted.`);
    await refresh();
  });
}

function importDrawer(project) {
  const body = `
    <p class="hint" style="margin-top:0">Into <strong>${esc(project ?? 'Globals')}</strong>. Paste the contents of a .env file or pick one.</p>
    <div class="field">
      <label for="f-env">.env contents</label>
      <textarea id="f-env" name="text" class="textarea mono masked" rows="9" spellcheck="false" autofocus placeholder="KEY=value"></textarea>
    </div>
    <label class="check"><input type="checkbox" name="overwrite"> Replace variables that already exist</label>`;
  const foot = `
    <button class="btn" data-act="pick-file" type="button">Choose file…</button>
    <span class="spacer"></span>
    <button class="btn btn-ghost" data-act="close" type="button">Cancel</button>
    <button class="btn btn-primary" type="submit">Import</button>`;
  const done = async (r) => {
    closeDrawer();
    toast(`Imported ${r.added}${r.skipped ? `, skipped ${r.skipped} existing` : ''}.`);
    await refresh();
  };
  openDrawer(drawerShell('Import .env', body, foot), async (form) => {
    const f = new FormData(form);
    await done(await call('import_text', { project, text: f.get('text'), overwrite: !!f.get('overwrite') }, { quiet: true }));
  });
  $('[data-act="pick-file"]', $('#drawer')).addEventListener('click', async () => {
    const overwrite = $('[name="overwrite"]', $('#drawer')).checked;
    const r = await call('import_file', { project, overwrite });
    if (r) await done(r);
  });
}

function settingsDrawer() {
  const d = state.data;
  const body = `
    <div class="section">
      <h3>Claude Code</h3>
      <p>Installs a skill so Claude uses <code>wallenv run</code>, a guard that blocks printing secrets, and rules that stop it from reading .env files.</p>
      <div class="status ${d.claude_ready ? 'ok' : ''}">${d.claude_ready ? 'Installed' : 'Not installed'}</div>
      <div class="row-btns"><button class="btn" data-act="setup-claude" type="button" ${d.cli_path ? '' : 'disabled'}>${d.claude_ready ? 'Reinstall' : 'Set up Claude Code'}</button></div>
      ${d.cli_path ? '' : '<p class="hint" style="margin-top:10px">The wallenv command line is not on PATH yet. See the README.</p>'}
      <ul class="report" id="claude-report"></ul>
    </div>
    <div class="section">
      <h3>Backup</h3>
      <p>The vault only opens with your Windows account. A backup opens anywhere with its password: keep one before reinstalling Windows or changing PCs.</p>
      <div class="field"><label for="f-bpw">Password</label><input id="f-bpw" type="password" class="input" minlength="8" placeholder="At least 8 characters"></div>
      <div class="row-btns">
        <button class="btn" data-act="export-backup" type="button">Export backup…</button>
        <button class="btn" data-act="import-backup" type="button">Restore backup…</button>
      </div>
    </div>
    <div class="section">
      <h3>Storage</h3>
      <dl class="kv">
        <dt>Vault</dt><dd>${esc(d.vault_dir)}</dd>
        <dt>CLI</dt><dd>${esc(d.cli_path ?? 'not found')}</dd>
      </dl>
    </div>
    <div class="section">
      <h3>Keyboard</h3>
      <dl class="kv">
        <dt>Ctrl K</dt><dd>Search</dd>
        <dt>Ctrl N</dt><dd>New variable</dd>
        <dt>Ctrl Enter</dt><dd>Save the open form</dd>
        <dt>Ctrl L</dt><dd>Lock</dd>
        <dt>Esc</dt><dd>Close / clear search</dd>
      </dl>
    </div>`;
  openDrawer(drawerShell('Settings', body, '<span class="spacer"></span><button class="btn btn-ghost" data-act="close" type="button">Close</button>'));
  const drawer = $('#drawer');
  const pw = () => $('#f-bpw', drawer).value;
  $('[data-act="setup-claude"]', drawer).addEventListener('click', async () => {
    const report = await call('setup_claude');
    $('#claude-report', drawer).innerHTML = report.map((l) => `<li>${esc(l)}</li>`).join('');
    state.data = await call('get_state');
    $('.status', drawer).className = 'status ok';
    $('.status', drawer).textContent = 'Installed';
  });
  $('[data-act="export-backup"]', drawer).addEventListener('click', async () => {
    if (pw().length < 8) return toast('Use a password of at least 8 characters.', 'err');
    const path = await call('export_backup', { password: pw() });
    if (path) toast(`Backup saved to ${path}`);
  });
  $('[data-act="import-backup"]', drawer).addEventListener('click', async () => {
    if (!pw()) return toast('Type the backup password first.', 'err');
    const ok = await confirmDialog({
      title: 'Replace the vault?',
      body: 'Everything currently in wallenv is replaced by the backup contents.',
      confirm: 'Choose backup…', danger: true,
    });
    if (!ok) return;
    const r = await call('import_backup', { password: pw() });
    if (!r) return;
    closeDrawer();
    toast(`Restored ${r.added} globals and ${r.skipped} projects.`);
    await refresh();
  });
}

// ---------- events ----------

document.addEventListener('click', async (e) => {
  const el = e.target.closest('[data-act], [data-view]');
  if (!el || !state.data) return;
  const rowEl = el.closest('.row');
  const project = state.view.type === 'project' ? state.view.name : null;
  try {
    switch (el.dataset.act ?? 'nav') {
      case 'nav':
        state.query = '';
        $('#search').value = '';
        state.view = el.dataset.view === 'project' ? { type: 'project', name: el.dataset.name } : { type: 'globals' };
        renderMain();
        $('#main').scrollTop = 0;
        break;
      case 'goto':
        state.query = '';
        $('#search').value = '';
        state.view = { type: 'project', name: el.dataset.name };
        renderMain();
        break;
      case 'reveal': await reveal(rowEl); break;
      case 'copy': await copy(rowEl); break;
      case 'edit': editVar({ project: rowEl.dataset.project || null, name: rowEl.dataset.name }); break;
      case 'new-var': editVar({ project: state.query ? null : project }); break;
      case 'import': importDrawer(project); break;
      case 'edit-project': editProject(project); break;
      case 'link': {
        const path = await call('link_folder', { project });
        if (path) { toast(`Linked ${path}`); await refresh(); }
        break;
      }
      case 'unlink':
        await call('unlink_folder', { project, path: el.dataset.path });
        await refresh();
        break;
      case 'envfile': {
        const ok = await confirmDialog({
          title: 'Write a real .env file?',
          body: 'Only for tools that cannot use `wallenv run`. The file holds plain values; wallenv adds it to .gitignore when the folder is a git repo.',
          confirm: 'Choose location…',
        });
        if (!ok) break;
        const notes = await call('write_envfile', { project });
        if (notes) notes.forEach((n) => toast(n));
        break;
      }
      case 'close': closeDrawer(); break;
      case 'toggle-mask': {
        const ta = $('#f-value');
        ta.classList.toggle('masked');
        el.innerHTML = icon(ta.classList.contains('masked') ? 'eye' : 'eyeOff');
        break;
      }
    }
  } catch { /* already reported */ }
});

$('#new-project').addEventListener('click', () => editProject());
$('#open-settings').addEventListener('click', () => settingsDrawer());
$('#lock-btn').addEventListener('click', () => lock());
$('#unlock-btn').addEventListener('click', () => unlock());
$('#scrim').addEventListener('click', () => closeDrawer());

let searchTimer;
$('#search').addEventListener('input', (e) => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => { state.query = e.target.value.trim(); renderMain(); }, 80);
});

document.addEventListener('keydown', (e) => {
  if (!state.data) return;
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl && e.key.toLowerCase() === 'k') { e.preventDefault(); $('#search').focus(); $('#search').select(); }
  else if (ctrl && e.key.toLowerCase() === 'n') { e.preventDefault(); editVar({ project: state.view.type === 'project' && !state.query ? state.view.name : null }); }
  else if (ctrl && e.key.toLowerCase() === 'l') { e.preventDefault(); lock(); }
  else if (e.key === 'Escape') {
    if (!$('#drawer').hidden) closeDrawer();
    else if (state.query) { state.query = ''; $('#search').value = ''; renderMain(); }
  }
});

['mousemove', 'keydown', 'mousedown'].forEach((ev) => document.addEventListener(ev, resetIdle, { passive: true }));
// Hide values when the window loses focus; a revealed key should not stay on screen.
window.addEventListener('blur', () => document.querySelectorAll('.row').forEach((r) => state.revealed.has(r.dataset.key) && hide(r)));

window.__TAURI__?.event.listen('vault-changed', () => { if (state.data) refresh({ live: true }).catch(() => {}); });

// ---------- start ----------
hydrateIcons();
$('#lock-key').innerHTML = keyShape('wallenv', 24);
resetIdle();
unlock();
