// Syncing the Starred list between computers through a folder they all sync (Google Drive, iCloud Drive, Dropbox…).
// No server: each computer writes its own encrypted file into `<folder>/MingClip Sync/devices/` and reads the others'.
//
// Each computer keeps a `State`: every starred text item with its label, text and when it last changed, a tombstone
// for each item unstarred or deleted, and the list's order with when it last changed. A round:
//   1. note_local: what changed here since the last round is stamped with now (edits, new stars, unstars, a new order);
//   2. merge: for each item the newest change wins (an edit, or an unstar); the order comes from whoever reordered last;
//   3. tidy: the same text starred on two computers becomes one item (the smaller id), the order is made whole;
//   4. apply: this computer's Starred list is made to match. Starred images and files aren't synced and keep their
//      place among the synced items.
// Files are sealed with XChaCha20-Poly1305 under a key derived from the passphrase with Argon2id; the folder holds the
// salt and a check value so a wrong passphrase is refused instead of making a second, unreadable sync.
//
// Everything here except the small file helpers at the bottom is pure and unit-tested.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

use crate::clips::{Clip, History, Kind, fingerprint, text_clip};

pub const DIR_NAME: &str = "MingClip Sync";
const CHECK: &[u8] = b"mingclip-sync-v1";
const TOMB_MS: u64 = 180 * 86_400_000;
pub const MIN_PASSPHRASE: usize = 8;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub label: String,
    pub text: String,
    pub changed: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct State {
    pub items: BTreeMap<String, Item>,
    /// Unstarred or deleted items, with when.
    pub tombs: BTreeMap<String, u64>,
    pub order: Vec<String>,
    pub order_changed: u64,
}

/// What one computer publishes (sealed in its file).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceFile {
    pub device: String,
    pub name: String,
    pub updated: u64,
    pub state: State,
}

fn newest(st: &State, id: &str) -> u64 {
    st.items.get(id).map(|i| i.changed).unwrap_or(0).max(st.tombs.get(id).copied().unwrap_or(0))
}

fn synced_here(h: &History) -> Vec<&Clip> {
    h.starred().into_iter().filter(|c| c.kind == Kind::Text).collect()
}

/// Stamps with `now` whatever changed on this computer since the state was last brought up to date.
pub fn note_local(h: &History, st: &mut State, now: u64) {
    let cur = synced_here(h);
    let here: HashSet<&str> = cur.iter().map(|c| c.id.as_str()).collect();
    for c in &cur {
        let same = st.items.get(&c.id).is_some_and(|i| i.label == c.label && i.text == c.text);
        if !same {
            st.items.insert(c.id.clone(), Item { label: c.label.clone(), text: c.text.clone(), changed: now });
            st.tombs.remove(&c.id);
        }
    }
    let gone: Vec<String> = st.items.keys().filter(|id| !here.contains(id.as_str())).cloned().collect();
    for id in gone {
        st.items.remove(&id);
        st.tombs.insert(id, now);
    }
    let order: Vec<String> = cur.iter().map(|c| c.id.clone()).collect();
    if order != st.order {
        st.order = order;
        st.order_changed = now;
    }
}

/// Takes in another computer's state: for each item the newest change wins; the newest order wins.
pub fn merge(st: &mut State, remote: &State) {
    // ties (the same millisecond) go to the larger content, so every computer picks the same winner
    for (id, it) in &remote.items {
        let mine = newest(st, id);
        let tie_win = it.changed == mine
            && st.items.get(id).is_some_and(|m| (&it.text, &it.label) > (&m.text, &m.label));
        if it.changed > mine || tie_win {
            st.items.insert(id.clone(), it.clone());
            st.tombs.remove(id);
        }
    }
    for (id, &t) in &remote.tombs {
        if t > newest(st, id) {
            st.items.remove(id);
            st.tombs.insert(id.clone(), t);
        }
    }
    if remote.order_changed > st.order_changed || (remote.order_changed == st.order_changed && remote.order > st.order) {
        st.order = remote.order.clone();
        st.order_changed = remote.order_changed;
    }
}

