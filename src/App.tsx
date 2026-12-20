// MingClip's panel: the clipboard history, searchable, and the Starred list (clips kept for frequent use, in an order
// you set, each with an editable label and text). Rust (src-tauri/src/lib.rs) owns the history; this renders a snapshot
// and calls commands. Keyboard first: type to search, ↑↓ to choose, ↵ to paste, Tab to switch lists.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Kind = "text" | "image" | "files";
type Clip = {
  id: string; kind: Kind; text: string; files: string[]; image?: string | null; thumb?: string | null;
  width?: number | null; height?: number | null; bytes: number; source_name?: string | null;
  created: number; used: number; starred: boolean; star: number; label: string; edited: boolean; count: number;
  rtf?: string | null; html?: string | null;
};
type Settings = {
  paused: boolean; keep_text_days: number; keep_image_days: number; keep_files_days: number;
  max_items: number; ignore_apps: string[]; keep_starred_days: number; hotkey: string; sync_dir: string;
};
type SyncStatus = {
  on: boolean; folder: string; name: string; last: number | null; error: string | null;
  others: { name: string; seen: number }[]; unreadable: number;
};
type Snapshot = {
  clips: Clip[]; settings: Settings; media: string; version: string; hotkey: string; can_paste: boolean; sync: SyncStatus;
  skipped: string | null;
};
type View = "list" | "edit" | "settings" | "about";
type Tab = "history" | "starred";
/// What the editor is editing: a clip by id, or a new item (id null).
type Editing = { id: string | null };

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
  const hay = (c.label + "\n" + c.text + "\n" + (c.source_name || "")).toLowerCase();
  return words.every((w) => hay.indexOf(w) >= 0);
}

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<Kind | "all">("all");
  const [sel, setSel] = useState(0);
  const [view, setView] = useState<View>("list");
  const [tab, setTabState] = useState<Tab>(() => (localStorage.getItem("mingclip.tab") === "starred" ? "starred" : "history"));
  const [editing, setEditing] = useState<Editing | null>(null);
  // Drag to reorder (Starred): mouse events, not HTML drag-and-drop, so no native drag session starts (one takes
  // focus from the panel, which then hides). `slot` is the gap the row would drop into: 0 = above the first row.
  const [drag, setDrag] = useState<{ id: string; from: number; slot: number } | null>(null);
  const press = useRef<{ id: string; from: number; y: number } | null>(null);
  const dragRef = useRef(drag);
  dragRef.current = drag;
  const swallowClick = useRef(false);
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
        setView((v) => (v === "edit" ? v : "list"));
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

  const setTab = useCallback((t: Tab) => {
    setTabState(t);
    localStorage.setItem("mingclip.tab", t);
    setSel(0);
  }, []);

  // History: every clip, newest first. Starred: the starred clips in their own order.
  const starredCount = snap ? snap.clips.filter((c) => c.starred).length : 0;
  const shown = useMemo(() => {
    if (!snap) return [] as Clip[];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const all = snap.clips.filter((c) => (kind === "all" || c.kind === kind) && matches(c, words));
    return tab === "starred" ? all.filter((c) => c.starred).sort((a, b) => a.star - b.star) : all;
  }, [snap, query, kind, tab]);
  // Reordering only makes sense when the whole starred list is showing.
  const canMove = tab === "starred" && !query && kind === "all";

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

  const openEditor = (id: string | null) => { setEditing({ id }); setView("edit"); };
  const closeEditor = () => { setEditing(null); setView("list"); setTimeout(() => search.current && search.current.focus(), 0); };

  // position is 1-based, in the whole starred list
  const moveTo = (c: Clip, position: number) => {
    if (position < 1 || position > starredCount || position === c.star) return;
    act("move_star", { id: c.id, position });
  };
  const moveToRef = useRef(moveTo);
  moveToRef.current = moveTo;
  const snapRef = useRef(snap);
  snapRef.current = snap;

  // While a press or drag is on, follow the mouse anywhere (even outside a row), scroll near the list's edges, drop on
  // release. Escape cancels.
  useEffect(() => {
    const slotAt = (y: number) => {
      const rows = listRef.current ? Array.from(listRef.current.querySelectorAll<HTMLElement>(".row[data-i]")) : [];
      let slot = 0;
      rows.forEach((r) => { const b = r.getBoundingClientRect(); if (y > b.top + b.height / 2) slot += 1; });
      return slot;
    };
    const onMove = (e: MouseEvent) => {
      const pr = press.current;
      if (!pr) return;
      const d = dragRef.current;
      if (!d && Math.abs(e.clientY - pr.y) < 5) return;
      e.preventDefault();
      const list = listRef.current;
      if (list) {
        const b = list.getBoundingClientRect();
        if (e.clientY < b.top + 24) list.scrollTop -= 10;
        else if (e.clientY > b.bottom - 24) list.scrollTop += 10;
      }
      const slot = slotAt(e.clientY);
      if (!d || d.slot !== slot) setDrag({ id: pr.id, from: pr.from, slot });
    };
    const onUp = () => {
      const pr = press.current;
      press.current = null;
      const d = dragRef.current;
      if (!pr || !d) return;
      swallowClick.current = true; // the click that follows this release isn't a paste
      setTimeout(() => { swallowClick.current = false; }, 0);
      setDrag(null);
      const to = d.slot > d.from ? d.slot - 1 : d.slot; // index once the row is lifted out
      const c = snapRef.current && snapRef.current.clips.find((x) => x.id === d.id);
      if (c && to !== d.from) moveToRef.current(c, to + 1);
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape" && press.current) { e.stopPropagation(); press.current = null; setDrag(null); }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("keydown", onEsc, true);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("keydown", onEsc, true);
    };
  }, []);

  const onKey = (e: React.KeyboardEvent) => {
    if (view === "edit") return; // the editor handles its own keys
    if (view !== "list") {
      if (e.key === "Escape") setView("list");
      return;
    }
    const cur = shown[sel];
    const mod = e.metaKey || e.ctrlKey;
    if (e.key === "Tab" && e.ctrlKey) {
      // ⌃Tab / ⌃⇧Tab: next / previous kind (All, Text, Images, Files), wrapping round
      e.preventDefault();
      const i = KINDS.findIndex((k) => k.id === kind);
      setKind(KINDS[(i + (e.shiftKey ? KINDS.length - 1 : 1)) % KINDS.length].id);
      setSel(0);
      return;
    }
    if (e.key === "Tab") { e.preventDefault(); setTab(tab === "history" ? "starred" : "history"); return; }
    if (e.altKey && canMove && cur && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      const to = cur.star + (e.key === "ArrowUp" ? -1 : 1);
      if (to >= 1 && to <= starredCount) { moveTo(cur, to); setSel(to - 1); }
      return;
    }
    if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, shown.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
    else if (e.key === "Enter") { e.preventDefault(); paste(cur, e.shiftKey); }
    else if (e.key === "Escape") {
      e.preventDefault();
      if (query) setQuery(""); else invoke("hide_panel");
    }
    else if (mod && /^[1-9]$/.test(e.key)) { e.preventDefault(); paste(shown[Number(e.key) - 1], e.shiftKey); }
    else if (mod && (e.key.toLowerCase() === "d" || e.key.toLowerCase() === "p") && cur) {
      e.preventDefault(); act("star", { id: cur.id, starred: !cur.starred });
    }
    else if (mod && e.key.toLowerCase() === "e" && cur) { e.preventDefault(); openEditor(cur.id); }
    else if (mod && e.key.toLowerCase() === "n") { e.preventDefault(); openEditor(null); }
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
          <nav className="tabs">
            <button className={tab === "history" ? "on" : ""} onClick={() => setTab("history")}>History</button>
            <button className={tab === "starred" ? "on" : ""} onClick={() => setTab("starred")}>
              ★ Starred{starredCount ? <span className="count">{starredCount}</span> : null}
            </button>
            <button className="add" title="New item (⌘N)" onClick={() => openEditor(null)}>+ New</button>
          </nav>
          <nav className="kinds">
            {KINDS.map((k) => (
              <button key={k.id} className={kind === k.id ? "on" : ""} onClick={() => { setKind(k.id); setSel(0); }}>{k.label}</button>
            ))}
            {snap.settings.paused && <span className="paused">Paused</span>}
          </nav>
          <div className="list" ref={listRef}>
            {shown.length === 0 && (
              <p className="empty">
                {tab === "starred" && starredCount === 0
                  ? "Star a clip (☆ or ⌘D) to keep it here for quick use, or add one with + New."
                  : snap.clips.length === 0 ? "Copy something and it shows up here." : "Nothing matches."}
              </p>
            )}
            {shown.map((c, i) => (
              <Row
                key={c.id} clip={c} index={i} selected={i === sel} media={snap.media}
                movable={canMove} dragging={!!drag && drag.id === c.id}
                dropBefore={!!drag && drag.slot === i && drag.slot !== drag.from && drag.slot !== drag.from + 1}
                dropAfter={!!drag && i === shown.length - 1 && drag.slot === shown.length && drag.from !== shown.length - 1}
                onHover={() => { if (!drag) setSel(i); }}
                onPaste={(plain) => { if (!swallowClick.current) paste(c, plain); }}
                onStar={() => act("star", { id: c.id, starred: !c.starred })}
                onEdit={() => openEditor(c.id)}
                onDelete={() => act("delete", { id: c.id })}
                onPress={(y) => { press.current = { id: c.id, from: i, y }; }}
              />
            ))}
          </div>
          <footer>
            {toast ? <span className="toast">{toast}</span>
              : snap.skipped ? <span className="note">Last copy not kept: {snap.skipped}.</span>
              : !snap.can_paste ? (
                <button className="link" onClick={() => act("ask_accessibility", {})}>Let MingClip paste for you…</button>
              ) : <span className="keys">
                {tab === "starred" && canMove ? "↵ paste · ⌘E edit · ⌥↑↓ move · Tab history" : "↵ paste · ⇧↵ plain · ⌘E edit · ⌘D star · Tab starred"}
              </span>}
          </footer>
        </>
      )}
      {view === "edit" && editing && (
        <Editor
          key={editing.id || "new"} clip={editing.id ? snap.clips.find((c) => c.id === editing.id) : undefined}
          media={snap.media} onDone={closeEditor}
          onSave={async (label, text) => {
            try {
              if (editing.id) await invoke("edit", { id: editing.id, label, text });
              else { await invoke("add_item", { label, text }); setTab("starred"); }
              setToast(editing.id ? "Saved." : "Added to Starred.");
              closeEditor();
            } catch (e) {
              setToast(String(e));
            }
          }}
          onStar={(c) => act("star", { id: c.id, starred: !c.starred })}
          toast={toast}
        />
      )}
      {view === "settings" && <SettingsView snap={snap} onBack={() => setView("list")} act={act} />}
      {view === "about" && <About snap={snap} onBack={() => setView("list")} />}
    </div>
  );
}

