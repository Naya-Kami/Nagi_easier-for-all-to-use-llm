# Nagi 配布ファイル

[ダウンロードページ](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/)からOSに合うファイルを選べます。ページ本体は `gh-pages`、アプリのソースは `main` にあります。

## 最新版（v2.0.1 ビルド21）

[ソースコード](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/v2.0.1) ・ [SHA-256](downloads/v2.0.1/SHA256SUMS.txt)

ホーム、会話内検索、回答の表示、プロンプト集、画像の拡大表示を更新しました。2.0.0（ビルド20）と同じアプリIDと保存先を使用します。[更新時の注意](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/#updates)をご確認ください。

Wi-Fi・Tailscale での分散処理を使うときは、すべての端末で同じ版を使ってください。初期設定ではオフです。モデルの重みは同梱していません。

- [Windows](downloads/v2.0.1/windows/) と [Linux](downloads/v2.0.1/linux/) は AVX2 対応 x86_64 向けです。CPU 用と Vulkan 用の推論エンジンを同梱しています。
- [macOS](downloads/v2.0.1/macos/) は Apple Silicon と Intel の ZIP およびソースキットです。Metal に対応します。Apple の公証は受けていません。
- [Android](downloads/v2.0.1/android/) の 4B 版・Lite 版は未署名です。インストール前に署名が必要です。旧版の更新には同じ署名鍵を使用してください。署名済みの [v1.5.8.2](downloads/v1.5.8.2/android/) には分散機能はありません。

## v2.0.0 初版（ビルド20）

[ソースコード](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/v2.0.0) ・ [配布ファイル](downloads/v2.0.0/) ・ [SHA-256](downloads/v2.0.0/SHA256SUMS.txt)

## 以前の配布情報（v1.5.8）

- ソース: [5fa5336](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/5fa533659a89b94354bb1df4e598463603ef07e5) · [SHA-256](downloads/v1.5.8/SHA256SUMS.txt)

v1.5.8 では、OS や他アプリのスワップ機能には触れず、Nagi の推論ワーカーだけを物理メモリ（RAM）と VRAM の範囲内で最大限動作させて SSD へのスワップを抑止するようにしました。

「生成設定」で、この端末で検出したCPU・GPUを機種名の一覧から選べます。機器を自動選択したまま「性能を優先」をオンにすることもできます。「設定を保存」を押すと次の生成から反映されます。

### ダウンロード

Androidの4B版とLite版はどちらも署名済みです（v3署名・16 KBページ対応・CPU＋Vulkan）。そのままインストール・上書き更新できます。

- 署名証明書 SHA-256: `64810e216b31fe843d5814415c82bdab4a3689009b2b3316a1727ce997f13189`
- 4B版とLite版はパッケージ名が異なるため、相互の上書き更新はできません。
- WindowsとLinuxはx86_64・AVX2対応環境向け（CPU＋Vulkan）です。旧版を「モデル管理」から終了し、アーカイブ全体を展開してください。
- macOSはソースからアプリを作るビルドキットです。Macで展開し、同梱の手順に沿ってビルドしてください。
- モデルの重みは同梱していません。各ファイルのSHA-256は `downloads/v1.5.8/SHA256SUMS.txt` で確認できます。
