#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out="${BT_OUT:-$PWD/bluetether/out}"
mkdir -p "$out"
work="$(mktemp -d "$out/pack.XXXXXXXX")"
app="$work/root/BlueTether.app"
c="$app/Contents"
mkdir -p "$c"/{MacOS,Helpers,Resources}
chmod 755 "$work/root" "$app" "$c" "$c"/{MacOS,Helpers,Resources}
export MACOSX_DEPLOYMENT_TARGET=15.0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
bin="$CARGO_TARGET_DIR/aarch64-apple-darwin/release"
if [[ "$(uname -s)" != Darwin && "${BT_CROSS:-0}" != 1 ]]; then
  echo "Run on an Apple Silicon Mac with Xcode tools and Rust." >&2; exit 1
fi
(cd bluetether/mac && cargo build --locked --release --target aarch64-apple-darwin)
install -m 755 "$bin/bluetether" "$c/MacOS/BlueTether"
install -m 755 "$bin/bluetether-link" "$c/Helpers/BlueTetherLink"
install -m 644 bluetether/mac/Info.plist "$c/Info.plist"
python3 bluetether/build/notices.py "$c/Resources/LICENSES.txt"
chmod 644 "$c/Resources/LICENSES.txt"
pkg="$out/BlueTether-Mac-arm64-0.1.pkg"
if [[ "${BT_CROSS:-0}" = 1 ]];then
  rcodesign -C /dev/null sign "$app"
  python3 bluetether/tests/check_bundle.py "$app"
  macospkg build "$work/root" "$pkg" --identifier dev.bluetether.poc.installer --version 0.1.0 --install-location /Applications --ownership recommended --min-os-version 15.0 --xattrs none --no-bundle-relocation
  macospkg extract "$pkg" "$work/extracted" --verify
  diff -qr "$work/root" "$work/extracted"
else
  codesign --force --sign - --identifier dev.bluetether.poc.link "$c/Helpers/BlueTetherLink"
  codesign --force --sign - "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
  pkgbuild --root "$work/root" --install-location /Applications --identifier dev.bluetether.poc.installer --version 0.1.0 --ownership recommended "$pkg"
  pkgutil --expand "$pkg" "$work/check"
fi
printf '%s\n' "$work" > "$out/pack-location"
printf 'Test .pkg (no Developer ID, not notarized): %s\nProbe application: %s\n' "$pkg" "$app"
