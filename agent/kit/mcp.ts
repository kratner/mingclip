/* four-ounces-agent kit v0.1.2 · kit/mcp.ts
   Serves the tool registry as an MCP server over stdio (how Claude Code and other MCP clients start it).
   Each tool's result is returned as JSON text; an error comes back as a tool error with its message, not a crash.
   Vendored copy: edit it in kratner/four-ounces-agent. */
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { mcpName, type Tool } from './tool.ts';

export interface McpOptions {
  /** Server name and the default tool-name prefix, e.g. social-hub → social_hub_posts_list. */
  name: string;
  version?: string;
  /** Tool-name prefix if it differs from the name (dashes become underscores either way). */
  prefix?: string;
  /** Told to the agent when it connects: what this is, where to start, what needs a person's go-ahead. */
  instructions: string;
  tools: Tool[];
}

const READ = { readOnlyHint: true, openWorldHint: true };
const WRITE = { readOnlyHint: false, destructiveHint: false, openWorldHint: true };

export function buildServer(o: McpOptions): McpServer {
  const server = new McpServer({ name: o.name, version: o.version ?? '1.0.0' }, { instructions: o.instructions });
  const prefix = (o.prefix ?? o.name).replace(/-/g, '_');
  for (const t of o.tools) {
    const name = mcpName(t, prefix);
    if (!name) continue;
    server.registerTool(name, {
      title: t.title, description: t.description, inputSchema: t.input,
      annotations: t.readOnly ? READ : WRITE,
    }, async (args: any) => {
      try { return { content: [{ type: 'text' as const, text: JSON.stringify(await t.run(args ?? {}), null, 2) }] }; }
      catch (e) { return { content: [{ type: 'text' as const, text: `Error: ${(e as Error).message}` }], isError: true }; }
    });
  }
  return server;
}

/** The MCP entry point: `await serveMcp({...})` at the bottom of agent/mcp.ts. */
export async function serveMcp(o: McpOptions): Promise<void> {
  await buildServer(o).connect(new StdioServerTransport());
}
