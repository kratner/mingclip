// The clipboard history itself: what a clip is, how a new copy joins the list, what's kept and for how long, search,
// and which copies are never kept (the privacy rules). No AppKit and no Tauri here, so all of it is unit-tested.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    Files,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    pub id: String,
    pub kind: Kind,
    /// The text; for files, their paths one per line; for an image, empty.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<String>,
    /// Text clips: the formatting as copied (RTF and HTML), so a normal paste keeps it and a plain paste drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Image clips: the PNG's file name in the media folder, and a smaller copy for the list.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Size of what was copied, in bytes.
    #[serde(default)]
    pub bytes: usize,
    /// Fingerprint of the content: copying the same thing again moves the old clip to the top instead of adding one.
    pub hash: String,
    /// The app that was in front when it was copied (bundle id and name), when known.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub source_name: Option<String>,
    /// First copied, and last copied or pasted (ms since 1970). The list is ordered by `used`.
    pub created: u64,
    pub used: u64,
    /// Starred clips are the list of things used often: kept until unstarred, in the order `star` gives (1 = first).
    /// (Saved as `pinned` before 0.2.)
    #[serde(default, alias = "pinned")]
    pub starred: bool,
    #[serde(default)]
    pub star: u32,
    /// A name for the clip, shown above it and searched with it. Empty = none.
    #[serde(default)]
    pub label: String,
    /// The text was changed by hand (or typed in as a new item) rather than copied as it is.
    #[serde(default)]
    pub edited: bool,
    /// How many times it has been copied.
    #[serde(default = "one")]
    pub count: u32,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Capture is paused: nothing new is kept until it's turned back on.
    pub paused: bool,
    /// How long each kind is kept, in days (0 = until the list is full).
    pub keep_text_days: u32,
    pub keep_image_days: u32,
    pub keep_files_days: u32,
    /// Starred clips not used for this many days are dropped (0 = kept until unstarred). They never count towards
    /// max_items.
    pub keep_starred_days: u32,
    /// The most unstarred clips kept; the oldest go first.
    pub max_items: usize,
    /// Bundle ids (Mac) whose copies are never kept, on top of the built-in password managers.
    pub ignore_apps: Vec<String>,
    /// The global shortcut that opens the panel, as an accelerator ("Ctrl+Alt+V", "Super+Shift+KeyV").
    pub hotkey: String,
    /// The folder the Starred list syncs through (empty = sync off). The passphrase's key is kept apart, in sync.key.
    pub sync_dir: String,
    /// The global shortcut that pastes what's on the clipboard now as plain text (empty = off).
    pub plain_hotkey: String,
}

pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+V";
pub const DEFAULT_PLAIN_HOTKEY: &str = "Ctrl+Alt+Shift+V";

impl Default for Settings {
    fn default() -> Self {
        Settings {
            paused: false,
            keep_text_days: 30,
            keep_image_days: 7,
            keep_files_days: 30,
            max_items: 500,
            keep_starred_days: 0,
            ignore_apps: vec![],
            hotkey: DEFAULT_HOTKEY.into(),
            sync_dir: String::new(),
            plain_hotkey: DEFAULT_PLAIN_HOTKEY.into(),
        }
    }
}

impl Settings {
    fn keep_ms(&self, kind: Kind) -> Option<u64> {
        let days = match kind {
            Kind::Text => self.keep_text_days,
            Kind::Image => self.keep_image_days,
            Kind::Files => self.keep_files_days,
        };
        (days > 0).then(|| days as u64 * 86_400_000)
    }

    fn keep_starred_ms(&self) -> Option<u64> {
        (self.keep_starred_days > 0).then(|| self.keep_starred_days as u64 * 86_400_000)
    }
}

/// How a hotkey is shown: on a Mac "Ctrl+Alt+KeyV" → "⌃⌥V", on Windows "Ctrl+Alt+V".
pub fn hotkey_label(accel: &str) -> String {
    if cfg!(windows) { hotkey_label_windows(accel) } else { hotkey_label_mac(accel) }
}

