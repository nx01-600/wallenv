// Records the demo video frame by frame: the real interface, a real pointer and invented data.
// Usage: node docs/demo/record.mjs <out.mp4> [fps]. Needs ffmpeg, Chrome and playwright-core (PLAYWRIGHT_CORE = its path).
// The terminal lines are the real output of the wallenv command line on a throwaway vault (WALLENV_HOME).
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import path from 'node:path';

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const out = process.argv[2];
const fps = Number(process.argv[3] ?? 60);
const root = path.resolve(import.meta.dirname, '../..');
const types = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.woff2': 'font/woff2' };
const server = createServer(async (req, res) => {
  try {
    const file = path.join(root, new URL(req.url, 'http://x').pathname);
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch { res.writeHead(404).end(); }
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
page.setDefaultTimeout(4000);
page.on('pageerror', (e) => console.error('page error:', e.message));
await page.addInitScript({ path: path.join(import.meta.dirname, 'shim.js') });
await page.goto(`http://127.0.0.1:${server.address().port}/docs/demo/stage.html`);
const app = page.frames()[1];
await page.evaluate(() => document.fonts.ready.then(() => {}));
await app.evaluate(() => document.fonts.ready.then(() => {}));
const cdp = await page.context().newCDPSession(page);
const ff = spawn('ffmpeg', ['-v', 'error', '-y', '-f', 'image2pipe', '-framerate', String(fps), '-c:v', 'mjpeg', '-i', '-',
  '-c:v', 'libx264', '-preset', 'slow', '-crf', '17', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'] });

const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);
const world = { x: 1180, y: 860, term: 0 };
let tweens = [];
let n = 0;
const to = (props, secs) => tweens.push({ from: { ...world }, props, secs, t: 0 });

async function frame() {
  for (const w of tweens) {
    w.t = Math.min(w.t + 1 / fps, w.secs);
    for (const k in w.props) world[k] = w.from[k] + (w.props[k] - w.from[k]) * ease(w.t / w.secs);
  }
  tweens = tweens.filter((w) => w.t < w.secs);
  await page.mouse.move(world.x, world.y);
  await page.evaluate(([w, dt]) => {
    const $ = (q) => document.querySelector(q);
    $('#cur').style.transform = `translate(${w.x - 5}px, ${w.y - 3}px)`;
    $('#term').style.transform = `translateY(${(1 - w.term) * 420}px)`;
    $('#app iframe').contentWindow.__tick(dt);
  }, [world, 1000 / fps]);
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 96 });
  if (!ff.stdin.write(Buffer.from(data, 'base64'))) await new Promise((r) => ff.stdin.once('drain', r));
  n++;
}
const wait = async (secs) => { for (let i = 0; i < Math.round(secs * fps); i++) await frame(); };
async function move(sel, secs = 0.8) {
  const b = await app.locator(sel).first().boundingBox();
  to({ x: b.x + b.width / 2, y: b.y + b.height / 2 }, secs);
  await wait(secs + 0.15);
}
async function click() { await page.mouse.down(); await wait(0.1); await page.mouse.up(); }
const log = (html) => page.evaluate((h) => document.querySelector('#log').insertAdjacentHTML('beforeend', h), html);
async function command(text) {
  if (!(await page.evaluate(() => document.querySelector('#log').textContent))) await log('$&nbsp;');
  let due = 0;
  for (const c of text) { await log(c); due += 1 / 32; if (due * fps >= 1) { await wait(due); due = 0; } }
  await wait(0.35);
  await log('\n');
}

// 1. Unlock, find a key, reveal it.
await wait(2.3);
await move('.row[data-name="MAPS_API_KEY"] [data-act="reveal"]', 1.1);
await click(); await wait(2);
await click(); await wait(0.7);

// 2. Claude needs a key: it declares the name and the app shows it.
await move('[data-name="bookshop"]', 0.9);
await click(); await wait(0.9);
to({ term: 1, x: 1120, y: 680 }, 0.7); await wait(0.9);
await command('wallenv need PAYMENTS_SECRET --note "Payments dashboard, API keys"');
await log('<span class="out">Declared 1 variable(s) in bookshop without a value.\nAsk the user to fill them in the wallenv app: PAYMENTS_SECRET</span>\n$&nbsp;');
await app.evaluate(() => window.__need());
await wait(2.6);
to({ term: 0 }, 0.6); await wait(0.5);

// 3. The user adds the value.
await move('.needs', 0.8);
await click(); await wait(0.7);
for (const c of 'demo-pay-3Tn8Rb5Wq1Zx7Lc') { await page.keyboard.type(c); await wait(Math.max(1 / 24, 1 / fps)); }
await wait(0.4);
await move('#drawer [type="submit"]', 0.8);
await click(); await wait(3.1);

// 4. Claude runs the program. The value is used, and masked in the output.
await page.evaluate(() => { document.querySelector('#log').textContent = ''; });
to({ term: 1, x: 1120, y: 680 }, 0.7); await wait(0.9);
await command('wallenv run -- node checkout.js');
await wait(0.3);
await log('<span class="out">Paying with <b>[wallenv:PAYMENTS_SECRET]</b>\nTest payment approved</span>\n$&nbsp;');
await wait(3);
to({ term: 0 }, 0.6); await wait(0.5);

// 5. Lock.
await move('#lock-btn', 0.9);
await click();
to({ x: 1180, y: 860 }, 0.9);
await wait(1.8);

ff.stdin.end();
await new Promise((r) => ff.on('close', r));
await browser.close();
server.close();
console.log(`${n} frames, ${(n / fps).toFixed(1)} s`);
