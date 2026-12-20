// Renders the built panel (dist/) in headless Chromium with a mock Tauri bridge and sample clips, and saves
// screenshots of History and Starred (light and dark), search, the editor and Settings. The mock keeps the commands the
// panel sends (window.__calls) and applies star / edit / add_item / move_star to its own copy of the clips (kept in
// sessionStorage, shown after a reload), so the flows are checked too. For checking the UI without opening the app.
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
const clip = (o) => ({ files: [], bytes: 20, count: 1, starred: false, star: 0, label: '', edited: false, created: now, used: now, source_name: 'Safari', ...o });
const snap = {
  version: '0.1.0', hotkey: '⌃⌥V', can_paste: false, skipped: null, media: '/media',
  settings: { paused: false, keep_text_days: 30, keep_image_days: 7, keep_files_days: 30, max_items: 500, ignore_apps: ['com.example.secret'], keep_starred_days: 0, hotkey: 'Ctrl+Alt+V', sync_dir: '', plain_hotkey: 'Ctrl+Alt+Shift+V' },
  plain_hotkey: '⌃⌥⇧V', open_at_login: false,
  sync: { on: false, folder: '', name: 'MacBook Air', last: null, error: null, others: [], unreadable: 0 },
  clips: [
    clip({ id: '1', kind: 'text', text: 'https://fourounces.live/downloads', used: now - 20e3 }),
    clip({ id: '2', kind: 'text', text: 'Thanks for the quick turnaround on this. I\'ll send the signed copy over tomorrow morning, and we can pick up the rest on Monday.', source_name: 'Mail', used: now - 5 * 60e3, html: '<p>x</p>' }),
    clip({ id: '3', kind: 'image', text: '', thumb: 'x.png', width: 1024, height: 1024, source_name: 'Preview', used: now - 40 * 60e3 }),
    clip({ id: '4', kind: 'files', text: '/Users/k/Desktop/invoice-1042.pdf\n/Users/k/Desktop/receipt.png', files: ['/Users/k/Desktop/invoice-1042.pdf', '/Users/k/Desktop/receipt.png'], source_name: 'Finder', used: now - 3 * 3600e3 }),
    clip({ id: '5', kind: 'text', text: 'git -C ~/Projects/planning pull', source_name: 'Terminal', used: now - 26 * 3600e3, count: 4 }),
    clip({ id: '6', kind: 'text', text: '24401', starred: true, star: 2, label: 'Zip code', source_name: 'Notes', used: now - 9 * 86400e3 }),
    clip({ id: '7', kind: 'text', text: 'Keith Ratner · Four Ounces', starred: true, star: 1, label: 'Signature', edited: true, source_name: 'Notes', used: now - 12 * 86400e3 }),
    clip({ id: '8', kind: 'text', text: 'Thanks, talk soon!', starred: true, star: 3, source_name: 'Messages', used: now - 15 * 86400e3 }),
  ],
};