function Row(p: {
  clip: Clip; index: number; selected: boolean; media: string; movable: boolean;
  dragging: boolean; dropBefore: boolean; dropAfter: boolean;
  onHover: () => void; onPaste: (plain: boolean) => void; onStar: () => void; onEdit: () => void; onDelete: () => void;
  onPress: (y: number) => void;
}) {
  const c = p.clip;
  let body: React.ReactNode;
  let meta: string;
  if (c.kind === "image") {
    const src = c.thumb ? convertFileSrc(`${p.media}/${c.thumb}`) : "";
    body = <img className="thumb" src={src} alt="" />;
    meta = `Image · ${c.width}×${c.height}`;
  } else if (c.kind === "files") {
    body = <span className={"text" + (c.label ? " one" : "")}>{c.files.map(baseName).join(", ")}</span>;
    meta = c.files.length === 1 ? "File" : `${c.files.length} files`;
  } else {
    body = <span className={"text" + (c.label ? " one" : "")}>{c.text.trim().slice(0, 400)}</span>;
    meta = c.text.length > 400 ? size(c.bytes) : `${c.text.length} characters`;
    if (c.rtf || c.html) meta += " · formatted";
    if (c.edited) meta += " · edited";
  }
  const parts = [meta, c.source_name, ago(c.used)].filter(Boolean);
  if (c.count > 1) parts.push(`×${c.count}`);
  return (
    <div
      className={"row" + (p.selected ? " sel" : "") + (p.movable ? " movable" : "") + (p.dragging ? " dragging" : "")
        + (p.dropBefore ? " drop" : "") + (p.dropAfter ? " drop-after" : "")}
      data-i={p.index}
      onMouseDown={(e) => {
        // press anywhere on a starred row but its buttons; it becomes a drag once the mouse moves
        if (!p.movable || e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
        e.preventDefault();
        p.onPress(e.clientY);
      }}
      onMouseMove={p.onHover} onClick={(e) => p.onPaste(e.shiftKey)} onDoubleClick={(e) => { e.preventDefault(); }}
      title={p.movable ? "Click to paste · drag to reorder" : "Click to paste · ⇧-click to paste as plain text"}
    >
      {p.movable && <span className="grip" aria-hidden>⋮⋮</span>}
      <div className="body">
        {c.label && <span className="label">{c.label}</span>}
        {body}
        <span className="meta">{parts.join(" · ")}</span>
      </div>
      <div className="actions">
        {p.index < 9 && <span className="num">⌘{p.index + 1}</span>}
        <button className="icon" title="Edit label and text (⌘E)" aria-label="Edit"
          onClick={(e) => { e.stopPropagation(); p.onEdit(); }}>✎</button>
        <button className={"icon" + (c.starred ? " starred" : "")} title={c.starred ? "Unstar (⌘D)" : "Star (⌘D)"}
          aria-label={c.starred ? "Unstar" : "Star"}
          onClick={(e) => { e.stopPropagation(); p.onStar(); }}>{c.starred ? "★" : "☆"}</button>
        <button className="icon" title="Delete (⌘⌫)" aria-label="Delete" onClick={(e) => { e.stopPropagation(); p.onDelete(); }}>×</button>
      </div>
    </div>
  );
}

/// Edits a clip's label and (for text) its text, or makes a new starred item. ⌘↵ saves, Esc cancels.
function Editor(p: {
  clip: Clip | undefined; media: string; toast: string | null;
  onSave: (label: string, text: string | null) => void; onDone: () => void; onStar: (c: Clip) => void;
}) {
  const c = p.clip;
  const isNew = !c;
  const textEditable = isNew || (c && c.kind === "text");
  const [label, setLabel] = useState(c ? c.label : "");
  const [text, setText] = useState(c ? c.text : "");
  const first = useRef<HTMLInputElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    // a new item starts in the text; an existing clip starts in its label
    const el = isNew ? area.current : first.current;
    if (el) { el.focus(); if (!isNew && first.current) first.current.select(); }
  }, [isNew]);
  const changed = c ? label.trim() !== c.label || (textEditable && text !== c.text) : text.trim() !== "";
  const save = () => {
    if (textEditable && !text.trim()) return;
    p.onSave(label, textEditable && (!c || text !== c.text) ? text : null);
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); p.onDone(); }
    else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); save(); }
  };
  let preview: React.ReactNode = null;
  if (c && c.kind === "image") preview = <img className="preview" src={c.image ? convertFileSrc(`${p.media}/${c.image}`) : ""} alt="" />;
  if (c && c.kind === "files") preview = <pre className="preview">{c.files.join("\n")}</pre>;
  return (
    <div className="page editor" onKeyDown={onKey}>
      <header>
        <button className="link" onClick={p.onDone}>← Back</button>
        <h1>{isNew ? "New starred item" : "Edit clip"}</h1>
        {c && (
          <button className={"icon star" + (c.starred ? " starred" : "")} onClick={() => p.onStar(c)}
            title={c.starred ? "Unstar" : "Star"}>{c.starred ? "★" : "☆"}</button>
        )}
      </header>
      <label className="block">
        <span>Label</span>
        <input ref={first} value={label} onChange={(e) => setLabel(e.target.value)} maxLength={200}
          placeholder="A name, e.g. Home address" spellCheck={false} />
      </label>
      {textEditable ? (
        <label className="block grow">
          <span>Text</span>
          <textarea ref={area} value={text} onChange={(e) => setText(e.target.value)} spellCheck={false}
            placeholder="What gets pasted" />
          {c && (c.rtf || c.html) && text !== c.text && <span className="hint">Saving drops the copied formatting.</span>}
        </label>
      ) : (
        <div className="block grow">
          <span>{c && c.kind === "image" ? "Image" : "Files"}</span>
          {preview}
          <span className="hint">Images and files take a label; their content can't be edited.</span>
        </div>
      )}
      <footer>
        {p.toast ? <span className="toast">{p.toast}</span> : <span className="keys">⌘↵ save · Esc cancel</span>}
        <span className="spacer" />
        <button className="btn" onClick={p.onDone}>Cancel</button>
        <button className="btn primary" disabled={!changed || (textEditable && !text.trim())} onClick={save}>
          {isNew ? "Add" : "Save"}
        </button>
      </footer>
    </div>
  );
}

