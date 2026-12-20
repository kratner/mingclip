// MingClip promo video: the real panel (the built frontend in dist/) open from the menu bar over a made-up desktop,
// with made-up clips, captioned in the Four Ounces style and assembled with ffmpeg into a silent 1920x1080 H.264 MP4.
// Made to loop in the MingClip pavilion of the Bright Hall on fourounces.live, and to use as a marketing clip.
//
//   npm run promo [-- out.mp4]        (or: npm run build && node scripts/promo-video.mjs [out.mp4])
//
// Default output: release/mingclip-promo.mp4. Needs ffmpeg with libx264 on PATH, and Playwright (borrowed from
// ~/Projects/mingchat/node_modules, as panel-shot.mjs does).
//
// Nothing real is touched: the panel runs in Chromium, not Tauri, behind a stand-in for window.__TAURI_INTERNALS__
// that answers with made-up clips (never Keith's history). Every request that isn't to this script's own server is
// aborted. Frames are full-resolution screenshots (1280x720 at 1.5x = 1920x1080) held for set times and cross-faded
// between beats, as in MingChat's promo-video.mjs, so the UI stays sharp.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const dist = path.join(root, 'dist');
const out = path.resolve(process.argv[2] ?? path.join(root, 'release', 'mingclip-promo.mp4'));
const work = path.join(os.tmpdir(), `mingclip-promo-${process.pid}`);
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
mkdirSync(path.dirname(out), { recursive: true });
const require = createRequire(path.join(os.homedir(), 'Projects/mingchat/package.json'));
const { chromium } = require('playwright');

const FPS = 30;
const FADE = 0.5;
const VERSION = JSON.parse(readFileSync(path.join(root, 'package.json'), 'utf8')).version;
if (!existsSync(path.join(dist, 'index.html'))) throw new Error('No dist/: run npm run build first');

// Brand art: the MingClip icon and the Four Ounces mark (geometry from MingTab's FourOuncesMark.tsx).
const icon = readFileSync(path.join(root, 'branding', 'mingclip.svg'), 'utf8').replace(/<title>.*?<\/title>/, '');
const ENSO_SRC = path.join(os.homedir(), 'Projects', 'mingtab', 'src', 'app', 'FourOuncesMark.tsx');
const enso = existsSync(ENSO_SRC) ? readFileSync(ENSO_SRC, 'utf8').match(/const ENSO = '([^']+)'/)?.[1] : null;
const mark = enso
  ? `<svg viewBox="0 0 104 72" width="208" height="144"><g fill="none" stroke="#EDE8DE" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"><path d="M16 12 L4 44 H32 M26 26 V62"/><path d="M76 32 H98 L76 62 H98"/></g><g transform="translate(52 47) scale(0.43) translate(-50 -50)" fill="#C9A24A"><path d="${enso}"/></g></svg>`
  : '';
const fontDir = [
  path.join(os.homedir(), 'Projects', 'four-ounces-brand', 'fonts'),
  path.join(os.homedir(), 'Projects', 'mingtab', 'public', 'fonts'),
].find((d) => existsSync(path.join(d, 'Inter.latin.woff2')));

