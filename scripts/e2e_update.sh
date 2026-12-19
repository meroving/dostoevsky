#!/usr/bin/env bash
# A real update, end to end on the Mac (TECH-NOTES §14): the bundled app finds a newer version in
# a local feed, downloads its disk image, checks the signature (a throwaway key) and the app's
# code signature, stages it, and on Restart to Update the helper swaps it in and opens it again.
#
#   scripts/e2e_update.sh              # build target/e2e-update/build/Dostoevsky.app and run
#   NO_BUILD=1 scripts/e2e_update.sh   # reuse it
#
# Two cases: Restart to Update (installs, opens the new app on the same file) and Quit (installs,
# opens nothing). A "new version" is the same build saying 9.9.9 (9.9.10) in its Info.plist,
# signed again ad hoc: the helper checks the bundle's version, the app checks the feed's. The app
# is installed in a scratch Applications folder with its own support folder, so nothing touches an
# installed Dostoevsky.
# Needs a logged-in macOS session (a window server), python3 for the feed's server.
set -euo pipefail
cd "$(dirname "$0")/.."

BUILD=target/e2e-update/build
SCRATCH="${E2E_SCRATCH:-${TMPDIR:-/tmp}/dostoevsky-e2e-update}"
case "$SCRATCH" in /*) ;; *) SCRATCH="$PWD/$SCRATCH" ;; esac

if [ -z "${NO_BUILD:-}" ]; then
  ARCH="$(uname -m)"; [ "$ARCH" = arm64 ] && ARCH=aarch64
  ARCHS="$ARCH" FEATURES=updates,shots BUNDLE_ID=app.dostoevsky.Dostoevsky.e2e OUT="$BUILD" NO_DMG=1 scripts/bundle.sh >/dev/null
fi
[ -d "$BUILD/Dostoevsky.app" ] || { echo "no $BUILD/Dostoevsky.app: run without NO_BUILD" >&2; exit 1; }

rm -rf "$SCRATCH"
mkdir -p "$SCRATCH/Applications" "$SCRATCH/feed" "$SCRATCH/support"
APP="$SCRATCH/Applications/Dostoevsky.app"
ditto "$BUILD/Dostoevsky.app" "$APP"
OLD_VERSION="$(plutil -extract CFBundleShortVersionString raw -o - "$APP/Contents/Info.plist")"

# A throwaway key signs the feed's entries; the app takes it from DOSTOEVSKY_UPDATE_KEY (shots builds).
SECRET="$(openssl rand -hex 32)"
cargo build -q -p update --example sign
SIGN=target/debug/examples/sign
PUBLIC="$(DOSTOEVSKY_UPDATE_SECRET="$SECRET" "$SIGN" --public)"
PORT="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 -m http.server --bind 127.0.0.1 --directory "$SCRATCH/feed" "$PORT" >"$SCRATCH/server.log" 2>&1 &
SERVER=$!
cleanup() {
  kill "$SERVER" 2>/dev/null || true
  pkill -f "$SCRATCH/Applications/" 2>/dev/null || true
}
trap cleanup EXIT
printf 'An update is on its way.\n' > "$SCRATCH/doc.md"

fail=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }
version_of() { plutil -extract CFBundleShortVersionString raw -o - "$1/Contents/Info.plist" 2>/dev/null || echo none; }
running() { pgrep -f "$APP/Contents/MacOS/dostoevsky" >/dev/null; }

# publish <version> [secret]: its disk image, the way scripts/bundle.sh makes one, and a feed naming it.
publish() {
  local v=$1 stage="$SCRATCH/new-$1"
  mkdir -p "$stage"
  ditto "$BUILD/Dostoevsky.app" "$stage/Dostoevsky.app"
  plutil -replace CFBundleShortVersionString -string "$v" "$stage/Dostoevsky.app/Contents/Info.plist"
  codesign --force --options runtime --entitlements packaging/entitlements.plist --sign - "$stage/Dostoevsky.app" 2>/dev/null
  ln -s /Applications "$stage/Applications"
  local dmg="$SCRATCH/feed/Dostoevsky-$v.dmg"
  local attempt
  for attempt in 1 2 3; do
    if hdiutil create -quiet -volname Dostoevsky -srcfolder "$stage" -format UDZO "$dmg"; then
      break
    fi
    rm -f "$dmg"
    if [ "$attempt" = 3 ]; then
      echo "hdiutil create failed three times: $dmg" >&2
      return 1
    fi
    sleep 1
  done
  local asset
  asset="$(DOSTOEVSKY_UPDATE_SECRET="${2:-$SECRET}" DOSTOEVSKY_UPDATE_ANY_KEY=1 "$SIGN" "$v" mac "$dmg" "http://127.0.0.1:$PORT/$(basename "$dmg")" 13.0)"
  printf '{"version":"%s","url":"https://example.org/release","mac":%s}\n' "$v" "$asset" > "$SCRATCH/feed/version.json"
}

# run_app <action>: the app on doc.md; 10 s before the first check, then the download and the
# staging (hdiutil, ditto, codesign), then the action.
run_app() {
  local steps
  steps="{\"wait\": 25000}
{\"action\": \"$1\"}
{\"wait\": 5000}"
  DOSTOEVSKY_SCRIPT="hex:$(printf '%s' "$steps" | xxd -p | tr -d '\n')" \
  DOSTOEVSKY_SUPPORT_DIR="$SCRATCH/support" \
  DOSTOEVSKY_UPDATES_URL="http://127.0.0.1:$PORT/version.json" \
  DOSTOEVSKY_UPDATE_KEY="$PUBLIC" \
    "$APP/Contents/MacOS/dostoevsky" "$SCRATCH/doc.md" >>"$SCRATCH/app.log" 2>&1 || true
}

installed() { # <case> <version> <dones>: the helper waited for the app to go, swapped, cleared up
  local v=$2 got
  # The helper swaps the apps in one step, then deletes the old one, then logs done: wait for all.
  for _ in $(seq 1 60); do
    [ "$(version_of "$APP")" = "$v" ] && [ "$(grep -c "done: 0" "$SCRATCH/support/Updates/updates.log" 2>/dev/null)" = "$3" ] && break
    sleep 0.5
  done
  got="$(version_of "$APP")"
  [ "$got" = "$v" ] && ok "$1: installed $got" || bad "$1: the installed version is $got, not $v"
  codesign --verify --strict "$APP" 2>/dev/null && ok "$1: its signature holds" || bad "$1: its signature is broken"
  ls -A "$SCRATCH/Applications" | grep -qv '^Dostoevsky.app$' && bad "$1: left over in Applications: $(ls -A "$SCRATCH/Applications" | tr '\n' ' ')" || ok "$1: the old app is gone"
  [ "$(grep -c "done: 0" "$SCRATCH/support/Updates/updates.log" 2>/dev/null)" = "$3" ] && ok "$1: the helper says done" || bad "$1: the helper didn't finish"
}

# 1. Restart to Update: installs and opens the new app on the same file.
OLD_VERSION="$(version_of "$APP")"
publish 9.9.9
run_app app::RestartToUpdate
installed restart 9.9.9 1
for _ in $(seq 1 20); do running && break; sleep 0.5; done
running && ok "restart: opened again ($OLD_VERSION → 9.9.9)" || bad "restart: not opened again"
for _ in $(seq 1 30); do [ -e "$SCRATCH/support/restart.json" ] || break; sleep 0.5; done
[ ! -e "$SCRATCH/support/restart.json" ] && ok "restart: the new app took the windows to reopen" || bad "restart: restart.json is still there"
pkill -f "$APP/Contents/MacOS/dostoevsky" 2>/dev/null || true
for _ in $(seq 1 20); do running || break; sleep 0.5; done

# 2. Quit: installs, opens nothing.
publish 9.9.10
run_app app::Quit
installed quit 9.9.10 2
sleep 3
running && bad "quit: the app opened again" || ok "quit: nothing opened"

# 3. A release signed with another key: downloaded, refused, nothing installed at Quit.
publish 9.9.11 "$(openssl rand -hex 32)"
run_app app::Quit
sleep 3
[ "$(version_of "$APP")" = 9.9.10 ] && ok "another key: still 9.9.10" || bad "another key: installed $(version_of "$APP")"
grep -q "download 9.9.11: no valid signature" "$SCRATCH/support/Updates/updates.log" && ok "another key: refused" || bad "another key: no refusal in the log"
ls "$SCRATCH/support/Updates" | grep -q '9.9.11.dmg$' && bad "another key: its disk image was kept" || ok "another key: its disk image is gone"

if [ "$fail" != 0 ]; then
  echo "--- app.log"; tail -20 "$SCRATCH/app.log" || true
  echo "--- updates.log"; cat "$SCRATCH/support/Updates/updates.log" 2>/dev/null || true
  exit 1
fi
echo "e2e_update: passed"
