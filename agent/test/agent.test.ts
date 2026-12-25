/* agent/test/agent.test.ts — the CLI and MCP server against a fake MingClip (a socket answering like agent.rs).
   Run: npm test (in agent/). The live app is checked by hand; see the README. */
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { createServer, type Server } from 'node:net';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { runCommand } from '../kit/cli.ts';
import { startMcp } from '../kit/testing.ts';
import { TOOLS } from '../tools.ts';

const dir = mkdtempSync(join(tmpdir(), 'mingclip-'));
// Windows can't listen on a socket file in a temp folder (EACCES); node's named pipes take the same net API.
const pipe = (name: string) => process.platform === 'win32'
  ? `\\\\.\\pipe\\mingclip-test-${process.pid}-${name}` : join(dir, `${name}.sock`);
const sock = pipe('agent');
process.env.MINGCLIP_SOCKET = sock;
const seen: any[] = [];
const clip = { id: 'a1', kind: 'text', text: 'hello world', files: [], source: 'Safari', copied: Date.now(), starred: false, star: 0, label: '' };
let server: Server;

before(async () => {
  server = createServer((s) => {
    let buf = '';
    s.on('data', (d) => {
      buf += d;
      let nl;
      while ((nl = buf.indexOf('\n')) >= 0) {
        const req = JSON.parse(buf.slice(0, nl)); buf = buf.slice(nl + 1);
        seen.push(req);
        const reply = req.cmd === 'clip.get' && req.args.id !== 'a1' ? { ok: false, error: 'no clip with that id' }
          : req.cmd === 'clip.star' ? { ok: true, result: { ...clip, starred: req.args.starred } }
          : req.cmd === 'clip.edit' || req.cmd === 'clip.add' ? { ok: true, result: { ...clip, label: req.args.label ?? '' } }
          : req.cmd === 'clip.move' ? { ok: true, result: { ...clip, starred: true, star: req.args.position } }
          : req.cmd.startsWith('sync.') ? { ok: true, result: { on: req.cmd !== 'sync.off', folder: '/f', name: 'Mac A', last: 1, error: null, unreadable: 0, others: [{ name: 'Mac B', seen: Date.now() }] } }
          : req.cmd === 'status' ? { ok: true, result: { version: '0.1.0', clips: 1, paused: false } }
          : { ok: true, result: req.cmd.startsWith('clips.') ? [clip] : clip };
        s.write(JSON.stringify(reply) + '\n');
      }
    });
  });
  await new Promise<void>((r, j) => { server.once('error', j); server.listen(sock, r); });
});
after(() => { server.close(); rmSync(dir, { recursive: true, force: true }); });

const cli = { bin: 'mingclip', tools: TOOLS, intro: 'mingclip' };

test('CLI: search sends the words as the query; star --unstar sends starred false', async () => {
  assert.match(await runCommand(cli, ['search', 'hello', 'there', '--limit', '3']), /a1 {2}hello world {2}\(Safari, just now\)/);
  assert.deepEqual(seen.at(-1), { cmd: 'clips.search', args: { query: 'hello there', limit: 3 } });
  assert.equal(await runCommand(cli, ['star', 'a1', '--unstar']), 'Unstarred a1');
  assert.deepEqual(seen.at(-1), { cmd: 'clip.star', args: { id: 'a1', starred: false } });
  await assert.rejects(runCommand(cli, ['get', 'zz']), /no clip with that id/);
});

test('MCP: tools are listed with the right read-only flags and answer', async () => {
  const m = await startMcp(new URL('../mcp.ts', import.meta.url), { MINGCLIP_SOCKET: sock });
  try {
    const tools = Object.fromEntries((await m.tools()).map((t) => [t.name, t.readOnly]));
    assert.deepEqual(tools, {
      mingclip_clips_recent: true, mingclip_clips_search: true, mingclip_clip_get: true,
      mingclip_clips_starred: true, mingclip_clip_star: false, mingclip_clip_move: false, mingclip_clip_edit: false,
      mingclip_clip_add: false, mingclip_clip_copy: false, mingclip_sync_status: true, mingclip_sync_setup: false, mingclip_sync_now: false,
      mingclip_sync_off: false, mingclip_status: true,
    });
    const r = await m.call('mingclip_clips_recent', { limit: 1 });
    assert.equal(r.json[0].text, 'hello world');
    assert.equal((await m.call('mingclip_clip_get', { id: 'zz' })).isError, true);
  } finally { await m.close(); }
});

