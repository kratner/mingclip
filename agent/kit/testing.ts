/* four-ounces-agent kit v0.1.3 · kit/testing.ts
   Test harness: starts an app's MCP server over stdio exactly as an MCP client does, so a test can list its tools and
   call them. Use with node:test. Vendored copy: edit it in kratner/four-ounces-agent. */
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';
import { fileURLToPath } from 'node:url';

export interface McpHarness {
  client: Client;
  /** Every tool: name, read-only flag. */
  tools(): Promise<{ name: string; readOnly: boolean }[]>;
  /** Calls a tool; text is its JSON (or the error message), json is that text parsed when it parses. */
  call(name: string, args?: Record<string, unknown>): Promise<{ isError: boolean; text: string; json: any }>;
  close(): Promise<void>;
}

/** Starts `node <mcpPath>` with the given environment added to this process's. */
export async function startMcp(mcpPath: string | URL, env: Record<string, string> = {}): Promise<McpHarness> {
  // fileURLToPath, not .pathname: on Windows .pathname is "/C:/...", which node can't open.
  const path = mcpPath instanceof URL ? fileURLToPath(mcpPath) : mcpPath;
  const client = new Client({ name: 'four-ounces-agent-test', version: '1' });
  await client.connect(new StdioClientTransport({
    command: process.execPath, args: ['--no-warnings', path],
    env: { ...process.env, ...env } as Record<string, string>,
  }));
  return {
    client,
    async tools() {
      const { tools } = await client.listTools();
      return tools.map((t) => ({ name: t.name, readOnly: t.annotations?.readOnlyHint === true }));
    },
    async call(name, args = {}) {
      const r: any = await client.callTool({ name, arguments: args });
      const text = r.content?.[0]?.text ?? '';
      let json: any; try { json = JSON.parse(text); } catch { json = undefined; }
      return { isError: !!r.isError, text, json };
    },
    close: () => client.close(),
  };
}