/// The same text starred on two computers becomes one item (the smaller id, so every computer picks the same one);
/// the order lists every item once; old tombstones go.
pub fn tidy(st: &mut State, now: u64) {
    let mut keeper: HashMap<String, String> = HashMap::new(); // text -> id
    let mut dups: Vec<(String, String)> = vec![]; // (dup, keeper)
    for (id, it) in &st.items {
        match keeper.get(&it.text) {
            Some(k) => dups.push((id.clone(), k.clone())),
            None => {
                keeper.insert(it.text.clone(), id.clone());
            }
        }
    }
    for (dup, keep) in &dups {
        let it = st.items.remove(dup).expect("listed");
        st.tombs.insert(dup.clone(), it.changed);
        let k = st.items.get_mut(keep).expect("listed");
        if k.label.is_empty() && !it.label.is_empty() {
            k.label = it.label;
        }
        k.changed = k.changed.max(it.changed);
    }
    let alias: HashMap<&String, &String> = dups.iter().map(|(d, k)| (d, k)).collect();
    let mut seen = HashSet::new();
    let mut order: Vec<String> = vec![];
    for id in &st.order {
        let id = alias.get(id).copied().unwrap_or(id);
        if st.items.contains_key(id) && seen.insert(id.clone()) {
            order.push(id.clone());
        }
    }
    let mut rest: Vec<(&u64, &String)> =
        st.items.iter().filter(|(id, _)| !seen.contains(*id)).map(|(id, it)| (&it.changed, id)).collect();
    rest.sort();
    order.extend(rest.into_iter().map(|(_, id)| id.clone()));
    st.order = order;
    st.tombs.retain(|_, t| now.saturating_sub(*t) < TOMB_MS);
}

/// Makes this computer's Starred list match the state. Returns whether anything changed.
pub fn apply(h: &mut History, st: &State, now: u64) -> bool {
    let mut changed = false;
    for (id, it) in &st.items {
        let mut at = h.clips.iter().position(|c| c.id == *id);
        if at.is_none() {
            // the same text is already here under another id: it becomes this item
            let hash = fingerprint(Kind::Text, it.text.as_bytes());
            at = h.clips.iter().position(|c| c.kind == Kind::Text && c.hash == hash && !st.items.contains_key(&c.id));
            if let Some(i) = at {
                h.clips[i].id = id.clone();
                changed = true;
            }
        }
        match at {
            Some(i) => {
                let c = &mut h.clips[i];
                if c.text != it.text {
                    c.hash = fingerprint(Kind::Text, it.text.as_bytes());
                    c.text = it.text.clone();
                    c.bytes = c.text.len();
                    c.rtf = None;
                    c.html = None;
                    c.edited = true;
                    changed = true;
                }
                if c.label != it.label {
                    c.label = it.label.clone();
                    changed = true;
                }
                if !c.starred {
                    c.starred = true;
                    c.star = u32::MAX;
                    changed = true;
                }
            }
            None => {
                let Some(mut c) = text_clip(it.text.clone(), now) else { continue };
                let when = it.changed.min(now);
                c.id = id.clone();
                c.label = it.label.clone();
                c.starred = true;
                c.star = u32::MAX;
                c.created = when;
                c.used = when;
                c.source_name = Some("Synced".into());
                let pos = h.clips.iter().position(|o| o.used < when).unwrap_or(h.clips.len());
                h.clips.insert(pos, c);
                changed = true;
            }
        }
    }
    for c in h.clips.iter_mut() {
        if c.starred && c.kind == Kind::Text && st.tombs.contains_key(&c.id) && !st.items.contains_key(&c.id) {
            c.starred = false;
            c.star = 0;
            changed = true;
        }
    }
    // the synced items take the state's order; starred images and files keep their slots
    let local: Vec<(String, bool)> = h.starred().iter().map(|c| (c.id.clone(), c.kind == Kind::Text)).collect();
    let texts: HashSet<&str> = local.iter().filter(|x| x.1).map(|x| x.0.as_str()).collect();
    let mut text_order: Vec<String> = st.order.iter().filter(|id| texts.contains(id.as_str())).cloned().collect();
    for (id, is_text) in &local {
        if *is_text && !text_order.contains(id) {
            text_order.push(id.clone());
        }
    }
    let mut next = text_order.into_iter();
    let order: Vec<String> =
        local.iter().map(|(id, is_text)| if *is_text { next.next().expect("same count") } else { id.clone() }).collect();
    let now_order: Vec<String> = local.iter().map(|x| x.0.clone()).collect();
    let numbered = h.clips.iter().filter(|c| c.starred).all(|c| c.star != u32::MAX && c.star != 0);
    if order != now_order || !numbered {
        h.renumber(&order);
        changed = true;
    }
    changed
}

