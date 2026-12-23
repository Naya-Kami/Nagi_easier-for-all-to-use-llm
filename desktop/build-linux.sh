#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="1.5.8.2"
export ENGINES="${ENGINES:-$ROOT/build/engines-src}"
BUILD_DIR="$ROOT/build/desktop/linux-x86_64"
PKG_NAME="Nagi-${VERSION}-distributed-preview1-linux-x86_64"
STAGE_PARENT="$ROOT/build/release/linux"
STAGE="$STAGE_PARENT/$PKG_NAME"
ARCHIVE="$STAGE_PARENT/${PKG_NAME}.tar.gz"
JOBS="${JOBS:-$(nproc 2>/dev/null || echo 4)}"
export CMAKE_BUILD_PARALLEL_LEVEL="${CMAKE_BUILD_PARALLEL_LEVEL:-$JOBS}"

if [[ ! -f "$ENGINES/llama/ggml/CMakeLists.txt" || ! -f "$ENGINES/sd/ggml/CMakeLists.txt" ]]; then
  "$ROOT/fetch-engines.sh"
fi

mkdir -p "$BUILD_DIR/llama" "$BUILD_DIR/sd"

for engine in llama sd; do
  variants=(cpu)
  if [[ ${NAGI_VULKAN:-ON} == ON ]]; then variants+=(vk); fi
  for variant in "${variants[@]}"; do
    dir="$BUILD_DIR/$engine"
    vulkan=OFF
    if [[ $variant == vk ]]; then dir="$dir-vk"; vulkan=ON; fi
    cmake -S "$ROOT/desktop/native" -B "$dir" -G Ninja \
      -DNAGI_VULKAN="$vulkan" -DENGINE="$engine" -DCMAKE_SKIP_RPATH=ON \
      -DENGINES="$ENGINES" \
      -DCMAKE_BUILD_TYPE=Release
    cmake --build "$dir" --target "nagi-$engine" -j"$JOBS"
  done
done

cargo build --release --locked --manifest-path "$ROOT/desktop/Cargo.toml" --target-dir "$ROOT/target"

rm -rf "$STAGE" "$ARCHIVE"
mkdir -p "$STAGE"

cp "$ROOT/target/release/nagi" "$STAGE/nagi"
cp "$BUILD_DIR/llama/nagi-llama" "$STAGE/nagi-llama"
cp "$BUILD_DIR/sd/nagi-sd" "$STAGE/nagi-sd"
strip "$STAGE/nagi" "$STAGE/nagi-llama" "$STAGE/nagi-sd"
if [[ ${NAGI_VULKAN:-ON} == ON ]]; then
  for engine in llama sd; do
    cp "$BUILD_DIR/$engine-vk/nagi-$engine" "$STAGE/nagi-$engine-vk"
    strip "$STAGE/nagi-$engine-vk"
    chmod 755 "$STAGE/nagi-$engine-vk"
  done
fi
chmod 755 "$STAGE/nagi" "$STAGE/nagi-llama" "$STAGE/nagi-sd"

cp "$ROOT/desktop/icon.svg" "$STAGE/icon.svg"
cp "$ROOT/LICENSE" "$ROOT/assets/licenses.txt" "$STAGE/"
awk '/^## / { show = /^## Wi-Fi・Tailscale/ } show' "$ROOT/README.md" > "$STAGE/WiFi.md"
test -s "$STAGE/WiFi.md"

cat > "$STAGE/nagi.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Nagi 試験版
Comment=Offline AI Chat & Image Generation
Exec=__NAGI_BIN__
Icon=nagi-preview
Terminal=false
Categories=Utility;Graphics;
StartupNotify=true
EOF

