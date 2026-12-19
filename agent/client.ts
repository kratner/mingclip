/* agent/client.ts — talks to the running MingClip over its agent socket (src-tauri/src/agent.rs): one JSON request
   per line, one reply per line. MINGCLIP_SOCKET overrides the path (the tests use a fake app). */
import { connect } from 'node:net';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const socketPath = () =>
  process.env.MINGCLIP_SOCKET ?? join(homedir(), 'Library/Application Support/live.fourounces.mingclip/agent.sock');

export function call(cmd: string, args: Record<string, unknown> = {}): Promise<any> {
  return new Promise((resolve, reject) => {
    const sock = connect(socketPath());
    let buf = '';
    const timer = setTimeout(() => { sock.destroy(); reject(new Error('MingClip did not answer within 5 s')); }, 5000);
    sock.on('connect', () => sock.write(JSON.stringify({ cmd, args }) + '\n'));
    sock.on('data', (d) => {
      buf += d.toString();
      const nl = buf.indexOf('\n');
      if (nl < 0) return;
      clearTimeout(timer);
      sock.end();
      try {
        const r = JSON.parse(buf.slice(0, nl));
        r.ok ? resolve(r.result) : reject(new Error(r.error));
      } catch (e) { reject(e); }
    });
    sock.on('error', (e: NodeJS.ErrnoException) => {
      clearTimeout(timer);
      reject(e.code === 'ENOENT' || e.code === 'ECONNREFUSED'
        ? new Error('MingClip is not running. Open it (it lives in the menu bar) and try again.')
        : e);
    });
  });
}