const DAY_CHOICES = [1, 7, 30, 90, 365, 0];
const DEFAULT_HOTKEY = "Ctrl+Alt+V";

/// The keys a keydown names, as an accelerator the Rust side registers: "Ctrl+Alt+KeyV".
function accelerator(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(e.code);
  return parts.join("+");
}

/// Click Change, press the new keys. The current hotkey is off while recording, so pressing it doesn't close the panel.
function HotkeyField(p: { label: string; current: string; onSave: (accel: string) => Promise<string | null> }) {
  const [rec, setRec] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  useEffect(() => {
    if (!rec) return;
    invoke("hotkey_recording", { active: true }).catch(() => {});
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (["Meta", "Control", "Alt", "Shift", "CapsLock", "Fn"].includes(e.key)) return;
      if (e.key === "Escape" && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) { setRec(false); setMsg(null); return; }
      if (!e.metaKey && !e.ctrlKey && !e.altKey) { setMsg("Hold ⌃, ⌥ or ⌘ with the key."); return; }
      const accel = accelerator(e);
      setRec(false);
      p.onSave(accel).then(setMsg);
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      invoke("hotkey_recording", { active: false }).catch(() => {});
    };
  }, [rec]);
  return (
    <>
      <div className="field hotkey">
        <span>Open MingClip</span>
        <kbd className={rec ? "recording" : ""}>{rec ? "Press keys…" : p.label}</kbd>
        <button className="btn" onClick={() => { setMsg(null); setRec(!rec); }}>{rec ? "Cancel" : "Change"}</button>
        {!rec && p.current !== DEFAULT_HOTKEY &&
          <button className="link" onClick={() => p.onSave(DEFAULT_HOTKEY).then(setMsg)}>Reset</button>}
      </div>
      {(rec || msg) && <p className={"hint" + (msg ? " warn" : "")}>{msg || "Hold ⌃, ⌥ or ⌘ and press a key. Esc cancels."}</p>}
    </>
  );
}