// --- made-up clips ------------------------------------------------------------------------------------------
const demoDate = new Date();
demoDate.setHours(14, 41, 0, 0);
const now = demoDate.getTime();
const clip = (o) => ({ files: [], bytes: 40, count: 1, starred: false, star: 0, label: '', edited: false, created: now, used: now, source_name: 'Safari', html: null, ...o });
const TRACKING = 'Tracking: 1Z 999 AA1 01 2345 6784';
const clips = [
  clip({ id: 'c1', kind: 'text', text: 'https://fourounces.live/mingchat', used: now - 2 * 60e3 }),
  clip({ id: 'c2', kind: 'text', text: "Can we move the call to Thursday at 10? I'll send the deck before then, and we can go through the numbers together.", source_name: 'Mail', used: now - 9 * 60e3, html: '<p>x</p>' }),
  clip({ id: 'c3', kind: 'image', text: '', thumb: 'ridge.png', image: 'ridge.png', width: 1200, height: 800, bytes: 1_240_000, source_name: 'Preview', used: now - 40 * 60e3 }),
  clip({ id: 'c4', kind: 'files', text: '/Users/sam/Desktop/invoice-1042.pdf\n/Users/sam/Desktop/receipt.png', files: ['/Users/sam/Desktop/invoice-1042.pdf', '/Users/sam/Desktop/receipt.png'], source_name: 'Finder', used: now - 3 * 3600e3 }),
  clip({ id: 'c5', kind: 'text', text: 'npm run build && npm test', source_name: 'Terminal', used: now - 26 * 3600e3, count: 4 }),
  clip({ id: 'c6', kind: 'text', text: 'Thanks, talk soon!', starred: true, star: 1, label: 'Sign-off', source_name: 'Notes', used: now - 6 * 86400e3 }),
  clip({ id: 'c7', kind: 'text', text: 'sam@example.com', starred: true, star: 2, label: 'Work email', source_name: 'Notes', used: now - 9 * 86400e3 }),
  clip({ id: 'c8', kind: 'text', text: '1 Market St, Suite 400\nSan Francisco, CA 94105', starred: true, star: 3, label: 'Office address', source_name: 'Notes', used: now - 12 * 86400e3 }),
];
const NEW_CLIP = clip({ id: 'c9', kind: 'text', text: TRACKING, source_name: 'Safari', used: now });
const snapshot = {
  version: VERSION, hotkey: '⌃⌥V', can_paste: true, skipped: null, media: '/media',
  settings: { paused: false, keep_text_days: 30, keep_image_days: 7, keep_files_days: 30, max_items: 500, ignore_apps: [], keep_starred_days: 0, hotkey: 'Ctrl+Alt+V', sync_dir: '', plain_hotkey: 'Ctrl+Alt+Shift+V' },
  plain_hotkey: '⌃⌥⇧V', open_at_login: true,
  sync: { on: true, folder: '/Users/sam/Library/CloudStorage/Dropbox', name: 'MacBook Air', last: now - 60e3, error: null, others: [{ name: 'Mac mini', seen: now - 120e3 }], unreadable: 0 },
  clips,
};

