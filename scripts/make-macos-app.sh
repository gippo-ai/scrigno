#!/usr/bin/env bash
# Builds Scrigno.app for macOS from the release binary and the brand app icon, in target/Scrigno.app.
# With --install it also copies the app to /Applications (or ~/Applications when that is not writable), so it opens
# from Launchpad, Spotlight and the Dock like any other app.
#
#   scripts/make-macos-app.sh            # build target/Scrigno.app
#   scripts/make-macos-app.sh --install  # build, then install
#
# The app is signed ad hoc (no developer certificate), which is enough to run on the Mac that built it. A copy
# downloaded onto another Mac would need a real signature and notarisation: see docs/THREAT_MODEL.md, "Known gaps".
set -euo pipefail

cd "$(dirname "$0")/.."
[[ "$(uname)" == "Darwin" ]] || { echo "make-macos-app.sh runs on macOS only" >&2; exit 1; }

install=false
case "${1:-}" in
  "") ;;
  --install) install=true ;;
  *) echo "usage: $0 [--install]" >&2; exit 2 ;;
esac

# "1.2.0-rc.1+abc" -> CFBundleShortVersionString "1.2.0-rc.1", CFBundleVersion "1.2.0" (digits and dots only)
version="$(cargo pkgid | sed 's/.*[#@]//')"
build_version="${version%%[-+]*}"
target_dir="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
app="$target_dir/Scrigno.app"
icon="brand/app-icon/scrigno-app-dark-1024.png"

cargo build --release --locked

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target_dir/release/scrigno" "$app/Contents/MacOS/scrigno"

# the icon: an .icns from the brand's native 1024 px square (no extra rounding, as the brand kit asks)
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
iconset="$work/Scrigno.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$icon" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z "$((size * 2))" "$((size * 2))" "$icon" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Scrigno.icns"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Scrigno</string>
  <key>CFBundleDisplayName</key><string>Scrigno</string>
  <key>CFBundleIdentifier</key><string>io.github.gippo-ai.scrigno</string>
  <key>CFBundleExecutable</key><string>scrigno</string>
  <key>CFBundleIconFile</key><string>Scrigno</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${build_version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# hardened runtime: no DYLD_* injection and no unsigned code loaded into the process, even with an ad hoc signature
codesign --force --options runtime --sign - "$app"
codesign --verify --strict "$app"
echo "built $app (version $version)"

if $install; then
  dest="/Applications"
  [[ -w "$dest" ]] || { dest="$HOME/Applications"; mkdir -p "$dest"; }
  rm -rf "$dest/Scrigno.app"
  cp -R "$app" "$dest/Scrigno.app"
  echo "installed $dest/Scrigno.app"
fi
