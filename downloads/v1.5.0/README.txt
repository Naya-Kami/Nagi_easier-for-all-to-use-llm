Nagi 1.5.0 配布ファイル一覧

すべての実行・生成処理は端末内（ローカル）で行い、会話履歴や入力内容を外部へ送信しません。

【フォルダ構成】
- Android/
  - Nagi-4B-1.5.0.apk     : 4Bモデル初回取得対応版（jp.nagi.chat）
  - Nagi-Lite-1.5.0.apk   : 通信権限なし・ローカル専用版（jp.nagi.chat.lite）

- Windows/
  - Nagi-1.5.0-windows-x86_64.zip
    展開して `Nagi.exe` を起動するだけで使えます（外部DLL不要・静的リンク済み）。
    初回に警告が出た場合は「詳細情報」→「実行」で起動してください。

- Linux/
  - Nagi-1.5.0-linux-x86_64.tar.gz
    展開後 `./nagi` で起動します。`./install-desktop.sh` でアプリメニューへ登録できます。
    ファイル選択ダイアログには `zenity` または `kdialog` を使用します。

- macOS/
  - Nagi-1.5.0-macos-source.tar.gz / README-macOS.txt
    Mac実機上で Metal GPU 対応の `Nagi.app` を 1 コマンド（`./build-macos-app.sh`）でビルドできるソース・手順一式です。

- SHA256SUMS.txt
  各ファイルの整合性を確認するための SHA-256 ハッシュ値一覧です。

【対応画像モデル（全11方式・OS共通）】
SD 1.5（対応済み） / Anima Base v1.0（対応済み） /
SD 2.x / SDXL / SD 3 / SD 3.5 / FLUX.1 / FLUX.2 Klein / Z-Image / Chroma / Qwen-Image（試験中）

【デスクトップ版のデータ保存先】
- Windows : %LOCALAPPDATA%\Nagi
- Linux   : ~/.local/share/nagi（または $XDG_DATA_HOME/nagi）
- macOS   : ~/Library/Application Support/Nagi
※ 実行ファイルと同じフォルダ内に `data` フォルダを作成して起動すると、その中にポータブル保存されます。