// --- server: dist/, fonts, the stage, and a made-up picture for the image clip --------------------------------
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.svg': 'image/svg+xml', '.woff2': 'font/woff2' };
let stageHtml = '';
let ridgePng = null;
const server = createServer((req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p === '/stage.html') return res.writeHead(200, { 'content-type': 'text/html' }).end(stageHtml);
  if (p.startsWith('/media/') && ridgePng) return res.writeHead(200, { 'content-type': 'image/png' }).end(ridgePng);
  const file = p.startsWith('/fonts/') && fontDir ? path.join(fontDir, path.basename(p)) : path.join(dist, p === '/' ? 'index.html' : p.slice(1));
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const origin = `http://127.0.0.1:${server.address().port}`;

// --- the stage: a desktop with a mail draft on the left and the MingClip panel under its menu-bar icon --------
const clock = demoDate.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });
const day = demoDate.toLocaleDateString('en-US', { weekday: 'short' });
const tray = readFileSync(path.join(root, 'src-tauri', 'icons', 'tray-template.png')).toString('base64');
const PANEL_SCALE = 1.12;
stageHtml = `<!doctype html><html><head><meta charset="utf-8"><style>
@font-face{font-family:'Archivo Black';src:url(/fonts/ArchivoBlack-Regular.latin.woff2) format('woff2')}
@font-face{font-family:Inter;src:url(/fonts/Inter.latin.woff2) format('woff2');font-weight:100 900}
html,body{margin:0;height:100%;overflow:hidden;background:#0E0D0B}
.screen{position:absolute;left:24px;top:16px;right:24px;height:630px;border-radius:14px;overflow:hidden;
  border:1px solid #2C2A26;box-shadow:0 30px 80px rgba(0,0,0,.6);
  background:radial-gradient(ellipse 55% 70% at 20% 80%,rgba(155,211,169,.16),transparent 70%),
    radial-gradient(ellipse 70% 60% at 85% 10%,rgba(45,94,62,.45),transparent 70%),linear-gradient(160deg,#18201a,#0e0f0d 60%,#141812)}
.menubar{position:absolute;left:0;right:0;top:0;height:26px;display:flex;align-items:center;gap:14px;padding:0 14px;
  background:rgba(20,18,15,.72);backdrop-filter:blur(12px);font:500 12.5px -apple-system,system-ui,sans-serif;color:#EDE8DE;z-index:3}
.menubar b{font-weight:700}.menubar .grow{flex:1}.menubar .dim{opacity:.55}
.menubar .tray{width:24px;height:22px;border-radius:5px;display:flex;align-items:center;justify-content:center}
.menubar .tray.on{background:rgba(237,232,222,.22)}
.menubar .tray img{width:16px;height:16px;filter:invert(1)}
.mail{position:absolute;left:46px;top:62px;width:620px;height:470px;border-radius:12px;overflow:hidden;background:#F7F5F0;
  box-shadow:0 22px 60px rgba(0,0,0,.5);font:14px/1.55 -apple-system,system-ui,sans-serif;color:#1A1916}
.mail .bar{height:38px;display:flex;align-items:center;gap:8px;padding:0 14px;background:#ECE9E2;border-bottom:1px solid #DDD8CD}
.mail .bar i{width:12px;height:12px;border-radius:50%;display:block}
.mail .bar span{flex:1;text-align:center;font-weight:600;color:#5F5A51;margin-right:52px}
.mail .f{padding:9px 22px;border-bottom:1px solid #E6E2D9;color:#5F5A51}.mail .f b{color:#1A1916;font-weight:500}
.mail .body{padding:18px 22px;white-space:pre-wrap}
.mail .caret{display:inline-block;width:2px;height:18px;background:#2D5E3E;vertical-align:-3px;margin-left:1px}
.mail .new{background:rgba(155,211,169,.45);border-radius:3px}
.toast{position:absolute;left:46px;top:548px;padding:9px 16px;border-radius:9px;background:rgba(20,18,15,.88);color:#EDE8DE;
  font:500 15px Inter,sans-serif;display:none}.toast kbd{font:600 14px Inter,sans-serif;color:#9BD3A9;margin-right:8px}
.panel{position:absolute;top:32px;right:118px;width:${380 * PANEL_SCALE}px;height:${540 * PANEL_SCALE}px;border-radius:11px;overflow:hidden;
  box-shadow:0 18px 50px rgba(0,0,0,.55),0 0 0 1px rgba(0,0,0,.4);display:none;z-index:2}
.panel iframe{width:380px;height:540px;border:0;transform:scale(${PANEL_SCALE});transform-origin:0 0;display:block}
</style></head><body>
<div class="screen">
  <div class="menubar"><b></b><span>Mail</span><span class="dim">File</span><span class="dim">Edit</span><span class="dim">View</span>
    <span class="grow"></span><span class="dim">◐</span><span class="dim">ᯤ</span>
    <span class="tray" id="tray"><img src="data:image/png;base64,${tray}" alt=""></span><span>${day} ${clock}</span></div>
  <div class="mail"><div class="bar"><i style="background:#E0605A"></i><i style="background:#E2B33C"></i><i style="background:#5DB95A"></i><span>Your order</span></div>
    <div class="f">To: <b>Alex Rivera</b></div><div class="f">Subject: <b>Your order is on its way</b></div>
    <div class="body" id="body">Hi Alex,

Good news: your order shipped this morning. You can follow it here:
<span id="ins"></span><span class="caret"></span></div></div>
  <div class="toast" id="toast"></div>
  <div class="panel" id="panelBox"><iframe id="panel" src="${origin}/"></iframe></div>
</div>
</body></html>`;

// --- browser ----------------------------------------------------------------------------------------------
const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5, colorScheme: 'dark', locale: 'en-US' });
await context.clock.setFixedTime(demoDate);
await context.route('**/*', (route) => {
  const u = route.request().url();
  return u.startsWith(origin) || u.startsWith('data:') ? route.continue() : route.abort();
});

