#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "desktop/build-macos.sh must be run on macOS." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="1.5.8.2"
ARCH="$(uname -m)"
export ENGINES="${ENGINES:-$ROOT/build/engines-src}"
BUILD_DIR="$ROOT/build/desktop/macos-$ARCH"
STAGE_PARENT="$ROOT/build/release/macos"
APP_BUNDLE="$STAGE_PARENT/Nagi 試験版.app"
ARCHIVE="$STAGE_PARENT/Nagi-${VERSION}-distributed-preview1-macos-${ARCH}.zip"
JOBS="${JOBS:-$(sysctl -n hw.ncpu 2>/dev/null || echo 4)}"

if [[ ! -f "$ENGINES/llama/ggml/CMakeLists.txt" || ! -f "$ENGINES/sd/ggml/CMakeLists.txt" ]]; then
  "$ROOT/fetch-engines.sh"
fi

mkdir -p "$BUILD_DIR/llama" "$BUILD_DIR/sd" "$STAGE_PARENT"

for engine in llama sd; do
  cmake -S "$ROOT/desktop/native" -B "$BUILD_DIR/$engine" -G Ninja \
    -DENGINE="$engine" \
    -DENGINES="$ENGINES" \
    -DCMAKE_BUILD_TYPE=Release
  cmake --build "$BUILD_DIR/$engine" --target "nagi-$engine" -j"$JOBS"
done

cargo build --release --locked --manifest-path "$ROOT/desktop/Cargo.toml" --target-dir "$ROOT/target"

rm -rf "$APP_BUNDLE" "$ARCHIVE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

cp "$ROOT/target/release/nagi" "$APP_BUNDLE/Contents/MacOS/nagi"
cp "$BUILD_DIR/llama/nagi-llama" "$APP_BUNDLE/Contents/MacOS/nagi-llama"
cp "$BUILD_DIR/sd/nagi-sd" "$APP_BUNDLE/Contents/MacOS/nagi-sd"
strip -x "$APP_BUNDLE/Contents/MacOS/nagi" "$APP_BUNDLE/Contents/MacOS/nagi-llama" "$APP_BUNDLE/Contents/MacOS/nagi-sd" || true
chmod 755 "$APP_BUNDLE/Contents/MacOS/nagi" "$APP_BUNDLE/Contents/MacOS/nagi-llama" "$APP_BUNDLE/Contents/MacOS/nagi-sd"

cp "$ROOT/desktop/icon.svg" "$APP_BUNDLE/Contents/Resources/icon.svg"
cp "$ROOT/LICENSE" "$ROOT/assets/licenses.txt" "$ROOT/PREVIEW.txt" "$APP_BUNDLE/Contents/Resources/"
awk '/^## / { show = /^## Wi-Fi・Tailscale/ } show' "$ROOT/README.md" > "$APP_BUNDLE/Contents/Resources/WiFi.md"
test -s "$APP_BUNDLE/Contents/Resources/WiFi.md"

# Generate a fresh AppIcon.icns. Never reuse a thumbnail from an older build.
ICONSET="$BUILD_DIR/AppIcon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
BASE_PNG="$BUILD_DIR/icon.svg.png"
rm -f "$BASE_PNG"
qlmanage -t -s 1024 -o "$BUILD_DIR" "$ROOT/desktop/icon.svg" >/dev/null
if [[ ! -s "$BASE_PNG" ]]; then
  echo "Quick Look could not render the preview icon." >&2
  exit 1
fi
for sz in 16 32 128 256 512; do
  sips -z "$sz" "$sz" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
  sz2=$((sz * 2))
  sips -z "$sz2" "$sz2" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"

test -s "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>ja</string>
  <key>CFBundleExecutable</key>
  <string>nagi</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>jp.nagi.chat.preview</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleDisplayName</key>
  <string>Nagi 試験版</string>
  <key>CFBundleName</key>
  <string>Nagi 試験版</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>18</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSLocalNetworkUsageDescription</key>
  <string>Wi-FiやTailscaleで指定した端末とモデルの重みと計算を分担します。</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_BUNDLE"
  codesign --verify --deep --strict "$APP_BUNDLE"
fi

if command -v ditto >/dev/null 2>&1; then
  ditto -c -k --keepParent "$APP_BUNDLE" "$ARCHIVE"
else
  (cd "$STAGE_PARENT" && zip -q -r "$ARCHIVE" "Nagi 試験版.app")
fi

echo "Built macOS app bundle: $APP_BUNDLE"
echo "Built macOS archive: $ARCHIVE"
