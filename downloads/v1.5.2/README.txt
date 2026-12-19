Nagi 1.5.2 配布ファイル一覧

すべての実行・生成処理は端末内（ローカル）で行い、会話履歴や入力内容を外部へ送信しません。

【v1.5.2 主な変更点】
- 画像生成のステップ数範囲を 1〜100 に拡大（Android ネイティブ / Rust / デスクトップ / UI 統一）。
- 全 11 方式ごとの推奨ステップ数・CFG ガイドと、モデル名 / 元ファイル名キーワード（schnell / z_image_turbo / turbo / lightning / lcm / hyper 等）に応じた目安表示・ワンタップ「推奨を適用」ボタンを追加（ソフト制限）。
- 詳細設定にステップ数の直接数値入力（全角数字対応）・−/＋ボタン・プリセットチップ（1, 4, 8, 16, 20, 28, 40, 50）・スライダー双方向同期を追加。
- モデルごとの画像設定保存を任意機能として追加（未保存のまま共通設定でも動作、「共通設定に戻す」でいつでも解除可能）。

【フォルダ構成】
- Android/
  - Nagi-4B-1.5.2-unsigned.apk   : 4Bモデル初回取得対応版（jp.nagi.chat、未署名・16 KB 整列済み）
  - Nagi-Lite-1.5.2-unsigned.apk : 通信権限なし・ローカル専用版（jp.nagi.chat.lite、未署名・16 KB 整列済み）
  ※ 既存署名鍵（nagi.jks）はビルド環境に含めないため未署名で出力しています。上書き更新する場合は手元の既存鍵で署名してください:
     apksigner sign --ks /path/to/nagi.jks --out Nagi-4B-1.5.2.apk Nagi-4B-1.5.2-unsigned.apk
     apksigner sign --ks /path/to/nagi.jks --out Nagi-Lite-1.5.2.apk Nagi-Lite-1.5.2-unsigned.apk

- Windows/
  - Nagi-1.5.2-windows-x86_64.zip
    展開して Nagi.exe を起動するだけで使えます（外部DLL不要・静的リンク済み）。

- Linux/
  - Nagi-1.5.2-linux-x86_64.tar.gz
    展開後 ./nagi で起動します。./install-desktop.sh でアプリメニューへ登録できます。

- macOS/
  - Nagi-1.5.2-macos-source.tar.gz / README-macOS.txt
    Mac実機上で Metal GPU 対応の Nagi.app を 1 コマンド（./build-macos-app.sh）でビルドできるソース一式です。

- SHA256SUMS.txt
  各ファイルの SHA-256 ハッシュ値一覧です。

【対応画像モデル（全11方式・OS共通）】
SD 1.5（対応済み） / Anima Base v1.0（対応済み） /
SD 2.x / SDXL / SD 3 / SD 3.5 / FLUX.1 / FLUX.2 Klein / Z-Image / Chroma / Qwen-Image（試験中）
