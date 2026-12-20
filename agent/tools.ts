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
  const label = c.label ? `${c.label}: ` : '';
  return `${c.starred ? '★' : ' '} ${c.id}  ${label}${what}  (${[c.source, ago(c.copied)].filter(Boolean).join(', ')})`;
};
const syncText = (s: any) => {
  if (!s.on) return 'Sync is off.';
  const others = s.others.length
    ? s.others.map((o: any) => `${o.name} (seen ${ago(o.seen)})`).join(', ')
    : 'none yet';
  return [`Syncing the Starred list through ${s.folder} as ${s.name}.`, `Other computers: ${others}.`,
    s.error ? `Problem: ${s.error}` : '', s.unreadable ? `${s.unreadable} file(s) couldn't be read.` : '']
    .filter(Boolean).join('\n');
};
const list = (cs: any[]) => (cs.length ? cs.map(line).join('\n') : 'No clips.');

export const TOOLS = [
  tool({
    name: 'clips.recent', title: 'Recent clips', readOnly: true, aliases: ['recent', 'ls'],
    description: 'What was copied most recently, newest first (starred and not together). Text over 2,000 ' +
      'characters is cut (truncated: true); clip.get has all of it. Images come as a PNG file path.',
    input: { limit: z.number().int().min(1).max(200).default(10), kind, starred: z.boolean().optional().describe('Only starred clips') },
    run: (a) => call('clips.recent', a),
    text: list,
  }),
  tool({
    name: 'clips.search', title: 'Search clips', readOnly: true, rest: 'query', aliases: ['search'],
    description: 'Clips containing every word of the query (any case), in the label, text, file paths or the app copied from. Newest first.',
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
    name: 'clips.starred', title: 'Starred clips', readOnly: true, aliases: ['starred'],
    description: 'The Starred list: clips the person keeps for frequent use, in the order they set (star: 1 = first), ' +
      'each with its label. Text over 2,000 characters is cut, as in clips.recent.',
    input: { kind },
    run: (a) => call('clips.starred', a),
    text: list,
  }),
  tool({
    name: 'clip.star', title: 'Star or unstar a clip', readOnly: false, positional: ['id'], aliases: ['star', 'pin'],
    description: 'Stars a clip (it goes to the end of the Starred list and is kept until unstarred, past the time ' +
      'limits and the size cap), or unstars it with starred: false.',
    input: { id: z.string().min(1), starred: z.boolean().default(true) },
    flags: { unstar: { field: 'starred', value: false } },
    run: (a) => call('clip.star', a),
    text: (c) => `${c.starred ? 'Starred' : 'Unstarred'} ${c.id}`,
  }),
  tool({
    name: 'clip.move', title: 'Move a starred clip', readOnly: false, positional: ['id', 'position'], aliases: ['move'],
    description: 'Moves a starred clip to a position in the Starred list (1 = first; past the end = last).',
    input: { id: z.string().min(1), position: z.coerce.number().int().min(1) },
    run: (a) => call('clip.move', a),
    text: (c) => `Moved ${c.id} to ${c.star}`,
  }),
  tool({
    name: 'clip.edit', title: 'Edit a clip', readOnly: false, positional: ['id'], aliases: ['edit'],
    description: 'Changes a clip\'s label, its text, or both. Only text clips take new text (edited text is plain: ' +
      'the copied formatting is dropped); images and files take a label. An empty label removes it.',
    input: { id: z.string().min(1), label: z.string().max(200).optional(), text: z.string().min(1).optional() },
    run: (a) => call('clip.edit', a),
    text: (c) => `Saved ${c.id}${c.label ? ` (${c.label})` : ''}`,
  }),
  tool({
    name: 'clip.add', title: 'Add a starred item', readOnly: false, rest: 'text', aliases: ['add'],
    description: 'Adds text the person wants to keep for frequent use (not something copied) to the end of the ' +
      'Starred list, with an optional label. Text already in the history is starred and labelled instead of repeated.',
    input: { text: z.string().min(1), label: z.string().max(200).optional() },
    run: (a) => call('clip.add', a),
    text: (c) => `Added ${c.id}${c.label ? ` (${c.label})` : ''} to Starred`,
  }),
  tool({
    name: 'clip.copy', title: 'Copy a clip to the clipboard', readOnly: false, positional: ['id'], aliases: ['copy'],
    description: 'Puts a clip back on the system clipboard (replacing what is there) and moves it to the top of the ' +
      'history. plain: true drops formatting. Does not paste: the person presses ⌘V (Ctrl+V on Windows).',
    input: { id: z.string().min(1), plain: z.boolean().default(false) },
    run: (a) => call('clip.copy', a),
    text: (c) => `Copied ${c.id} to the clipboard`,
  }),
  tool({
    name: 'sync.status', title: 'Sync status', readOnly: true, aliases: ['sync'],
    description: 'Whether the Starred list syncs between computers, through which folder, which other computers ' +
      'share it and when each was last seen, and any problem (folder missing, unreadable files).',
    input: {},
    run: () => call('sync.status'),
    text: syncText,
  }),
  tool({
    name: 'sync.setup', title: 'Turn on sync', readOnly: false,
    description: 'Syncs the Starred list (text items, labels, order) through a folder the computers all sync ' +
      '(Google Drive, iCloud Drive, Dropbox), encrypted with a passphrase (8+ characters). The first computer ' +
      'starts the sync; the others join with the same folder and passphrase. Only the person should choose the ' +
      'passphrase. From the command line, pass it in MINGCLIP_SYNC_PASSPHRASE rather than --passphrase so it ' +
      'stays out of the process list.',
    input: { folder: z.string().min(1).describe('The folder to sync through'), passphrase: z.string().optional() },
    run: (a) => call('sync.setup', { folder: a.folder, passphrase: a.passphrase ?? process.env.MINGCLIP_SYNC_PASSPHRASE ?? '' }),
    text: syncText,
  }),
  tool({
    name: 'sync.now', title: 'Sync now', readOnly: false,
    description: 'Runs a sync round now instead of waiting the few seconds for the next one.',
    input: {},
    run: () => call('sync.now'),
    text: syncText,
  }),
  tool({
    name: 'sync.off', title: 'Turn off sync', readOnly: false,
    description: 'Stops syncing on this computer: forgets the key and takes its file out of the folder. The Starred ' +
      'list stays as it is here and on the other computers.',
    input: {},
    run: () => call('sync.off'),
    text: syncText,
  }),
  tool({
    name: 'status', title: 'MingClip status', readOnly: true,
    description: 'Whether MingClip is running, its version, how many clips it holds, whether capture is paused, and its settings.',
    input: {},
    run: () => call('status'),
    text: (s) => `MingClip ${s.version}: ${s.clips} clips${s.paused ? ', capture paused' : ''}`,
  }),
];
