# Changelog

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
