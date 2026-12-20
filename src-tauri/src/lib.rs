// MingClip: clipboard history from the menu bar. Search it, star and label what you use often, edit, paste as plain text.
//
// Rust owns the watcher and the history, so capture keeps going while the panel is hidden; the panel (src/App.tsx)
// renders what it's given and calls the commands below. The history (history.json) and images (media/) stay in
// ~/Library/Application Support/live.fourounces.mingclip and never leave the computer. The privacy rules (what is
// never kept) are in clips.rs. Agents reach the running app through agent.rs.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Rect, WindowEvent,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

mod agent;
mod clips;
mod hub;
mod pasteboard;
mod sync;

use clips::{Added, Clip, History, Kind, Settings, hotkey_label};

const PANEL: &str = "main";
const TRAY: &str = "mingclip";
/// How often the clipboard is checked. macOS has no change notification; reading the change count is cheap.
const POLL: Duration = Duration::from_millis(350);
const THUMB: u32 = 320;

struct State {
    hist: Mutex<History>,
    settings: Mutex<Settings>,
    /// The change count of MingClip's own last write, so the watcher doesn't take it as a new copy.
    ours: AtomicIsize,
    /// Why the last copy wasn't kept (shown in the panel for a moment), and when.
    last_skip: Mutex<Option<(String, u64)>>,
    hidden_at: Mutex<Option<Instant>>,
    sync: Mutex<SyncRt>,
    /// A dialog of ours is open (the folder picker): losing focus to it mustn't hide the panel.
    modal: AtomicBool,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// ~/Library/Application Support/live.fourounces.mingclip, and its media/ folder: owner-only (0700), like the files
/// in them (0600), since a clipboard history can hold anything.
fn data_dir(app: &AppHandle) -> PathBuf {
    let d = app.path().app_data_dir().expect("app data dir");
    let _ = fs::create_dir_all(d.join("media"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [d.clone(), d.join("media")] {
            let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o700));
        }
    }
    d
}

fn private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn media_dir(app: &AppHandle) -> PathBuf {
    data_dir(app).join("media")
}

/// Writes a file whole or not at all (a crash mid-write can't leave half a history).
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    private(&tmp);
    fs::rename(tmp, path)
}

fn load_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_history(app: &AppHandle) {
    let st = app.state::<State>();
    let text = serde_json::to_vec(&*st.hist.lock().unwrap()).unwrap_or_default();
    if let Err(e) = write_atomic(&data_dir(app).join("history.json"), &text) {
        eprintln!("MingClip: couldn't save the history: {e}");
    }
}

fn save_settings(app: &AppHandle) {
    let st = app.state::<State>();
    let text = serde_json::to_vec_pretty(&*st.settings.lock().unwrap()).unwrap_or_default();
    let _ = write_atomic(&data_dir(app).join("settings.json"), &text);
}

fn delete_media(app: &AppHandle, gone: &[Clip]) {
    let dir = media_dir(app);
    for c in gone {
        for f in [&c.image, &c.thumb].into_iter().flatten() {
            let _ = fs::remove_file(dir.join(f));
        }
    }
}

/// Tells the panel the list changed (it fetches a fresh snapshot).
fn changed(app: &AppHandle) {
    let _ = app.emit("clips:changed", ());
}

// ---- Capture ----------------------------------------------------------------------------------------------------

