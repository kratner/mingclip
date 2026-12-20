#!/bin/sh
# Gives the Release workflow the "MingDesk Dev" certificate, so downloads are signed like local builds and the
# Accessibility permission carries over between versions (PLAN.md §5, decided 2026-11-22).
#
# 1. In Keychain Access, find "MingDesk Dev" under login → My Certificates, Control-click it, Export…, save as
#    a .p12 with a password.
# 2. gh auth switch -u kratner
# 3. sh scripts/set-release-secrets.sh ~/Desktop/MingDesk\ Dev.p12
#    It asks for the .p12's password, stores both as GitHub Actions secrets on kratner/mingclip, then deletes the
#    .p12 file. The key stays in your keychain; GitHub keeps the secret encrypted and never shows it again.
set -eu
P12="$1"
[ -f "$P12" ] || { echo "No file at $P12" >&2; exit 1; }
if [ -t 0 ]; then
  printf 'Password for %s: ' "$P12"
  stty -echo
  read -r PASS
  stty echo
  echo
else
  # No terminal (run from an app or by Claude): ask with a macOS password box instead.
  PASS=$(/usr/bin/osascript -e 'text returned of (display dialog "Password for the MingDesk Dev .p12 (it goes straight to GitHub as a secret):" default answer "" with hidden answer with title "MingClip release signing" buttons {"Cancel", "OK"} default button "OK")') \
    || { echo "Cancelled." >&2; exit 1; }
fi
/usr/bin/openssl pkcs12 -in "$P12" -passin "pass:$PASS" -nokeys -noout 2>/dev/null \
  || { echo "That password doesn't open the file." >&2; exit 1; }
base64 -i "$P12" | gh secret set MINGDESK_DEV_P12 --repo kratner/mingclip
printf '%s' "$PASS" | gh secret set MINGDESK_DEV_P12_PASSWORD --repo kratner/mingclip
rm -P "$P12" 2>/dev/null || rm -f "$P12"
echo "Secrets set on kratner/mingclip; $P12 deleted."
