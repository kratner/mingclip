# MingClip

Clipboard history from the menu bar. Everything you copy (text, images, files) is kept, so you can search it, star
and label what you reuse, edit it, and paste something from an hour ago, with or without its formatting. A Four Ounces app; free, MIT
licence.

- **Sync** (Settings → Sync) shares the Starred list with your other computers through a folder they all sync
  (Google Drive, iCloud Drive, Dropbox), encrypted with your passphrase. Text items only.
- **⌘Y** previews a clip in full. **⌃⌥⇧V** anywhere pastes what's on the clipboard as plain text (Settings → Hotkey).
- **⌃⌥V** opens the panel (change it in Settings → Hotkey). Type to search; ↑↓ to choose.
- **↵** pastes into the app you were in. **⇧↵** pastes as plain text. **⌘1–9** pastes the first nine.
- **⌘D** stars a clip: it goes on the **Starred** list (**Tab** switches History ↔ Starred; **⌃Tab** / **⌃⇧Tab** step through All, Text, Images, Files), your list of things
  used often, kept until you unstar it. Drag rows (or **⌥↑↓**) to put the list in your order; ⌘1–9 then paste its
  first nine.
- **⌘E** edits a clip: its label (a name shown above it, and searched) and, for text, the text itself. Edited text
  pastes as plain text. Images and files take a label. **+ New** (**⌘N**) adds an item you type in, starred.
- **⌘⌫** deletes a clip. **⌘C** copies without pasting.
- Settings (⌘,): pause capture, how long each kind is kept, the most clips kept, apps to ignore, clear history.

## Privacy

- Your history never leaves your computer. It's in `~/Library/Application Support/live.fourounces.mingclip/`
  (Windows: `%APPDATA%\live.fourounces.mingclip\`), readable only by you. MingClip never connects to the internet:
  the optional Starred-list sync only writes encrypted files into a folder you choose.
- Never kept: copies from password managers and Keychain (1Password, Bitwarden, Apple Passwords, KeePassXC, LastPass,
  Dashlane, Enpass, NordPass, Proton Pass, KeeWeb), anything an app marks as concealed, transient or auto-generated
  ([nspasteboard.org](http://nspasteboard.org) markers), and any app you add in Settings. On Windows: anything
  marked `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore` or
  `CanIncludeInClipboardHistory = 0` (what KeePass and other password managers set), and copies from the same
  password managers by their .exe.
- Text is kept 30 days, images 7, files 30, at most 500 clips, unless you change it. Pause capture from the menu.

## Pasting for you

To type ⌘V into the app you were in, MingClip needs Accessibility permission (System Settings → Privacy & Security →
Accessibility). Without it, ↵ copies the clip and you press ⌘V yourself; the panel's footer has a link that asks.
Windows needs no permission: MingClip puts the window you were in back in front and types Ctrl+V.

## Agents and the command line

The running app answers on a local socket, and `agent/` (the [four-ounces-agent](https://github.com/kratner/four-ounces-agent)
kit) turns that into a CLI and an MCP server from one list of tools:

| Tool | What it does |
|---|---|
| `clips.recent` | What was copied most recently (`--limit`, `--kind text\|image\|files`, `--starred`) |
| `clips.search` | Clips containing every word of a query (label, text, file paths, app) |
| `clips.starred` | The Starred list, in its order, with labels |
| `clip.get` | One clip in full |
| `clip.star` | Star (or `--unstar`) a clip; `clip.pin` still works |
| `clip.move` | Move a starred clip to a position (`mingclip move <id> 1`) |
| `clip.edit` | Change a clip's `--label` and/or `--text` (text clips only) |
| `clip.add` | Add typed-in text to Starred (`mingclip add 1 Main St --label Home`) |
| `clip.copy` | Put a clip back on the clipboard (`--plain` drops formatting). Never pastes. |
| `sync.status` | Whether the Starred list syncs, through which folder, the other computers and when each was seen |
| `sync.setup` | Turn on sync with `--folder`; passphrase in `MINGCLIP_SYNC_PASSPHRASE` (kept out of the process list) |
| `sync.now` / `sync.off` | Sync now / stop syncing on this computer (its Starred list stays) |
| `status` | Version, clip count, paused, settings |

```sh
cd agent && npm install
ln -s "$PWD/../bin/mingclip" ~/.local/bin/mingclip      # mingclip recent, mingclip search invoice, mingclip --help
claude mcp add mingclip -s user -- node ~/Projects/mingclip/agent/mcp.ts
```

On a Mac the app answers on a Unix socket in its own folder. Windows has no such socket, so the app listens on
127.0.0.1 and writes the port and a random token to `%APPDATA%\live.fourounces.mingclip\agent.port` (yours only);
every request must carry the token, so other accounts on the PC can reach the port but not your history. Put
`bin\` on PATH and use `mingclip.cmd`.

## Build

```sh
npm install
npm run icons        # app and menu-bar icons from branding/mingclip.svg
npm test             # Rust unit tests (history, privacy rules, agent protocol)
npm run test:agent   # CLI + MCP against a fake app
npm run app          # build/MingClip.app (universal, signed with the "MingDesk Dev" cert when present)
cp -R build/MingClip.app /Applications/ && open /Applications/MingClip.app
```

Windows (10 and 11): `npm install`, then `npx tauri build --no-bundle` gives
`src-tauri\target\release\mingclip.exe`; it lives in the tray, and its keys are Ctrl, Alt and Shift where the Mac
has ⌘, ⌥ and ⇧ (open is Ctrl+Alt+V). An installer comes with the release ([PLAN.md](PLAN.md), M4).
