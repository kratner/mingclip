#!/usr/bin/env node
/* agent/cli.ts — `mingclip`, the command line. Everything comes from tools.ts. */
import { runCli } from './kit/cli.ts';
import { TOOLS } from './tools.ts';

await runCli({
  bin: 'mingclip', tools: TOOLS,
  intro: `mingclip — your clipboard history from the terminal. MingClip must be running (${process.platform === 'win32' ? 'tray' : 'menu bar'}).`,
  footer: 'Examples:\n  mingclip recent --limit 5\n  mingclip search invoice\n  mingclip get <id>\n  mingclip copy <id> --plain',
});
