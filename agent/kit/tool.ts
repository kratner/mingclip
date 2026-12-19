/* four-ounces-agent kit v0.1.2 · kit/tool.ts
   The tool registry: describe each thing an agent may do once, and the kit builds both the CLI command and the MCP tool
   from it, so the two can't drift apart. Vendored copy: edit it in kratner/four-ounces-agent, then run bin/vendor. */
import type { z } from 'zod';

export interface Tool<S extends z.ZodRawShape = z.ZodRawShape> {
  /** Dotted CLI name, e.g. posts.list. The CLI also accepts it as two words ("posts list"). */
  name: string;
  title: string;
  description: string;
  /** true: reads only. false: changes something (the MCP tool is marked as a write). */
  readOnly: boolean;
  /** Zod fields for the input. CLI flags come from these (--account-id for account_id). */
  input: S;
  run: (args: z.infer<z.ZodObject<S>>) => Promise<unknown>;
  /** Human-readable CLI output. --json and MCP return the data as JSON instead. Default: JSON. */
  text?: (data: any) => string;

  /** MCP tool name. Default: <prefix>_<name with dots as underscores>. false: CLI only. */
  mcp?: string | false;
  /** Other CLI names for this command, e.g. ['needs'] for needs.you. */
  aliases?: string[];
  /** CLI: bare arguments fill these fields, in order. */
  positional?: (keyof S & string)[];
  /** CLI: this field takes every remaining bare word, joined with spaces (free text such as a comment). */
  rest?: keyof S & string;
  /** CLI: extra flags. A flag maps to a field; with `value` it is a switch that sets that value.
      e.g. { m: { field: 'message' }, 'not-planned': { field: 'reason', value: 'not_planned' } } */
  flags?: Record<string, { field: keyof S & string; value?: unknown }>;
}

/** Declares a tool with its input types checked against its schema. */
export const tool = <S extends z.ZodRawShape>(t: Tool<S>) => t as unknown as Tool;

/** Looks a tool up by CLI name or alias. */
export const findTool = (tools: Tool[], name: string) => tools.find((t) => t.name === name || t.aliases?.includes(name));

/** The MCP name of a tool, or null when it is CLI only. */
export const mcpName = (t: Tool, prefix: string) =>
  t.mcp === false ? null : t.mcp ?? `${prefix}_${t.name.replace(/[.-]/g, '_')}`;

/** Drops null, undefined, empty-array and empty-object fields, to keep output an agent reads short. */
export const compact = <T extends Record<string, any>>(o: T): Partial<T> => Object.fromEntries(Object.entries(o).filter(([, v]) =>
  v !== null && v !== undefined && !(Array.isArray(v) && !v.length) && !(typeof v === 'object' && !Array.isArray(v) && !Object.keys(v).length))) as Partial<T>;

/** Shortens text to one line of at most n characters. */
export const short = (s: string | null | undefined, n = 70) => {
  const t = (s ?? '').replace(/\s+/g, ' ').trim();
  return t.length > n ? t.slice(0, n - 1) + '…' : t;
};