test('a clear message when MingClip is not running', async () => {
  const old = process.env.MINGCLIP_SOCKET;
  process.env.MINGCLIP_SOCKET = pipe('nothing');
  try { await assert.rejects(runCommand(cli, ['status']), /MingClip is not running/); }
  finally { process.env.MINGCLIP_SOCKET = old; }
});

test('CLI: edit, add and move send what the app expects', async () => {
  assert.equal(await runCommand(cli, ['edit', 'a1', '--label', 'Greeting', '--text', 'hello there']), 'Saved a1 (Greeting)');
  assert.deepEqual(seen.at(-1), { cmd: 'clip.edit', args: { id: 'a1', label: 'Greeting', text: 'hello there' } });
  assert.equal(await runCommand(cli, ['add', '1', 'Main', 'St', '--label', 'Home']), 'Added a1 (Home) to Starred');
  assert.deepEqual(seen.at(-1), { cmd: 'clip.add', args: { text: '1 Main St', label: 'Home' } });
  assert.equal(await runCommand(cli, ['move', 'a1', '2']), 'Moved a1 to 2');
  assert.deepEqual(seen.at(-1), { cmd: 'clip.move', args: { id: 'a1', position: 2 } });
  assert.match(await runCommand(cli, ['starred']), /a1 {2}hello world/);
  assert.deepEqual(seen.at(-1), { cmd: 'clips.starred', args: {} });
});

test('CLI: sync setup takes the passphrase from the environment, and status names the other computers', async () => {
  process.env.MINGCLIP_SYNC_PASSPHRASE = 'correct horse';
  try {
    const out = await runCommand(cli, ['sync.setup', '--folder', '/f']);
    assert.deepEqual(seen.at(-1), { cmd: 'sync.setup', args: { folder: '/f', passphrase: 'correct horse' } });
    assert.match(out, /Other computers: Mac B \(seen just now\)/);
  } finally { delete process.env.MINGCLIP_SYNC_PASSPHRASE; }
  assert.equal(await runCommand(cli, ['sync.off']), 'Sync is off.');
});

test('Windows-style port file: the request goes to 127.0.0.1 with the token', async () => {
  const got: any[] = [];
  const tcp = createServer((s) => s.on('data', (d) => {
    const req = JSON.parse(d.toString().trim()); got.push(req);
    s.write(JSON.stringify(req.token === 'tok123' ? { ok: true, result: { version: 'w', clips: 2, paused: false } } : { ok: false, error: 'wrong or missing token' }) + '\n');
  }));
  await new Promise<void>((r) => tcp.listen(0, '127.0.0.1', r));
  const port = (tcp.address() as any).port;
  const file = join(dir, 'agent.port');
  writeFileSync(file, `${port}\ntok123\n`);
  const saved = process.env.MINGCLIP_SOCKET;
  delete process.env.MINGCLIP_SOCKET;
  process.env.MINGCLIP_PORT_FILE = file;
  try {
    const { call } = await import('../client.ts');
    assert.equal((await call('status')).clips, 2);
    assert.deepEqual(got.at(-1), { cmd: 'status', args: {}, token: 'tok123' });
    process.env.MINGCLIP_PORT_FILE = join(dir, 'missing.port');
    await assert.rejects(call('status'), /MingClip is not running/);
  } finally {
    process.env.MINGCLIP_SOCKET = saved;
    delete process.env.MINGCLIP_PORT_FILE;
    tcp.close();
  }
});