pub fn hotkey_label_windows(accel: &str) -> String {
    let mac = hotkey_label_mac(accel);
    let mut parts: Vec<String> = vec![];
    let mut key = String::new();
    for ch in mac.chars() {
        match ch {
            '⌃' => parts.push("Ctrl".into()),
            '⌥' => parts.push("Alt".into()),
            '⇧' => parts.push("Shift".into()),
            '⌘' => parts.push("Win".into()),
            c => key.push(c),
        }
    }
    parts.push(key);
    parts.join("+")
}

fn hotkey_label_mac(accel: &str) -> String {
    let (mut mods, mut key) = (String::new(), String::new());
    let mut have = [false; 4];
    for t in accel.split('+').map(str::trim) {
        match t.to_uppercase().as_str() {
            "CONTROL" | "CTRL" => have[0] = true,
            "OPTION" | "ALT" => have[1] = true,
            "SHIFT" => have[2] = true,
            "COMMAND" | "CMD" | "SUPER" | "META" => have[3] = true,
            "COMMANDORCONTROL" | "COMMANDORCTRL" | "CMDORCTRL" | "CMDORCONTROL" => have[3] = true,
            _ => {
                let k = t.strip_prefix("Key").or_else(|| t.strip_prefix("Digit")).unwrap_or(t);
                key = match k {
                    "ArrowUp" => "↑", "ArrowDown" => "↓", "ArrowLeft" => "←", "ArrowRight" => "→",
                    "Space" => "Space", "Enter" => "↩", "Backspace" => "⌫", "Tab" => "⇥", "Escape" => "⎋",
                    "Backquote" => "`", "Minus" => "-", "Equal" => "=", "BracketLeft" => "[", "BracketRight" => "]",
                    "Backslash" => "\\", "Semicolon" => ";", "Quote" => "'", "Comma" => ",", "Period" => ".",
                    "Slash" => "/",
                    other => other,
                }
                .to_string();
                if key.chars().count() == 1 {
                    key = key.to_uppercase();
                }
            }
        }
    }
    for (on, sym) in have.iter().zip(["⌃", "⌥", "⇧", "⌘"]) {
        if *on {
            mods.push_str(sym);
        }
    }
    mods + &key
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub clips: Vec<Clip>,
}

/// Biggest text kept (a copied log or file is still fine; a copied database dump isn't).
pub const MAX_TEXT_BYTES: usize = 1_000_000;
/// Formatting bigger than this is dropped (the plain text is still kept).
pub const MAX_RICH_BYTES: usize = 2_000_000;
/// Biggest image kept (decoded PNG/TIFF as copied).
pub const MAX_IMAGE_BYTES: usize = 40_000_000;

/// Longest label kept.
pub const MAX_LABEL_CHARS: usize = 200;

pub enum Added {
    New,
    /// Already in the history: moved to the top.
    Again,
}

impl History {
    /// Puts a fresh copy at the top. The same content copied again moves the existing clip up (keeping its star,
    /// label and id) rather than adding a duplicate.
    pub fn add(&mut self, clip: Clip) -> Added {
        if let Some(i) = self.clips.iter().position(|c| c.hash == clip.hash) {
            let mut old = self.clips.remove(i);
            old.used = clip.used;
            old.count = old.count.saturating_add(1);
            if (clip.rtf.is_some() || clip.html.is_some()) && !old.edited {
                // the same words with new formatting: the latest formatting wins
                old.rtf = clip.rtf;
                old.html = clip.html;
            }
            if clip.source.is_some() {
                old.source = clip.source;
                old.source_name = clip.source_name;
            }
            self.clips.insert(0, old);
            return Added::Again;
        }
        self.clips.insert(0, clip);
        Added::New
    }

    /// Marks a clip as just used (pasted or copied back) and moves it to the top.
    pub fn touch(&mut self, id: &str, now: u64) -> bool {
        let Some(i) = self.clips.iter().position(|c| c.id == id) else { return false };
        let mut c = self.clips.remove(i);
        c.used = now;
        self.clips.insert(0, c);
        true
    }

