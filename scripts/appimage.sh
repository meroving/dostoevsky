#!/usr/bin/env bash
# Dostoevsky for Linux as an AppImage (dsky-fbso.13): one file that runs on Linux desktops with
# the glibc of the system it was built on or newer, with its .desktop entry, icons and AppStream
# metadata inside. It's built for the machine's own architecture, x86_64 or aarch64; CI builds both
# on Ubuntu 22.04 (.github/workflows/ci.yml, release.yml).
#
#   scripts/appimage.sh              # target/bundle/Dostoevsky-<version>-<x86_64|aarch64>.AppImage
#   UPDATES=1 scripts/appimage.sh    # updating itself (updates.rs, crates/update linux.rs): the project's releases;
#                                    # also its update information for AppImage managers, and the .zsync beside it
#   FEATURES=shots UPDATES=1 scripts/appimage.sh   # more features (scripts/e2e_update_linux.sh)
#
# Needs GPUI's build libraries (ci.yml lists them), curl, and cargo-about for the third-party
# licenses (cargo install cargo-about). No FUSE needed: appimagetool runs extracted.
#
# Libraries: the AppImage carries none. Everything the binary links is on every desktop that can
# draw a window (Wayland or X11, fontconfig, FreeType, ALSA, zstd); Vulkan is opened at runtime.
# A library outside that list fails the build, so a new one is a decision, not an accident.
set -euo pipefail
cd "$(dirname "$0")/.."

ID=app.dostoevsky.Dostoevsky
ARCH="$(uname -m)"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
OUT=target/bundle
WORK=target/appimage
APPDIR="$WORK/AppDir"
APPIMAGE="$OUT/Dostoevsky-$VERSION-$ARCH.AppImage"

# appimagetool and the runtime it puts in front of the image, pinned by version and checksum.
APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$ARCH.AppImage
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$ARCH
case "$ARCH" in
  x86_64)
    APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    LOADER='ld-linux-x86-64\.so\.2' ;;
  aarch64)
    APPIMAGETOOL_SHA256=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    RUNTIME_SHA256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    LOADER='ld-linux-aarch64\.so\.1' ;;
  *) echo "only x86_64 and aarch64 so far (the tools are pinned for them)" >&2; exit 1 ;;
esac

FEATURES="${FEATURES:-}"
[ "${UPDATES:-}" = 1 ] && FEATURES="updates${FEATURES:+,$FEATURES}"
cargo build --release --locked -p dostoevsky ${FEATURES:+--features "$FEATURES"}
BIN=target/release/dostoevsky

# What the binary links, against what every desktop has.
ALLOWED='^('"$LOADER"'|libc\.so\.6|libm\.so\.6|libdl\.so\.2|libpthread\.so\.0|librt\.so\.1|libgcc_s\.so\.1|libxkbcommon(-x11)?\.so\.0|libwayland-(client|cursor|egl)\.so\.0|libX11(-xcb)?\.so\.6|libX11-xcb\.so\.1|libxcb[a-z0-9-]*\.so\.[0-9]+|libfontconfig\.so\.1|libfreetype\.so\.6|libasound\.so\.2|libzstd\.so\.1|libz\.so\.1)$'
needed="$(readelf -d "$BIN" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')"
echo "links: $(echo $needed)"
unexpected="$(echo "$needed" | grep -Ev "$ALLOWED" || true)"
if [ -n "$unexpected" ]; then
  echo "the binary links libraries a desktop may not have: $(echo $unexpected)" >&2
  echo "bundle them into the AppImage or add them to ALLOWED in $0" >&2
  exit 1
fi
echo "needs glibc $(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -1) or newer"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/doc/dostoevsky" "$OUT"
install -m 755 "$BIN" "$APPDIR/usr/bin/dostoevsky"
strip "$APPDIR/usr/bin/dostoevsky"
cp "packaging/linux/$ID.desktop" "$APPDIR/usr/share/applications/"
sed -e "s/__VERSION__/$VERSION/" -e "s/__DATE__/$(date -u +%Y-%m-%d)/" \
  "packaging/linux/$ID.metainfo.xml" > "$APPDIR/usr/share/metainfo/$ID.metainfo.xml"
for px in 256 512; do
  mkdir -p "$APPDIR/usr/share/icons/hicolor/${px}x${px}/apps"
  cp "packaging/linux/icon-$px.png" "$APPDIR/usr/share/icons/hicolor/${px}x${px}/apps/$ID.png"
