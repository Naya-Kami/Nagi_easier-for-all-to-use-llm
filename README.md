# Nagi 配布ファイル

[ダウンロードページ](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/)からOSに合うファイルを選べます。ページ本体は `gh-pages`、アプリのソースは `main` にあります。

## 最新版（v1.5.8）

- ソース: [5fa5336](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/5fa533659a89b94354bb1df4e598463603ef07e5) · [SHA-256](downloads/v1.5.8/SHA256SUMS.txt)

v1.5.8 では、OS や他アプリのスワップ機能には触れず、Nagi の推論ワーカーだけを物理メモリ（RAM）と VRAM の範囲内で最大限動作させて SSD へのスワップを抑止するようにしました。

「生成設定」で、この端末で検出したCPU・GPUを機種名の一覧から選べます。機器を自動選択したまま「性能を優先」をオンにすることもできます。「設定を保存」を押すと次の生成から反映されます。

### ダウンロード

Androidの4B版とLite版はどちらも署名済みです（v3署名・16 KBページ対応・CPU＋Vulkan）。そのままインストール・上書き更新できます。

- 署名証明書 SHA-256: `64810e216b31fe843d5814415c82bdab4a3689009b2b3316a1727ce997f13189`
- 4B版とLite版はパッケージ名が異なるため、相互の上書き更新はできません。
- Windows版は x86_64・AVX2 対応環境向け（CPU＋Vulkan）、Linux版は x86_64・AVX2 対応環境向け（CPU版）です。旧版を「モデル管理」から終了し、アーカイブ全体を展開してください。
- macOSはソースからアプリを作るビルドキットです。Macで展開し、同梱の手順に沿ってビルドしてください。
- モデルの重みは同梱していません。各ファイルのSHA-256は `downloads/v1.5.8/SHA256SUMS.txt` で確認できます。
