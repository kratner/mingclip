// MingClip's panel: the clipboard history, searchable, with pinned clips on top. Rust (src-tauri/src/lib.rs) owns the
// history; this renders a snapshot and calls commands. Keyboard first: type to search, ↑↓ to choose, ↵ to paste.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Kind = "text" | "image" | "files";
type Clip = {
  id: string; kind: Kind; text: string; files: string[]; image?: string | null; thumb?: string | null;
  width?: number | null; height?: number | null; bytes: number; source_name?: string | null;
  created: number; used: number; pinned: boolean; count: number; rtf?: string | null; html?: string | null;
};
type Settings = {
  paused: boolean; keep_text_days: number; keep_image_days: number; keep_files_days: number;
  max_items: number; ignore_apps: string[];
};
type Snapshot = {
  clips: Clip[]; settings: Settings; media: string; version: string; hotkey: string; can_paste: boolean;
  skipped: string | null;
};
type View = "list" | "settings" | "about";

const KINDS: { id: Kind | "all"; label: string }[] = [
  { id: "all", label: "All" }, { id: "text", label: "Text" }, { id: "image", label: "Images" }, { id: "files", label: "Files" },
];

function ago(ms: number): string {
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  const d = Math.floor(s / 86400);
  return d === 1 ? "yesterday" : `${d} days ago`;
}