function SettingsView(p: { snap: Snapshot; onBack: () => void; act: (c: string, a: Record<string, unknown>, d?: string) => void }) {
  const [s, setS] = useState<Settings>(p.snap.settings);
  const [apps, setApps] = useState(p.snap.settings.ignore_apps.join("\n"));
  const [confirm, setConfirm] = useState(false);
  const save = (next: Settings) => { setS(next); p.act("set_settings", { settings: next }); };
  // A hotkey macOS won't take isn't saved: say why and keep the old one.
  const saveHotkey = async (hotkey: string): Promise<string | null> => {
    try {
      await invoke("set_settings", { settings: { ...s, hotkey } });
      setS({ ...s, hotkey });
      return null;
    } catch (e) {
      return String(e);
    }
  };
  type DayKey = "keep_text_days" | "keep_image_days" | "keep_files_days" | "keep_starred_days";
  const days = (key: DayKey, label: string, forever = "Until the list is full", unused = false) => (
    <label className="field">
      <span>{label}</span>
      <select value={s[key]} onChange={(e) => save({ ...s, [key]: Number(e.target.value) })}>
        {DAY_CHOICES.map((d) => <option key={d} value={d}>
          {d === 0 ? forever : (d === 1 ? "1 day" : `${d} days`) + (unused ? " unused" : "")}
        </option>)}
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
      <h2>Hotkey</h2>
      <HotkeyField label={p.snap.hotkey} current={s.hotkey} onSave={saveHotkey} />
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
      {days("keep_starred_days", "Starred", "Until I unstar them", true)}
      <p className="hint">
        The list limit counts only unstarred clips. A starred clip's time counts from the last time you pasted or
        copied it.
      </p>
      <SyncSection sync={p.snap.sync} />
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
        <button onClick={() => p.act("clear", { keep_starred: true }, "History cleared. Starred clips kept.")}>Clear history</button>
        {confirm
          ? <button className="danger" onClick={() => { setConfirm(false); p.act("clear", { keep_starred: false }, "Everything cleared."); }}>Really clear starred too</button>
          : <button onClick={() => setConfirm(true)}>Clear everything…</button>}
      </div>
    </div>
  );
}