    pub fn get(&self, id: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    /// The starred clips in their own order.
    pub fn starred(&self) -> Vec<&Clip> {
        let mut v: Vec<&Clip> = self.clips.iter().filter(|c| c.starred).collect();
        v.sort_by_key(|c| c.star);
        v
    }

    /// Numbers the starred clips 1, 2, 3… in their current order (after one is added, removed or moved).
    pub(crate) fn renumber(&mut self, order: &[String]) {
        for c in self.clips.iter_mut() {
            c.star = order.iter().position(|id| *id == c.id).map(|i| i as u32 + 1).unwrap_or(0);
            c.starred = c.star > 0;
        }
    }

    fn star_order(&self) -> Vec<String> {
        self.starred().into_iter().map(|c| c.id.clone()).collect()
    }

    /// Stars a clip (it goes to the end of the starred list) or unstars it.
    pub fn set_starred(&mut self, id: &str, on: bool) -> Option<&Clip> {
        let c = self.get(id)?;
        if c.starred != on {
            let mut order = self.star_order();
            if on {
                order.push(id.to_string());
            } else {
                order.retain(|x| x != id);
            }
            self.renumber(&order);
        }
        self.get(id)
    }

    /// Moves a starred clip to position `to` (0 = first) in the starred list.
    pub fn move_starred(&mut self, id: &str, to: usize) -> Result<(), &'static str> {
        let mut order = self.star_order();
        let from = order.iter().position(|x| x == id).ok_or("that clip isn't starred")?;
        let item = order.remove(from);
        order.insert(to.min(order.len()), item);
        self.renumber(&order);
        Ok(())
    }

