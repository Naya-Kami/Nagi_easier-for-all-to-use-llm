Nagi 1.5.1 配布ファイル一覧

すべての実行・生成処理は端末内（ローカル）で行い、会話履歴や入力内容を外部へ送信しません。

【v1.5.1 主な変更点】
- 4B版・デスクトップ版の画像登録画面に、VAE・テキストエンコーダのワンタップ取得（固定コミット・SHA-256検証・中断再開・ハードリンク再利用）を追加。
  - 無検閲（Heretic abliterated）プリセットを含む: Qwen3 4B Abliterated V1 / Qwen3 8B Abliterated v2 FP8（8.19 GB） / Qwen2.5-VL 7B Heretic（BF16）
  - 標準・軽量プリセット: ae.safetensors / flux2-vae.safetensors / qwen_image_vae.safetensors / clip_l / clip_g / t5xxl_fp8 / qwen_3_06b_base / qwen_3_4b / qwen_3_8b FP8（8.19 GB）＆ BF16（16.38 GB） / qwen_2.5_vl_7b_fp8_scaled
- Nagi-Lite（通信権限なし）にはダウンロード欄を表示しません。
- 実ヘッダー検証で見つかった SD 2.x SGM 形式（sd_turbo.safetensors 等）および FLUX.2 Klein 4B（148 テンソル）の誤拒否バグを修正。

Windows 版と Linux 版はどちらも単体で起動できます。初回起動時にアプリのデータ保存先に推論エンジンを自動配置します（約 53 MB）。モデルは別途必要です。

【フォルダ構成】
- Android/
  - Nagi-4B-1.5.1-unsigned.apk   : 4Bモデル初回取得対応版（jp.nagi.chat、未署名・16 KB 整列済み）
  - Nagi-Lite-1.5.1-unsigned.apk : 通信権限なし・ローカル専用版（jp.nagi.chat.lite、未署名・16 KB 整列済み）
  ※ 既存署名鍵（nagi.jks）はビルド環境に含めないため未署名で出力しています。上書き更新する場合は手元の既存鍵で署名してください:
     apksigner sign --ks /path/to/nagi.jks --out Nagi-4B-1.5.1.apk Nagi-4B-1.5.1-unsigned.apk
     apksigner sign --ks /path/to/nagi.jks --out Nagi-Lite-1.5.1.apk Nagi-Lite-1.5.1-unsigned.apk

- Windows/
  - Nagi-1.5.1-windows-x86_64.exe
    保存した .exe ファイルをダブルクリックします。未署名のため、実行前に SHA-256 を確認してください。

- Linux/
  - Nagi-1.5.1-linux-x86_64
    保存先のフォルダで次のコマンドを実行します。1行目は初回のみ必要です。
    chmod +x Nagi-1.5.1-linux-x86_64
    ./Nagi-1.5.1-linux-x86_64
    ファイル選択には zenity または kdialog が必要です。

- macOS/
  - Nagi-1.5.1-macos-source.tar.gz / README-macOS.txt
    Mac実機上で Metal GPU 対応の Nagi.app を 1 コマンド（./build-macos-app.sh）でビルドできるソース一式です。

- SHA256SUMS.txt
  各ファイルの SHA-256 ハッシュ値一覧です。

【対応画像モデル（全11方式・OS共通）】
SD 1.5（対応済み） / Anima Base v1.0（対応済み） /
SD 2.x / SDXL / SD 3 / SD 3.5 / FLUX.1 / FLUX.2 Klein / Z-Image / Chroma / Qwen-Image（試験中）