// The made-up picture for the image clip: a ridge at dusk, rendered here.
{
  const p = await context.newPage();
  await p.setViewportSize({ width: 1200, height: 800 });
  await p.setContent(`<body style="margin:0"><svg width="1200" height="800" viewBox="0 0 1200 800" style="display:block">
    <defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#23365C"/><stop offset=".55" stop-color="#C46B4E"/><stop offset="1" stop-color="#F2C57C"/></linearGradient></defs>
    <rect width="1200" height="800" fill="url(#sky)"/><circle cx="820" cy="470" r="70" fill="#FBE3A6" opacity=".9"/>
    <path d="M0 560 L180 420 L300 500 L470 330 L640 520 L780 430 L960 560 L1080 470 L1200 540 V800 H0Z" fill="#3B3A4E"/>
    <path d="M0 650 L220 540 L420 620 L600 520 L820 640 L1000 560 L1200 630 V800 H0Z" fill="#25283A"/>
    <path d="M0 740 L300 660 L560 720 L860 650 L1200 720 V800 H0Z" fill="#15171F"/></svg></body>`);
  ridgePng = await p.screenshot({ type: 'png' });
  await p.close();
}

// The Tauri stand-in: snapshot, events, and the commands the video uses.
await context.addInitScript(({ snap }) => {
  if (location.pathname !== '/' && location.pathname !== '/index.html') return;
  localStorage.setItem('mingclip.toured', '1');
  const state = JSON.parse(JSON.stringify(snap));
  const callbacks = new Map();
  const listeners = new Map();
  let next = 1;
  const emit = (event, payload) => { for (const [id, cb] of listeners.get(event) || []) callbacks.get(cb)?.({ event, id, payload }); };
  const reply = {
    snapshot: () => ({ ...state, clips: [...state.clips] }),
    'plugin:app|version': () => state.version,
    'plugin:event|listen': ({ event, handler }) => {
      const id = next++;
      if (!listeners.has(event)) listeners.set(event, new Map());
      listeners.get(event).set(id, handler);
      return id;
    },
    'plugin:event|unlisten': ({ event, eventId }) => listeners.get(event)?.delete(eventId),
    paste: ({ id, plain }) => { window.parent.postMessage({ promo: 'paste', clip: state.clips.find((c) => c.id === id), plain }, '*'); return 'pasted'; },
    hide_panel: () => null,
    apps: () => ({ choices: [], names: {} }),
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    plugins: {},
    transformCallback(cb) { const id = next++; callbacks.set(id, cb); return id; },
    unregisterCallback: (id) => callbacks.delete(id),
    convertFileSrc: (f) => f,
    invoke: async (cmd, args) => (reply[cmd] ? reply[cmd](args || {}) : null),
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (event, id) => listeners.get(event)?.delete(id) };
  window.__promo = { emit, add: (c) => { state.clips.unshift(c); emit('clips:changed', null); } };
}, { snap: snapshot });

const page = await context.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(e.message));
await page.goto(`${origin}/stage.html`);
await page.evaluate(() => {
  window.__pasted = null;
  addEventListener('message', (e) => { if (e.data?.promo === 'paste') window.__pasted = e.data; });
});
const panel = page.frameLocator('#panel');
const panelFrame = () => page.frames().find((f) => f.url().startsWith(origin + '/') && !f.url().includes('stage'));
await panel.locator('.row').first().waitFor({ state: 'attached' });
await page.evaluate(() => document.fonts.ready);

const openPanel = async (on) => {
  await page.evaluate((on) => {
    document.getElementById('panelBox').style.display = on ? 'block' : 'none';
    document.getElementById('tray').classList.toggle('on', on);
  }, on);
  if (on) {
    await panelFrame().evaluate(() => window.__promo.emit('clips:shown', null));
    await panel.locator('.search').focus();
    await page.waitForTimeout(150);
  }
};
const toast = (html) => page.evaluate((html) => {
  const t = document.getElementById('toast');
  t.innerHTML = html || '';
  t.style.display = html ? 'block' : 'none';
}, html);