    /// Changes a clip's label and, for a text clip, its text. Edited text is plain (the copied formatting no longer
    /// matches it, so it's dropped). If the new text is the same as another clip's, the two become one: the edited
    /// clip stays and takes the other's star if it had none.
    pub fn edit(&mut self, id: &str, label: Option<&str>, text: Option<&str>) -> Result<&Clip, &'static str> {
        let i = self.clips.iter().position(|c| c.id == id).ok_or("no clip with that id")?;
        if let Some(t) = text {
            if self.clips[i].kind != Kind::Text {
                return Err("only text clips can be edited; images and files can have a label");
            }
            if t.trim().is_empty() {
                return Err("the text can't be empty");
            }
            if t.len() > MAX_TEXT_BYTES {
                return Err("that text is too long to keep");
            }
        }
        if let Some(l) = label {
            self.clips[i].label = l.trim().chars().take(MAX_LABEL_CHARS).collect();
        }
        if let Some(t) = text.filter(|t| *t != self.clips[i].text) {
            let hash = fingerprint(Kind::Text, t.as_bytes());
            let c = &mut self.clips[i];
            c.text = t.to_string();
            c.bytes = t.len();
            c.hash = hash.clone();
            c.rtf = None;
            c.html = None;
            c.edited = true;
            if let Some(j) = self.clips.iter().position(|o| o.hash == hash && o.id != id) {
                let mut order = self.star_order();
                let other = self.clips.remove(j);
                let me = self.clips.iter_mut().find(|c| c.id == id).expect("still there");
                me.count = me.count.saturating_add(other.count);
                if me.label.is_empty() {
                    me.label = other.label.clone();
                }
                if other.starred && !me.starred {
                    // take the other's place in the starred list
                    if let Some(p) = order.iter().position(|x| *x == other.id) {
                        order[p] = id.to_string();
                    }
                } else {
                    order.retain(|x| *x != other.id);
                }
                self.renumber(&order);
            }
        }
        Ok(self.get(id).expect("still there"))
    }

    /// A new text item typed in by hand (not copied): starred, at the end of the starred list. If the same text is
    /// already in the history, that clip is starred and labelled instead.
    pub fn add_item(&mut self, label: &str, text: &str, now: u64) -> Result<&Clip, &'static str> {
        let mut c = text_clip(text.to_string(), now).ok_or(if text.trim().is_empty() {
            "the text can't be empty"
        } else {
            "that text is too long to keep"
        })?;
        c.edited = true;
        let id = match self.clips.iter().find(|o| o.hash == c.hash) {
            Some(o) => o.id.clone(),
            None => {
                let id = c.id.clone();
                self.clips.insert(0, c);
                id
            }
        };
        if !label.trim().is_empty() {
            self.edit(&id, Some(label), None)?;
        }
        self.set_starred(&id, true);
        Ok(self.get(&id).expect("just added"))
    }

    /// Removes one clip; returns it so its image files can be deleted.
    pub fn remove(&mut self, id: &str) -> Option<Clip> {
        let i = self.clips.iter().position(|c| c.id == id)?;
        let c = self.clips.remove(i);
        if c.starred {
            let order = self.star_order();
            self.renumber(&order);
        }
        Some(c)
    }

    /// Clear history: removes every clip, or every unstarred one. Returns what was removed.
    pub fn clear(&mut self, keep_starred: bool) -> Vec<Clip> {
        let (keep, gone) = std::mem::take(&mut self.clips).into_iter().partition(|c| keep_starred && c.starred);
        self.clips = keep;
        gone
    }

    /// Drops what's past its kind's time limit and the oldest unstarred clips beyond `max_items`. Starred clips stay.
    /// Returns what was dropped.
    pub fn prune(&mut self, now: u64, s: &Settings) -> Vec<Clip> {
        let mut kept = Vec::with_capacity(self.clips.len());
        let mut gone = Vec::new();
        let mut unstarred = 0usize;
        let mut lost_star = false;
        for c in std::mem::take(&mut self.clips) {
            if c.starred {
                if s.keep_starred_ms().is_some_and(|ms| now.saturating_sub(c.used) > ms) {
                    lost_star = true;
                    gone.push(c);
                } else {
                    kept.push(c);
                }
                continue;
            }
            let expired = s.keep_ms(c.kind).is_some_and(|ms| now.saturating_sub(c.used) > ms);
            if expired || unstarred >= s.max_items.max(1) {
                gone.push(c);
            } else {
                unstarred += 1;
                kept.push(c);
            }
        }
        self.clips = kept;
        if lost_star {
            let order = self.star_order();
            self.renumber(&order);
        }
        gone
    }

    /// Old histories (0.1) have starred clips with no order: give them one, in list order.
    pub fn fix_star_order(&mut self) {
        if self.clips.iter().any(|c| c.starred && c.star == 0) {
            let mut v: Vec<(u32, usize, String)> =
                self.clips.iter().enumerate().filter(|(_, c)| c.starred).map(|(i, c)| (if c.star == 0 { u32::MAX } else { c.star }, i, c.id.clone())).collect();
            v.sort();
            let order: Vec<String> = v.into_iter().map(|x| x.2).collect();
            self.renumber(&order);
        }
    }

    /// Clips matching every word of `query` (case-insensitive, in the label, text, file paths or source app), newest
    /// first. An empty query matches everything. `kind` narrows to one kind.
    pub fn search(&self, query: &str, kind: Option<Kind>, limit: usize) -> Vec<&Clip> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        self.clips
            .iter()
            .filter(|c| kind.is_none_or(|k| c.kind == k))
            .filter(|c| {
                if words.is_empty() {
                    return true;
                }
                let hay = format!("{}\n{}\n{}", c.label, c.text, c.source_name.as_deref().unwrap_or("")).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .take(limit)
            .collect()
    }
}

// ---- Privacy ----------------------------------------------------------------------------------------------------

/// Pasteboard types that mean "don't keep this": the nspasteboard.org markers that password managers and other
/// apps set (concealed = a secret, transient = a moment's use, auto-generated = not something a person copied),
/// plus the older ones some apps still write.
pub const SKIP_TYPES: &[&str] = &[
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "org.nspasteboard.AutoGeneratedType",
    "com.agilebits.onepassword",
    "de.petermaurer.TransientPasteboardType",
    "com.typeit4me.clipping",
    "Pasteboard generator type",
    "net.antelle.keeweb",
    // Windows: what KeePass, password managers and Windows' own clipboard history use
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
    "CanIncludeInClipboardHistory=0",
];