/// An image clip: saves the PNG (converting a TIFF) and a thumbnail for the list.
fn image_clip(app: &AppHandle, bytes: &[u8], now: u64) -> Option<Clip> {
    if bytes.len() > clips::MAX_IMAGE_BYTES {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?;
    let id = clips::new_id();
    let dir = media_dir(app);
    let (name, thumb) = (format!("{id}.png"), format!("{id}.thumb.png"));
    let is_png = bytes.starts_with(&[0x89, b'P', b'N', b'G']);
    if is_png {
        fs::write(dir.join(&name), bytes).ok()?;
    } else {
        img.save_with_format(dir.join(&name), image::ImageFormat::Png).ok()?;
    }
    let _ = img.thumbnail(THUMB, THUMB).save_with_format(dir.join(&thumb), image::ImageFormat::Png);
    private(&dir.join(&name));
    private(&dir.join(&thumb));
    Some(Clip {
        id,
        kind: Kind::Image,
        text: String::new(),
        files: vec![],
        rtf: None,
        html: None,
        image: Some(name),
        thumb: Some(thumb),
        width: Some(img.width()),
        height: Some(img.height()),
        bytes: bytes.len(),
        hash: clips::fingerprint(Kind::Image, bytes),
        source: None,
        source_name: None,
        created: now,
        used: now,
        starred: false,
        star: 0,
        label: String::new(),
        edited: false,
        count: 1,
    })
}

fn capture(app: &AppHandle, snap: pasteboard::Snapshot) {
    let st = app.state::<State>();
    let settings = st.settings.lock().unwrap().clone();
    let now = now_ms();
    let source_id = snap.source.as_ref().map(|s| s.0.as_str());
    if let Some(reason) = clips::skip_reason(&snap.types, source_id, &settings) {
        // Say so in the panel, but never what it was.
        *st.last_skip.lock().unwrap() = Some((reason.to_string(), now));
        changed(app);
        return;
    }
    // Files first (Finder also puts their names as text), then text (a copied paragraph can carry a picture of
    // itself), then an image.
    let clip = if !snap.files.is_empty() {
        clips::files_clip(snap.files, now)
    } else if let Some(text) = snap.text.filter(|t| !t.trim().is_empty()) {
        clips::text_clip(text, now).map(|mut c| {
            c.rtf = snap.rtf.filter(|r| r.len() <= clips::MAX_RICH_BYTES);
            c.html = snap.html.filter(|h| h.len() <= clips::MAX_RICH_BYTES);
            c
        })
    } else if let Some(bytes) = snap.image {
        image_clip(app, &bytes, now)
    } else {
        None
    };
    let Some(mut clip) = clip else { return };
    if let Some((id, name)) = snap.source {
        clip.source = Some(id).filter(|s| !s.is_empty());
        clip.source_name = Some(name).filter(|s| !s.is_empty());
    }
    let new_files = if clip.kind == Kind::Image { vec![clip.clone()] } else { vec![] };
    let gone = {
        let mut h = st.hist.lock().unwrap();
        if let Added::Again = h.add(clip) {
            // the same image again: the old clip's files stay, the new copies go
            delete_media(app, &new_files);
        }
        h.prune(now, &settings)
    };
    delete_media(app, &gone);
    save_history(app);
    changed(app);
}

fn start_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        // What's on the clipboard at launch is not a new copy.
        let mut last = pasteboard::change_count();
        let mut last_prune = Instant::now();
        loop {
            std::thread::sleep(POLL);
            let c = pasteboard::change_count();
            if c != last {
                last = c;
                if c != app.state::<State>().ours.load(Ordering::SeqCst) {
                    capture(&app, pasteboard::read());
                }
            }
            // time limits apply even when nothing is being copied
            if last_prune.elapsed() > Duration::from_secs(600) {
                last_prune = Instant::now();
                let st = app.state::<State>();
                let s = st.settings.lock().unwrap().clone();
                let gone = st.hist.lock().unwrap().prune(now_ms(), &s);
                if !gone.is_empty() {
                    delete_media(&app, &gone);
                    save_history(&app);
                    changed(&app);
                }
            }
        }
    });
}

// ---- Actions (shared by the panel and the agent socket) ----------------------------------------------------------

/// Puts a clip back on the clipboard. `plain` drops a text clip's formatting.
fn copy_clip(app: &AppHandle, id: &str, plain: bool) -> Result<Clip, String> {
    let st = app.state::<State>();
    let clip = st.hist.lock().unwrap().get(id).cloned().ok_or("no clip with that id")?;
    let count = match clip.kind {
        Kind::Text if plain => pasteboard::write_text(&clip.text, None, None),
        Kind::Text => pasteboard::write_text(&clip.text, clip.rtf.as_deref(), clip.html.as_deref()),
        Kind::Files if plain => pasteboard::write_text(&clip.text, None, None),
        Kind::Files => {
            let missing: Vec<&String> = clip.files.iter().filter(|f| !Path::new(f).exists()).collect();
            if !missing.is_empty() {
                return Err(format!("{} no longer exists", missing[0]));
            }
            pasteboard::write_files(&clip.files)
        }
        Kind::Image => {
            let f = clip.image.as_ref().ok_or("image missing")?;
            let bytes = fs::read(media_dir(app).join(f)).map_err(|e| format!("image missing: {e}"))?;
            pasteboard::write_png(&bytes)
        }
    };
    st.ours.store(count, Ordering::SeqCst);
    st.hist.lock().unwrap().touch(id, now_ms());
    save_history(app);
    changed(app);
    Ok(clip)
}

/// One clip as agents see it: long text cut to `max` characters (clip.get has the whole thing).
fn clip_json(app: &AppHandle, c: &Clip, max: usize) -> Value {
    let truncated = c.text.chars().count() > max;
    let text: String = if truncated { c.text.chars().take(max).collect() } else { c.text.clone() };
    json!({
        "id": c.id, "kind": c.kind, "text": text, "truncated": truncated, "files": c.files,
        "image": c.image.as_ref().map(|f| media_dir(app).join(f).to_string_lossy().into_owned()),
        "width": c.width, "height": c.height, "bytes": c.bytes,
        "source": c.source_name, "copied": c.used, "first_copied": c.created,
        "starred": c.starred, "star": c.star, "label": c.label, "edited": c.edited,
        "times_copied": c.count, "formatted": c.rtf.is_some() || c.html.is_some(),
    })
}

fn kind_arg(args: &Value) -> Result<Option<Kind>, String> {
    match args.get("kind").and_then(|k| k.as_str()) {
        None | Some("") | Some("any") => Ok(None),
        Some(k) => serde_json::from_value(json!(k)).map(Some).map_err(|_| format!("kind must be text, image or files, not {k}")),
    }
}

/// A yes/no argument; `pinned` is 0.1's name for `starred`.
fn flag(args: &Value, name: &str) -> Option<bool> {
    args.get(name).or_else(|| if name == "starred" { args.get("pinned") } else { None }).and_then(|v| v.as_bool())
}

/// Runs a change to the history, saves it and tells the panel.
fn change(app: &AppHandle, f: impl FnOnce(&mut History) -> Result<Clip, String>) -> Result<Value, String> {
    let c = f(&mut app.state::<State>().hist.lock().unwrap())?;
    save_history(app);
    changed(app);
    Ok(clip_json(app, &c, 200))
}