done
cp LICENSE NOTICE crates/app/assets/fonts/OFL-*.txt "$APPDIR/usr/share/doc/dostoevsky/"
# Apache/MIT/BSD ask for their notices to travel with the binary (dsky-a8n.3).
if command -v cargo-about >/dev/null; then
  # The license list covers every system's crates (about.toml), which a build for one doesn't download.
  cargo fetch --locked --quiet
  cargo about generate --frozen packaging/about.hbs -o "$APPDIR/usr/share/doc/dostoevsky/THIRD-PARTY-LICENSES.txt"
else
  echo "cargo-about is needed for a release build (cargo install cargo-about)" >&2; exit 1
fi

# The AppDir's own entry points: the .desktop file and icon at its root, and AppRun.
ln -s "usr/share/applications/$ID.desktop" "$APPDIR/$ID.desktop"
ln -s "usr/share/icons/hicolor/256x256/apps/$ID.png" "$APPDIR/$ID.png"
ln -s "$ID.png" "$APPDIR/.DirIcon"
cat > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/dostoevsky" "$@"
APPRUN
chmod 755 "$APPDIR/AppRun"

fetch() { # url sha256 path
  if [ ! -f "$3" ] || ! echo "$2  $3" | sha256sum -c --quiet - 2>/dev/null; then
    curl -sSLf --retry 3 -o "$3.part" "$1"
    echo "$2  $3.part" | sha256sum -c --quiet -
    mv "$3.part" "$3"
  fi
}
mkdir -p "$WORK/tools"
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$WORK/tools/appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$WORK/tools/runtime"
chmod 755 "$WORK/tools/appimagetool"

# English spelling for systems with no Hunspell dictionary (dsky-67pw.4): LibreOffice's en_US
# (SCOWL, permissive; its README is the notice). Other languages come from the system or Add….
DICT_URL=https://raw.githubusercontent.com/LibreOffice/dictionaries/4fa94195b8136364dd40bf2b0366a0fe32058899/en
mkdir -p "$WORK/dict" "$APPDIR/usr/share/dostoevsky/dictionaries"
fetch "$DICT_URL/en_US.dic" f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647 "$WORK/dict/en_US.dic"
fetch "$DICT_URL/en_US.aff" c7a8c4d08c29d237880844b1623099f59092602f189be38ce3912e457ff38bc1 "$WORK/dict/en_US.aff"
fetch "$DICT_URL/README_en_US.txt" 168b4c01cb841f766a72f310b065c04d09cff46376c37a81d799593ce751c371 "$WORK/dict/README_en_US.txt"
cp "$WORK/dict/en_US.dic" "$WORK/dict/en_US.aff" "$APPDIR/usr/share/dostoevsky/dictionaries/"
cp "$WORK/dict/README_en_US.txt" "$APPDIR/usr/share/doc/dostoevsky/"

# A release build also tells AppImage managers (AppImageUpdate, AppManager, Gear Lever) where its
# updates are: the project's newest GitHub release, whose .zsync for this architecture lets them
# fetch only what changed (GitHub issue 6). appimagetool embeds the line and writes the .zsync with
# the zsyncmake it carries; the release workflow attaches it beside the AppImage. A fork's build
# names no one's releases, as it asks no one's feed (TECH-NOTES §14).
UPDATE_INFO=()
ZSYNC=
if [ "${UPDATES:-}" = 1 ]; then
  UPDATE_INFO=(--updateinformation "gh-releases-zsync|meroving|dostoevsky|latest|Dostoevsky-*-$ARCH.AppImage.zsync")
  ZSYNC="$APPIMAGE.zsync"
fi

rm -f "$APPIMAGE" "$APPIMAGE.zsync" "$(basename "$APPIMAGE").zsync"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" VERSION="$VERSION" \
  "$WORK/tools/appimagetool" --no-appstream --runtime-file "$WORK/tools/runtime" ${UPDATE_INFO[@]+"${UPDATE_INFO[@]}"} "$APPDIR" "$APPIMAGE"
if [ -n "$ZSYNC" ]; then
  # zsyncmake writes into the folder it runs in; its URL is the AppImage's bare name, which resolves
  # beside the .zsync on the release page.
  [ -f "$ZSYNC" ] || mv "$(basename "$APPIMAGE").zsync" "$ZSYNC" 2>/dev/null || true
  [ -f "$ZSYNC" ] || { echo "appimagetool wrote no $(basename "$ZSYNC") (is its zsyncmake missing?)" >&2; exit 1; }
  echo "$ZSYNC"
fi
echo "$APPIMAGE"