/// Apps whose copies are never kept, whatever they mark: password managers and Keychain.
pub const SKIP_APPS: &[&str] = &[
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.agilebits.onepassword-osx",
    "com.bitwarden.desktop",
    "com.apple.keychainaccess",
    "com.apple.Passwords",
    "org.keepassxc.keepassxc",
    "com.lastpass.LastPass",
    "com.dashlane.dashlanephonefinal",
    "com.dashlane.Dashlane",
    "in.sinew.Enpass-Desktop",
    "com.nordsec.nordpass",
    "com.protonpass.mac",
    "net.antelle.keeweb",
    // Windows: by .exe
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "keepassxc.exe",
    "dashlane.exe",
    "enpass.exe",
    "nordpass.exe",
    "proton pass.exe",
    "roboform.exe",
    "keeper password manager.exe",
    "lastpass.exe",
];

/// Why a copy isn't kept, or None to keep it.
pub fn skip_reason(types: &[String], source: Option<&str>, s: &Settings) -> Option<&'static str> {
    if s.paused {
        return Some("paused");
    }
    if types.iter().any(|t| SKIP_TYPES.contains(&t.as_str())) {
        return Some("marked concealed or transient");
    }
    if let Some(app) = source {
        if SKIP_APPS.iter().any(|a| a.eq_ignore_ascii_case(app)) || s.ignore_apps.iter().any(|a| a.eq_ignore_ascii_case(app)) {
            return Some("from a password manager or an ignored app");
        }
    }
    None
}

// ---- Helpers ----------------------------------------------------------------------------------------------------

