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
    #[serde(default)]
    pub pinned: bool,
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
    /// How long each kind is kept, in days (0 = until the list is full). Pinned clips are kept until unpinned.
    pub keep_text_days: u32,
    pub keep_image_days: u32,
    pub keep_files_days: u32,
    /// The most unpinned clips kept; the oldest go first.
    pub max_items: usize,
    /// Bundle ids (Mac) whose copies are never kept, on top of the built-in password managers.
    pub ignore_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { paused: false, keep_text_days: 30, keep_image_days: 7, keep_files_days: 30, max_items: 500, ignore_apps: vec![] }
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

pub enum Added {
    New,
    /// Already in the history: moved to the top.
    Again,
}

impl History {
    /// Puts a fresh copy at the top. The same content copied again moves the existing clip up (keeping its pin and
    /// id) rather than adding a duplicate.
    pub fn add(&mut self, clip: Clip) -> Added {
        if let Some(i) = self.clips.iter().position(|c| c.hash == clip.hash) {
            let mut old = self.clips.remove(i);
            old.used = clip.used;
            old.count = old.count.saturating_add(1);
            if clip.rtf.is_some() || clip.html.is_some() {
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

    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> Option<&Clip> {
        let c = self.clips.iter_mut().find(|c| c.id == id)?;
        c.pinned = pinned;
        Some(c)
    }

    /// Removes one clip; returns it so its image files can be deleted.
    pub fn remove(&mut self, id: &str) -> Option<Clip> {
        let i = self.clips.iter().position(|c| c.id == id)?;
        Some(self.clips.remove(i))
    }

    /// Clear history: removes every clip, or every unpinned one. Returns what was removed.
    pub fn clear(&mut self, keep_pinned: bool) -> Vec<Clip> {
        let (keep, gone) = std::mem::take(&mut self.clips).into_iter().partition(|c| keep_pinned && c.pinned);
        self.clips = keep;
        gone
    }

    /// Drops what's past its kind's time limit and the oldest unpinned clips beyond `max_items`. Pinned clips stay.
    /// Returns what was dropped.
    pub fn prune(&mut self, now: u64, s: &Settings) -> Vec<Clip> {
        let mut kept = Vec::with_capacity(self.clips.len());
        let mut gone = Vec::new();
        let mut unpinned = 0usize;
        for c in std::mem::take(&mut self.clips) {
            if c.pinned {
                kept.push(c);
                continue;
            }
            let expired = s.keep_ms(c.kind).is_some_and(|ms| now.saturating_sub(c.used) > ms);
            if expired || unpinned >= s.max_items.max(1) {
                gone.push(c);
            } else {
                unpinned += 1;
                kept.push(c);
            }
        }
        self.clips = kept;
        gone
    }

    /// Clips matching every word of `query` (case-insensitive, in the text, file paths or source app), newest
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
                let hay = format!("{}\n{}", c.text, c.source_name.as_deref().unwrap_or("")).to_lowercase();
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
        pinned: false,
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
        h.set_pinned(&first, true);
        assert!(matches!(h.add(t("one", 3)), Added::Again));
        assert_eq!(h.clips[0].id, first);
        assert_eq!(h.clips.len(), 2);
        assert_eq!((h.clips[0].text.as_str(), h.clips[0].count, h.clips[0].used, h.clips[0].pinned), ("one", 2, 3, true));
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
        pinned_old.pinned = true;
        let mut img = t("pretend image", now - 8 * DAY);
        img.kind = Kind::Image;
        h.clips = vec![t("c", now), t("b", now - DAY), t("a", now - 2 * DAY), old, pinned_old, img];
        let gone: Vec<String> = h.prune(now, &s).into_iter().map(|c| c.text).collect();
        let kept: Vec<&str> = h.clips.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(kept, ["c", "b", "pinned old"]);
        assert_eq!(gone, ["a", "old", "pretend image"]);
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
        h.clips[1].pinned = true;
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
        assert_eq!((h.clips[0].count, h.clips[0].pinned), (1, false));
        let s: Settings = serde_json::from_str(r#"{"paused":true}"#).unwrap();
        assert_eq!((s.paused, s.max_items), (true, 500));
    }
}
