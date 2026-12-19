/* agent/tools.ts — everything an agent (or the `mingclip` command) can do with MingClip. One list; the CLI and the MCP
   server are both generated from it by the four-ounces-agent kit (agent/kit/). Every tool asks the running app. */
import { z } from 'zod';
import { tool, short } from './kit/tool.ts';
import { call } from './client.ts';

const kind = z.enum(['text', 'image', 'files']).optional().describe('Only this kind of clip');

const ago = (ms: number) => {
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s < 60) return 'just now';
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} d ago`;
};

const line = (c: any) => {
  const what = c.kind === 'image' ? `[image ${c.width}×${c.height}] ${c.image}`
    : c.kind === 'files' ? `[files] ${c.files.join(', ')}` : short(c.text, 80);
  return `${c.pinned ? '★' : ' '} ${c.id}  ${what}  (${[c.source, ago(c.copied)].filter(Boolean).join(', ')})`;
};
const list = (cs: any[]) => (cs.length ? cs.map(line).join('\n') : 'No clips.');

export const TOOLS = [
  tool({
    name: 'clips.recent', title: 'Recent clips', readOnly: true, aliases: ['recent', 'ls'],
    description: 'What was copied most recently, newest first (pinned and unpinned together). Text over 2,000 ' +
      'characters is cut (truncated: true); clip.get has all of it. Images come as a PNG file path.',
    input: { limit: z.number().int().min(1).max(200).default(10), kind, pinned: z.boolean().optional().describe('Only pinned clips') },
    run: (a) => call('clips.recent', a),
    text: list,
  }),
  tool({
    name: 'clips.search', title: 'Search clips', readOnly: true, rest: 'query', aliases: ['search'],
    description: 'Clips containing every word of the query (any case), in the text, file paths or the app copied from. Newest first.',
    input: { query: z.string().min(1), limit: z.number().int().min(1).max(200).default(10), kind },
    run: (a) => call('clips.search', a),
    text: list,
  }),
  tool({
    name: 'clip.get', title: 'Get a clip', readOnly: true, positional: ['id'], aliases: ['get'],
    description: 'One clip in full, by id (from clips.recent or clips.search).',
    input: { id: z.string().min(1) },
    run: (a) => call('clip.get', a),
    text: (c) => (c.kind === 'text' ? c.text : line(c)),
  }),
  tool({
    name: 'clip.pin', title: 'Pin or unpin a clip', readOnly: false, positional: ['id'], aliases: ['pin'],
    description: 'Pins a clip so it stays (pinned clips skip the time limits and the size cap), or unpins it with pinned: false.',
    input: { id: z.string().min(1), pinned: z.boolean().default(true) },
    flags: { unpin: { field: 'pinned', value: false } },
    run: (a) => call('clip.pin', a),
    text: (c) => `${c.pinned ? 'Pinned' : 'Unpinned'} ${c.id}`,
  }),
  tool({
    name: 'clip.copy', title: 'Copy a clip to the clipboard', readOnly: false, positional: ['id'], aliases: ['copy'],
    description: 'Puts a clip back on the system clipboard (replacing what is there) and moves it to the top of the ' +
      'history. plain: true drops formatting. Does not paste: the person presses ⌘V.',
    input: { id: z.string().min(1), plain: z.boolean().default(false) },
    run: (a) => call('clip.copy', a),
    text: (c) => `Copied ${c.id} to the clipboard`,
  }),
  tool({
    name: 'status', title: 'MingClip status', readOnly: true,
    description: 'Whether MingClip is running, its version, how many clips it holds, whether capture is paused, and its settings.',
    input: {},
    run: () => call('status'),
    text: (s) => `MingClip ${s.version}: ${s.clips} clips${s.paused ? ', capture paused' : ''}`,
  }),
];
