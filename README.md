# MingClip

Clipboard history from the menu bar. Everything you copy (text, images, files) is kept, so you can search it, pin
what you reuse, and paste something from an hour ago, with or without its formatting. A Four Ounces app; free, MIT
licence.

- **⌃⌥V** opens the panel. Type to search; ↑↓ to choose.
- **↵** pastes into the app you were in. **⇧↵** pastes as plain text. **⌘1–9** pastes the first nine.
- **⌘P** pins a clip (pinned clips stay until you unpin them). **⌘⌫** deletes one. **⌘C** copies without pasting.
- Settings (⌘,): pause capture, how long each kind is kept, the most clips kept, apps to ignore, clear history.

## Privacy

- Your history never leaves your computer. It's in `~/Library/Application Support/live.fourounces.mingclip/`,
  readable only by you, and MingClip has no network code.
- Never kept: copies from password managers and Keychain (1Password, Bitwarden, Apple Passwords, KeePassXC, LastPass,
  Dashlane, Enpass, NordPass, Proton Pass, KeeWeb), anything an app marks as concealed, transient or auto-generated
  ([nspasteboard.org](http://nspasteboard.org) markers), and any app you add in Settings.
- Text is kept 30 days, images 7, files 30, at most 500 clips, unless you change it. Pause capture from the menu.

## Pasting for you

To type ⌘V into the app you were in, MingClip needs Accessibility permission (System Settings → Privacy & Security →
Accessibility). Without it, ↵ copies the clip and you press ⌘V yourself; the panel's footer has a link that asks.

## Agents and the command line

The running app answers on a local socket, and `agent/` (the [four-ounces-agent](https://github.com/kratner/four-ounces-agent)
kit) turns that into a CLI and an MCP server from one list of tools:

| Tool | What it does |
|---|---|
| `clips.recent` | What was copied most recently (`--limit`, `--kind text\|image\|files`, `--pinned`) |
| `clips.search` | Clips containing every word of a query |
| `clip.get` | One clip in full |
| `clip.pin` | Pin (or `--unpin`) a clip |
| `clip.copy` | Put a clip back on the clipboard (`--plain` drops formatting). Never pastes. |
| `status` | Version, clip count, paused, settings |

```sh
cd agent && npm install
ln -s "$PWD/../bin/mingclip" ~/.local/bin/mingclip      # mingclip recent, mingclip search invoice, mingclip --help
claude mcp add mingclip -s user -- node ~/Projects/mingclip/agent/mcp.ts
```

## Build

```sh
npm install
npm run icons        # app and menu-bar icons from branding/mingclip.svg
npm test             # Rust unit tests (history, privacy rules, agent protocol)
npm run test:agent   # CLI + MCP against a fake app
npm run app          # build/MingClip.app (universal, signed with the "MingDesk Dev" cert when present)
cp -R build/MingClip.app /Applications/ && open /Applications/MingClip.app
```

Mac only for now (macOS 10.14+); Windows is planned ([PLAN.md](PLAN.md)).