fn agent_call(app: &AppHandle, cmd: &str, args: &Value) -> Result<Value, String> {
    let st = app.state::<State>();
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10).clamp(1, 200) as usize;
    let id = || args.get("id").and_then(|v| v.as_str()).ok_or("id is required".to_string());
    match cmd {
        "status" => {
            let s = st.settings.lock().unwrap().clone();
            let n = st.hist.lock().unwrap().clips.len();
            Ok(json!({"version": env!("CARGO_PKG_VERSION"), "clips": n, "paused": s.paused, "settings": s}))
        }
        "sync.status" => Ok(json!(sync_status(app.clone()))),
        "sync.now" => {
            sync_once(app);
            Ok(json!(sync_status(app.clone())))
        }
        "sync.setup" => {
            let folder = args.get("folder").and_then(|v| v.as_str()).ok_or("folder is required")?;
            let pass = args.get("passphrase").and_then(|v| v.as_str()).ok_or("passphrase is required")?;
            sync_setup_inner(app, folder, pass).map(|s| json!(s))
        }
        "sync.off" => {
            sync_off_inner(app);
            Ok(json!(sync_status(app.clone())))
        }
        "clips.recent" | "clips.search" => {
            let q = if cmd == "clips.search" {
                args.get("query").and_then(|v| v.as_str()).ok_or("query is required")?.to_string()
            } else {
                String::new()
            };
            let kind = kind_arg(args)?;
            let starred_only = flag(args, "starred").unwrap_or(false);
            let h = st.hist.lock().unwrap();
            let found: Vec<Value> = h
                .search(&q, kind, usize::MAX)
                .into_iter()
                .filter(|c| !starred_only || c.starred)
                .take(limit)
                .map(|c| clip_json(app, c, 2000))
                .collect();
            Ok(json!(found))
        }
        "clip.get" => {
            let h = st.hist.lock().unwrap();
            let c = h.get(&id()?).ok_or("no clip with that id")?;
            Ok(clip_json(app, c, usize::MAX))
        }
        "clips.starred" => {
            let kind = kind_arg(args)?;
            let h = st.hist.lock().unwrap();
            let v: Vec<Value> =
                h.starred().into_iter().filter(|c| kind.is_none_or(|k| c.kind == k)).map(|c| clip_json(app, c, 2000)).collect();
            Ok(json!(v))
        }
        // clip.pin is 0.1's name for clip.star
        "clip.star" | "clip.pin" => {
            let on = flag(args, "starred").unwrap_or(true);
            change(app, |h| h.set_starred(&id()?, on).map(|c| c.clone()).ok_or_else(|| "no clip with that id".into()))
        }
        "clip.move" => {
            let to = args.get("position").and_then(|v| v.as_u64()).ok_or("position is required (1 = first)")?;
            let id = id()?;
            change(app, |h| {
                h.move_starred(&id, to.saturating_sub(1) as usize)?;
                Ok(h.get(&id).cloned().expect("moved"))
            })
        }
        "clip.edit" => {
            let label = args.get("label").and_then(|v| v.as_str());
            let text = args.get("text").and_then(|v| v.as_str());
            if label.is_none() && text.is_none() {
                return Err("give a label, text or both".into());
            }
            let id = id()?;
            change(app, |h| h.edit(&id, label, text).map(|c| c.clone()).map_err(String::from))
        }
        "clip.add" => {
            let text = args.get("text").and_then(|v| v.as_str()).ok_or("text is required")?;
            let label = args.get("label").and_then(|v| v.as_str()).unwrap_or("");
            change(app, |h| h.add_item(label, text, now_ms()).map(|c| c.clone()).map_err(String::from))
        }
        "clip.copy" => {
            let plain = args.get("plain").and_then(|v| v.as_bool()).unwrap_or(false);
            let c = copy_clip(app, &id()?, plain)?;
            Ok(clip_json(app, &c, 200))
        }
        _ => Err(format!("unknown command {cmd}")),
    }
}

// ---- Panel commands ------------------------------------------------------------------------------------------------

#[derive(Serialize)]
struct Snapshot {
    clips: Vec<Clip>,
    settings: Settings,
    media: String,
    version: &'static str,
    /// The hotkey as a Mac shows it ("⌃⌥V").
    hotkey: String,
    can_paste: bool,
    sync: SyncStatus,
    /// The plain-text hotkey as a Mac shows it, or empty when it's off.
    plain_hotkey: String,
    open_at_login: bool,
    /// Why the last copy wasn't kept, if it was in the last 10 seconds.
    skipped: Option<String>,
}

#[tauri::command]
fn snapshot(app: AppHandle) -> Snapshot {
    let st = app.state::<State>();
    let skipped = st.last_skip.lock().unwrap().clone().filter(|(_, t)| now_ms().saturating_sub(*t) < 10_000).map(|(r, _)| r);
    // one lock: two in the same expression would deadlock (the first guard lives to the end of the statement)
    let settings = st.settings.lock().unwrap().clone();
    Snapshot {
        clips: st.hist.lock().unwrap().clips.clone(),
        hotkey: hotkey_label(&settings.hotkey),
        sync: sync_status(app.clone()),
        plain_hotkey: if settings.plain_hotkey.is_empty() { String::new() } else { hotkey_label(&settings.plain_hotkey) },
        open_at_login: {
            use tauri_plugin_autostart::ManagerExt;
            app.autolaunch().is_enabled().unwrap_or(false)
        },
        settings,
        media: media_dir(&app).to_string_lossy().into_owned(),
        version: env!("CARGO_PKG_VERSION"),
        can_paste: pasteboard::ax_trusted(),
        skipped,
    }
}