// --- overlays -----------------------------------------------------------------------------------------------
await page.addStyleTag({ content: `
#promo-cap{position:fixed;left:0;right:0;bottom:0;z-index:2147483646;display:flex;align-items:center;gap:18px;
  padding:16px 32px;background:rgba(14,13,11,.94);border-top:1px solid #2C2A26;pointer-events:none}
#promo-cap .k{font:400 12px 'Archivo Black',sans-serif;letter-spacing:.18em;color:#9BD3A9;white-space:nowrap}
#promo-cap .l{font:600 24px/1.2 Inter,sans-serif;color:#EDE8DE;letter-spacing:-.01em}
#promo-card{position:fixed;inset:0;z-index:2147483647;background:#0E0D0B;color:#EDE8DE;display:flex;flex-direction:column;
  align-items:center;justify-content:center;gap:22px;text-align:center}
#promo-card .row{display:flex;align-items:center;gap:26px}
#promo-card .n{font:400 64px 'Archivo Black',sans-serif;letter-spacing:.04em}
#promo-card .h{font:500 30px Inter,sans-serif;color:#9BD3A9}
#promo-card .t{font:600 34px Inter,sans-serif;color:#EDE8DE;max-width:1200px}
#promo-card .s{font:400 22px Inter,sans-serif;color:#9A948A}
#promo-card .g{font:400 22px Inter,sans-serif;color:#C9A24A}` });

const caption = (label, line) => page.evaluate(([label, line]) => {
  document.getElementById('promo-cap')?.remove();
  if (!line) return;
  const d = document.createElement('div');
  d.id = 'promo-cap';
  d.innerHTML = '<span class="k"></span><span class="l"></span>';
  d.querySelector('.k').textContent = label;
  d.querySelector('.l').textContent = line;
  document.body.append(d);
}, [label, line]);
const card = async (html) => {
  await page.evaluate((html) => {
    document.getElementById('promo-card')?.remove();
    if (!html) return;
    const d = document.createElement('div');
    d.id = 'promo-card';
    d.innerHTML = html;
    document.body.append(d);
  }, html);
  await page.evaluate(() => document.fonts.ready);
};

// --- frames -------------------------------------------------------------------------------------------------
const beats = [];
let frameNo = 0;
const beat = () => beats.push([]);
const shot = async (seconds) => {
  const file = path.join(work, `f${String(frameNo++).padStart(4, '0')}.png`);
  await page.screenshot({ path: file });
  beats[beats.length - 1].push({ file, seconds });
};
const typeIn = async (locator, text, hold = 0.11) => {
  for (const ch of text) { await locator.pressSequentially(ch); await shot(hold); }
};
const iconAt = (size) => icon.replace('<svg ', `<svg width="${size}" height="${size}" `);
const key = (k) => page.keyboard.press(k);

// 1. Title
beat();
await card(`<div class="row">${iconAt(120)}<div class="n">MINGCLIP</div></div><div class="h">明剪: a clear clip</div>` +
  `<div class="t">Everything you copy, kept and searchable</div><div class="s">Clipboard history for Mac and Windows · free and open source</div>`);
await shot(3.6);
await card('');

// 2. Copy something: it joins the history
beat();
await caption('MINGCLIP', 'Copy as you work. MingClip keeps it: text, links, images and files.');
await toast(`<kbd>⌘C</kbd>${TRACKING}`);
await shot(2.0);
await toast('');
await openPanel(true);
await shot(0.6);
await panelFrame().evaluate((c) => window.__promo.add(c), NEW_CLIP);
await panel.locator('.row .text', { hasText: TRACKING }).waitFor();
await shot(3.2);

// 3. Search
beat();
await caption('SEARCH', 'Press ⌃⌥V (Ctrl+Alt+V on Windows) and type a word or two to find it.');
await openPanel(false);
await shot(0.5);
await openPanel(true);
await shot(0.5);
await typeIn(panel.locator('.search'), 'track');
await shot(2.6);

// 4. Paste back where you were
beat();
await caption('PASTE', 'Press Enter and it pastes right back where you were.');
await key('Enter');
await page.waitForFunction(() => window.__pasted);
await shot(0.3);
await openPanel(false);
await page.evaluate(() => {
  const ins = document.getElementById('ins');
  ins.textContent = window.__pasted.clip.text;
  ins.className = 'new';
});
await shot(1.4);
await page.evaluate(() => { document.getElementById('ins').className = ''; });
await shot(1.8);

