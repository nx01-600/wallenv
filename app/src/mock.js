// DEMO backend for design previews in a plain browser. Fake data only; never used in the app.
const now = Math.floor(Date.now() / 1000);
const day = 86400;
const values = {
  '::MAPS_API_KEY': 'demo-maps-7Kq2vN9xTf4LwZ8sRb3Hc6Yd',
  '::MAIL_TOKEN': 'demo-mail-Xp5Jm8Qe2Wt',
  '::WEATHER_API_KEY': 'demo-wx-9fGh3Lk7',
  '::STORAGE_SECRET': 'demo-store-Vb6Nc1Zr8Ty4Uo2Pa5Sd9Fg3Hj7Kl0Qw',
  'bookshop::DATABASE_URL': 'postgres://demo:demo@localhost:5432/bookshop',
  'bookshop::SESSION_SECRET': 'demo-session-4Rt7Yu1Io5Pa8Sd2Fg6Hj',
};
const data = {
  globals: [
    { name: 'MAIL_TOKEN', note: 'Sending only', tags: ['mail'], updated: now - 12 * day, length: 21, used_by: [] },
    { name: 'MAPS_API_KEY', note: 'Free plan, 1,000 calls a day', tags: ['maps'], updated: now - 3 * day, length: 34, used_by: ['bookshop'] },
    { name: 'STORAGE_SECRET', note: 'Read and write', tags: ['files'], updated: now - 40 * day, length: 46, used_by: [] },
    { name: 'WEATHER_API_KEY', note: '', tags: [], updated: now - 70 * day, length: 16, used_by: [] },
  ],
  projects: [
    {
      name: 'bookshop', note: 'Online store demo',
      paths: ['C:\\Users\\demo\\projects\\bookshop'],
      vars: [
        { name: 'DATABASE_URL', kind: 'value', global: null, note: 'Local Postgres', updated: now - 5 * day, length: 44, broken: false },
        { name: 'GEOCODER_KEY', kind: 'ref', global: 'MAPS_API_KEY', note: '', updated: now - 3 * day, length: 34, broken: false },
        { name: 'PAYMENTS_SECRET', kind: 'value', global: null, note: 'Payments dashboard, API keys', updated: now, length: 0, broken: false },
        { name: 'SESSION_SECRET', kind: 'value', global: null, note: '', updated: now - 5 * day, length: 35, broken: false },
      ],
    },
    { name: 'field-notes', note: '', paths: [], vars: [] },
    { name: 'weather-station', note: '', paths: ['C:\\Users\\demo\\projects\\weather-station'], vars: [] },
  ],
  vault_dir: 'C:\\Users\\demo\\AppData\\Roaming\\wallenv',
  cli_path: 'C:\\Users\\demo\\.cargo\\bin\\wallenv.exe',
  claude_ready: false,
};

export async function invoke(cmd, args = {}) {
  await new Promise((r) => setTimeout(r, 60));
  switch (cmd) {
    case 'unlock': return 'verified';
    case 'get_state': return structuredClone(data);
    case 'reveal': {
      const p = data.projects.find((x) => x.name === args.project);
      const v = p?.vars.find((x) => x.name === args.name);
      const key = v?.kind === 'ref' ? `::${v.global}` : `${args.project ?? ''}::${args.name}`;
      return values[key] ?? 'demo-value';
    }
    case 'copy_value': return 30;
    case 'pick_folder': return 'C:\\Users\\demo\\projects\\new-app';
    case 'save_project': return args.name || (args.path ?? '').split(/[\\/]/).pop();
    case 'save_global':
      if (!args.input.original && data.globals.some((g) => g.name === args.input.name)) throw `${args.input.name} already exists in globals`;
      return null;
    default: return null;
  }
}