/// Copies the clip and pastes it into the app that was in front: hides MingClip (so that app has focus again) and
/// types ⌘V. Without Accessibility it only copies; the panel then says to press ⌘V. Returns "pasted" or "copied".
#[tauri::command]
async fn paste(app: AppHandle, id: String, plain: bool) -> Result<String, String> {
    copy_clip(&app, &id, plain)?;
    hide(&app);
    #[cfg(target_os = "macos")]
    let _ = app.hide();
    pasteboard::restore_front();
    if !pasteboard::ax_trusted() {
        return Ok("copied".into());
    }
    std::thread::sleep(Duration::from_millis(180));
    Ok(if pasteboard::send_paste() { "pasted" } else { "copied" }.into())
}

#[tauri::command]
fn copy(app: AppHandle, id: String, plain: bool) -> Result<(), String> {
    copy_clip(&app, &id, plain).map(|_| ())
}

#[tauri::command]
fn star(app: AppHandle, id: String, starred: bool) -> Result<(), String> {
    agent_call(&app, "clip.star", &json!({"id": id, "starred": starred})).map(|_| ())
}

/// position: 1 = first in the starred list.
#[tauri::command]
fn move_star(app: AppHandle, id: String, position: u32) -> Result<(), String> {
    agent_call(&app, "clip.move", &json!({"id": id, "position": position})).map(|_| ())
}

/// Changes a clip's label and/or text (text clips only). Returns the clip's id.
#[tauri::command]
fn edit(app: AppHandle, id: String, label: Option<String>, text: Option<String>) -> Result<String, String> {
    let v = agent_call(&app, "clip.edit", &json!({"id": id, "label": label, "text": text}))?;
    Ok(v["id"].as_str().unwrap_or_default().to_string())
}

/// A new starred item typed in by hand. Returns its id.
#[tauri::command]
fn add_item(app: AppHandle, label: String, text: String) -> Result<String, String> {
    let v = agent_call(&app, "clip.add", &json!({"label": label, "text": text}))?;
    Ok(v["id"].as_str().unwrap_or_default().to_string())
}

#[tauri::command]
fn delete(app: AppHandle, id: String) {
    let gone = app.state::<State>().hist.lock().unwrap().remove(&id);
    if let Some(c) = gone {
        delete_media(&app, &[c]);
        save_history(&app);
        changed(&app);
    }
}

#[tauri::command]
fn clear(app: AppHandle, keep_starred: bool) {
    let gone = app.state::<State>().hist.lock().unwrap().clear(keep_starred);
    delete_media(&app, &gone);
    save_history(&app);
    changed(&app);
}

/// Saves the settings. A new hotkey is registered first; if macOS won't take it (bad keys, or another app has it),
/// nothing is saved and the old one stays.
#[tauri::command]
fn set_settings(app: AppHandle, mut settings: Settings) -> Result<(), String> {
    let st = app.state::<State>();
    // the sync folder changes only through sync_setup / sync_off (the panel's copy may be out of date)
    settings.sync_dir = st.settings.lock().unwrap().sync_dir.clone();
    let old = st.settings.lock().unwrap().hotkey.clone();
    if !settings.plain_hotkey.is_empty() && same_keys(&settings.plain_hotkey, &settings.hotkey) {
        return Err("Those keys already open MingClip. Pick different ones.".into());
    }
    if settings.hotkey != old {
        swap_shortcut(&app, &old, &settings.hotkey)?;
        set_open_label(&app, &hotkey_label(&settings.hotkey));
    }
    let old_plain = st.settings.lock().unwrap().plain_hotkey.clone();
    if settings.plain_hotkey != old_plain {
        swap_shortcut(&app, &old_plain, &settings.plain_hotkey)?;
    }
    *st.settings.lock().unwrap() = settings.clone();
    let gone = st.hist.lock().unwrap().prune(now_ms(), &settings);
    delete_media(&app, &gone);
    save_settings(&app);
    save_history(&app);
    set_paused_menu(&app, settings.paused);
    changed(&app);
    Ok(())
}

/// Moves a global shortcut from `old` to `new` (either may be empty = none). If macOS won't take `new`, `old` stays.
fn swap_shortcut(app: &AppHandle, old: &str, new: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    if !old.is_empty() {
        let _ = gs.unregister(old);
    }
    if new.is_empty() {
        return Ok(());
    }
    if let Err(e) = gs.register(new) {
        if !old.is_empty() {
            let _ = gs.register(old);
        }
        return Err(format!("Couldn't use {}: {e}. Another app may already use it.", hotkey_label(new)));
    }
    Ok(())
}

fn keys_id(accel: &str) -> Option<u32> {
    accel.parse::<tauri_plugin_global_shortcut::Shortcut>().ok().map(|k| k.id())
}

fn same_keys(a: &str, b: &str) -> bool {
    keys_id(a).is_some() && keys_id(a) == keys_id(b)
}

/// Both hotkeys: (open the panel, paste plain text).
fn hotkeys(app: &AppHandle) -> (String, String) {
    let s = app.state::<State>().settings.lock().unwrap().clone();
    (s.hotkey, s.plain_hotkey)
}