// 5. Preview
beat();
await caption('PREVIEW', '⌘Y shows a clip in full before you paste it: the whole note, the picture, every file.');
await openPanel(true);
await key('ArrowDown');
await key('ArrowDown');
await key('ArrowDown');
await shot(1.0);
await key('Meta+y');
await panel.locator('.preview-body img.full').waitFor();
await panelFrame().waitForFunction(() => [...document.querySelectorAll('img')].every((i) => i.complete && i.naturalWidth));
await shot(3.4);
await key('Escape');

// 6. Starred
beat();
await caption('STARRED', 'Star the clips you reuse, give them labels and drag them into order.');
await panel.locator('.row').first().waitFor();
await key('Tab');
await panel.locator('.row .grip').first().waitFor();
await shot(4.2);

// 7. Private
beat();
await caption('PRIVATE', 'Passwords are skipped. Nothing leaves your computer, except the Starred list you sync through your own folder, encrypted.');
await panel.locator('header .icon').click();
await panel.locator('.field.hotkey').first().waitFor();
await panelFrame().evaluate(() => [...document.querySelectorAll('h2')].find((h) => /sync/i.test(h.textContent))?.scrollIntoView({ block: 'start' }));
await page.waitForTimeout(200);
await shot(4.8);

// 8. End card
beat();
await caption('', '');
await openPanel(false);
await card(`<div class="row">${iconAt(96)}<div class="n" style="font-size:52px">MINGCLIP</div></div>` +
  `<div class="t"><span class="g" style="font-size:34px;font-weight:600">fourounces.live/mingclip</span></div>` +
  `<div class="s">Mac + Windows · free and open source</div>` +
  `<div style="margin-top:24px">${mark}</div><div class="s">A Four Ounces tool · <span class="g">fourounces.live</span></div>`);
await shot(4.6);

await browser.close();
server.close();
if (errors.length) throw new Error('page errors: ' + errors.join(' | '));

// --- assemble -----------------------------------------------------------------------------------------------
const ff = (args) => execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...args], { stdio: 'inherit' });
const clipsOut = beats.map((frames, i) => {
  // Each frame is looped for exactly its hold time, then the frames are joined (as MingChat's promo does).
  const inputs = frames.flatMap((f) => ['-loop', '1', '-framerate', String(FPS), '-t', String(f.seconds), '-i', f.file]);
  const join = frames.map((_, k) => `[${k}:v]scale=1920:1080:flags=lanczos,setsar=1,format=yuv420p[f${k}]`).join(';');
  const concat = `${frames.map((_, k) => `[f${k}]`).join('')}concat=n=${frames.length}:v=1:a=0[v]`;
  const clipFile = path.join(work, `beat${i}.mp4`);
  ff([...inputs, '-filter_complex', `${join};${concat}`, '-map', '[v]', '-c:v', 'libx264', '-crf', '14', '-preset', 'slow', '-r', String(FPS), clipFile]);
  const seconds = Number(execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', clipFile]).toString().trim());
  return { clip: clipFile, seconds };
});
const inputs = clipsOut.flatMap((c) => ['-i', c.clip]);
let filter = '';
let last = '[0:v]';
let offset = 0;
for (let i = 1; i < clipsOut.length; i++) {
  offset += clipsOut[i - 1].seconds - FADE;
  const label = i === clipsOut.length - 1 ? '[v]' : `[x${i}]`;
  filter += `${last}[${i}:v]xfade=transition=fade:duration=${FADE}:offset=${offset.toFixed(3)}${label};`;
  last = label;
}
const total = offset + clipsOut.at(-1).seconds;
filter += `[v]fade=t=in:st=0:d=0.4,fade=t=out:st=${(total - 0.6).toFixed(3)}:d=0.6[out]`;
ff([...inputs, '-filter_complex', filter, '-map', '[out]', '-an', '-c:v', 'libx264', '-crf', '16', '-preset', 'slow', '-pix_fmt', 'yuv420p',
  '-r', String(FPS), '-movflags', '+faststart', out]);
rmSync(work, { recursive: true, force: true });
console.log(`→ ${out} (${total.toFixed(1)} s)`);