/// One round against the other computers' states. Returns (this computer's list changed, the state changed).
pub fn round(h: &mut History, st: &mut State, remotes: &[State], now: u64) -> (bool, bool) {
    let before = st.clone();
    note_local(h, st, now);
    for r in remotes {
        merge(st, r);
    }
    tidy(st, now);
    let local = apply(h, st, now);
    note_local(h, st, now);
    (local, *st != before)
}

// ---- Encryption ---------------------------------------------------------------------------------------------------

pub type Key = [u8; 32];

pub fn derive_key(passphrase: &str, salt: &[u8]) -> Result<Key, String> {
    let mut k = [0u8; 32];
    argon2::Argon2::default().hash_password_into(passphrase.as_bytes(), salt, &mut k).map_err(|e| e.to_string())?;
    Ok(k)
}

/// base64(nonce ‖ ciphertext)
pub fn seal(key: &Key, plain: &[u8]) -> String {
    let mut n = [0u8; 24];
    getrandom::fill(&mut n).expect("random");
    let cipher = XChaCha20Poly1305::new_from_slice(key).expect("32-byte key");
    let ct = cipher.encrypt(&XNonce::from(n), plain).expect("encrypt");
    let mut out = n.to_vec();
    out.extend(ct);
    B64.encode(out)
}

pub fn open(key: &Key, sealed: &str) -> Option<Vec<u8>> {
    let raw = B64.decode(sealed.trim()).ok()?;
    if raw.len() < 24 {
        return None;
    }
    let (n, ct) = raw.split_at(24);
    let n: [u8; 24] = n.try_into().ok()?;
    XChaCha20Poly1305::new_from_slice(key).ok()?.decrypt(&XNonce::from(n), ct).ok()
}

// ---- The folder ---------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct FolderMeta {
    v: u32,
    salt: String,
    check: String,
}

pub fn sync_dir(folder: &str) -> PathBuf {
    Path::new(folder).join(DIR_NAME)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Starts a sync in the folder, or joins the one already there (the passphrase must match). Returns the key.
pub fn join(folder: &str, passphrase: &str) -> Result<Key, String> {
    if passphrase.chars().count() < MIN_PASSPHRASE {
        return Err(format!("Use a passphrase of at least {MIN_PASSPHRASE} characters."));
    }
    if folder.is_empty() || !Path::new(folder).is_dir() {
        return Err("Choose a folder that exists.".into());
    }
    let dir = sync_dir(folder);
    std::fs::create_dir_all(dir.join("devices")).map_err(|e| format!("Couldn't make the sync folder: {e}"))?;
    let meta = dir.join("sync.json");
    if let Ok(text) = std::fs::read_to_string(&meta) {
        let m: FolderMeta = serde_json::from_str(&text).map_err(|_| "The sync folder's sync.json is damaged.")?;
        let salt = B64.decode(&m.salt).map_err(|_| "The sync folder's sync.json is damaged.")?;
        let key = derive_key(passphrase, &salt)?;
        if open(&key, &m.check).as_deref() != Some(CHECK) {
            return Err("That passphrase doesn't match the one this folder already uses.".into());
        }
        return Ok(key);
    }
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).expect("random");
    let key = derive_key(passphrase, &salt)?;
    let m = FolderMeta { v: 1, salt: B64.encode(salt), check: seal(&key, CHECK) };
    write_atomic(&meta, &serde_json::to_vec_pretty(&m).unwrap_or_default())
        .map_err(|e| format!("Couldn't write to the folder: {e}"))?;
    Ok(key)
}

fn device_path(folder: &str, device: &str) -> PathBuf {
    sync_dir(folder).join("devices").join(format!("{device}.mcsync"))
}

/// The other computers' files. Ones that can't be read (a half-synced file, another passphrase) are skipped and
/// counted.
pub fn read_others(folder: &str, key: &Key, me: &str) -> Result<(Vec<DeviceFile>, usize), String> {
    let dir = sync_dir(folder).join("devices");
    let entries = std::fs::read_dir(&dir).map_err(|_| "The sync folder isn't there. Is the drive connected?")?;
    let (mut files, mut bad) = (vec![], 0);
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("mcsync") || p.file_stem().and_then(|x| x.to_str()) == Some(me) {
            continue;
        }
        let parsed = std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| open(key, &s))
            .and_then(|b| serde_json::from_slice::<DeviceFile>(&b).ok());
        match parsed {
            Some(f) => files.push(f),
            None => bad += 1,
        }
    }
    Ok((files, bad))
}

