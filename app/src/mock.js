// DEMO backend for design previews in a plain browser. Fake data only; never used in the app.
const now = Math.floor(Date.now() / 1000);
const values = {
  '::DEEPSEEK_API_KEY': 'demo-ds-0000000000000000000000000000',
  '::SUPABASE_ACCESS_TOKEN': 'demo-sbp-00000000000000000000000000000000000000',
  '::GITHUB_TOKEN': 'demo-ghp-000000000000000000000',
  '::RESEND_API_KEY': 'demo-re-00000000000000',
  'cali-cuida::NEXT_PUBLIC_SUPABASE_URL': 'https://demo-project.supabase.co',
  'cali-cuida::SUPABASE_SERVICE_ROLE_KEY': 'demo-service-role-000000000000000000000000000000000000000000',
  'cali-cuida::TWILIO_AUTH_TOKEN': 'demo-twilio-00000000000000000000',
};
const data = {
  globals: [
    { name: 'DEEPSEEK_API_KEY', note: 'Personal key, pay-as-you-go', tags: ['ai'], updated: now, length: 35, used_by: ['cali-cuida'] },
    { name: 'GITHUB_TOKEN', note: 'Fine-grained, repo scope', tags: ['git'], updated: now, length: 29, used_by: [] },
    { name: 'RESEND_API_KEY', note: '', tags: ['email'], updated: now, length: 22, used_by: [] },
    { name: 'SUPABASE_ACCESS_TOKEN', note: 'CLI / management API', tags: ['supabase'], updated: now, length: 47, used_by: [] },
  ],
  projects: [
    {
      name: 'cali-cuida', note: 'Hackathon: Next 16 + Supabase + Twilio',
      paths: ['C:\\Users\\demo\\Documents\\proyectos\\cali-cuida'],
      vars: [
        { name: 'NEXT_PUBLIC_SUPABASE_URL', kind: 'value', global: null, note: 'Public', updated: now, length: 32, broken: false },
        { name: 'OPENAI_API_KEY', kind: 'ref', global: 'DEEPSEEK_API_KEY', note: 'OpenAI-compatible SDK', updated: now, length: 35, broken: false },
        { name: 'SUPABASE_SERVICE_ROLE_KEY', kind: 'value', global: null, note: 'Server only', updated: now, length: 60, broken: false },
        { name: 'TWILIO_AUTH_TOKEN', kind: 'value', global: null, note: '', updated: now, length: 32, broken: false },
        { name: 'STRIPE_SECRET_KEY', kind: 'value', global: null, note: 'Stripe dashboard > Developers > API keys', updated: now, length: 0, broken: false },
      ],
    },
    { name: 'moregria', note: '', paths: [], vars: [] },
    { name: 'wallenv', note: '', paths: ['C:\\Users\\demo\\proyectos\\wallenv'], vars: [] },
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
    case 'pick_folder': return 'C:\\Users\\demo\\proyectos\\new-app';
    case 'save_project': return args.name || (args.path ?? '').split(/[\\/]/).pop();
    case 'save_global':
      if (!args.input.original && data.globals.some((g) => g.name === args.input.name)) throw `${args.input.name} already exists in globals`;
      return null;
    default: return null;
  }
}