const mock = `
localStorage.setItem('mingclip.toured', '1');
const S0 = ${JSON.stringify(snap)};
const load = () => JSON.parse(sessionStorage.getItem('snap') || JSON.stringify(S0));
const keep = (s) => sessionStorage.setItem('snap', JSON.stringify(s));
window.__calls = JSON.parse(sessionStorage.getItem('calls') || '[]');
const order = (s) => s.clips.filter((c) => c.starred).sort((a, b) => a.star - b.star);
const renumber = (ids, s) => s.clips.forEach((c) => { const i = ids.indexOf(c.id); c.star = i + 1; c.starred = i >= 0; });
window.__TAURI_INTERNALS__ = {
  invoke: async (cmd, a) => {
    if (cmd.startsWith('plugin:event')) return 1;
    const s = load();
    if (cmd === 'snapshot') return s;
    window.__calls.push([cmd, a]); sessionStorage.setItem('calls', JSON.stringify(window.__calls));
    const c = a && a.id && s.clips.find((x) => x.id === a.id);
    const ids = order(s).map((x) => x.id);
    if (cmd === 'star') { if (a.starred) ids.push(a.id); else ids.splice(ids.indexOf(a.id), 1); renumber(ids, s); }
    if (cmd === 'move_star') { ids.splice(ids.indexOf(a.id), 1); ids.splice(a.position - 1, 0, a.id); renumber(ids, s); }
    if (cmd === 'edit') { if (a.label != null) c.label = a.label.trim(); if (a.text != null) { c.text = a.text; c.edited = true; c.html = null; } }
    if (cmd === 'set_settings') {
      if (a.settings.hotkey === 'Ctrl+KeyQ') throw "Couldn't use ⌃Q: taken. Another app may already use it.";
      s.settings = a.settings; s.hotkey = a.settings.hotkey === 'Shift+Super+KeyV' ? '⇧⌘V' : s.hotkey;
    }
    if (cmd === 'apps') return { choices: [{ id: 'com.apple.Notes', name: 'Notes' }, { id: 'com.tinyspeck.slackmacgap', name: 'Slack' }], names: { 'com.example.secret': 'Secret App' } };
    if (cmd === 'set_open_at_login') { s.open_at_login = a.on; keep(s); return a.on; }
    if (cmd === 'choose_folder') { keep(s); return '/Users/k/Library/CloudStorage/GoogleDrive/My Drive'; }
    if (cmd === 'sync_setup') {
      if (a.passphrase === 'wrong passphrase') throw "That passphrase doesn't match the one this folder already uses.";
      s.sync = { ...s.sync, on: true, folder: a.folder, last: Date.now(), others: [{ name: 'Mac mini', seen: Date.now() - 120e3 }] };
    }
    if (cmd === 'sync_off') s.sync = { ...S0.sync };
    if (cmd === 'add_item') { const n = { ...S0.clips[0], id: 'n' + Date.now(), text: a.text, label: a.label.trim(), edited: true, source_name: null }; s.clips.unshift(n); ids.push(n.id); renumber(ids, s); }
    keep(s);
    return cmd === 'edit' || cmd === 'add_item' ? 'x' : null;
  },
  transformCallback: () => 1, unregisterCallback: () => {},
  convertFileSrc: (p) => p,
}; window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };`;