cat > "$STAGE/install-desktop.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
mkdir -p "$APP_DIR" "$ICON_DIR"
cp "$HERE/icon.svg" "$ICON_DIR/nagi-preview.svg"
# Desktop entries parse string escapes before the quoting rules for Exec.
[[ $HERE != *$'\n'* && $HERE != *$'\r'* ]] || exit 1
bin=$(printf '%s/nagi\n' "$HERE" | sed 's/["$`\\]/\\&/g; s/\\/\\\\/g; s/%/%%/g')
while IFS= read -r line; do
  if [[ $line == Exec=__NAGI_BIN__ ]]; then
    printf 'Exec="%s"\n' "$bin"
  else
    printf '%s\n' "$line"
  fi
done < "$HERE/nagi.desktop" > "$APP_DIR/nagi-preview.desktop"
chmod 644 "$APP_DIR/nagi-preview.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
echo "アプリメニューに登録しました: $APP_DIR/nagi-preview.desktop"
EOF
chmod 755 "$STAGE/install-desktop.sh"

cat > "$STAGE/README.txt" <<'EOF'
Nagi 試験版 1（1.5.8.2）for Linux (x86_64)
試験版です。動作の安定性および正常な動作は保証できません。

AVX2対応のx86_64 CPUが必要です。旧版が常駐している場合は「モデル管理」→「Nagiを終了」で終了してから起動してください。

【起動方法】
1. ターミナルまたはファイルマネージャから `./nagi` を実行します。
   - Google Chrome / Chromium / Microsoft Edge がある場合はアプリ専用ウィンドウで開きます。
   - 見つからない場合は通常のブラウザで開きます。
2. アプリメニューに登録したい場合は `./install-desktop.sh` を実行してください。
3. ウィンドウを閉じてもバックグラウンドで動作（生成・ダウンロード継続）します。もう一度 `./nagi` を起動すると画面を開き直せます。
4. 完全に終了する場合は「モデル管理」→「Nagiを終了」、または `./nagi --quit` を実行してください（`--exit-on-close` で自動終了に切り替えられます）。

【生成に使う機器とメモリ】
- 「生成設定」→「生成に使う機器」で「自動で選ぶ」か、一覧にあるGPU・CPUのいずれか1つを選び、設定を保存します。
- GPUでの生成にはVulkan版の推論エンジンと、Vulkan 1.2以降に対応するドライバーが必要です。GPUが使えない場合は「CPUのみ」を選択してください。
- 「性能を優先」をオンにすると、使えるCPUスレッドを活用し、メモリに余裕があるときは長文をまとめて処理します。発熱や消費電力が増える場合があります。
- 「端末情報」で各機種名と端末全体のメモリ使用量を確認できます。生成中は返答欄からも開けます。

【モデルの登録とファイル選択について】
- Linux 版では OS のファイル選択ダイアログを開くために `zenity` または `kdialog` を使用します。
  未導入の場合はパッケージマネージャで `zenity` 等をインストールしてください。
- 会話モデル（.gguf）および画像モデル（.safetensors）の形式・登録欄は Android 版と共通です。

【データの保存先】
- 通常時: `~/.local/share/nagi-preview`（`$XDG_DATA_HOME` が設定されていれば `$XDG_DATA_HOME/nagi-preview`）
- ポータブル運用: `./nagi` と同じフォルダ内に `data` フォルダを作成しておくと、その中に保存します。
- `--data-dir <フォルダ>` で保存先を指定することもできます。

【同梱ファイル】
- nagi         : 本体（ローカルサーバー＋ランチャー）
- nagi-llama   : チャット推論エンジン（llama.cpp）
- nagi-sd      : 画像生成エンジン（stable-diffusion.cpp）
- nagi-llama-vk / nagi-sd-vk   Vulkan版の推論エンジン（GPU対応ビルドのみ）。
- icon.svg     : アプリアイコン
- LICENSE      : ライセンス表記（第三者ライセンスはアプリ設定内にも表示されます）
EOF

tar -C "$STAGE_PARENT" -czf "$ARCHIVE" "$PKG_NAME"
echo "Built Linux package: $ARCHIVE"