/// FNV-1a, 64-bit: stable across versions (unlike std's hasher), so fingerprints in the saved history stay valid.
pub fn fingerprint(kind: Kind, bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in [kind as u8].iter().chain(bytes) {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn new_id() -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("random");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A text clip, or None for nothing worth keeping (empty, only whitespace, or too big).
pub fn text_clip(text: String, now: u64) -> Option<Clip> {
    if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
        return None;
    }
    Some(Clip {
        id: new_id(),
        kind: Kind::Text,
        hash: fingerprint(Kind::Text, text.as_bytes()),
        bytes: text.len(),
        text,
        files: vec![],
        rtf: None,
        html: None,
        image: None,
        thumb: None,
        width: None,
        height: None,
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

pub fn files_clip(files: Vec<String>, now: u64) -> Option<Clip> {
    if files.is_empty() {
        return None;
    }
    let text = files.join("\n");
    let mut c = text_clip(text, now)?;
    c.kind = Kind::Files;
    c.hash = fingerprint(Kind::Files, c.text.as_bytes());
    c.files = files;
    Some(c)
}

/// The path in a `file://` URL, percent-decoded. None for anything else.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn path_from_file_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    // file:///Users/… or file://localhost/Users/…
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(v) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let mut s = String::from_utf8(out).ok()?;
    if s.len() > 1 && s.ends_with('/') {
        s.pop(); // a folder's URL ends in /
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400_000;

    fn t(text: &str, now: u64) -> Clip {
        text_clip(text.into(), now).unwrap()
    }

    #[test]
    fn copying_the_same_thing_again_moves_it_up() {
        let mut h = History::default();
        h.add(t("one", 1));
        h.add(t("two", 2));
        let first = h.clips[1].id.clone();
        h.set_starred(&first, true);
        assert!(matches!(h.add(t("one", 3)), Added::Again));
        assert_eq!(h.clips[0].id, first);
        assert_eq!(h.clips.len(), 2);
        assert_eq!((h.clips[0].text.as_str(), h.clips[0].count, h.clips[0].used, h.clips[0].starred), ("one", 2, 3, true));
    }

    #[test]
    fn empty_and_huge_text_are_not_kept() {
        assert!(text_clip("   \n\t".into(), 1).is_none());
        assert!(text_clip("x".repeat(MAX_TEXT_BYTES + 1), 1).is_none());
        assert!(text_clip(" x ".into(), 1).is_some());
    }

    #[test]
    fn text_and_files_with_the_same_words_are_different_clips() {
        let a = t("/tmp/a", 1);
        let b = files_clip(vec!["/tmp/a".into()], 1).unwrap();
        assert_ne!(a.hash, b.hash);
        assert_eq!(fingerprint(Kind::Text, b"hi"), fingerprint(Kind::Text, b"hi"));
    }

    #[test]
    fn prune_keeps_pins_and_honours_time_limits_and_size() {
        let s = Settings { max_items: 2, keep_text_days: 30, keep_image_days: 7, ..Default::default() };
        let now = 1000 * DAY;
        let mut h = History::default();
        let mut old = t("old", now - 31 * DAY);
        old.used = now - 31 * DAY;
        let mut pinned_old = t("pinned old", now - 365 * DAY);
        pinned_old.starred = true;
        let mut img = t("pretend image", now - 8 * DAY);
        img.kind = Kind::Image;
        h.clips = vec![t("c", now), t("b", now - DAY), t("a", now - 2 * DAY), old, pinned_old, img];
        let gone: Vec<String> = h.prune(now, &s).into_iter().map(|c| c.text).collect();
        let kept: Vec<&str> = h.clips.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(kept, ["c", "b", "pinned old"]);
        assert_eq!(gone, ["a", "old", "pretend image"]);
    }

    #[test]
    fn starred_clips_have_their_own_time_limit() {
        let now = 1000 * DAY;
        let mk = |text: &str, used: u64, star: u32| {
            let mut c = t(text, used);
            c.used = used;
            c.starred = true;
            c.star = star;
            c
        };
        let clips = vec![mk("fresh", now - DAY, 3), mk("stale", now - 100 * DAY, 1), mk("used lately", now - 5 * DAY, 2)];
        // 0 = kept until unstarred, however old, and the text limit doesn't touch them
        let mut h = History { clips: clips.clone() };
        let s = Settings { keep_text_days: 1, ..Default::default() };
        assert!(h.prune(now, &s).is_empty());
        // 30 days: the stale one goes and the others close up the order
        let mut h = History { clips };
        let s = Settings { keep_starred_days: 30, ..Default::default() };
        let gone: Vec<String> = h.prune(now, &s).into_iter().map(|c| c.text).collect();
        assert_eq!(gone, ["stale"]);
        let order: Vec<(&str, u32)> = h.starred().iter().map(|c| (c.text.as_str(), c.star)).collect();
        assert_eq!(order, [("used lately", 1), ("fresh", 2)]);
    }

    #[test]
    fn hotkey_labels() {
        assert_eq!(hotkey_label_mac("Ctrl+Alt+V"), "⌃⌥V");
        assert_eq!(hotkey_label_mac("Super+Shift+KeyV"), "⇧⌘V");
        assert_eq!(hotkey_label_mac("Alt+Super+Space"), "⌥⌘Space");
        assert_eq!(hotkey_label_mac("Ctrl+Digit1"), "⌃1");
        assert_eq!(hotkey_label_windows("Ctrl+Alt+Shift+V"), "Ctrl+Alt+Shift+V");
        assert_eq!(hotkey_label_windows("Super+Space"), "Win+Space");
    }

    #[test]
    fn settings_without_the_new_fields_load_with_defaults() {
        let s: Settings = serde_json::from_str(r#"{"paused":false,"keep_text_days":30,"max_items":500}"#).unwrap();
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);
        assert_eq!(s.keep_starred_days, 0);
        assert_eq!(s.plain_hotkey, DEFAULT_PLAIN_HOTKEY);
        assert_eq!(s.sync_dir, "");
    }

    #[test]
    fn zero_days_means_no_time_limit() {
        let s = Settings { keep_text_days: 0, ..Default::default() };
        let mut h = History { clips: vec![t("ancient", 0)] };
        assert!(h.prune(10_000 * DAY, &s).is_empty());
    }

    #[test]
    fn clear_can_keep_pins() {
        let mut h = History { clips: vec![t("a", 1), t("b", 2)] };
        h.clips[1].starred = true;
        assert_eq!(h.clear(true).len(), 1);
        assert_eq!(h.clips[0].text, "b");
        assert_eq!(h.clear(false).len(), 1);
        assert!(h.clips.is_empty());
    }

    #[test]
    fn search_matches_every_word_any_case() {
        let mut h = History::default();
        h.add(t("Ship the MingClip build", 1));
        h.add(t("ship date", 2));
        let mut from_safari = t("a link", 3);
        from_safari.source_name = Some("Safari".into());
        h.add(from_safari);
        let r: Vec<&str> = h.search("SHIP", None, 10).iter().map(|c| c.text.as_str()).collect();
        assert_eq!(r, ["ship date", "Ship the MingClip build"]);
        assert_eq!(h.search("ship mingclip", None, 10).len(), 1);
        assert_eq!(h.search("safari", None, 10).len(), 1);
        assert_eq!(h.search("", None, 2).len(), 2);
        assert!(h.search("", Some(Kind::Image), 10).is_empty());
    }

    #[test]
    fn touch_moves_to_top() {
        let mut h = History::default();
        h.add(t("a", 1));
        h.add(t("b", 2));
        let a = h.clips[1].id.clone();
        assert!(h.touch(&a, 5));
        assert_eq!((h.clips[0].text.as_str(), h.clips[0].used), ("a", 5));
        assert!(!h.touch("nope", 6));
    }

    #[test]
    fn concealed_transient_and_password_managers_are_skipped() {
        let s = Settings::default();
        let types = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(skip_reason(&types(&["public.utf8-plain-text"]), Some("com.apple.Safari"), &s), None);
        for marker in ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType", "org.nspasteboard.AutoGeneratedType"] {
            assert!(skip_reason(&types(&["public.utf8-plain-text", marker]), None, &s).is_some(), "{marker}");
        }
        assert!(skip_reason(&types(&["public.utf8-plain-text"]), Some("com.1password.1password"), &s).is_some());
        assert!(skip_reason(&types(&["public.utf8-plain-text"]), Some("COM.BITWARDEN.DESKTOP"), &s).is_some());
        let mine = Settings { ignore_apps: vec!["com.example.secret".into()], ..Default::default() };
        assert!(skip_reason(&types(&["public.utf8-plain-text"]), Some("com.example.secret"), &mine).is_some());
        let paused = Settings { paused: true, ..Default::default() };
        assert_eq!(skip_reason(&[], None, &paused), Some("paused"));
    }

    #[test]
    fn file_urls_become_paths() {
        assert_eq!(path_from_file_url("file:///Users/k/My%20File.txt").as_deref(), Some("/Users/k/My File.txt"));
        assert_eq!(path_from_file_url("file://localhost/tmp/x/").as_deref(), Some("/tmp/x"));
        assert_eq!(path_from_file_url("file:///").as_deref(), Some("/"));
        assert_eq!(path_from_file_url("https://a.b/c"), None);
        assert_eq!(path_from_file_url("file:///caf%C3%A9").as_deref(), Some("/café"));
    }

    #[test]
    fn old_saved_history_without_new_fields_loads() {
        let h: History = serde_json::from_str(r#"{"clips":[{"id":"a","kind":"text","text":"hi","hash":"x","created":1,"used":1}]}"#).unwrap();
        assert_eq!((h.clips[0].count, h.clips[0].starred), (1, false));
        // 0.1 saved stars as "pinned" with no order
        let mut old: History = serde_json::from_str(r#"{"clips":[
            {"id":"a","kind":"text","text":"a","hash":"1","created":1,"used":1,"pinned":true},
            {"id":"b","kind":"text","text":"b","hash":"2","created":1,"used":1},
            {"id":"c","kind":"text","text":"c","hash":"3","created":1,"used":1,"pinned":true}]}"#).unwrap();
        old.fix_star_order();
        let order: Vec<&str> = old.starred().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, ["a", "c"]);
        let s: Settings = serde_json::from_str(r#"{"paused":true}"#).unwrap();
        assert_eq!((s.paused, s.max_items), (true, 500));
    }

    fn ids(v: Vec<&Clip>) -> Vec<String> {
        v.iter().map(|c| c.text.clone()).collect()
    }

    #[test]
    fn starred_list_keeps_its_own_order() {
        let mut h = History::default();
        for (i, w) in ["a", "b", "c", "d"].iter().enumerate() {
            h.add(t(w, i as u64));
        }
        let id = |h: &History, w: &str| h.clips.iter().find(|c| c.text == w).unwrap().id.clone();
        for w in ["c", "a", "d"] {
            let i = id(&h, w);
            h.set_starred(&i, true);
        }
        assert_eq!(ids(h.starred()), ["c", "a", "d"]);
        // copying or pasting moves a clip up the history, not the starred list
        let a = id(&h, "a");
        h.touch(&a, 99);
        assert_eq!(ids(h.starred()), ["c", "a", "d"]);
        let d = id(&h, "d");
        h.move_starred(&d, 0).unwrap();
        assert_eq!(ids(h.starred()), ["d", "c", "a"]);
        h.move_starred(&d, 99).unwrap();
        assert_eq!(ids(h.starred()), ["c", "a", "d"]);
        let c = id(&h, "c");
        h.set_starred(&c, false);
        assert_eq!(ids(h.starred()), ["a", "d"]);
        assert_eq!(h.starred().iter().map(|c| c.star).collect::<Vec<_>>(), [1, 2]);
        h.remove(&a);
        assert_eq!(h.starred()[0].star, 1);
        let b = id(&h, "b");
        assert!(h.move_starred(&b, 0).is_err());
    }

    #[test]
    fn editing_changes_text_and_label_and_drops_formatting() {
        let mut h = History::default();
        let mut c = t("Hello wrold", 1);
        c.html = Some("<b>Hello wrold</b>".into());
        h.add(c);
        let id = h.clips[0].id.clone();
        let e = h.edit(&id, Some("  Greeting  "), Some("Hello world")).unwrap();
        assert_eq!((e.label.as_str(), e.text.as_str(), e.html.is_none(), e.edited, e.bytes), ("Greeting", "Hello world", true, true, 11));
        assert_eq!(h.clips[0].hash, fingerprint(Kind::Text, b"Hello world"));
        // copying the edited text again finds it
        assert!(matches!(h.add(t("Hello world", 2)), Added::Again));
        assert_eq!(h.clips.len(), 1);
        // label only; empty text refused
        h.edit(&id, Some(""), None).unwrap();
        assert_eq!(h.clips[0].label, "");
        assert!(h.edit(&id, None, Some("   ")).is_err());
        assert!(h.edit("nope", Some("x"), None).is_err());
        assert_eq!(h.search("greeting", None, 5).len(), 0);
        h.edit(&id, Some("Greeting"), None).unwrap();
        assert_eq!(h.search("greeting", None, 5).len(), 1);
    }

    #[test]
    fn images_and_files_take_a_label_but_not_new_text() {
        let mut h = History::default();
        h.add(files_clip(vec!["/tmp/a".into()], 1).unwrap());
        let id = h.clips[0].id.clone();
        assert!(h.edit(&id, Some("Report"), Some("/tmp/b")).is_err());
        assert_eq!(h.clips[0].label, "");
        h.edit(&id, Some("Report"), None).unwrap();
        assert_eq!(h.clips[0].label, "Report");
    }

    #[test]
    fn editing_into_another_clips_text_merges_them() {
        let mut h = History::default();
        h.add(t("same", 1));
        h.add(t("typo", 2));
        let same = h.clips[1].id.clone();
        let typo = h.clips[0].id.clone();
        h.set_starred(&same, true);
        h.edit(&same, Some("Keep"), None).unwrap();
        h.edit(&typo, None, Some("same")).unwrap();
        assert_eq!(h.clips.len(), 1);
        let c = &h.clips[0];
        assert_eq!((c.id.as_str(), c.starred, c.star, c.label.as_str(), c.count), (typo.as_str(), true, 1, "Keep", 2));
    }

    #[test]
    fn new_items_are_starred_at_the_end() {
        let mut h = History::default();
        h.add(t("copied", 1));
        let first = h.clips[0].id.clone();
        h.set_starred(&first, true);
        let n = h.add_item("Address", "1 Main St", 5).unwrap().id.clone();
        assert_eq!(ids(h.starred()), ["copied", "1 Main St"]);
        let c = h.get(&n).unwrap();
        assert_eq!((c.label.as_str(), c.edited, c.source.is_none()), ("Address", true, true));
        // the same text again stars and labels the clip already there
        h.add(t("phone 555", 6));
        let again = h.add_item("Phone", "phone 555", 7).unwrap().id.clone();
        assert_eq!(h.clips.len(), 3);
        assert_eq!(h.get(&again).unwrap().label, "Phone");
        assert_eq!(ids(h.starred()), ["copied", "1 Main St", "phone 555"]);
        assert!(h.add_item("x", "  ", 8).is_err());
    }
}
