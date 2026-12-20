Nagi 1.5.3 配布ファイル一覧

すべての実行・生成処理は端末内（ローカル）で行い、会話履歴や入力内容を外部へ送信しません。

【v1.5.3 の主な変更点】
- 全媒体（Android 4B / Lite・Windows・Linux・macOS）でバックグラウンド実行に対応
  - Android: フォアグラウンドサービス（推論: specialUse / 転送: dataSync）＋ PARTIAL_WAKE_LOCK、通知欄からの進捗確認・停止、Activity 再作成・プロセス終了からの結果復元（Lite 版は通信権限なしのまま維持）
  - Desktop: ウィンドウを閉じてもバックグラウンドに常駐（再起動で再接続、終了は「モデル管理」→「Nagiを終了」または `--quit`、`--exit-on-close` で従来の自動終了）、処理中のスリープ抑止、SSE 再接続同期
- 起動画面バッジ・設定タブ・モデル管理下部の 3 箇所にバージョン番号を表示
- Android 4B / Lite ともに v1.5.0 と同一の署名証明書で署名済み（上書き更新可能）

【フォルダ構成】
- android/
  - Nagi-4B-1.5.3.apk     : 4Bモデル初回取得対応版（jp.nagi.chat / 署名済み・16 KB 整列済み）
  - Nagi-Lite-1.5.3.apk   : 通信権限なし・ローカル専用版（jp.nagi.chat.lite / 署名済み・16 KB 整列済み）

- windows/
  - Nagi-1.5.3-windows-x86_64.zip
    展開して `Nagi.exe` をダブルクリック（外部DLL不要・静的リンク済み）。
    ウィンドウを閉じても常駐し、もう一度 `Nagi.exe` を開くと再接続します。

- linux/
  - Nagi-1.5.3-linux-x86_64.tar.gz
    展開して `./nagi` を実行（`./install-desktop.sh` でメニュー登録）。
    ウィンドウを閉じても常駐し、もう一度 `./nagi` を実行すると再接続します。

- macos/
  - Nagi-1.5.3-macos-source.tar.gz / README-macOS.txt
    Mac実機上で Metal GPU 対応の `Nagi.app` を `./build-macos-app.sh` でビルドするソース一式です。

- SHA256SUMS.txt
  各ファイルの整合性を確認するための SHA-256 ハッシュ値一覧です。

【デスクトップ版のデータ保存先】
- Windows : %LOCALAPPDATA%\Nagi
- Linux   : ~/.local/share/nagi（または $XDG_DATA_HOME/nagi）
- macOS   : ~/Library/Application Support/Nagi
※ 実行ファイルと同じフォルダ内に `data` フォルダを作成して起動すると、その中にポータブル保存されます。