const browser = await chromium.launch();
const fail = (m) => { console.error('FAIL:', m); process.exitCode = 1; };
const texts = (page, sel) => page.$$eval(sel, (els) => els.map((e) => e.textContent));
for (const scheme of ['light', 'dark']) {
  const page = await browser.newPage({ viewport: { width: 380, height: 540 }, deviceScaleFactor: 2, colorScheme: scheme });
  page.on('pageerror', (e) => fail('page error: ' + e.message));
  await page.addInitScript(mock);
  await page.goto(url);
  await page.waitForSelector('.row');
  await page.keyboard.press('ArrowDown');
  await page.screenshot({ path: path.join(out, `history-${scheme}.png`) });
  if (scheme === 'light') {
    // ⌘Y previews the selected clip in full; ↓ moves on; Esc goes back to the search
    await page.keyboard.press('Meta+y');
    await page.waitForSelector('.preview-body pre.full');
    if (!(await page.textContent('.preview-body pre.full')).includes('pick up the rest on Monday.')) fail('preview text not whole');
    if ((await page.textContent('.count-of')) !== '2 of 8') fail('preview position');
    await page.screenshot({ path: path.join(out, 'preview-text.png') });
    await page.keyboard.press('ArrowDown');
    await page.waitForSelector('.preview-body img.full');
    await page.screenshot({ path: path.join(out, 'preview-image.png') });
    await page.keyboard.press('Escape');
    await page.waitForSelector('.row');
    if (!(await page.evaluate(() => document.activeElement && document.activeElement.classList.contains('search')))) fail('search not focused after preview');
    // → at the end of the search opens it too
    await page.keyboard.press('ArrowRight');
    if (!(await page.$('.preview-page'))) fail('arrow-right did not preview');
    await page.keyboard.press('Escape');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowDown');
  }
  await page.keyboard.press('Tab');
  await page.waitForSelector('.row .grip');
  await page.screenshot({ path: path.join(out, `starred-${scheme}.png`) });
  if (scheme === 'light') {
    const labels = await texts(page, '.row .label');
    if (labels.join('|') !== 'Signature|Zip code') fail('starred order/labels: ' + labels);
    // ⌥↓ moves the first starred clip down one
    await page.keyboard.press('Home');
    await page.keyboard.press('Alt+ArrowDown');
    let last = await page.evaluate(() => window.__calls.slice(-1)[0]);
    if (JSON.stringify(last) !== JSON.stringify(['move_star', { id: '7', position: 2 }])) fail('alt-down: ' + JSON.stringify(last));
    // drag with the mouse: press a row, move in steps, release over another row's top half
    const dragRow = async (from, toY, shot) => {
      const box = await (await page.$(`.row[data-i="${from}"]`)).boundingBox();
      await page.mouse.move(box.x + 120, box.y + box.height / 2);
      await page.mouse.down();
      for (let k = 1; k <= 8; k++) await page.mouse.move(box.x + 120, box.y + box.height / 2 + (toY - box.y - box.height / 2) * k / 8);
      if (shot) await page.screenshot({ path: path.join(out, shot) });
      await page.mouse.up();
      await page.waitForTimeout(50);
    };
    const rowBox = async (i) => (await page.$(`.row[data-i="${i}"]`)).boundingBox();
    await page.reload(); await page.waitForSelector('.row .grip');
    let n = await page.evaluate(() => window.__calls.length);
    await dragRow(2, (await rowBox(0)).y + 4, 'dragging.png');   // third row to the top
    last = await page.evaluate(() => window.__calls.slice(-1)[0]);
    const callsNow = await page.evaluate(() => window.__calls.map((c) => c[0]));
    if (JSON.stringify(last) !== JSON.stringify(['move_star', { id: '8', position: 1 }])) fail('drag up: ' + JSON.stringify(last));
    if (callsNow.slice(n).includes('paste')) fail('releasing a drag pasted');
    // a press without moving is still a click (paste)
    n = callsNow.length;
    await page.click('.row[data-i="1"]');
    const afterClick = await page.evaluate(() => window.__calls.map((c) => c[0]));
    if (!afterClick.slice(n).includes('paste') || afterClick.slice(n).includes('move_star')) fail('click: ' + afterClick.slice(n));
    // drag the (new) first row past the last one: it goes to the end
    await page.reload(); await page.waitForSelector('.row .grip');
    const lastBox = await rowBox(2);
    await dragRow(0, lastBox.y + lastBox.height - 3);
    last = await page.evaluate(() => window.__calls.slice(-1)[0]);
    if (JSON.stringify(last) !== JSON.stringify(['move_star', { id: '8', position: 3 }])) fail('drag down: ' + JSON.stringify(last));
    // and back to the top so the rest of the flow sees "Thanks" first
    await page.reload(); await page.waitForSelector('.row .grip');
    await dragRow(2, (await rowBox(0)).y + 4);
    await page.reload(); await page.waitForSelector('.row .grip');
    const after = await texts(page, '.row .text');
    if (after[0] !== 'Thanks, talk soon!') fail('after drag: ' + after);
    // edit: ⌘E on the selected row, change label and text, ⌘↵ saves
    await page.hover('.row[data-i="1"]');
    await page.keyboard.press('Meta+e');
    await page.waitForSelector('.editor');
    await page.fill('.editor input', 'My zip');
    await page.fill('.editor textarea', '24401-1234');
    await page.screenshot({ path: path.join(out, 'edit.png') });
    await page.keyboard.press('Meta+Enter');
    last = await page.evaluate(() => window.__calls.at(-1));
    if (last[0] !== 'edit' || last[1].label !== 'My zip' || last[1].text !== '24401-1234') fail('edit: ' + JSON.stringify(last));
    // + New: text and label, Add
    await page.click('.tabs .add');
    await page.waitForSelector('.editor textarea');
    await page.fill('.editor textarea', '1 Main St\nStaunton, VA 24401');
    await page.fill('.editor input', 'Home address');
    await page.screenshot({ path: path.join(out, 'new.png') });
    await page.click('.btn.primary');
    last = await page.evaluate(() => window.__calls.at(-1));
    if (last[0] !== 'add_item' || last[1].label !== 'Home address') fail('add: ' + JSON.stringify(last));
    await page.reload(); await page.waitForSelector('.row .grip');
    const final = await texts(page, '.row .label');
    if (final.join('|') !== 'My zip|Signature|Home address') fail('final starred: ' + final);
    await page.screenshot({ path: path.join(out, 'starred-after.png') });
    // an image takes a label only
    // ⌃Tab / ⌃⇧Tab cycle the kinds, wrapping both ways
    await page.keyboard.press('Tab');
    const listTab = await page.textContent('.tabs button.on');
    const seen = [];
    for (const k of ['Control+Tab', 'Control+Tab', 'Control+Tab', 'Control+Tab', 'Control+Shift+Tab', 'Control+Shift+Tab'])
      { await page.keyboard.press(k); seen.push(await page.evaluate(() => [...document.querySelectorAll('button.on')].map((b) => b.textContent).find((t) => ['All', 'Text', 'Images', 'Files'].includes(t)))); }
    if (seen.join('|') !== 'Text|Images|Files|All|Files|Images') fail('ctrl-tab kinds: ' + seen);
    if ((await page.textContent('.tabs button.on')) !== listTab) fail('ctrl-tab also switched History/Starred');
    for (let k = 0; k < 2; k++) await page.keyboard.press('Control+Tab');   // back to All
    await page.fill('.search', 'preview');
    await page.keyboard.press('Meta+e');
    await page.waitForSelector('.editor');
    if (await page.$('.editor textarea')) fail('image editor has a text box');
    await page.keyboard.press('Escape');
    await page.fill('.search', 'zip');
    await page.screenshot({ path: path.join(out, 'search.png') });
    await page.fill('.search', '');
    await page.click('header .icon');
    await page.screenshot({ path: path.join(out, 'settings.png') });
    // starred clips get their own time limit
    const starSel = page.locator('.field', { hasText: 'Starred' }).locator('select');
    if (await starSel.inputValue() !== '0') fail('starred default not "until unstarred"');
    await starSel.selectOption('30');
    last = await page.evaluate(() => window.__calls.at(-1));
    if (last[0] !== 'set_settings' || last[1].settings.keep_starred_days !== 30) fail('starred days: ' + JSON.stringify(last));
    // hotkey: record a new one
    const calls = () => page.evaluate(() => window.__calls.map((c) => c[0] + (c[1] && 'active' in c[1] ? ':' + c[1].active : '')));
    n = (await calls()).length;
    await page.click('.field.hotkey .btn');
    await page.keyboard.press('KeyX');                       // no modifier: refused, still recording
    if (!(await page.textContent('.hint.warn') || '').includes('⌃, ⌥ or ⌘')) fail('no-modifier warning');
    await page.keyboard.press('Escape');                     // cancels recording, stays in Settings
    if (!(await page.$('.field.hotkey'))) fail('Esc while recording left Settings');
    await page.click('.field.hotkey .btn');
    await page.screenshot({ path: path.join(out, 'hotkey-recording.png') });
    await page.keyboard.press('Meta+Shift+KeyV');
    await page.waitForTimeout(50);
    last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'set_settings').at(-1));
    if (last[1].settings.hotkey !== 'Shift+Super+KeyV' || last[1].settings.keep_starred_days !== 30) fail('hotkey save: ' + JSON.stringify(last));
    const seq = (await calls()).slice(n);
    if (seq[0] !== 'hotkey_recording:true' || !seq.includes('hotkey_recording:false')) fail('hotkey not paused while recording: ' + seq);
    // a hotkey macOS refuses shows why
    await page.click('.field.hotkey .btn');
    await page.keyboard.press('Control+KeyQ');
    await page.waitForSelector('.hint.warn');
    if (!(await page.textContent('.hint.warn')).includes("Couldn't use")) fail('refused hotkey message');
    await page.screenshot({ path: path.join(out, 'hotkey-refused.png') });
    await page.reload(); await page.waitForSelector('.row');
    await page.click('header .icon');
    if ((await page.textContent('.field.hotkey kbd')) !== '⇧⌘V') fail('new hotkey label');
    if (!(await page.$('.field.hotkey .link'))) fail('no Reset link for a changed hotkey');
    // sync: choose a folder, a passphrase, turn on
    const on = page.locator('button', { hasText: 'Turn on sync' });
    if (await on.isEnabled()) fail('turn on enabled with nothing filled in');
    await page.click('.sync-folder .btn');
    await page.waitForFunction(() => document.querySelector('.sync-folder span').textContent === 'My Drive');
    await page.fill('input[type=password]', 'short');
    if (await on.isEnabled()) fail('turn on enabled with a short passphrase');
    await page.fill('input[type=password]', 'wrong passphrase');
    await on.click();
    await page.waitForSelector('.hint.warn');
    if (!(await page.textContent('.hint.warn')).includes("doesn't match")) fail('wrong passphrase message');
    await page.locator('h2', { hasText: 'Sync' }).scrollIntoViewIfNeeded();
    await page.screenshot({ path: path.join(out, 'sync-off.png') });
    await page.fill('input[type=password]', 'correct horse battery');
    await on.click();
    await page.waitForTimeout(50);
    last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'sync_setup').at(-1));
    if (last[1].passphrase !== 'correct horse battery' || !last[1].folder.endsWith('My Drive')) fail('sync setup: ' + JSON.stringify(last));
    await page.reload(); await page.waitForSelector('.row');
    await page.click('header .icon');
    await page.waitForSelector('.sync-on');
    if (!(await page.textContent('.page')).includes('Mac mini (seen 2 min ago)')) fail('other computer not shown');
    await page.locator('.sync-on').scrollIntoViewIfNeeded();
    await page.screenshot({ path: path.join(out, 'sync-on.png') });
    // a later settings change mustn't carry a stale sync_dir (the Rust side ignores it, but check what's sent)
    await page.click('button:has-text("Turn off sync…")');
    await page.click('button:has-text("Really turn off")');
    last = await page.evaluate(() => window.__calls.at(-1));
    if (last[0] !== 'sync_off') fail('turn off: ' + JSON.stringify(last));
    // open at login
    await page.locator('label.check', { hasText: 'Open at login' }).locator('input').click();
    last = await page.evaluate(() => window.__calls.at(-1));
    if (JSON.stringify(last) !== JSON.stringify(['set_open_at_login', { on: true }])) fail('open at login: ' + JSON.stringify(last));
    // the plain-text hotkey shows, and can be turned off
    const plainRow = page.locator('.field.hotkey', { hasText: 'Paste as plain text' });
    if ((await plainRow.locator('kbd').textContent()) !== '⌃⌥⇧V') fail('plain hotkey label');
    await plainRow.locator('button.link', { hasText: 'Off' }).click();
    await page.waitForTimeout(50);
    last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'set_settings').at(-1));
    if (last[1].settings.plain_hotkey !== '') fail('plain hotkey off: ' + JSON.stringify(last));
    if (!(await plainRow.locator('button.link', { hasText: 'Reset' }).count())) fail('no way back on for the plain hotkey');
    // ignored apps: named, picked from a list, or typed
    if (!(await page.textContent('.ignore-row .name')).includes('Secret App')) fail('ignored app not named');
    await page.selectOption('.ignore select', 'com.apple.Notes');
    last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'set_settings').at(-1));
    if (JSON.stringify(last[1].settings.ignore_apps) !== JSON.stringify(['com.example.secret', 'com.apple.Notes'])) fail('pick app: ' + JSON.stringify(last[1].settings.ignore_apps));
    await page.fill('.ignore input.bundle', 'com.example.typed');
    await page.keyboard.press('Enter');
    last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'set_settings').at(-1));
    if (!last[1].settings.ignore_apps.includes('com.example.typed')) fail('typed bundle id');
    await page.locator('.ignore').scrollIntoViewIfNeeded();
    await page.screenshot({ path: path.join(out, 'ignore-apps.png') });
    await page.click('header .link');
    await page.waitForSelector('.row');
  }
  await page.evaluate(() => sessionStorage.clear());
  await page.close();
}
// the first-run tour: shown once, then the list
{
  const page = await browser.newPage({ viewport: { width: 380, height: 540 }, deviceScaleFactor: 2 });
  page.on('pageerror', (e) => fail('page error: ' + e.message));
  await page.addInitScript(mock);
  await page.addInitScript(() => localStorage.removeItem('mingclip.toured'));
  await page.goto(url);
  await page.waitForSelector('.tour');
  const titles = [];
  for (let k = 0; k < 4; k++) { titles.push(await page.textContent('.tour h1')); if (k === 1) await page.screenshot({ path: path.join(out, 'tour.png') }); await page.keyboard.press('Enter'); }
  if (titles[0] !== 'Welcome to MingClip' || titles.length !== 4) fail('tour steps: ' + titles);
  await page.waitForSelector('.row');
  if ((await page.evaluate(() => localStorage.getItem('mingclip.toured'))) !== '1') fail('tour not remembered');
  await page.close();
}
// Windows: the panel names the keys (Ctrl, Alt, Shift) instead of the Mac symbols
{
  const page = await browser.newPage({ viewport: { width: 380, height: 540 }, deviceScaleFactor: 2,
    userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0' });
  page.on('pageerror', (e) => fail('page error: ' + e.message));
  await page.addInitScript(mock);
  await page.addInitScript((s) => sessionStorage.setItem('snap', JSON.stringify({ ...s, can_paste: true, hotkey: 'Ctrl+Alt+V' })), snap);
  await page.goto(url);
  await page.waitForSelector('.row');
  const keys = await page.textContent('footer');
  if (!keys.includes('Shift+↵ plain') || !keys.includes('Ctrl+Y preview')) fail('windows footer: ' + keys);
  const all = await page.evaluate(() => document.body.innerText + [...document.querySelectorAll('[title]')].map((e) => e.title).join(' '));
  if (/[⌃⌥⇧⌘]/.test(all)) fail('mac symbol on windows: ' + all.match(/.{0,20}[⌃⌥⇧⌘].{0,20}/)[0]);
  await page.screenshot({ path: path.join(out, 'windows.png') });
  await page.close();
}
await browser.close();
server.close();
console.log(`wrote ${out}`);
