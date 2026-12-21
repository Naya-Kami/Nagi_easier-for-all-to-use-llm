# Nagi 配布ファイル

[ダウンロードページ](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/)からOSに合うファイルを選べます。ページ本体は `gh-pages`、アプリのソースは `main` にあります。

## 最新版（Android v1.5.7 / デスクトップ v1.5.6）

- Android: [ソース (493272a)](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/493272a6bdb0225bac2bfa37225f7a84a3b1c15b) · [SHA-256](downloads/v1.5.7/SHA256SUMS.txt)
- デスクトップ: [ソース (7c2fd46)](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/7c2fd46351232f2802b3acb2d53e4ad67ecf298b) · [SHA-256](downloads/v1.5.6/SHA256SUMS.txt)

Android v1.5.7 では、空きメモリに応じたローカル推論の最適化、CPU/GPU 処理の高速化、チャット履歴のページ追加読み込みと検索処理の無駄削減を反映しています。

「生成設定」で、この端末で検出したCPU・GPUを機種名の一覧から選べます。機器を自動選択したまま「性能を優先」をオンにすることもできます。「設定を保存」を押すと次の生成から反映されます。

### ダウンロード

Androidの4B版とLite版はどちらも署名済みです（v3署名・16 KBページ対応）。そのままインストール・上書き更新できます。

- 署名証明書 SHA-256: `64810e216b31fe843d5814415c82bdab4a3689009b2b3316a1727ce997f13189`
- 4B版とLite版はパッケージ名が異なるため、相互の上書き更新はできません。
- WindowsとLinuxはx86_64・AVX2対応環境向けです。旧版を「モデル管理」から終了し、アーカイブ全体を展開してください。
- macOSはソースからアプリを作るビルドキットです。Macで展開し、同梱の手順に沿ってビルドしてください。
- モデルの重みは同梱していません。各ファイルのSHA-256は各 `SHA256SUMS.txt` で確認できます。