/// The plain-text hotkey: whatever text is on the clipboard now goes back on it without formatting and is pasted
/// (⌘V into the app in front, with Accessibility; without it, the clipboard is plain and the person presses ⌘V).
/// Files and images are left alone.
fn paste_plain_now(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let snap = pasteboard::read();
        if !snap.files.is_empty() {
            return;
        }
        let Some(text) = snap.text.filter(|t| !t.is_empty()) else { return };
        let st = app.state::<State>();
        st.ours.store(pasteboard::write_text(&text, None, None), Ordering::SeqCst);
        // let go of the hotkey's own keys first, or the app sees ⌃⌥⇧⌘V
        std::thread::sleep(Duration::from_millis(150));
        pasteboard::send_paste();
    });
}

/// The panel turns the hotkey off while it records a new one, so pressing the current keys doesn't close it.
#[tauri::command]
fn hotkey_recording(app: AppHandle, active: bool) {
    let (open, plain) = hotkeys(&app);
    let gs = app.global_shortcut();
    for hk in [open, plain].iter().filter(|h| !h.is_empty()) {
        if active {
            let _ = gs.unregister(hk.as_str());
        } else if !gs.is_registered(hk.as_str()) {
            let _ = gs.register(hk.as_str());
        }
    }
}

/// Registers the saved hotkey, or the default if the saved one can't be used.
fn register_hotkey(app: &AppHandle) {
    let st = app.state::<State>();
    let hk = st.settings.lock().unwrap().hotkey.clone();
    let gs = app.global_shortcut();
    if let Err(e) = gs.register(hk.as_str()) {
        eprintln!("MingClip: couldn't register {hk}: {e}");
        if hk != clips::DEFAULT_HOTKEY && gs.register(clips::DEFAULT_HOTKEY).is_ok() {
            st.settings.lock().unwrap().hotkey = clips::DEFAULT_HOTKEY.into();
            save_settings(app);
        }
    }
    let plain = st.settings.lock().unwrap().plain_hotkey.clone();
    if !plain.is_empty() {
        if let Err(e) = gs.register(plain.as_str()) {
            eprintln!("MingClip: couldn't register {plain}: {e}");
        }
    }
}

struct OpenItem(MenuItem<tauri::Wry>);

fn set_open_label(app: &AppHandle, label: &str) {
    let h = app.clone();
    let text = format!("Open MingClip    {label}");
    let _ = app.run_on_main_thread(move || {
        if let Some(item) = h.try_state::<OpenItem>() {
            let _ = item.0.set_text(text);
        }
    });
}

fn set_paused(app: &AppHandle, paused: bool) {
    let mut s = app.state::<State>().settings.lock().unwrap().clone();
    s.paused = paused;
    let _ = set_settings(app.clone(), s);
}

#[tauri::command]
fn ask_accessibility() -> bool {
    pasteboard::ax_request()
}

#[tauri::command]
fn hide_panel(app: AppHandle) {
    hide(&app);
}

/// Open at login: a LaunchAgent pointing at this copy of the app. Returns whether it's on now.
#[tauri::command]
fn set_open_at_login(app: AppHandle, on: bool) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if on { al.enable() } else { al.disable() }.map_err(|e| format!("Couldn't change open at login: {e}"))?;
    let now = al.is_enabled().unwrap_or(on);
    changed(&app);
    Ok(now)
}

#[derive(Serialize)]
struct AppInfo {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct Apps {
    /// Apps to choose from: the ones running now and the ones clips were copied from, by name, not already ignored.
    choices: Vec<AppInfo>,
    /// Names for the ignored bundle ids (the id itself when the app isn't installed).
    names: std::collections::HashMap<String, String>,
}

#[tauri::command]
fn apps(app: AppHandle) -> Apps {
    let st = app.state::<State>();
    let ignored = st.settings.lock().unwrap().ignore_apps.clone();
    let mut seen: std::collections::BTreeMap<String, String> = pasteboard::running_apps().into_iter().collect();
    for c in st.hist.lock().unwrap().clips.iter() {
        if let (Some(id), Some(name)) = (&c.source, &c.source_name) {
            seen.entry(id.clone()).or_insert_with(|| name.clone());
        }
    }
    let ours = app.config().identifier.clone();
    let mut choices: Vec<AppInfo> = seen
        .into_iter()
        .filter(|(id, _)| *id != ours && !ignored.contains(id))
        .map(|(id, name)| AppInfo { id, name })
        .collect();
    choices.sort_by_key(|a| a.name.to_lowercase());
    let names = ignored.iter().map(|id| (id.clone(), pasteboard::app_name(id).unwrap_or_else(|| id.clone()))).collect();
    Apps { choices, names }
}

// ---- Sync (the Starred list, between computers, through a folder) --------------------------------------------------

#[derive(Default)]
struct SyncRt {
    key: Option<sync::Key>,
    state: sync::State,
    device: String,
    name: String,
    last: Option<u64>,
    last_write: u64,
    error: Option<String>,
    others: Vec<OtherComputer>,
    unreadable: usize,
}

#[derive(Serialize, Clone, PartialEq)]
struct OtherComputer {
    name: String,
    /// When it last wrote its file (ms since 1970).
    seen: u64,
}

#[derive(Serialize, Clone)]
struct SyncStatus {
    on: bool,
    folder: String,
    /// This computer's name, as the others see it.
    name: String,
    last: Option<u64>,
    error: Option<String>,
    others: Vec<OtherComputer>,
    /// Files in the folder that couldn't be read (still syncing, or written with another passphrase).
    unreadable: usize,
}

const SYNC_EVERY: Duration = Duration::from_secs(3);
/// Even with nothing new, a computer rewrites its file this often so the others can show when it was last seen.
const SYNC_HEARTBEAT_MS: u64 = 10 * 60_000;

fn computer_name() -> String {
    #[cfg(target_os = "macos")]
    let n = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string());
    #[cfg(not(target_os = "macos"))]
    let n = std::env::var("COMPUTERNAME").ok();
    n.filter(|s| !s.is_empty()).unwrap_or_else(|| "This computer".into())
}

