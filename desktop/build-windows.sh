#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="1.5.8.2"
export ENGINES="${ENGINES:-$ROOT/build/engines-src}"
BUILD_DIR="$ROOT/build/desktop/win-x86_64"
PKG_NAME="Nagi-${VERSION}-distributed-preview1-windows-x86_64"
STAGE_PARENT="$ROOT/build/release/windows"
STAGE="$STAGE_PARENT/$PKG_NAME"
ARCHIVE="$STAGE_PARENT/${PKG_NAME}.zip"
JOBS="${JOBS:-$(nproc 2>/dev/null || echo 4)}"
export CMAKE_BUILD_PARALLEL_LEVEL="${CMAKE_BUILD_PARALLEL_LEVEL:-$JOBS}"

if [[ ! -f "$ENGINES/llama/ggml/CMakeLists.txt" || ! -f "$ENGINES/sd/ggml/CMakeLists.txt" ]]; then
  "$ROOT/fetch-engines.sh"
fi

mkdir -p "$BUILD_DIR/llama" "$BUILD_DIR/sd"

# Render 256x256 transparent PNG from desktop/icon.svg and wrap as PNG-in-ICO.
ICON_PNG="$BUILD_DIR/nagi-256.png"
ICON_ICO="$BUILD_DIR/nagi.ico"
rm -f "$ICON_PNG"
if command -v inkscape >/dev/null 2>&1; then
  inkscape "$ROOT/desktop/icon.svg" --export-area-page --export-width=256 --export-height=256 \
    --export-filename="$ICON_PNG"
else
  HTML_TMP="$BUILD_DIR/icon.html"
  cat > "$HTML_TMP" <<'EOF'
<!doctype html>
<html><body style="margin:0;background:transparent;width:256px;height:256px;overflow:hidden">
<img src="icon.svg" width="256" height="256" style="display:block">
</body></html>
EOF
  cp "$ROOT/desktop/icon.svg" "$BUILD_DIR/icon.svg"
  CHROME_BIN=""
  for cand in "${CHROMIUM:-}" /usr/bin/google-chrome /usr/bin/chromium /usr/bin/chromium-browser; do
    if [[ -n "$cand" && -x "$cand" ]]; then
      CHROME_BIN="$cand"
      break
    fi
  done
  if [[ -z "$CHROME_BIN" ]]; then
    echo "Install Inkscape or Chromium to render the Windows icon." >&2
    exit 1
  fi

  timeout 60 "$CHROME_BIN" --headless --no-sandbox --disable-gpu --default-background-color=00000000 \
    --window-size=256,256 --screenshot="$ICON_PNG" "file://$HTML_TMP" >/dev/null
fi

python3 - "$ICON_PNG" "$ICON_ICO" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    png = f.read()
assert png[:8] == b"\x89PNG\r\n\x1a\n", "Rendered icon is not a PNG"
# ICONDIR (6 bytes) + ICONDIRENTRY (16 bytes) + PNG payload
header = struct.pack("<HHHBBBBHHII", 0, 1, 1, 0, 0, 0, 0, 1, 32, len(png), 22)
with open(sys.argv[2], "wb") as f:
    f.write(header)
    f.write(png)
PY

cp "$ROOT/desktop/win/nagi.manifest" "$BUILD_DIR/nagi.manifest"
cp "$ROOT/desktop/win/nagi.rc" "$BUILD_DIR/nagi.rc"
(cd "$BUILD_DIR" && x86_64-w64-mingw32-windres -O coff nagi.rc -o nagi.res.o)

for engine in llama sd; do
  variants=(cpu)
  if [[ ${NAGI_VULKAN:-ON} == ON ]]; then variants+=(vk); fi
  for variant in "${variants[@]}"; do
    dir="$BUILD_DIR/$engine"
    vulkan=OFF
    if [[ $variant == vk ]]; then dir="$dir-vk"; vulkan=ON; fi
    cmake -S "$ROOT/desktop/native" -B "$dir" -G Ninja \
      -DNAGI_VULKAN="$vulkan" -DENGINE="$engine" \
      -DENGINES="$ENGINES" \
      -DCMAKE_BUILD_TYPE=Release \
      -DCMAKE_SYSTEM_NAME=Windows \
      -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
      -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc-posix \
      -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++-posix \
      -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres
    cmake --build "$dir" --target "nagi-$engine" -j"$JOBS"
  done
done

# Ensure static libgcc / pthread linkage in Rust PE binary alongside nagi.res.o.
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
  NAGI_WIN_RES_OBJ="$BUILD_DIR/nagi.res.o" \
  RUSTFLAGS="-C link-arg=-static -C link-arg=-static-libgcc" \
  cargo build --release --locked --target x86_64-pc-windows-gnu --manifest-path "$ROOT/desktop/Cargo.toml" --target-dir "$ROOT/target"

rm -rf "$STAGE" "$ARCHIVE"
mkdir -p "$STAGE"