pub fn write_mine(folder: &str, key: &Key, file: &DeviceFile) -> Result<(), String> {
    let plain = serde_json::to_vec(file).map_err(|e| e.to_string())?;
    write_atomic(&device_path(folder, &file.device), seal(key, &plain).as_bytes())
        .map_err(|e| format!("Couldn't write to the sync folder: {e}"))
}

pub fn remove_mine(folder: &str, device: &str) {
    let _ = std::fs::remove_file(device_path(folder, device));
}

pub fn has_mine(folder: &str, device: &str) -> bool {
    device_path(folder, device).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(h: &mut History, text: &str, label: &str) -> String {
        let id = h.add_item(label, text, 1).unwrap().id.clone();
        id
    }
    fn labels(h: &History) -> Vec<String> {
        h.starred().iter().map(|c| if c.label.is_empty() { c.text.clone() } else { c.label.clone() }).collect()
    }

    /// Two computers, A and B, each with its own history and state, syncing through `round`.
    struct Two {
        a: History,
        sa: State,
        b: History,
        sb: State,
    }
    impl Two {
        fn new() -> Self {
            Two { a: History::default(), sa: State::default(), b: History::default(), sb: State::default() }
        }
        fn sync(&mut self, now: u64) {
            // A publishes, B takes it in, B publishes, A takes it in, then once more so both settle
            for k in 0..2 {
                round(&mut self.a, &mut self.sa, &[self.sb.clone()], now + k);
                round(&mut self.b, &mut self.sb, &[self.sa.clone()], now + k);
            }
        }
    }

    #[test]
    fn new_items_reach_the_other_computer_in_order() {
        let mut t = Two::new();
        item(&mut t.a, "24401", "Zip");
        item(&mut t.a, "Keith", "Name");
        t.sync(100);
        assert_eq!(labels(&t.b), ["Zip", "Name"]);
        assert_eq!(t.b.starred()[0].source_name.as_deref(), Some("Synced"));
    }

    #[test]
    fn joining_keeps_both_lists() {
        let mut t = Two::new();
        item(&mut t.a, "a text", "A1");
        item(&mut t.b, "b text", "B1");
        t.sync(100);
        let (mut la, mut lb) = (labels(&t.a), labels(&t.b));
        assert_eq!(la, lb);
        la.sort();
        lb.sort();
        assert_eq!(la, ["A1", "B1"]);
    }

    #[test]
    fn edits_unstars_and_reorders_follow_the_newest() {
        let mut t = Two::new();
        let zip = item(&mut t.a, "24401", "Zip");
        item(&mut t.a, "Keith", "Name");
        item(&mut t.a, "bye", "Bye");
        t.sync(100);
        // edit on B
        let bid = t.b.starred()[0].id.clone();
        assert_eq!(bid, zip, "B uses A's ids");
        t.b.edit(&bid, Some("Home zip"), Some("24402")).unwrap();
        t.sync(200);
        assert_eq!(t.a.get(&zip).unwrap().label, "Home zip");
        assert_eq!(t.a.get(&zip).unwrap().text, "24402");
        // reorder on A, unstar on B
        t.a.move_starred(&zip, 2).unwrap();
        t.sync(300);
        assert_eq!(labels(&t.b), ["Name", "Bye", "Home zip"]);
        let name = t.b.starred()[0].id.clone();
        t.b.set_starred(&name, false);
        t.sync(400);
        assert_eq!(labels(&t.a), ["Bye", "Home zip"]);
        assert!(t.a.get(&name).is_some(), "unstarring elsewhere unstars, it doesn't delete");
    }

    #[test]
    fn deleting_elsewhere_unstars_here() {
        let mut t = Two::new();
        let id = item(&mut t.a, "gone soon", "");
        t.sync(100);
        t.b.remove(&id);
        t.sync(200);
        assert!(t.a.starred().is_empty());
    }

    #[test]
    fn the_same_text_starred_on_both_becomes_one_item() {
        let mut t = Two::new();
        item(&mut t.a, "same words", "From A");
        item(&mut t.b, "same words", "");
        t.sync(100);
        assert_eq!(t.a.starred().len(), 1);
        assert_eq!(t.b.starred().len(), 1);
        assert_eq!(t.a.starred()[0].id, t.b.starred()[0].id);
        assert_eq!(t.b.starred()[0].label, "From A");
    }

    #[test]
    fn starred_images_stay_here_and_keep_their_place() {
        let mut t = Two::new();
        item(&mut t.a, "one", "One");
        let mut img = text_clip("x".into(), 1).unwrap();
        img.kind = Kind::Image;
        img.text = String::new();
        img.hash = "img".into();
        let img_id = img.id.clone();
        t.a.clips.push(img);
        t.a.set_starred(&img_id, true);
        item(&mut t.a, "two", "Two");
        t.sync(100);
        assert_eq!(labels(&t.b), ["One", "Two"]);
        // B reorders; A's image stays in its slot between the synced items
        let two = t.b.starred()[1].id.clone();
        t.b.move_starred(&two, 0).unwrap();
        t.sync(200);
        let a: Vec<Kind> = t.a.starred().iter().map(|c| c.kind).collect();
        assert_eq!(a, [Kind::Text, Kind::Image, Kind::Text]);
        assert_eq!(t.a.starred()[0].label, "Two");
    }

    #[test]
    fn a_quiet_round_changes_nothing() {
        let mut t = Two::new();
        item(&mut t.a, "x", "X");
        t.sync(100);
        let (local, state) = round(&mut t.a, &mut t.sa, &[t.sb.clone()], 500);
        assert!(!local && !state);
    }

    #[test]
    fn sealed_files_open_only_with_the_key() {
        let k = derive_key("correct horse", b"0123456789abcdef").unwrap();
        let other = derive_key("wrong horse!", b"0123456789abcdef").unwrap();
        let s = seal(&k, b"secret zip 24401");
        assert!(!s.contains("24401"));
        assert_eq!(open(&k, &s).unwrap(), b"secret zip 24401");
        assert!(open(&other, &s).is_none());
    }

    #[test]
    fn joining_a_folder_needs_the_same_passphrase() {
        let dir = std::env::temp_dir().join(format!("mingclip-sync-test-{}", crate::clips::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.to_string_lossy().into_owned();
        assert!(join(&f, "short").is_err());
        let k1 = join(&f, "first passphrase").unwrap();
        let k2 = join(&f, "first passphrase").unwrap();
        assert_eq!(k1, k2);
        assert!(join(&f, "another passphrase").unwrap_err().contains("doesn't match"));
        // files round-trip and our own file isn't read back as another computer's
        let mut st = State::default();
        st.items.insert("abc".into(), Item { label: "L".into(), text: "secret".into(), changed: 5 });
        write_mine(&f, &k1, &DeviceFile { device: "me".into(), name: "Mine".into(), updated: 5, state: st.clone() }).unwrap();
        write_mine(&f, &k1, &DeviceFile { device: "you".into(), name: "Yours".into(), updated: 6, state: st }).unwrap();
        let raw = std::fs::read_to_string(device_path(&f, "you")).unwrap();
        assert!(!raw.contains("secret"));
        let (others, bad) = read_others(&f, &k1, "me").unwrap();
        assert_eq!((others.len(), bad), (1, 0));
        assert_eq!(others[0].name, "Yours");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Live-test helper, run by hand: plays a second computer against a real sync folder.
    /// MC_SYNC_FOLDER, MC_SYNC_PASS; MC_SYNC_TOMB=<id> unstars that item from the "other computer".
    /// Prints only items whose label starts with MC-TEST.
    #[test]
    #[ignore]
    fn live_fake_second_computer() {
        let folder = std::env::var("MC_SYNC_FOLDER").unwrap();
        let key = join(&folder, &std::env::var("MC_SYNC_PASS").unwrap()).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let (others, bad) = read_others(&folder, &key, "fake-mac").unwrap();
        println!("read {} other file(s), {} unreadable", others.len(), bad);
        let mut st = State::default();
        for f in &others {
            let n = f.state.items.len();
            println!("{}: {} synced item(s)", f.name, n);
            for (id, it) in &f.state.items {
                if it.label.starts_with("MC-TEST") {
                    println!("  {id} {:?} {:?}", it.label, it.text);
                }
            }
            merge(&mut st, &f.state);
        }
        if !st.items.contains_key("mctest0000000001") && !st.tombs.contains_key("mctest0000000001") {
            st.items.insert("mctest0000000001".into(), Item { label: "MC-TEST remote".into(), text: "MC-TEST-REMOTE".into(), changed: now });
        }
        if let Ok(id) = std::env::var("MC_SYNC_TOMB") {
            st.items.remove(&id);
            st.tombs.insert(id, now);
        }
        tidy(&mut st, now);
        write_mine(&folder, &key, &DeviceFile { device: "fake-mac".into(), name: "Test Mac".into(), updated: now, state: st }).unwrap();
        println!("wrote fake-mac");
    }
}