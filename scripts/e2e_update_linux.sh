#!/usr/bin/env bash
# A real update on Linux, end to end (TECH-NOTES §14, dsky-67pw.1): the AppImage finds a newer
# version in a local feed, downloads it, checks the signature (a throwaway key), stages it beside
# itself and asks it its version, and on Restart to Update the helper renames it over the old file
# and starts it again from the same path.
#
#   scripts/e2e_update_linux.sh              # build the AppImage (updates, shots) and run
#   NO_BUILD=1 scripts/e2e_update_linux.sh   # reuse target/bundle's and target/appimage's
#
# A "new version" is the same build packed again with an AppRun that answers --version with
# 9.9.9 (9.9.10, …): that's what the app checks before it installs. Cases: Restart to Update
# (installs, opens again), Quit (installs, opens nothing), another key and another architecture's
# file (refused), an AppImage in a read-only folder and a bare binary (they only download from the
# release page). Everything lives in a scratch folder with its own support folder.
# Needs a desktop session (Wayland or X11), FUSE for AppImages, python3, openssl.
set -euo pipefail
cd "$(dirname "$0")/.."

ARCH="$(uname -m)"
OTHER_ARCH=aarch64; [ "$ARCH" = aarch64 ] && OTHER_ARCH=x86_64
SCRATCH="${E2E_SCRATCH:-${TMPDIR:-/tmp}/dostoevsky-e2e-update}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
BUILT="target/bundle/Dostoevsky-$VERSION-$ARCH.AppImage"
APPDIR=target/appimage/AppDir
TOOL=target/appimage/tools/appimagetool
RUNTIME=target/appimage/tools/runtime

if [ -z "${NO_BUILD:-}" ]; then
  FEATURES=shots UPDATES=1 scripts/appimage.sh >/dev/null
fi
[ -f "$BUILT" ] || { echo "no $BUILT: run without NO_BUILD" >&2; exit 1; }

rm -rf "$SCRATCH"
mkdir -p "$SCRATCH/Applications" "$SCRATCH/feed" "$SCRATCH/support"
APP="$SCRATCH/Applications/Dostoevsky.AppImage"
cp "$BUILT" "$APP"
chmod 755 "$APP"

SECRET="$(openssl rand -hex 32)"
cargo build -q -p update --example sign
SIGN=target/debug/examples/sign
PUBLIC="$(DOSTOEVSKY_UPDATE_SECRET="$SECRET" "$SIGN" --public)"
PORT="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 -m http.server --bind 127.0.0.1 --directory "$SCRATCH/feed" "$PORT" >"$SCRATCH/server.log" 2>&1 &
SERVER=$!
running() { pgrep -f '/usr/bin/dostoevsky' >/dev/null; }
stop_app() {
  pkill -f '/usr/bin/dostoevsky' 2>/dev/null || true
  for _ in $(seq 1 20); do running || break; sleep 0.5; done
}
cleanup() {
  kill "$SERVER" 2>/dev/null || true
  chmod -R u+w "$SCRATCH" 2>/dev/null || true
  stop_app
}
trap cleanup EXIT
printf 'An update is on its way.\n' > "$SCRATCH/doc.md"

fail=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }
version_of() { "$1" --version 2>/dev/null | awk '{print $2}' || echo none; }
log_has() { grep -q "$1" "$SCRATCH/support/Updates/updates.log" 2>/dev/null; }

# publish <version> [secret] [arch it's signed for]: the AppImage packed again, and a feed naming it.
publish() {
  local v=$1 key=${2:-$SECRET} signed_for=${3:-$ARCH} dir="$SCRATCH/appdir-$1"
  rm -rf "$dir"
  cp -a "$APPDIR" "$dir"
  rm -f "$dir/AppRun"
  cat > "$dir/AppRun" <<APPRUN
#!/bin/sh
here="\$(dirname "\$(readlink -f "\$0")")"
[ "\$1" = --version ] && { echo "Dostoevsky $v"; exit 0; }
exec "\$here/usr/bin/dostoevsky" "\$@"
APPRUN
  chmod 755 "$dir/AppRun"
  local img="$SCRATCH/feed/Dostoevsky-$v-$ARCH.AppImage"
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" "$TOOL" --no-appstream --runtime-file "$RUNTIME" "$dir" "$img" >/dev/null 2>&1
  local asset
  asset="$(DOSTOEVSKY_UPDATE_SECRET="$key" DOSTOEVSKY_UPDATE_ANY_KEY=1 "$SIGN" "$v" "linux-$signed_for" "$img" "http://127.0.0.1:$PORT/$(basename "$img")")"
  printf '{"version":"%s","url":"https://example.org/release","linux-%s":%s}\n' "$v" "$ARCH" "$asset" > "$SCRATCH/feed/version.json"
}