cp "$ROOT/target/x86_64-pc-windows-gnu/release/nagi.exe" "$STAGE/Nagi 試験版.exe"
cp "$BUILD_DIR/llama/nagi-llama.exe" "$STAGE/nagi-llama.exe"
cp "$BUILD_DIR/sd/nagi-sd.exe" "$STAGE/nagi-sd.exe"
x86_64-w64-mingw32-strip "$STAGE/Nagi 試験版.exe" "$STAGE/nagi-llama.exe" "$STAGE/nagi-sd.exe"
if [[ ${NAGI_VULKAN:-ON} == ON ]]; then
  for engine in llama sd; do
    cp "$BUILD_DIR/$engine-vk/nagi-$engine.exe" "$STAGE/nagi-$engine-vk.exe"
    x86_64-w64-mingw32-strip "$STAGE/nagi-$engine-vk.exe"
  done
fi

cp "$ROOT/assets/licenses.txt" "$STAGE/licenses.txt"
mkdir -p "$STAGE/data"
python3 - "$ROOT/LICENSE" "$STAGE/LICENSE.txt" "$STAGE/README.txt" "$ROOT/README.md" <<'PY'
from pathlib import Path
import sys
stage = Path(sys.argv[3]).parent
guide = Path(sys.argv[4]).read_text(encoding="utf-8")
guide = guide[guide.index("## Wi-Fi・Tailscale"):guide.index("## 生成に使う機器")].strip()
(stage / "接続ガイド.txt").write_text(guide.replace("\n", "\r\n") + "\r\n", encoding="utf-8-sig")
(stage / "data/README.txt").write_text(
    "試験版の保存先です。履歴やモデルを含むため第三者に共有しないでください。\r\n",
    encoding="utf-8-sig",
)
with open(sys.argv[1], "r", encoding="utf-8") as f:
    lic = f.read().replace("\r\n", "\n").replace("\n", "\r\n")
with open(sys.argv[2], "w", encoding="utf-8") as f:
    f.write(lic)

readme = """Nagi 試験版 1（1.5.8.2）for Windows (x86_64)
試験版です。動作の安定性および正常な動作は保証できません。

AVX2対応のx86_64 CPUが必要です。旧版が常駐している場合は「モデル管理」→「Nagiを終了」で終了してから起動してください。

【起動方法】
1. このフォルダごと任意の場所（デスクトップや `C:\\Apps\\Nagi-Preview` 等）へ展開してください。
2. `Nagi 試験版.exe` をダブルクリックすると、Edge / Chrome のアプリウィンドウで Nagi が起動します。
3. ウィンドウを閉じてもバックグラウンドで動作（生成・ダウンロード継続）します。もう一度 `Nagi 試験版.exe` を起動すると画面を開き直せます。
4. 完全に終了する場合は、アプリ内の「モデル管理」→「Nagiを終了」、または `"Nagi 試験版.exe" --quit` を実行してください（`--exit-on-close` でウィンドウを閉じた際に自動終了することもできます）。

※ Windows SmartScreen の警告が出た場合:
自己署名の試験版や未署名の個人ビルドでは「WindowsによってPCが保護されました」と表示されることがあります。
起動する前に、入手したZIPのSHA-256が配布ページに掲載された値と一致することを確認してください。
https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/

【特徴】
- 「生成設定」→「生成に使う機器」で「自動で選ぶ」か、一覧にあるGPU・CPUのいずれか1つを選び、設定を保存します。
- GPUでの生成にはVulkan版の推論エンジンと、Vulkan 1.2以降に対応するドライバーが必要です。
- 「性能を優先」をオンにすると、使えるCPUスレッドを活用し、メモリに余裕があるときは長文をまとめて処理します。発熱や消費電力が増える場合があります。
- 「端末情報」で各機種名と端末全体のメモリ使用量を確認できます。生成中は返答欄からも開けます。
- 初回起動時に Qwen3.5 4B（約 2.7 GB）をアプリ内からダウンロードするか、手元の `.gguf` / 画像用 `.safetensors` を登録して使えます。
- 対応画像方式: SD 1.5 / SD 2.x / SDXL / SD 3 / SD 3.5 / FLUX.1 / FLUX.2 Klein / Z-Image / Chroma / Anima / Qwen-Image

【データの保存先】
- 同梱の `data` フォルダ内に保存します。更新時は履歴やモデルが入ったフォルダを引き継いでください。
- `data` フォルダがない場合は `%LOCALAPPDATA%\\Nagi-Preview` を使用します。

【同梱ファイル】
- Nagi 試験版.exe       : 本体（GUIランチャー＋ローカルサーバー）
- nagi-llama.exe : チャット推論エンジン（llama.cpp）
- nagi-sd.exe    : 画像生成エンジン（stable-diffusion.cpp）
- nagi-llama-vk.exe / nagi-sd-vk.exe   Vulkan版の推論エンジン（GPU対応ビルドのみ）。
- LICENSE.txt    : ライセンス表記
""".replace("\n", "\r\n")
with open(sys.argv[3], "w", encoding="utf-8") as f:
    f.write(readme)
PY

if [[ -n "${NAGI_PREVIEW_KEY_DIR:-}" ]]; then
  "$ROOT/desktop/sign-preview.sh" "$STAGE"
fi
# Mark Japanese filenames as UTF-8 even for extractors using a legacy code page.
python3 - "$STAGE" "$ARCHIVE" <<'PYZIP'
from pathlib import Path
import sys, zipfile
stage = Path(sys.argv[1])
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as archive:
    for path in sorted(stage.rglob("*")):
        archive.write(path, path.relative_to(stage.parent))
PYZIP
echo "Built Windows package: $ARCHIVE"
