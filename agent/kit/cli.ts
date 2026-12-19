/* four-ounces-agent kit v0.1.2 · kit/cli.ts
   Builds a command line from the tool registry: `<bin> <tool> [positional] [--flags]`, `--json` on every command,
   help and per-command usage generated from the schemas. Vendored copy: edit it in kratner/four-ounces-agent. */
import { z } from 'zod';
import { findTool, type Tool } from './tool.ts';

/** The schema's base type with optional/default/nullable wrappers removed (zod 4). */
export function baseType(s: unknown): string {
  let t: any = s;
  while (['optional', 'default', 'nullable'].includes(t._zod.def.type)) t = t._zod.def.innerType;
  return t._zod.def.type;
}
const isOptional = (s: any) => ['optional', 'default'].includes(s._zod.def.type) || s.isOptional?.();
/** A field's flag: always --name (account_id → --account-id). */
const flag = (k: string) => `--${k.replace(/_/g, '-')}`;
/** An extra flag from tool.flags: one letter → -m, longer → --not-planned. */
const extraFlag = (k: string) => (k.length === 1 ? `-${k}` : `--${k}`);

/** Turns argv into the tool's validated input. --flag value, --flag=value, --switch (booleans), lists comma-separated,
    records/objects as JSON, positional and rest fields from bare words, extra flags from tool.flags. */
export function parseArgs(t: Tool, argv: string[]): Record<string, unknown> {
  const raw: Record<string, string | boolean | unknown> = {};
  const pos: string[] = [];
  const extra = t.flags ?? {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const m = /^--?([^=]+)(?:=(.*))?$/s.exec(a);
    if (!m || a === '-' || /^-\d/.test(a)) { pos.push(a); continue; }
    const [, name, inline] = m;
    if (extra[name]) {
      const { field, value } = extra[name];
      if (value !== undefined) raw[field] = value;
      else if (inline !== undefined) raw[field] = inline;
      else if (argv[i + 1] === undefined) throw new Error(`${extraFlag(name)} needs a value`);
      else raw[field] = argv[++i];
      continue;
    }
    if (!a.startsWith('--')) throw new Error(`Unknown option ${a}`);
    const key = name.replace(/-/g, '_');
    if (inline !== undefined) raw[key] = inline;
    else if (t.input[key] && baseType(t.input[key]) === 'boolean') raw[key] = true;
    else if (argv[i + 1] === undefined) throw new Error(`${flag(key)} needs a value`);
    else raw[key] = argv[++i];
  }
  const slots = t.positional ?? [];
  slots.forEach((k, i) => { if (pos[i] !== undefined && raw[k] === undefined) raw[k] = pos[i]; });
  const left = pos.slice(slots.length);
  if (t.rest && left.length && raw[t.rest] === undefined) raw[t.rest] = left.join(' ');
  else if (left.length) throw new Error(`Unexpected argument "${left[0]}"`);

  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(raw)) {
    const s = t.input[k] as z.ZodType | undefined;
    if (!s) throw new Error(`Unknown option ${flag(k)}. Options: ${Object.keys(t.input).map(flag).join(' ') || 'none'}`);
    if (typeof v !== 'string' && typeof v !== 'boolean') { out[k] = v; continue; }   // a switch from tool.flags
    const type = baseType(s);
    const str = String(v);
    if (type === 'number') out[k] = Number(str);
    else if (type === 'boolean') out[k] = v === true || str === 'true';
    else if (type === 'array') {
      let inner: any = s; while (inner._zod.def.type !== 'array') inner = inner._zod.def.innerType;
      const el = inner._zod.def.element._zod.def.type;
      const parts = str.split(',').map((x) => x.trim()).filter(Boolean);
      out[k] = el === 'number' ? parts.map(Number) : parts;
    } else if (type === 'record' || type === 'object') {
      try { out[k] = JSON.parse(str); } catch { throw new Error(`${flag(k)} must be JSON, e.g. '{"key":"value"}'`); }
    } else out[k] = str;
  }
  const parsed = z.object(t.input).safeParse(out);
  if (!parsed.success) {
    throw new Error(parsed.error.issues.map((i) =>
      `${i.path.length ? flag(String(i.path[0])) + ': ' : ''}${/received undefined/.test(i.message) ? 'required' : i.message}`).join('\n'));
  }
  return parsed.data;
}

