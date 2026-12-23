#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="1.5.8.2"
PKG_NAME="Nagi-${VERSION}-distributed-preview1-macos-source"
OUT_DIR="$ROOT/build/release/macos"
STAGE="$OUT_DIR/$PKG_NAME"
ARCHIVE="$OUT_DIR/${PKG_NAME}.tar.gz"
GUIDE="$OUT_DIR/README-macOS.txt"

rm -rf "$STAGE" "$ARCHIVE"
mkdir -p "$STAGE"

cp "$ROOT/Cargo.toml" "$ROOT/Cargo.lock" "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/PREVIEW.txt" "$ROOT/fetch-engines.sh" "$STAGE/"
chmod 755 "$STAGE/fetch-engines.sh"

for dir in src native assets res; do
  cp -R "$ROOT/$dir" "$STAGE/$dir"
done

mkdir -p "$STAGE/desktop"
cp "$ROOT/desktop/Cargo.toml" "$ROOT/desktop/Cargo.lock" "$ROOT/desktop/build.rs" "$ROOT/desktop/icon.svg" \
   "$ROOT/desktop/build-macos.sh" "$ROOT/desktop/build-linux.sh" "$ROOT/desktop/build-windows.sh" "$ROOT/desktop/sign-preview.sh" \
   "$STAGE/desktop/"
chmod 755 "$STAGE/desktop/build-macos.sh" "$STAGE/desktop/build-linux.sh" "$STAGE/desktop/build-windows.sh" "$STAGE/desktop/sign-preview.sh"
cp -R "$ROOT/desktop/src" "$STAGE/desktop/src"
cp -R "$ROOT/desktop/native" "$STAGE/desktop/native"
mkdir -p "$STAGE/desktop/win" "$STAGE/tests"
cp "$ROOT"/desktop/win/{nagi.rc,nagi.manifest,worker.rc,preview.crt} "$STAGE/desktop/win/"
# CMake resolves sources of EXCLUDE_FROM_ALL targets at configure time too.
cp "$ROOT"/tests/{arm_dotprod,chat,matmul,sd}.cpp "$STAGE/tests/"

cat > "$STAGE/build-macos-app.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
for cmd in git cmake ninja cargo clang curl shasum qlmanage sips iconutil; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "必要なツールが見つかりません: $cmd" >&2
    echo "Xcode Command Line Tools（xcode-select --install）、Homebrew（brew install cmake ninja）、Rust（rustup）を用意してください。" >&2
    exit 1
  fi
done
exec ./desktop/build-macos.sh
EOF
chmod 755 "$STAGE/build-macos-app.sh"

cat > "$GUIDE" <<'EOF'
試験版です。動作の安定性および正常な動作は保証できません。

Nagi 1.5.8.2 for macOS（Apple Silicon / Intel Mac 向けビルドキット）

このフォルダには、Mac 上で Metal GPU 対応の `Nagi 試験版.app` を 1 コマンドで作成できるソース一式が入っています。
（Linux ビルド環境には Apple の macOS SDK が含まれないため、Mac 実機上でビルドしてください。）

【事前準備（初回のみ）】
1. Xcode Command Line Tools を入れる:
   xcode-select --install
2. Homebrew で cmake / ninja を入れる:
   brew install cmake ninja
3. Rust を入れる（未導入の場合）:
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

【Nagi 試験版.app の作成手順】
1. `Nagi-1.5.8.2-distributed-preview1-macos-source.tar.gz` を展開し、そのフォルダへ移動します:
   tar -xzf Nagi-1.5.8.2-distributed-preview1-macos-source.tar.gz
   cd Nagi-1.5.8.2-distributed-preview1-macos-source
2. ビルドスクリプトを実行します:
   ./build-macos-app.sh
3. 完了すると以下にアプリと ZIP が生成されます:
   - `build/release/macos/Nagi 試験版.app`
   - `build/release/macos/Nagi-1.5.8.2-distributed-preview1-macos-<arm64 または x86_64>.zip`

【生成に使う機器とメモリ】
「生成設定」→「生成に使う機器」で「自動で選ぶ」か、一覧にある機器を選びます。Apple Silicon の GPU は「内蔵GPU」です。Metal ではシステム既定の GPU を使います。
「性能を優先」をオンにすると、使えるCPUスレッドを活用し、メモリに余裕があるときは長文をまとめて処理します。発熱や消費電力が増える場合があります。
「端末情報」で機種名と端末全体のメモリ使用量を確認できます。生成中は返答欄からも開けます。

【起動方法】
- 生成された `Nagi 試験版.app` を「アプリケーション」フォルダへコピーして開きます。
- 初回起動時に警告が出る場合は、Control キーを押しながらクリック →「開く」を選んでください。
- データの保存先は `~/Library/Application Support/Nagi-Preview` です（`Contents/MacOS/data` を作成するとポータブル保存にも対応します）。
- ウィンドウを閉じてもバックグラウンドで動作（生成・ダウンロード継続）します。もう一度 `Nagi 試験版.app` を開くと画面に再接続できます。
- 完全に終了する場合は「モデル管理」→「Nagiを終了」、または `"Nagi 試験版.app/Contents/MacOS/nagi" --quit` を実行してください（`--exit-on-close` で自動終了に切り替えられます）。
EOF

cp "$GUIDE" "$STAGE/README-macOS.txt"

# Clean any stray editor temp files before archiving
find "$STAGE" -name '.DS_Store' -delete
tar -C "$OUT_DIR" -czf "$ARCHIVE" "$PKG_NAME"
echo "Built macOS source kit: $ARCHIVE"