/// Loads this computer's sync identity, key and state at launch.
fn sync_init(dir: &Path, settings: &Settings) -> SyncRt {
    let id_path = dir.join("device-id");
    let device = fs::read_to_string(&id_path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| {
        let id = clips::new_id();
        let _ = write_atomic(&id_path, id.as_bytes());
        id
    });
    let key = if settings.sync_dir.is_empty() {
        None
    } else {
        use base64::Engine;
        fs::read_to_string(dir.join("sync.key"))
            .ok()
            .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s.trim()).ok())
            .and_then(|b| <sync::Key>::try_from(b.as_slice()).ok())
    };
    SyncRt { key, state: load_json(&dir.join("sync-state.json")), device, name: computer_name(), ..Default::default() }
}

#[tauri::command]
fn sync_status(app: AppHandle) -> SyncStatus {
    let st = app.state::<State>();
    let folder = st.settings.lock().unwrap().sync_dir.clone();
    let rt = st.sync.lock().unwrap();
    SyncStatus {
        on: rt.key.is_some() && !folder.is_empty(),
        folder,
        name: rt.name.clone(),
        last: rt.last,
        error: rt.error.clone(),
        others: rt.others.clone(),
        unreadable: rt.unreadable,
    }
}

/// One sync round: read the other computers' files, merge, apply here, write ours if anything changed.
fn sync_once(app: &AppHandle) {
    let st = app.state::<State>();
    let folder = st.settings.lock().unwrap().sync_dir.clone();
    let (key, device, name) = {
        let rt = st.sync.lock().unwrap();
        match rt.key {
            Some(k) if !folder.is_empty() => (k, rt.device.clone(), rt.name.clone()),
            _ => return,
        }
    };
    let now = now_ms();
    let (files, bad) = match sync::read_others(&folder, &key, &device) {
        Ok(x) => x,
        Err(e) => {
            let mut rt = st.sync.lock().unwrap();
            if rt.error.as_deref() != Some(e.as_str()) {
                rt.error = Some(e);
                drop(rt);
                changed(app);
            }
            return;
        }
    };
    let remotes: Vec<sync::State> = files.iter().map(|f| f.state.clone()).collect();
    let (local, state_changed, mine) = {
        let mut h = st.hist.lock().unwrap();
        let mut rt = st.sync.lock().unwrap();
        let (l, s) = sync::round(&mut h, &mut rt.state, &remotes, now);
        (l, s, sync::DeviceFile { device: device.clone(), name, updated: now, state: rt.state.clone() })
    };
    if local {
        save_history(app);
    }
    if state_changed {
        let _ = write_atomic(&data_dir(app).join("sync-state.json"), &serde_json::to_vec(&mine.state).unwrap_or_default());
    }
    let last_write = st.sync.lock().unwrap().last_write;
    let need_write =
        state_changed || now.saturating_sub(last_write) > SYNC_HEARTBEAT_MS || !sync::has_mine(&folder, &device);
    let write_err = if need_write { sync::write_mine(&folder, &key, &mine).err() } else { None };
    let mut others: Vec<OtherComputer> = files.iter().map(|f| OtherComputer { name: f.name.clone(), seen: f.updated }).collect();
    others.sort_by(|a, b| a.name.cmp(&b.name));
    let tell = {
        let mut rt = st.sync.lock().unwrap();
        if need_write && write_err.is_none() {
            rt.last_write = now;
        }
        let news = rt.error != write_err || rt.others != others || rt.unreadable != bad;
        rt.last = Some(now);
        rt.error = write_err;
        rt.others = others;
        rt.unreadable = bad;
        news || local
    };
    if tell {
        changed(app);
    }
}

fn start_sync(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(SYNC_EVERY);
        sync_once(&app);
    });
}

fn sync_setup_inner(app: &AppHandle, folder: &str, passphrase: &str) -> Result<SyncStatus, String> {
    let key = sync::join(folder, passphrase)?;
    let dir = data_dir(app);
    {
        use base64::Engine;
        write_atomic(&dir.join("sync.key"), base64::engine::general_purpose::STANDARD.encode(key).as_bytes())
            .map_err(|e| format!("Couldn't save the key: {e}"))?;
    }
    let _ = fs::remove_file(dir.join("sync-state.json"));
    let st = app.state::<State>();
    {
        let mut rt = st.sync.lock().unwrap();
        rt.key = Some(key);
        rt.state = sync::State::default();
        rt.error = None;
        rt.others.clear();
        rt.last = None;
        rt.last_write = 0;
    }
    st.settings.lock().unwrap().sync_dir = folder.to_string();
    save_settings(app);
    sync_once(app);
    changed(app);
    Ok(sync_status(app.clone()))
}