function size(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1048576) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1048576).toFixed(1)} MB`;
}

function baseName(p: string): string {
  const parts = p.split("/");
  return parts[parts.length - 1] || p;
}

function matches(c: Clip, words: string[]): boolean {
  if (!words.length) return true;
  const hay = (c.text + "\n" + (c.source_name || "")).toLowerCase();
  return words.every((w) => hay.indexOf(w) >= 0);
}

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<Kind | "all">("all");
  const [sel, setSel] = useState(0);
  const [view, setView] = useState<View>("list");
  const [toast, setToast] = useState<string | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const refresh = useCallback(() => {
    invoke<Snapshot>("snapshot").then(setSnap).catch((e) => setToast(String(e)));
  }, []);

  useEffect(() => {
    refresh();
    const un = [
      listen("clips:changed", refresh),
      listen("clips:shown", () => {
        refresh();
        setView("list");
        setQuery("");
        setSel(0);
        setTimeout(() => search.current && search.current.focus(), 0);
      }),
      listen("clips:about", () => setView("about")),
    ];
    return () => { un.forEach((p) => p.then((f) => f())); };
  }, [refresh]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 2600);
    return () => clearTimeout(t);
  }, [toast]);

  // Pinned first (in their own order), then the rest, newest first: the order the rows are drawn and navigated.
  const shown = useMemo(() => {
    if (!snap) return [] as Clip[];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const all = snap.clips.filter((c) => (kind === "all" || c.kind === kind) && matches(c, words));
    return all.filter((c) => c.pinned).concat(all.filter((c) => !c.pinned));
  }, [snap, query, kind]);

  useEffect(() => { setSel((s) => Math.min(s, Math.max(0, shown.length - 1))); }, [shown.length]);
  useEffect(() => {
    const el = listRef.current && listRef.current.querySelector(`[data-i="${sel}"]`);
    if (el) (el as HTMLElement).scrollIntoView({ block: "nearest" });
  }, [sel]);

  const paste = useCallback(async (c: Clip | undefined, plain: boolean) => {
    if (!c) return;
    try {
      const how = await invoke<string>("paste", { id: c.id, plain });
      if (how === "copied") setToast("Copied. Press ⌘V to paste.");
    } catch (e) {
      setToast(String(e));
    }
  }, []);

  const act = useCallback(async (cmd: string, args: Record<string, unknown>, done?: string) => {
    try {
      await invoke(cmd, args);
      if (done) setToast(done);
    } catch (e) {
      setToast(String(e));
    }
  }, []);

  const onKey = (e: React.KeyboardEvent) => {
    if (view !== "list") {
      if (e.key === "Escape") setView("list");
      return;
    }
    const cur = shown[sel];
    const mod = e.metaKey || e.ctrlKey;
    if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, shown.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
    else if (e.key === "Enter") { e.preventDefault(); paste(cur, e.shiftKey); }
    else if (e.key === "Escape") {
      e.preventDefault();
      if (query) setQuery(""); else invoke("hide_panel");
    }
    else if (mod && /^[1-9]$/.test(e.key)) { e.preventDefault(); paste(shown[Number(e.key) - 1], e.shiftKey); }
    else if (mod && e.key.toLowerCase() === "p" && cur) { e.preventDefault(); act("pin", { id: cur.id, pinned: !cur.pinned }); }
    else if (mod && e.key === "Backspace" && cur) { e.preventDefault(); act("delete", { id: cur.id }); }
    else if (mod && e.key.toLowerCase() === "c" && cur && !(window.getSelection() || "").toString()) {
      e.preventDefault(); act("copy", { id: cur.id, plain: e.shiftKey }, "Copied.");
    }
    else if (mod && e.key === ",") { e.preventDefault(); setView("settings"); }
  };

  if (!snap) return <div className="panel" />;

  return (
    <div className="panel" onKeyDown={onKey}>
      {view === "list" && (
        <>
          <header>
            <input
              ref={search} className="search" autoFocus placeholder={`Search ${snap.clips.length} clips`}
              value={query} onChange={(e) => { setQuery(e.target.value); setSel(0); }} spellCheck={false}
            />
            <button className="icon" title="Settings (⌘,)" onClick={() => setView("settings")} aria-label="Settings">⚙</button>
          </header>
          <nav className="kinds">
            {KINDS.map((k) => (
              <button key={k.id} className={kind === k.id ? "on" : ""} onClick={() => { setKind(k.id); setSel(0); }}>{k.label}</button>
            ))}
            {snap.settings.paused && <span className="paused">Paused</span>}
          </nav>
          <div className="list" ref={listRef}>
            {shown.length === 0 && (
              <p className="empty">
                {snap.clips.length === 0 ? "Copy something and it shows up here." : "Nothing matches."}
              </p>
            )}
            {shown.map((c, i) => {
              const firstOfRecent = !c.pinned && (i === 0 || shown[i - 1].pinned);
              return (
                <div key={c.id}>
                  {c.pinned && i === 0 && <h2>Pinned</h2>}
                  {firstOfRecent && shown.some((x) => x.pinned) && <h2>Recent</h2>}
                  <Row
                    clip={c} index={i} selected={i === sel} media={snap.media}
                    onHover={() => setSel(i)}
                    onPaste={(plain) => paste(c, plain)}
                    onPin={() => act("pin", { id: c.id, pinned: !c.pinned })}
                    onDelete={() => act("delete", { id: c.id })}
                  />
                </div>
              );
            })}
          </div>
          <footer>
            {toast ? <span className="toast">{toast}</span>
              : snap.skipped ? <span className="note">Last copy not kept: {snap.skipped}.</span>
              : !snap.can_paste ? (
                <button className="link" onClick={() => act("ask_accessibility", {})}>Let MingClip paste for you…</button>
              ) : <span className="keys">↵ paste · ⇧↵ plain text · ⌘P pin · ⌘⌫ delete</span>}
          </footer>
        </>
      )}
      {view === "settings" && <SettingsView snap={snap} onBack={() => setView("list")} act={act} />}
      {view === "about" && <About snap={snap} onBack={() => setView("list")} />}
    </div>
  );
}

function Row(p: {
  clip: Clip; index: number; selected: boolean; media: string;
  onHover: () => void; onPaste: (plain: boolean) => void; onPin: () => void; onDelete: () => void;
}) {
  const c = p.clip;
  let body: React.ReactNode;
  let meta: string;
  if (c.kind === "image") {
    const src = c.thumb ? convertFileSrc(`${p.media}/${c.thumb}`) : "";
    body = <img className="thumb" src={src} alt="" />;
    meta = `Image · ${c.width}×${c.height}`;
  } else if (c.kind === "files") {
    body = <span className="text">{c.files.map(baseName).join(", ")}</span>;
    meta = c.files.length === 1 ? "File" : `${c.files.length} files`;
  } else {
    body = <span className="text">{c.text.trim().slice(0, 400)}</span>;
    meta = c.text.length > 400 ? size(c.bytes) : `${c.text.length} characters`;
    if (c.rtf || c.html) meta += " · formatted";
  }
  const parts = [meta, c.source_name, ago(c.used)].filter(Boolean);
  if (c.count > 1) parts.push(`×${c.count}`);
  return (
    <div
      className={"row" + (p.selected ? " sel" : "")} data-i={p.index}
      onMouseMove={p.onHover} onClick={(e) => p.onPaste(e.shiftKey)}
      title="Click to paste · ⇧-click to paste as plain text"
    >
      <div className="body">{body}<span className="meta">{parts.join(" · ")}</span></div>
      <div className="actions">
        {p.index < 9 && <span className="num">⌘{p.index + 1}</span>}
        <button className={"icon" + (c.pinned ? " pinned" : "")} title={c.pinned ? "Unpin (⌘P)" : "Pin (⌘P)"}
          onClick={(e) => { e.stopPropagation(); p.onPin(); }}>{c.pinned ? "★" : "☆"}</button>
        <button className="icon" title="Delete (⌘⌫)" onClick={(e) => { e.stopPropagation(); p.onDelete(); }}>×</button>
      </div>
    </div>
  );
}

const DAY_CHOICES = [1, 7, 30, 90, 365, 0];

function SettingsView(p: { snap: Snapshot; onBack: () => void; act: (c: string, a: Record<string, unknown>, d?: string) => void }) {
  const [s, setS] = useState<Settings>(p.snap.settings);
  const [apps, setApps] = useState(p.snap.settings.ignore_apps.join("\n"));
  const [confirm, setConfirm] = useState(false);
  const save = (next: Settings) => { setS(next); p.act("set_settings", { settings: next }); };
  const days = (key: "keep_text_days" | "keep_image_days" | "keep_files_days", label: string) => (
    <label className="field">
      <span>{label}</span>
      <select value={s[key]} onChange={(e) => save({ ...s, [key]: Number(e.target.value) })}>
        {DAY_CHOICES.map((d) => <option key={d} value={d}>{d === 0 ? "Until the list is full" : d === 1 ? "1 day" : `${d} days`}</option>)}
      </select>
    </label>
  );
  return (
    <div className="page">
      <header><button className="link" onClick={p.onBack}>← Back</button><h1>Settings</h1></header>
      <label className="check">
        <input type="checkbox" checked={s.paused} onChange={(e) => save({ ...s, paused: e.target.checked })} />
        Pause capture (nothing new is kept)
      </label>
      <h2>Keep</h2>
      {days("keep_text_days", "Text")}
      {days("keep_image_days", "Images")}
      {days("keep_files_days", "Files")}
      <label className="field">
        <span>At most</span>
        <select value={s.max_items} onChange={(e) => save({ ...s, max_items: Number(e.target.value) })}>
          {[100, 250, 500, 1000, 2000].map((n) => <option key={n} value={n}>{n} clips</option>)}
        </select>
      </label>
      <p className="hint">Pinned clips are kept until you unpin them.</p>
      <h2>Never keep copies from</h2>
      <p className="hint">
        Password managers (1Password, Bitwarden, Keychain, Passwords, KeePassXC, LastPass, Dashlane and others) and
        anything an app marks as concealed or transient are never kept. Add more apps by bundle id, one per line.
      </p>
      <textarea value={apps} onChange={(e) => setApps(e.target.value)} rows={3} spellCheck={false}
        placeholder="com.example.app"
        onBlur={() => save({ ...s, ignore_apps: apps.split(/\s+/).filter(Boolean) })} />
      <h2>History</h2>
      <div className="buttons">
        <button onClick={() => p.act("clear", { keep_pinned: true }, "History cleared. Pinned clips kept.")}>Clear history</button>
        {confirm
          ? <button className="danger" onClick={() => { setConfirm(false); p.act("clear", { keep_pinned: false }, "Everything cleared."); }}>Really clear pinned too</button>
          : <button onClick={() => setConfirm(true)}>Clear everything…</button>}
      </div>
    </div>
  );
}

function About(p: { snap: Snapshot; onBack: () => void }) {
  return (
    <div className="page">
      <header><button className="link" onClick={p.onBack}>← Back</button><h1>About MingClip</h1></header>
      <p><strong>MingClip {p.snap.version}</strong> by Four Ounces. Free, MIT licence.</p>
      <p>Clipboard history from the menu bar. Open it with <kbd>{p.snap.hotkey}</kbd>, type to search, press ↵ to paste
        or ⇧↵ to paste as plain text. ⌘P pins a clip so it stays.</p>
      <p>Your history stays on this computer. Copies from password managers, and anything marked concealed or
        transient, are never kept.</p>
      <p className="hint">fourounces.live</p>
    </div>
  );
}
