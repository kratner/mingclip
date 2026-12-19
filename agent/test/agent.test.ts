/* agent/test/agent.test.ts — the CLI and MCP server against a fake MingClip (a socket answering like agent.rs).
   Run: npm test (in agent/). The live app is checked by hand; see the README. */
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { createServer, type Server } from 'node:net';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { runCommand } from '../kit/cli.ts';
import { startMcp } from '../kit/testing.ts';
import { TOOLS } from '../tools.ts';

const dir = mkdtempSync(join(tmpdir(), 'mingclip-'));
const sock = join(dir, 'agent.sock');
process.env.MINGCLIP_SOCKET = sock;
const seen: any[] = [];
const clip = { id: 'a1', kind: 'text', text: 'hello world', files: [], source: 'Safari', copied: Date.now(), pinned: false };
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
          : req.cmd === 'clip.pin' ? { ok: true, result: { ...clip, pinned: req.args.pinned } }
          : req.cmd === 'status' ? { ok: true, result: { version: '0.1.0', clips: 1, paused: false } }
          : { ok: true, result: req.cmd.startsWith('clips.') ? [clip] : clip };
        s.write(JSON.stringify(reply) + '\n');
      }
    });
  });
  await new Promise<void>((r) => server.listen(sock, r));
});
after(() => { server.close(); rmSync(dir, { recursive: true, force: true }); });

const cli = { bin: 'mingclip', tools: TOOLS, intro: 'mingclip' };

test('CLI: search sends the words as the query; pin --unpin sends pinned false', async () => {
  assert.match(await runCommand(cli, ['search', 'hello', 'there', '--limit', '3']), /a1 {2}hello world {2}\(Safari, just now\)/);
  assert.deepEqual(seen.at(-1), { cmd: 'clips.search', args: { query: 'hello there', limit: 3 } });
  assert.equal(await runCommand(cli, ['pin', 'a1', '--unpin']), 'Unpinned a1');
  assert.deepEqual(seen.at(-1).args, { id: 'a1', pinned: false });
  await assert.rejects(runCommand(cli, ['get', 'zz']), /no clip with that id/);
});

test('MCP: tools are listed with the right read-only flags and answer', async () => {
  const m = await startMcp(new URL('../mcp.ts', import.meta.url), { MINGCLIP_SOCKET: sock });
  try {
    const tools = Object.fromEntries((await m.tools()).map((t) => [t.name, t.readOnly]));
    assert.deepEqual(tools, {
      mingclip_clips_recent: true, mingclip_clips_search: true, mingclip_clip_get: true,
      mingclip_clip_pin: false, mingclip_clip_copy: false, mingclip_status: true,
    });
    const r = await m.call('mingclip_clips_recent', { limit: 1 });
    assert.equal(r.json[0].text, 'hello world');
    assert.equal((await m.call('mingclip_clip_get', { id: 'zz' })).isError, true);
  } finally { await m.close(); }
});

test('a clear message when MingClip is not running', async () => {
  const old = process.env.MINGCLIP_SOCKET;
  process.env.MINGCLIP_SOCKET = join(dir, 'nothing.sock');
  try { await assert.rejects(runCommand(cli, ['status']), /MingClip is not running/); }
  finally { process.env.MINGCLIP_SOCKET = old; }
});