/// Turns sync off here: forgets the key, takes this computer's file out of the folder. The Starred list stays.
fn sync_off_inner(app: &AppHandle) {
    let st = app.state::<State>();
    let folder = std::mem::take(&mut st.settings.lock().unwrap().sync_dir);
    let device = {
        let mut rt = st.sync.lock().unwrap();
        rt.key = None;
        rt.state = sync::State::default();
        rt.error = None;
        rt.others.clear();
        rt.last = None;
        rt.device.clone()
    };
    if !folder.is_empty() {
        sync::remove_mine(&folder, &device);
    }
    let dir = data_dir(app);
    let _ = fs::remove_file(dir.join("sync.key"));
    let _ = fs::remove_file(dir.join("sync-state.json"));
    save_settings(app);
    changed(app);
}

/// Argon2 takes a moment: off the main thread.
#[tauri::command]
async fn sync_setup(app: AppHandle, folder: String, passphrase: String) -> Result<SyncStatus, String> {
    sync_setup_inner(&app, &folder, &passphrase)
}

#[tauri::command]
fn sync_off(app: AppHandle) {
    sync_off_inner(&app);
}

#[tauri::command]
async fn sync_now(app: AppHandle) -> SyncStatus {
    sync_once(&app);
    sync_status(app)
}

/// The system folder picker. The panel stays open behind it.
#[tauri::command]
async fn choose_folder(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let st = app.state::<State>();
    st.modal.store(true, Ordering::SeqCst);
    let picked = app.dialog().file().set_title("Choose a folder to sync through").blocking_pick_folder();
    st.modal.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(PANEL) {
        let _ = w.set_focus();
    }
    picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
}

// ---- Panel, tray and hub ------------------------------------------------------------------------------------------

/// The Four Ounces hub (kratner/fourounces-hub): while it runs, MingClip's own icon is hidden and the panel opens
/// under the hub's icon instead.
static HUB: Mutex<Option<Option<hub::Anchor>>> = Mutex::new(None);

fn hub_rect() -> Option<Rect> {
    let a = (*HUB.lock().unwrap())??;
    Some(Rect {
        position: tauri::Position::Physical(PhysicalPosition::new(a.x as i32, a.y as i32)),
        size: tauri::Size::Physical(tauri::PhysicalSize::new(a.w as u32, a.h as u32)),
    })
}

fn start_hub(app: &AppHandle) {
    let (a, b) = (app.clone(), app.clone());
    let label = hotkey_label(&app.state::<State>().settings.lock().unwrap().hotkey);
    hub::start(
        "live.fourounces.mingclip",
        "MingClip",
        vec![
            ("open", format!("Open MingClip    {label}")),
            ("pause", "Pause / resume capture".into()),
            ("about", "About MingClip".into()),
            ("-", String::new()),
            ("quit", "Quit MingClip".into()),
        ],
        move |on| {
            *HUB.lock().unwrap() = if on { Some(None) } else { None };
            let h = a.clone();
            let _ = a.run_on_main_thread(move || {
                if let Some(t) = h.tray_by_id(TRAY) {
                    let _ = t.set_visible(!on);
                }
            });
        },
        move |cmd| {
            if let Some(anchor) = cmd.anchor {
                if let Some(slot) = HUB.lock().unwrap().as_mut() {
                    *slot = Some(anchor);
                }
            }
            match cmd.action.as_str() {
                "open" => toggle(&b, hub_rect()),
                "pause" => {
                    let p = b.state::<State>().settings.lock().unwrap().paused;
                    set_paused(&b, !p);
                }
                "about" => about(&b, hub_rect()),
                "quit" => b.exit(0),
                _ => {}
            }
        },
    );
}

fn hide(app: &AppHandle) {
    hotkey_recording(app.clone(), false);
    if let Some(w) = app.get_webview_window(PANEL) {
        let _ = w.hide();
        *app.state::<State>().hidden_at.lock().unwrap() = Some(Instant::now());
    }
}

fn about(app: &AppHandle, rect: Option<Rect>) {
    let open = app.get_webview_window(PANEL).map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false);
    if !open {
        toggle(app, rect);
    }
    let _ = app.emit("clips:about", ());
}

fn show_panel(app: &AppHandle) {
    let open = app.get_webview_window(PANEL).map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false);
    if !open {
        toggle(app, None);
    }
}

