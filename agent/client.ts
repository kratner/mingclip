/* agent/client.ts — talks to the running MingClip over its agent socket (src-tauri/src/agent.rs): one JSON request
   per line, one reply per line. MINGCLIP_SOCKET overrides the path (the tests use a fake app).
   Windows: MingClip listens on 127.0.0.1 and writes "<port>\n<token>\n" to agent.port in its data folder; every
   request carries the token. MINGCLIP_PORT_FILE overrides that file's path. */
import { connect, type Socket } from 'node:net';
import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const windows = process.platform === 'win32';
const where = windows ? 'the tray' : 'the menu bar';

export const socketPath = () =>
  process.env.MINGCLIP_SOCKET ?? join(homedir(), 'Library/Application Support/live.fourounces.mingclip/agent.sock');

export const portFile = () =>
  process.env.MINGCLIP_PORT_FILE ??
  join(process.env.APPDATA ?? join(homedir(), 'AppData/Roaming'), 'live.fourounces.mingclip/agent.port');

/** Where to connect, and the token to send (Windows only). */
function target(): { open: () => Socket; token?: string } {
  if (!process.env.MINGCLIP_SOCKET && (windows || process.env.MINGCLIP_PORT_FILE)) {
    let text: string;
    try { text = readFileSync(portFile(), 'utf8'); } catch { throw notRunning(); }
    const [port, token] = text.split('\n').map((s) => s.trim());
    return { open: () => connect(Number(port), '127.0.0.1'), token };
  }
  return { open: () => connect(socketPath()) };
}

const notRunning = () => new Error(`MingClip is not running. Open it (it lives in ${where}) and try again.`);

export function call(cmd: string, args: Record<string, unknown> = {}): Promise<any> {
  return new Promise((resolve, reject) => {
    let t: ReturnType<typeof target>;
    try { t = target(); } catch (e) { return reject(e); }
    const sock = t.open();
    let buf = '';
    const timer = setTimeout(() => { sock.destroy(); reject(new Error('MingClip did not answer within 5 s')); }, 5000);
    sock.on('connect', () => sock.write(JSON.stringify(t.token ? { cmd, args, token: t.token } : { cmd, args }) + '\n'));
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
      reject(e.code === 'ENOENT' || e.code === 'ECONNREFUSED' ? notRunning() : e);
    });
  });
}