const folderName = (f: string) => f.split("/").filter(Boolean).pop() || f;

/// Settings → Sync: the Starred list between computers, through a folder they all sync, encrypted with a passphrase.
function SyncSection(p: { sync: SyncStatus }) {
  const [folder, setFolder] = useState("");
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [confirmOff, setConfirmOff] = useState(false);
  const s = p.sync;
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true); setMsg(null);
    try { await f(); } catch (e) { setMsg(String(e)); } finally { setBusy(false); }
  };
  const choose = () => run(async () => {
    const f = await invoke<string | null>("choose_folder");
    if (f) setFolder(f);
  });
  const turnOn = () => run(async () => { await invoke("sync_setup", { folder, passphrase: pass }); setPass(""); });
  if (!s.on) {
    return (
      <>
        <h2>Sync</h2>
        <p className="hint">
          Share the Starred list with your other computers through a folder they all sync, such as Google Drive,
          iCloud Drive or Dropbox. It's encrypted with your passphrase before it leaves this computer. Text items only:
          starred images and files stay here.
        </p>
        <div className="field sync-folder">
          <span title={folder}>{folder ? folderName(folder) : "No folder chosen"}</span>
          <button className="btn" onClick={choose} disabled={busy}>Choose…</button>
        </div>
        <label className="field">
          <span>Passphrase</span>
          <input type="password" value={pass} onChange={(e) => setPass(e.target.value)} placeholder="8 or more characters"
            onKeyDown={(e) => { if (e.key === "Enter" && folder && pass.length >= 8) turnOn(); }} />
        </label>
        <p className="hint">
          Use the same folder and passphrase on every computer. The passphrase can't be recovered: if you forget it,
          turn sync off everywhere and start again with a new folder.
        </p>
        <div className="buttons">
          <button className="btn primary" disabled={busy || !folder || pass.length < 8} onClick={turnOn}>
            {busy ? "Turning on…" : "Turn on sync"}
          </button>
        </div>
        {msg && <p className="hint warn">{msg}</p>}
      </>
    );
  }
  return (
    <>
      <h2>Sync</h2>
      <p className="sync-on">
        Syncing the Starred list through <strong title={s.folder}>{folderName(s.folder)}</strong> as {s.name}.
      </p>
      <p className="hint">
        {s.others.length
          ? "With " + s.others.map((o) => `${o.name} (seen ${ago(o.seen)})`).join(", ") + "."
          : "No other computers yet. On each one, turn on sync with the same folder and passphrase."}
        {s.unreadable > 0 && ` ${s.unreadable} file${s.unreadable === 1 ? "" : "s"} in the folder couldn't be read (still syncing, or another passphrase).`}
      </p>
      {s.error && <p className="hint warn">{s.error}</p>}
      {msg && <p className="hint warn">{msg}</p>}
      <div className="buttons">
        <button onClick={() => run(() => invoke("sync_now"))} disabled={busy}>Sync now</button>
        {confirmOff
          ? <button className="danger" onClick={() => { setConfirmOff(false); run(() => invoke("sync_off")); }}>Really turn off</button>
          : <button onClick={() => setConfirmOff(true)}>Turn off sync…</button>}
      </div>
      {confirmOff && <p className="hint">The Starred list stays as it is, here and on the other computers. They just stop hearing from this one.</p>}
    </>
  );
}

function About(p: { snap: Snapshot; onBack: () => void }) {
  return (
    <div className="page">
      <header><button className="link" onClick={p.onBack}>← Back</button><h1>About MingClip</h1></header>
      <p><strong>MingClip {p.snap.version}</strong> by Four Ounces. Free, MIT licence.</p>
      <p>Clipboard history from the menu bar. Open it with <kbd>{p.snap.hotkey}</kbd>, type to search, press ↵ to paste
        or ⇧↵ to paste as plain text.</p>
      <p>Star what you use often (⌘D): it goes on the Starred list (Tab), kept until you unstar it, in the order you
        drag it to (or ⌥↑↓). ⌃Tab and ⌃⇧Tab step through All, Text, Images and Files. ⌘E edits a clip's label and text; + New (⌘N) adds an item you type in.</p>
      <p>Your history stays on this computer. Copies from password managers, and anything marked concealed or
        transient, are never kept.</p>
      <p className="hint">fourounces.live</p>
    </div>
  );
}