/// Opens the panel under the menu-bar icon (or the hub's), or shuts it. From the hotkey (no icon rect), it opens
/// under the icon too, so it's always in the same place.
fn toggle(app: &AppHandle, rect: Option<Rect>) {
    let Some(w) = app.get_webview_window(PANEL) else { return };
    if w.is_visible().unwrap_or(false) {
        hide(app);
        return;
    }
    // Clicking the icon while the panel is open first blurs (and hides) it; don't reopen on that same click.
    let just_hidden = app.state::<State>().hidden_at.lock().unwrap().map(|t| t.elapsed() < Duration::from_millis(250));
    if just_hidden == Some(true) && rect.is_some() {
        return;
    }
    pasteboard::remember_front();
    let hub_on = HUB.lock().unwrap().is_some();
    let rect = rect.or_else(|| if hub_on { hub_rect() } else { app.tray_by_id(TRAY).and_then(|t| t.rect().ok().flatten()) });
    if let Some(rect) = rect {
        let scale = w.scale_factor().unwrap_or(1.0);
        let pos = rect.position.to_physical::<f64>(scale);
        let size = rect.size.to_physical::<f64>(scale);
        let (width, height) =
            w.outer_size().map(|s| (s.width as f64, s.height as f64)).unwrap_or((380.0 * scale, 540.0 * scale));
        let gap = 4.0 * scale;
        let mut x = pos.x + size.width / 2.0 - width / 2.0;
        let mut y = pos.y + size.height + gap;
        if let Ok(Some(m)) = w.monitor_from_point(pos.x, pos.y) {
            let area = m.work_area();
            let (ax, ay) = (area.position.x as f64, area.position.y as f64);
            let (aw, ah) = (area.size.width as f64, area.size.height as f64);
            let left = ax + 8.0 * scale;
            let right = ax + aw - width - 8.0 * scale;
            x = x.clamp(left, right.max(left));
            if y + height > ay + ah {
                y = pos.y - height - gap;
            }
            let bottom = ay + ah - height - 8.0 * scale;
            y = y.clamp(ay, bottom.max(ay));
        }
        let _ = w.set_position(PhysicalPosition::new(x, y));
    } else {
        let _ = w.center();
    }
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit("clips:shown", ());
}

fn set_paused_menu(app: &AppHandle, paused: bool) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(item) = h.try_state::<PauseItem>() {
            let _ = item.0.set_checked(paused);
        }
        if let Some(t) = h.tray_by_id(TRAY) {
            let _ = t.set_tooltip(Some(if paused { "MingClip (paused)" } else { "MingClip" }));
        }
    });
}

struct PauseItem(CheckMenuItem<tauri::Wry>);

fn build_tray(app: &AppHandle, paused: bool) -> tauri::Result<()> {
    let label = hotkey_label(&app.state::<State>().settings.lock().unwrap().hotkey);
    let open = MenuItem::with_id(app, "open", format!("Open MingClip    {label}"), true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause capture", true, paused, None::<&str>)?;
    let about_item = MenuItem::with_id(app, "about", "About MingClip", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit MingClip", true, Some("CmdOrCtrl+Q"))?;
    let menu = Menu::with_items(
        app,
        &[&open, &pause, &PredefinedMenuItem::separator(app)?, &about_item, &PredefinedMenuItem::separator(app)?, &quit],
    )?;
    app.manage(PauseItem(pause));
    app.manage(OpenItem(open.clone()));
    let builder = TrayIconBuilder::with_id(TRAY);
    // macOS draws the template (black + alpha) in the menu bar's own colour; Windows shows the gold glyph as is.
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray-windows.png"))?);
    builder
        .tooltip(if paused { "MingClip (paused)" } else { "MingClip" })
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => toggle(app, None),
            "pause" => {
                let p = app.state::<State>().settings.lock().unwrap().paused;
                set_paused(app, !p);
            }
            "about" => about(app, None),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event
            {
                toggle(tray.app_handle(), Some(rect));
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_panel(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let plain = hotkeys(app).1;
                        if !plain.is_empty() && keys_id(&plain) == Some(shortcut.id()) {
                            paste_plain_now(app);
                        } else {
                            toggle(app, None);
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            snapshot, paste, copy, star, move_star, edit, add_item, delete, clear, set_settings, ask_accessibility,
            hide_panel, hotkey_recording, set_open_at_login, apps, sync_status, sync_setup, sync_off, sync_now, choose_folder
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle().clone();
            let dir = data_dir(&handle);
            let first_run = !dir.join("settings.json").exists();
            let settings: Settings = load_json(&dir.join("settings.json"));
            let mut hist: History = load_json(&dir.join("history.json"));
            hist.fix_star_order();
            let gone = hist.prune(now_ms(), &settings);
            let paused = settings.paused;
            let sync_rt = sync_init(&dir, &settings);
            app.manage(State {
                hist: Mutex::new(hist),
                settings: Mutex::new(settings),
                ours: AtomicIsize::new(-1),
                last_skip: Mutex::new(None),
                hidden_at: Mutex::new(None),
                sync: Mutex::new(sync_rt),
                modal: AtomicBool::new(false),
            });
            delete_media(&handle, &gone);
            if first_run {
                save_settings(&handle);
            }
            build_tray(&handle, paused)?;
            start_hub(&handle);
            register_hotkey(&handle);
            let h = handle.clone();
            agent::serve(dir.join("agent.sock"), move |cmd, args| agent_call(&h, cmd, args));
            start_watcher(handle.clone());
            start_sync(handle.clone());
            if first_run {
                let h = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1500));
                    let h2 = h.clone();
                    let _ = h.run_on_main_thread(move || show_panel(&h2));
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(false)
                if window.label() == PANEL && !window.app_handle().state::<State>().modal.load(Ordering::SeqCst) =>
            {
                hide(window.app_handle())
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide(window.app_handle());
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building MingClip")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_panel(_app);
            }
            if let tauri::RunEvent::Exit = _event {
                let _ = fs::remove_file(data_dir(_app).join("agent.sock"));
                let _ = fs::remove_file(data_dir(_app).join("agent.port"));
            }
        });
}
