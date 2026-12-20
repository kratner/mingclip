#!/bin/sh
# Prints the release notes for a version: its section of CHANGELOG.md, then how to install on the Mac (the
# Release workflow adds the Windows steps when it uploads the installer).
#
#   sh scripts/release-notes.sh 0.6.0
set -eu
cd "$(dirname "$0")/.."
V="$1"
SECTION=$(awk -v v="$V" '
  /^## / { if (found) exit; if (index($0, "## " v " ") == 1 || $0 == "## " v) { found = 1; next } }
  found' CHANGELOG.md)
[ -n "$SECTION" ] || { echo "CHANGELOG.md has no section for $V" >&2; exit 1; }
printf '%s\n' "$SECTION"
cat <<'NOTES'

## Install on the Mac

1. Download **MingClip-*-universal.dmg** below. One download for Apple silicon and Intel Macs, macOS 10.14 Mojave
   or later.
2. Open it and drag **MingClip** onto **Applications**.
3. Open MingClip from Applications. macOS will say it can't check MingClip for malicious software: it's signed
   with Four Ounces' own certificate, not through Apple's paid developer programme (yet).
   - **macOS 15 Sequoia and later:** click **Done**, then open **System Settings → Privacy & Security**, scroll to
     *"MingClip" was blocked*, click **Open Anyway** and confirm with your password.
   - **macOS 14 and earlier:** Control-click MingClip in Applications, choose **Open**, then **Open** again.
4. MingClip lives in the menu bar. Click its icon, or press **⌃⌥V**, for your clipboard history: type to search,
   ↵ to paste, ⇧↵ to paste as plain text, ⌘D to star.
5. To let MingClip paste for you, click **Let MingClip paste for you…** at the bottom of the panel and turn on
   MingClip under **Privacy & Security → Accessibility**. Without it, ↵ copies and you press ⌘V.

Your history stays on your computer, readable only by you. Copies from password managers are never kept.
NOTES
