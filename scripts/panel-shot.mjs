// Renders the built panel (dist/) in headless Chromium with a mock Tauri bridge and sample clips, and saves
// screenshots of the list, light and dark, and Settings. For checking the UI without opening the app.
//   npm run build && node scripts/panel-shot.mjs [outdir]      (playwright from ~/Projects/mingchat/node_modules)
import { createServer } from 'node:http';
import { readFileSync, existsSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const out = process.argv[2] || path.join(root, 'build/shots');
mkdirSync(out, { recursive: true });
const require = createRequire(path.join(process.env.HOME, 'Projects/mingchat/package.json'));
const { chromium } = require('playwright');

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png' };
const server = createServer((req, res) => {
  let p = decodeURIComponent(req.url.split('?')[0]);
  if (p === '/') p = '/index.html';
  const f = p.startsWith('/media/') ? path.join(root, 'branding/app-icon-1024.png') : path.join(root, 'dist', p);
  if (!existsSync(f)) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { 'content-type': types[path.extname(f)] || 'application/octet-stream' });
  res.end(readFileSync(f));
}).listen(0);
const url = `http://127.0.0.1:${server.address().port}/`;

const now = Date.now();
const clip = (o) => ({ files: [], bytes: 20, count: 1, pinned: false, created: now, used: now, source_name: 'Safari', ...o });
const snap = {
  version: '0.1.0', hotkey: '⌃⌥V', can_paste: false, skipped: null, media: '/media',
  settings: { paused: false, keep_text_days: 30, keep_image_days: 7, keep_files_days: 30, max_items: 500, ignore_apps: [] },
  clips: [
    clip({ id: '1', kind: 'text', text: 'https://fourounces.live/downloads', used: now - 20e3 }),
    clip({ id: '2', kind: 'text', text: 'Thanks for the quick turnaround on this. I\'ll send the signed copy over tomorrow morning, and we can pick up the rest on Monday.', source_name: 'Mail', used: now - 5 * 60e3, html: '<p>x</p>' }),
    clip({ id: '3', kind: 'image', text: '', thumb: 'x.png', width: 1024, height: 1024, source_name: 'Preview', used: now - 40 * 60e3 }),
    clip({ id: '4', kind: 'files', text: '/Users/k/Desktop/invoice-1042.pdf\n/Users/k/Desktop/receipt.png', files: ['/Users/k/Desktop/invoice-1042.pdf', '/Users/k/Desktop/receipt.png'], source_name: 'Finder', used: now - 3 * 3600e3 }),
    clip({ id: '5', kind: 'text', text: 'git -C ~/Projects/planning pull', source_name: 'Terminal', used: now - 26 * 3600e3, count: 4 }),
    clip({ id: '6', kind: 'text', text: '24401', pinned: true, source_name: 'Notes', used: now - 9 * 86400e3 }),
    clip({ id: '7', kind: 'text', text: 'Keith Ratner · Four Ounces', pinned: true, source_name: 'Notes', used: now - 12 * 86400e3 }),
  ],
};

const mock = `window.__TAURI_INTERNALS__ = {
  invoke: async (cmd, args) => cmd === 'snapshot' ? ${JSON.stringify(snap)} : (cmd.startsWith('plugin:event') ? 1 : null),
  transformCallback: () => 1, unregisterCallback: () => {},
  convertFileSrc: (p) => p,
}; window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };`;

const browser = await chromium.launch();
for (const scheme of ['light', 'dark']) {
  const page = await browser.newPage({ viewport: { width: 380, height: 540 }, deviceScaleFactor: 2, colorScheme: scheme });
  page.on('pageerror', (e) => console.error('page error:', e.message));
  await page.addInitScript(mock);
  await page.goto(url);
  await page.waitForSelector('.row');
  await page.keyboard.press('ArrowDown');
  await page.screenshot({ path: path.join(out, `list-${scheme}.png`) });
  if (scheme === 'light') {
    await page.fill('.search', 'invoice');
    await page.screenshot({ path: path.join(out, 'search.png') });
    await page.fill('.search', '');
    await page.click('header .icon');
    await page.screenshot({ path: path.join(out, 'settings.png') });
  }
  await page.close();
}
await browser.close();
server.close();
console.log(`wrote ${out}`);