/** One line of usage for a tool, from its schema. */
export function usage(t: Tool, bin: string): string {
  const slots = [...(t.positional ?? []), ...(t.rest ? [t.rest] : [])];
  const pos = slots.map((k) => {
    const o = isOptional(t.input[k]);
    const s = k === t.rest ? `<${k}…>` : `<${k}>`;
    return o ? `[${s}]` : s;
  }).join(' ');
  const opts = Object.entries(t.input).filter(([k]) => !slots.includes(k)).map(([k, s]) => {
    const type = baseType(s as z.ZodType);
    const v = type === 'boolean' ? '' : type === 'array' ? ' a,b' : type === 'record' || type === 'object' ? ' JSON' : ' ..';
    return isOptional(s) ? `[${flag(k)}${v}]` : `${flag(k)}${v}`;
  });
  for (const [f, { value }] of Object.entries(t.flags ?? {})) opts.push(value !== undefined ? `[${extraFlag(f)}]` : `[${extraFlag(f)} ..]`);
  return `${bin} ${t.name.replace(/\./g, ' ')}${pos ? ' ' + pos : ''}${opts.length ? ' ' + opts.join(' ') : ''}`;
}

/** Finds the command in argv: "posts list", "posts.list", an alias, or a one-word name. Two words win over one. */
export function resolve(tools: Tool[], argv: string[]): { tool: Tool; args: string[] } | null {
  const [cmd, next, ...rest] = argv;
  if (!cmd) return null;
  if (next && !next.startsWith('-')) {
    const two = findTool(tools, `${cmd}.${next}`);
    if (two) return { tool: two, args: rest };
  }
  const one = findTool(tools, cmd);
  return one ? { tool: one, args: argv.slice(1) } : null;
}

export interface Command { usage: string; description: string; run: (argv: string[]) => Promise<void> }

export interface CliOptions {
  /** The command's name, e.g. social-hub. Used in help and error messages. */
  bin: string;
  tools: Tool[];
  /** First lines of `help`. */
  intro: string;
  /** Last lines of `help` (conventions, examples). */
  footer?: string;
  /** Commands that aren't tools (login, logout, …): shown under commandsHeading. */
  commands?: Record<string, Command>;
  /** The help heading over `commands`. Default "Setup". */
  commandsHeading?: string;
}

export function help(o: CliOptions): string {
  const line = (t: Tool) => `  ${usage(t, o.bin)}\n      ${t.description}`;
  const reads = o.tools.filter((t) => t.readOnly), writes = o.tools.filter((t) => !t.readOnly);
  const setup = Object.entries(o.commands ?? {}).map(([, c]) => `  ${c.usage}\n      ${c.description}`);
  return [o.intro,
    ...(setup.length ? ['', o.commandsHeading ?? 'Setup', ...setup] : []),
    ...(reads.length ? ['', 'Read', ...reads.map(line)] : []),
    ...(writes.length ? ['', 'Change', ...writes.map(line)] : []),
    '', `Add --json to any command for machine-readable output. "${o.bin} <command> --help" shows one command.`,
    ...(o.footer ? [o.footer] : [])].join('\n');
}

/** Runs one command line and returns what it printed (for tests); throws on bad input or a failed tool. */
export async function runCommand(o: CliOptions, argv: string[]): Promise<string> {
  const json = argv.includes('--json');
  argv = argv.filter((a) => a !== '--json');
  const [cmd, ...rest] = argv;
  if (!cmd || cmd === 'help' || cmd === '-h' || cmd === '--help') return help(o);
  const c = o.commands?.[cmd];
  if (c && (rest.includes('--help') || rest.includes('-h'))) return `${c.usage}\n\n${c.description}`;
  if (c) { await c.run(rest); return ''; }
  const hit = resolve(o.tools, argv);
  if (!hit) throw new Error(`Unknown command "${cmd}${rest[0] && !rest[0].startsWith('-') ? ' ' + rest[0] : ''}". Run: ${o.bin} help`);
  const { tool: t, args } = hit;
  if (args.includes('--help') || args.includes('-h')) return `${usage(t, o.bin)}\n\n${t.description}`;
  const data = await t.run(parseArgs(t, args) as any);
  return json || !t.text ? JSON.stringify(data, null, 2) : t.text(data);
}

/** The CLI entry point: runs process.argv, prints the result, and exits 1 with "<bin>: <message>" on an error. */
export async function runCli(o: CliOptions): Promise<void> {
  try {
    const out = await runCommand(o, process.argv.slice(2));
    if (out) console.log(out);
  } catch (e) {
    console.error(`${o.bin}: ${(e as Error).message}`);
    process.exit(1);
  }
}
