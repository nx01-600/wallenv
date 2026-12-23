// Runs before any page script. It replaces the clock, so frames can be rendered one by one, and stands in for
// the Rust side with invented data. Nothing here reads a real vault.
(() => {
  if (window.top === window) return;
  let now = 0, id = 0;
  const base = Date.now();
  const timers = new Map();
  let rafs = [];
  performance.now = () => now;
  Date.now = () => base + now;
  window.setTimeout = (f, ms = 0, ...a) => (timers.set(++id, { at: now + ms, f: () => f(...a) }), id);
  window.clearTimeout = (i) => timers.delete(i);
  window.requestAnimationFrame = (f) => rafs.push(f);
  const born = new WeakMap();
  window.__tick = (dt) => {
    now += dt;
    [...timers].filter(([, t]) => t.at <= now).sort((a, b) => a[1].at - b[1].at).forEach(([i, t]) => { timers.delete(i); t.f(); });
    const due = rafs; rafs = [];
    due.forEach((f) => f(now));
    for (const a of document.getAnimations()) {
      if (!born.has(a)) { born.set(a, now); a.pause(); }
      const end = a.effect.getComputedTiming().endTime, t = now - born.get(a);
      if (t >= end) a.finish(); else a.currentTime = t;
    }
  };

  const s = Math.floor(base / 1000), day = 86400;
  const g = (name, note, tags, days, value) => ({ name, note, tags, updated: s - days * day, length: value.length, used_by: [], value });
  const v = (name, note, days, value) => ({ name, kind: 'value', global: null, note, updated: s - days * day, length: value.length, broken: false, value });
  const data = {
    globals: [
      g('MAIL_TOKEN', 'Sending only', ['mail'], 12, 'demo-mail-Xp5Jm8Qe2Wt'),
      g('MAPS_API_KEY', 'Free plan, 1,000 calls a day', ['maps'], 3, 'demo-maps-7Kq2vN9xTf4LwZ8sRb3Hc6Yd'),
      g('STORAGE_SECRET', 'Read and write', ['files'], 40, 'demo-store-Vb6Nc1Zr8Ty4Uo2Pa5Sd9Fg3Hj7Kl0Qw'),
      g('WEATHER_API_KEY', '', [], 70, 'demo-wx-9fGh3Lk7'),
    ],
    projects: [
      { name: 'bookshop', note: 'Online store demo', paths: ['C:\\projects\\bookshop'], vars: [
        v('DATABASE_URL', 'Local Postgres', 5, 'postgres://demo:demo@localhost:5432/bookshop'),
        v('SESSION_SECRET', '', 5, 'demo-session-4Rt7Yu1Io5Pa8Sd2Fg6Hj'),
      ] },
      { name: 'field-notes', note: '', paths: [], vars: [] },
      { name: 'weather-station', note: '', paths: [], vars: [] },
    ],
    vault_dir: 'C:\\demo\\wallenv', cli_path: 'C:\\demo\\wallenv.exe', claude_ready: true,
  };
  const shop = data.projects[0];
  let changed = () => {};
  window.__need = () => { shop.vars.push(v('PAYMENTS_SECRET', 'Payments dashboard, API keys', 0, '')); changed(); };
  window.__TAURI__ = {
    event: { listen: (_, f) => { changed = f; } },
    core: { invoke: async (cmd, a) => {
      if (cmd === 'unlock') return new Promise((r) => setTimeout(() => r('verified'), 1500));
      if (cmd === 'get_state') return JSON.parse(JSON.stringify(data));
      if (cmd === 'reveal') return (a.project ? shop.vars : data.globals).find((x) => x.name === a.name).value;
      if (cmd === 'save_var') Object.assign(shop.vars.find((x) => x.name === a.input.name), { value: a.input.value, length: a.input.value.length, updated: Math.floor(Date.now() / 1000) });
      return null;
    } },
  };
})();
