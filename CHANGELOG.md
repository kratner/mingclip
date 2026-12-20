# Changelog

## 0.6.0 (2026-12-20): Windows, and the first release

MingClip keeps everything you copy (text, images, files) so you can find it again: open it from the menu bar or
tray (⌃⌥V, Ctrl+Alt+V on Windows), type to search, press ↵ to paste it where you were. Star what you use often to
keep it on a Starred list, in your own order, with labels you can edit; sync that list between your computers
through a folder you choose, encrypted. Your history never leaves your computer, and copies from password
managers are never kept. Free and open source (MIT). New in 0.6.0:

- **MingClip runs on Windows** (10 and 11), in the tray, with the same panel, Starred list, preview, hotkeys
  (Ctrl+Alt+V to open, Ctrl+Alt+Shift+V for plain text) and sync. The panel names the keys Ctrl, Alt and Shift.
- **Privacy on Windows:** copies marked `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore` or
  `CanIncludeInClipboardHistory = 0` are never kept, nor copies from password managers (by their .exe).
- **Paste for you** puts the window you were in back in front, then types Ctrl+V. No permission needed.
- **Agent on Windows:** the app listens on 127.0.0.1 and writes the port and a random token to `agent.port` in its
  own folder; every request must carry the token. `bin\mingclip.cmd` runs the CLI.

## 0.5.0 (2026-12-20): M2 polish

- **Preview:** ⌘Y (or → at the end of the search) shows the selected clip in full: long text scrolls, images at
  their own size, every file path. ↑↓ moves through the list, ↵ pastes, Esc goes back.
- **Paste as plain text, anywhere:** a second hotkey (⌃⌥⇧V by default; change it or turn it off in Settings →
  Hotkey) puts what's on the clipboard now back without its formatting and pastes it.
- **Open at login** (Settings), as a LaunchAgent for this copy of the app.
- **Ignored apps from a list:** Settings → Never keep copies from shows each app by name; add one from the apps
  running now or ones clips came from, or type a bundle id.
- **First-run tour of the keys** (four short cards), shown once; About → Show the tour brings it back.

## 0.4.0 (2026-12-20)

- **Sync the Starred list between computers.** Settings → Sync: choose a folder your computers all sync (Google
  Drive, iCloud Drive, Dropbox) and a passphrase, and turn it on; do the same on the other computers. No server and
  no account. Each computer writes its own file into `<folder>/MingClip Sync/`, encrypted (XChaCha20-Poly1305, key
  from the passphrase with Argon2id), and reads the others' every few seconds. For each item the newest change wins
  (an edit, a star, an unstar or a delete), and the order comes from whoever reordered last. The same text starred
  on two computers becomes one item. Text items only: starred images and files stay on their computer and keep
  their place. A wrong passphrase is refused rather than starting a second sync.
- **Agents:** `sync.status`, `sync.setup` (passphrase from `MINGCLIP_SYNC_PASSPHRASE`), `sync.now`, `sync.off`.

## 0.3.1 (2026-12-20)

- **⌃Tab / ⌃⇧Tab** step forwards and backwards through All, Text, Images and Files, wrapping round. Tab still switches
  History ↔ Starred.

## 0.3.0 (2026-12-20)

- **The hotkey is a setting.** Settings → Hotkey → Change, then press the new keys (hold ⌃, ⌥ or ⌘ with a key); Esc
  cancels, Reset goes back to ⌃⌥V. While recording, the current hotkey is off so pressing it doesn't close the panel.
  Keys macOS won't take (another app has them) aren't saved, and the panel says why. The menu-bar menu shows the new
  keys (under the Four Ounces hub, after MingClip restarts).
- **Starred clips have their own time limit.** Settings → Keep → Starred: until you unstar them (the default, as
  before) or 1, 7, 30, 90 or 365 days since you last pasted or copied one. The others close up the order.

## 0.2.1 (2026-12-19)

- **Drag to reorder the Starred list works in the app.** 0.2.0 used HTML drag-and-drop, which starts a native drag
  session that can take focus from the panel (and the panel hides when it loses focus). Rows now follow the mouse
  directly: press a starred row, drag, release where the gold bar shows; the list scrolls near its edges, Esc cancels,
  and releasing a drag doesn't paste.

## 0.2.0 (2026-12-19)

- **Starred list.** Pin is now Star (⌘D). A Starred tab (Tab to switch) keeps starred clips in an order you set by
  dragging or ⌥↑↓; ⌘1–9 paste from it. A 0.1 history loads with its pins as stars.
- **Labels and editing.** Every clip can have a label (shown above it, searched). ⌘E edits the label and, for text
  clips, the text; edited text pastes plain. Editing a clip into another's text merges them.
- **New items.** + New (⌘N) adds text you type in, starred, with a label.
- **Agents:** `clips.starred`, `clip.star` (`clip.pin` still accepted), `clip.move`, `clip.edit`, `clip.add`; clips
  now carry `label`, `starred`, `star`, `edited`.

## 0.1.0 (2026-12-19)

First build. Menu-bar clipboard history for the Mac: text (with formatting), images and files; search, kind filter,
pin, delete; paste, paste as plain text, ⌘1–9; privacy rules (concealed/transient markers, password managers,
ignored apps), per-kind time limits and a size cap; Four Ounces hub; CLI and MCP server over a local socket.
