
Nagi 2.2.0 for macOS（Apple Silicon / Intel Mac 向けビルドキット）

このフォルダには、Mac 上で Metal GPU 対応の `Nagi.app` を 1 コマンドで作成できるソース一式が入っています。
（Linux ビルド環境には Apple の macOS SDK が含まれないため、Mac 実機上でビルドしてください。）

【事前準備（初回のみ）】
1. Xcode Command Line Tools を入れる:
   xcode-select --install
2. Homebrew で cmake / ninja を入れる:
   brew install cmake ninja
3. Rust を入れる（未導入の場合）:
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

【Nagi.app の作成手順】
1. `Nagi-2.2.0-macos-source.tar.gz` を展開し、そのフォルダへ移動します:
   tar -xzf Nagi-2.2.0-macos-source.tar.gz
   cd Nagi-2.2.0-macos-source
2. ビルドスクリプトを実行します:
   ./build-macos-app.sh
3. 完了すると以下にアプリと ZIP が生成されます:
   - `build/release/macos/Nagi.app`
   - `build/release/macos/Nagi-2.2.0-macos-<arm64 または x86_64>.zip`

【生成に使う機器とメモリ】
「生成設定」→「生成に使う機器」で「自動で選ぶ」か、一覧にある機器を選びます。Apple Silicon の GPU は「内蔵GPU」です。Metal ではシステム既定の GPU を使います。
「性能を優先」をオンにすると、使えるCPUスレッドを活用し、メモリに余裕があるときは長文をまとめて処理します。発熱や消費電力が増える場合があります。
「端末情報」で機種名と端末全体のメモリ使用量を確認できます。生成中は返答欄からも開けます。

【起動方法】
- 生成された `Nagi.app` を「アプリケーション」フォルダへコピーして開きます。
- 初回起動時に警告が出る場合は、Control キーを押しながらクリック →「開く」を選んでください。
- データの保存先は `~/Library/Application Support/Nagi` です。展開したフォルダなど、書き込みできる場所では `Contents/MacOS/data` を作成するとポータブル保存にも対応します。
- このキットは `Nagi.app` を作るためのものです。リポジトリ全体の UI 試験や Android 検査は含みません。
- ウィンドウを閉じてもバックグラウンドで動作（生成・ダウンロード継続）します。もう一度 `Nagi.app` を開くと画面に再接続できます。
- 完全に終了する場合は「モデル管理」→「Nagiを終了」、または `"Nagi.app/Contents/MacOS/nagi" --quit` を実行してください（`--exit-on-close` で自動終了に切り替えられます）。
