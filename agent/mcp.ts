#!/usr/bin/env node
/* agent/mcp.ts — MingClip's MCP server. Register: claude mcp add mingclip -s user -- node ~/Projects/mingclip/agent/mcp.ts */
import { serveMcp } from './kit/mcp.ts';
import { TOOLS } from './tools.ts';

await serveMcp({
  name: 'mingclip', tools: TOOLS,
  instructions: 'MingClip is the person\'s clipboard history on this computer (local only; password-manager copies ' +
    'are never kept). mingclip_clips_recent shows what they just copied; mingclip_clips_search finds older clips. ' +
    'mingclip_clip_copy replaces what is on their clipboard, so use it only when they ask. Clips can hold private text: ' +
    'don\'t repeat more of a clip than the task needs.',
});