# run_app <program> <action>: 10 s before the first check, then the download and the staging, then the action.
run_app() {
  local steps
  steps="{\"wait\": 25000}
{\"action\": \"$2\"}
{\"wait\": 5000}"
  DOSTOEVSKY_SCRIPT="hex:$(printf '%s' "$steps" | xxd -p | tr -d '\n')" \
  DOSTOEVSKY_SUPPORT_DIR="$SCRATCH/support" \
  DOSTOEVSKY_UPDATES_URL="http://127.0.0.1:$PORT/version.json" \
  DOSTOEVSKY_UPDATE_KEY="$PUBLIC" \
    timeout 90 "$1" "$SCRATCH/doc.md" >>"$SCRATCH/app.log" 2>&1 || true
}

installed() { # <case> <version> <helpers done so far>
  local v=$2 got
  for _ in $(seq 1 60); do [ "$(version_of "$APP")" = "$v" ] && break; sleep 0.5; done
  got="$(version_of "$APP")"
  [ "$got" = "$v" ] && ok "$1: installed $got at the same path" || bad "$1: the AppImage says $got, not $v"
  [ -x "$APP" ] && ok "$1: still executable" || bad "$1: not executable"
  ls -A "$SCRATCH/Applications" | grep -qv '^Dostoevsky.AppImage$' && bad "$1: left over: $(ls -A "$SCRATCH/Applications" | tr '\n' ' ')" || ok "$1: nothing staged is left"
  [ "$(grep -c "done: 0" "$SCRATCH/support/Updates/updates.log" 2>/dev/null)" = "$3" ] && ok "$1: the helper says done" || bad "$1: the helper didn't finish"
}

# 1. Restart to Update: installs and opens the new AppImage on the same file.
publish 9.9.9
run_app "$APP" app::RestartToUpdate
installed restart 9.9.9 1
for _ in $(seq 1 30); do running && break; sleep 0.5; done
running && ok "restart: opened again" || bad "restart: not opened again"
for _ in $(seq 1 30); do [ -e "$SCRATCH/support/restart.json" ] || break; sleep 0.5; done
[ ! -e "$SCRATCH/support/restart.json" ] && ok "restart: the new app took the windows to reopen" || bad "restart: restart.json is still there"
# It inherited the script: stop it before it acts on it.
stop_app

# 2. Quit: installs, opens nothing.
publish 9.9.10
run_app "$APP" app::Quit
installed quit 9.9.10 2
sleep 3
running && bad "quit: the app opened again" || ok "quit: nothing opened"

# 3. Signed with another key: downloaded, refused, nothing installed.
publish 9.9.11 "$(openssl rand -hex 32)"
run_app "$APP" app::Quit
[ "$(version_of "$APP")" = 9.9.10 ] && ok "another key: still 9.9.10" || bad "another key: installed $(version_of "$APP")"
log_has "download 9.9.11: no valid signature" && ok "another key: refused" || bad "another key: no refusal in the log"

# 4. Another architecture's file offered as this one's: the signed statement names the other.
publish 9.9.12 "$SECRET" "$OTHER_ARCH"
run_app "$APP" app::Quit
[ "$(version_of "$APP")" = 9.9.10 ] && ok "another architecture: still 9.9.10" || bad "another architecture: installed $(version_of "$APP")"
log_has "download 9.9.12: no valid signature" && ok "another architecture: refused" || bad "another architecture: no refusal in the log"

# 5. A folder it can't write to, and a bare binary: nothing is downloaded or installed.
publish 9.9.13
chmod a-w "$SCRATCH/Applications"
run_app "$APP" app::Quit
chmod u+w "$SCRATCH/Applications"
[ "$(version_of "$APP")" = 9.9.10 ] && ok "read-only folder: still 9.9.10" || bad "read-only folder: installed $(version_of "$APP")"
log_has "download 9.9.13" && bad "read-only folder: it downloaded" || ok "read-only folder: nothing downloaded"
run_app target/release/dostoevsky app::Quit
log_has "9.9.13 ready" && bad "bare binary: it staged an update" || ok "bare binary: nothing staged"

if [ "$fail" != 0 ]; then
  echo "--- app.log"; tail -20 "$SCRATCH/app.log" || true
  echo "--- updates.log"; cat "$SCRATCH/support/Updates/updates.log" 2>/dev/null || true
  exit 1
fi
echo "e2e_update_linux: passed"
