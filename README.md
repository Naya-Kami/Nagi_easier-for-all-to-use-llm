# Nagi

端末の中でチャットと画像生成ができるアプリです。Android、Windows、Linux、macOS で動きます。

いまの版は **Nagi 2.2.0（ビルド27）** です。

- [ダウンロードとチェックサム](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/)
- [ソースコード](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/v2.2.0)

モデルの重みはアプリに入っていません。チャット用の GGUF や、画像用のファイルを自分で用意して登録します。4B 版とデスクトップ版では、一部のモデルをアプリ内からダウンロードできます。

Wi-Fi や Tailscale で、ほかの端末と計算を分ける機能もあります。最初はオフです。分散を使わない場合、モデルを用意したあとの生成はオフラインで行えます。分散を使うときは、関係する端末をすべて 2.2.0 にしてください。手順は [Wi-Fi・Tailscaleで計算を分ける](#wi-fi・tailscaleで計算を分ける) にあります。

Android の 4B 版と Lite 版は、従来と同じ署名鍵で署名した APK を配布しています。自分でビルドして署名する手順は [GitHub Pages 向けの未署名 APK](#github-pages-向けの未署名-apk) を見てください。

## 目次

- [どの版を使うか](#どの版を使うか)
- [動作環境](#動作環境)
- [インストールと起動](#インストールと起動)
- [更新するとき](#更新するとき)
- [使い始める](#使い始める)
- [会話と履歴](#会話と履歴)
- [表示と入力](#表示と入力)
- [デスクトップ版の操作](#デスクトップ版の操作)
- [画面を閉じたあとの処理](#画面を閉じたあとの処理)
- [チャット用モデル](#チャット用モデル)
- [画像用モデルの登録](#画像用モデルの登録)
- [画像の画質とサイズ](#画像の画質とサイズ)
- [LoRA](#lora)
- [モデルの表示名を変える](#モデルの表示名を変える)
- [Wi-Fi・Tailscaleで計算を分ける](#wi-fi・tailscaleで計算を分ける)
- [生成に使う機器](#生成に使う機器)
- [端末情報](#端末情報)
- [メモリの扱い](#メモリの扱い)
- [容量と削除](#容量と削除)
- [開発者向け](#開発者向け)
- [権利表示](#権利表示)

## どの版を使うか

| 版 | 向いている使い方 |
| --- | --- |
| **Nagi 4B**（Android、`jp.nagi.chat`） | 64 ビットの Android。チャットと画像生成。最初の候補は Qwen3.5 4B で、アプリ内からダウンロードできます。 |
| **Nagi Lite**（Android、`jp.nagi.chat.lite`） | 手元のファイルを登録して使う版。32 ビット（armeabi-v7a / x86）ではチャットだけです。履歴と設定は 4B 版と分かれています。 |
| **デスクトップ版** | Windows、Linux、macOS。チャットと画像生成。モデルのダウンロードもできます。 |

配布 APK にモデルの重みは入っていません。Android 版は 16 KB ページに対応しています。

## 動作環境

- Android 9 以降（API 28）
- Windows 10 / 11、Linux の x86_64 版は、AVX2 対応の CPU が必要です。Linux は配布ページに書いてある glibc と libstdc++ を確認してください。
- macOS は Apple Silicon と Intel Mac 向けです。

デスクトップ版の保存先は次のとおりです。

- Windows: `%LOCALAPPDATA%\Nagi`
- Linux: `~/.local/share/nagi`
- macOS: `~/Library/Application Support/Nagi`

実行ファイルと同じフォルダに `data` フォルダを置くと、その中に保存します。

## インストールと起動

### Android

1. 配布ページから APK を入れます。
2. 4B 版では、最初の候補の Qwen3.5 4B を「ダウンロードして使う」から取れます。取得先は [Unsloth の Q4_K_M](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) です。空き容量は約 3 GB 以上用意してください。途中で止まっても再開できます。一時データはモデル管理から消せます。
3. 自分の GGUF を選ぶ場合は、ダウンロードせずに使えます。
4. Lite 版は、手元のファイルを登録して使います。分散機能のため、Lite 版にもネットワーク権限があります。

更新するときは、同じパッケージ名、同じ署名、インストール済み以上のバージョンコードが必要です。別の鍵で署名した APK では上書きできません。アンインストールすると、履歴やアプリ内のデータは消えます。

### デスクトップ

アーカイブを展開して起動します。

- Windows: `Nagi.exe`
- Linux: `./nagi`
- macOS: `Nagi.app`

ウィンドウを閉じても、本体は裏で動き続けます。完全に止めるときは「モデル管理」→「Nagiを終了」を使います。

## 更新するとき

2.0.0（ビルド20）と同じアプリ ID と保存先を使います。いまのビルド番号は「生成設定」の下部で確認できます。

デスクトップ版は、先に「モデル管理」→「Nagiを終了」で常駐を止めてから、新しいフォルダに展開してください。

試験版の履歴やモデルは、自動では移りません。

- デスクトップで試験版のデータを使う場合は、両方を終了し、試験版の保存フォルダをバックアップします。コピーしたフォルダを `--data-dir` で指定します。通常版のデータには上書きしないでください。
- Android の試験版は別アプリです。必要な画像やモデルを確認するまで、旧アプリは残しておいてください。

「生成設定」では、検出した CPU と GPU を機種名から選べます。迷ったら「自動で選ぶ」のまま使えます。端末の性能を優先したいときは「性能を優先」をオンにします。

## 使い始める

1. 起動したらモデルを選びます。選ぶと新しい会話が始まります。最初の送信で履歴が作られます。
2. モデルがまだないときは「＋ 登録」から追加します。登録済みのモデルと LoRA は「管理」（PC では「モデル管理」）で扱います。
3. モデルを 4 件以上登録すると、ホームと切り替え画面で、名前・ファイル名・形式を検索できます。
4. 画面上部のモデル名から切り替えられます。下の入力欄に書いて、↑ で送ります。入力例は押したあとで直せます。生成中の ■ で止めます。
5. 左下の設定で、返答の長さや画像サイズを変えられます。

チャットでは、同じモデルの直近の発言を使います。今回の入力を含めて最大 16 往復分です。返答上限は 256 / 512 / 1,024 トークンです。履歴・質問・返答の合計は、空きメモリに応じて最大 2,048〜8,192 トークンまで自動で変わります。入力が長いときや、モデル側の制限があるときは、返答が短くなったり、古い発言が省かれたりします。画像生成は、毎回そのときの指示だけを使います。

「じっくり考える（思考モード）」をオンにすると、Qwen3 や Gemma 4 などの対応モデルで、回答の前に短い思考をします。応答は少し長くなります。

モデルは誤った内容を出すことがあります。大事な情報は、必ず自分で確認してください。

## 会話と履歴

- 「前回の会話を続ける」か、「お気に入り」のタイトルから、過去の会話を開けます。最後に使ったモデルが残っていれば、そのモデルも戻します。前回の会話がお気に入り欄にあるときは、一度だけ表示します。
- 左上のメニューか、右へのスワイプで履歴を開きます。会話名を約 0.5 秒長押しすると、お気に入りの追加と解除が切り替わります。履歴の「…」や、会話画面右上の星でも同じ操作ができます。星を外しても、会話自体は残ります。
- 起動画面には、最後に送った日時が新しいお気に入りを最大 3 件出します。「すべて見る」か、履歴の「お気に入り」で全部を検索できます。履歴は 20 件ずつ読み込みます。星を付けても日付順のままです。「…」から名前の変更と削除もできます。
- チャット右上の作成ボタンか、Android の戻る操作でメニューに戻れます。アプリを開いているあいだに直前の会話へ戻ると、書きかけの文章とスクロール位置が残ります。新規会話の下書きはモデルごとにメモリ上だけに置き、アプリを終了すると消えます。

履歴は端末内のアプリ専用領域に保存します。自動バックアップはオフです。追加したモデルを削除しても、元のファイルや過去の会話は残ります。履歴を消すと、関係する画像も消えます。残したい画像は「画像を保存」から PNG で書き出してください。クリップボードや外部の保存先は、端末の設定に従います。

## 表示と入力

ホーム右上の画面アイコンか、「生成設定」→「表示と入力」から、テーマ（端末に合わせる・ライト・ダーク）と会話の文字サイズ（4段階）を選べます。内容を見て「設定を保存」で確定します。

入力欄の本のアイコンで、プロンプト集を開きます。例文や保存済みの文章を選ぶと、送る前に直せます。下書きがあるときは、追記・置き換え・キャンセルを選べます。

よく使う文章は、「入力中の文章を保存」か「プロンプトを作成」から 60 件まで保存できます。保存先は端末内の `prompts.json` です。会話を消しても、別に保存したプロンプトは残ります。「保存済み」の鉛筆ボタンから編集と削除ができます。

入力の上限は、チャットが 8,192 文字かつ UTF-8 で 16,000 バイト、画像生成が 12,000 文字です。長くなると文字数を出し、必要ならバイト数も出します。実際に扱える量は、モデルのトークン数にも左右されます。

会話右上の虫眼鏡で、質問と回答の本文を検索できます。上下の矢印で一致箇所を移動します。生成中も過去の発言を読めます。画面下の下向き矢印で、最新の発言へ戻れます。

回答では、見出し、太字、リスト、引用、表、コードを表示します。「回答をコピー」で文章全体を、「コードをコピー」でコード部分をコピーします。HTML や外部画像の指定は、文字として扱います。

生成した画像を開くと、その画像のプロンプトと設定を確認できます。もう一度押すと拡大し、同じ会話の画像を左右の矢印で切り替えられます。

## デスクトップ版の操作

- ウィンドウ幅が 960 px 以上のときは、左に履歴、右にモデル選択や会話を出します。履歴は左上のボタンで開閉できます。幅が狭いときは、メニューから開きます。
- `Ctrl+K`（Mac は `⌘K`）で履歴を検索できます。サイドバーでは上下の矢印キーで会話を選び、`Enter` で開きます。「…」からお気に入り、改名、削除ができます。
- 最初の設定では `Enter` で改行し、`Ctrl+Enter`（Mac は `⌘Enter`）で送ります。「表示と入力」で `Enter` 送信に変えた場合は、`Shift+Enter` で改行します。日本語の変換中は送りません。
- `Ctrl+F`（Mac は `⌘F`）で開いている会話を検索します。`Enter` で次、`Shift+Enter` で前の一致へ移り、`Esc` で閉じます。

## 画面を閉じたあとの処理

**Android（4B 版 / Lite 版）**  
生成、ダウンロード、ファイルのコピーは、フォアグラウンドサービスと `PARTIAL_WAKE_LOCK` で続けます。別のアプリに切り替えたり、画面を消したりしても処理は続きます。通知欄から進捗の確認と停止ができます。画面が作り直されたりアプリが終了したりしても、結果を保存し、次に開いたときに戻します。

**Windows / Linux / macOS**  
ウィンドウを閉じても本体は裏で動き、生成やダウンロードを続けます。処理中は、画面の消灯を妨げない範囲でスリープを抑えます。もう一度起動すると、実行中の画面に戻れます。完全に止めるときは「モデル管理」→「Nagiを終了」、または `--quit` を使います。`--exit-on-close` を付けると、以前のようにウィンドウを閉じた時点で終了します。

## チャット用モデル

追加できる会話モデルは、llama.cpp v1.2.0 が扱える単体の GGUF v2/v3 です。最初は Instruct / Chat 向けの軽い量子化モデルから試してください。会話テンプレートの対応はモデルによって違います。対象は Qwen3.5、Gemma 4、Llama、Mistral などのテキスト生成です。端末のメモリや量子化形式によっては読み込めないことがあります。

分割された GGUF は、先に結合してください。画像認識用のプロジェクター、Hugging Face のモデルディレクトリ、ONNX、MLX には対応していません。

OS のファイル選択で選んだモデルは、アプリ内にコピーします。信頼できる配布元のファイルを使い、利用条件も確認してください。登録時にヘッダーを調べます。実際に推論できるかどうかは、最初の生成で分かります。

## 画像用モデルの登録

画像生成は 64 ビット環境で使います。重みは、利用条件を確認したうえで端末に用意してください。

| 方式 | 確認状況 | 登録するファイル |
| --- | --- | --- |
| SD 1.5 | 対応済み | UNet・CLIP・VAE を含む SD 1.4 / 1.5 の単体モデル（例: `v1-5-pruned-emaonly.safetensors`） |
| SD 2.x | Linux で確認（SD-Turbo） | SD 2.0 / 2.1・SD-Turbo の単体モデル（例: `v2-1_512-ema-pruned.safetensors`、`sd_turbo.safetensors`） |
| SDXL | Linux で確認（SDXL-Turbo） | SDXL 1.0・Illustrious・NoobAI・Pony・Turbo・SSD-1B・Vega などの単体モデル。必要なら外部 VAE も指定できます。 |
| SD 3 | Linux で確認（3.5M 一体） | CLIP を内蔵した SD 3 / 3.5 の単体モデル |
| SD 3.5 | Linux で確認（3.5M 分割） | 本体 ＋ CLIP-L ＋ CLIP-G ＋ T5-XXL |
| FLUX.1 | Linux で確認（schnell） | 本体 ＋ CLIP-L ＋ T5-XXL ＋ FLUX VAE（`ae.safetensors`） |
| FLUX.2 Klein | Linux で確認（4B FP8） | 本体 ＋ 画像用 Qwen3（4B / 8B）＋ FLUX.2 VAE（`flux2-vae.safetensors`） |
| Z-Image | Linux で確認（Turbo） | 本体 ＋ 画像用 Qwen3 4B ＋ FLUX VAE（`ae.safetensors`） |
| Chroma | Linux で確認（HD FP8） | 本体 ＋ T5-XXL ＋ FLUX VAE（`ae.safetensors`） |
| Anima | Base v1.0 対応済み | 本体 ＋ `qwen_3_06b_base.safetensors` ＋ `qwen_image_vae.safetensors` |
| Qwen-Image | Linux で確認（FP8） | 本体 ＋ Qwen2.5-VL 7B ＋ `qwen_image_vae.safetensors` |
| 汎用（単体） | 未確認 | stable-diffusion.cpp が扱える単体モデル（`.safetensors` / `.gguf`）。必要なら外部 VAE。 |
| 汎用（分割構成） | 未確認 | 本体と、必要なテキストエンコーダ・VAE の組み合わせ |

ファイルは基本的に `.safetensors` です。方式によっては `.gguf` も選べます。画像用の Qwen3 / Qwen2.5-VL は画像モデル用の部品なので、チャット用の GGUF とは別に用意してください。

### 登録の手順

1. 起動画面の「画像モデルを登録」か、「＋ 登録」→「画像生成」を開きます。
2. 「モデル本体」を押して、端末のファイルを選びます。Safetensors のヘッダーを読み、テンソル名と形から方式を判定します。自動で分からないときは、方式を選んで再確認できます。手動で選んでも検査は行います。
3. 分割モデルでは、各部品のファイルを選びます。
4. 表示名と合計容量を確認し、「登録して使う」を押します。アプリ内へコピーするため、元ファイルとは別に、合計サイズと 64 MB 以上の空きが必要です。ダウンロード済みの共有部品は、同じファイルシステム上ならハードリンクするので、追加の容量は使いません。指定の Anima 3 ファイルは合計約 5.63 GB です。画像の保存用にも空きを残してください。
5. 生成設定で画質とサイズを選び、「設定を保存」します。入力欄に絵の内容を書いて ↑ を押します。最初は 256 × 256 px の「下書き」で動作を確認できます。端末のメモリや設定によっては生成できないことがあります。

4B 版とデスクトップ版では、VAE やテキストエンコーダを、各部品欄から Hugging Face の公開ファイルとして取得できます。固定コミット、SHA-256 の確認、中断からの再開、ハードリンクの再利用に対応しています。Git や APK に重みは入っていません。Lite 版にはこのダウンロード欄は出ません。不要になった共有部品は「モデル管理」から消せます。

収録している共有部品の例は次のとおりです。

- VAE: `ae.safetensors` / `flux2-vae.safetensors` / `qwen_image_vae.safetensors`
- テキストエンコーダ: `clip_l` / `clip_g` / `t5xxl_fp8` / `qwen_3_06b_base` / `qwen_3_4b` / `qwen_3_8b` / `qwen_2.5_vl_7b`

ファイルの役割違い、足りない部品、ヘッダーの破損、重みの範囲やサイズの食い違いは、日本語で案内します。生成の前にも、アプリ内のファイルを再検査します。中身のすべてや、配布元が本物かどうかまでは判定できません。

動画生成（SVD・Wan・HunyuanVideo など）、修復専用（Inpaint）、編集専用（Pix2Pix / FLUX Fill / Control / SDXL Refiner 単体）、FLUX.2 dev（24B）、LoRA 単体での生成には対応していません。Anima では LoRA と CLIP スキップを使いません。FLUX.2 Klein・Z-Image・Chroma・Qwen-Image では CLIP スキップを使いません。

SD 2.x から Qwen-Image までの方式は、Linux x86_64 で実モデルの登録と 256 × 256 px の生成を確認したため、画面上の「試験中」表示を外しています。カードには `· Linux` が付き、Android で確認済みの SD 1.5 / Anima と区別しています。Android での登録と生成完了は、まだ確認していません。

公式配布の `sd_xl_turbo_1.0_fp16.safetensors` と `sd_xl_base_1.0.safetensors` は、ヘッダー末尾が 16 バイト境界に揃っていません。取り込み時に空白を足して揃えます。元のファイルは変えません。

対応範囲と未確認のモデルは、下の検証の記録も見てください。

## 画像の画質とサイズ

起動画面の「画像生成」横にある「画質・サイズ」、または画像入力欄の上の設定ボタンから開きます。画像用モデルの重みは同梱していません。

| 項目 | 選べる内容 |
| --- | --- |
| 画質 | 方式やモデル名に応じた 3 段階（例: SD 1.5 は 8 / 16 / 28、FLUX.2 Klein は 4 / 6 / 8）。詳細設定では 1〜100 ステップを指定できます。 |
| 画像サイズ | 正方形、縦長 3:4、横長 4:3、壁紙 9:16、ワイド 16:9。SDXL 向けのサイズもあります。幅と高さはそれぞれ 256〜2,048 px です。 |
| 指示の強さ | CFG 1.0〜15.0（0.5 刻み） |
| シード | 空欄なら毎回変わります。0〜2,147,483,647 で固定できます。 |
| 除外したい要素 | ネガティブプロンプトを 600 文字まで |
| サンプラー | 自動、Euler a、Euler、DPM++ 2M、DPM++ 2M v2、DPM++ 2M SDE、DPM++ 2M SDE (Brownian)、DPM++ 2S a、DPM2、Heun、RES Multistep、RES 2S、ER-SDE、Euler a CFG++、Euler CFG++、Euler GE、LCM、TCD、DDIM Trailing、iPNDM、iPNDM-v、LMS |
| スケジューラー | 自動、Discrete、Karras、Exponential、AYS (Align Your Steps)、Simple、SGM Uniform、Beta、SmoothStep、KL Optimal、Bong Tangent、GITS、LCM、Flux、Flux2、Logit-Normal |
| CLIP スキップ | CLIP を使う方式のみ。自動、1、2 |
| 予測方式 | 自動、EPS、V-pred、EDM V-pred、Flow、FLUX Flow |
| Zero Terminal SNR | 自動、オン、オフ |
| CFG Rescale | 0〜1。V-pred では 0.5〜0.7 が目安です。0 で無効です。 |
| 乱数生成器 | 自動、CUDA、CPU、標準（std）。サンプラー用も別に選べます。 |
| ETA | 0.0（自動）〜2.0。SDE / DDIM 系向けです。 |
| Flow Shift | 0.0（自動）〜20.0。Flow 系のときだけ出ます。 |
| Distilled Guidance | 0.0（自動）〜15.0。FLUX.1 dev などの蒸留ガイダンス向けです。 |
| 高速化キャッシュ | オフ、高速キャッシュ、Spectrum |
| 重みの軽量化 | 自動、そのまま、Q8_0、Q5_K、Q4_K、Q4_0 |

最初は 384 × 384 px、16 ステップ、CFG 7 が目安です。画質は描き込む回数を変える設定です。PNG はどの画質でも可逆圧縮です。ステップ数を増やすと描き込みは増えます。好みの絵になるかどうかは、モデルとプロンプトにもよります。蒸留モデル（Turbo / Schnell など）は、1〜8 ステップ、CFG 1〜2 が目安です。

生成時の内部サイズは、各辺を 64 の倍数に切り上げます。端数があるときは中央を切り出して、指定したサイズで保存します。大きな画像では、メモリを抑えるために VAE のタイル処理を使います。サイズやステップを増やすほど重くなります。メモリが足りないときは、まず 384 px 前後まで小さくしてください。

「設定を保存」で確定します。画像モデルを選んでいるときは、「このモデル専用として保存」をオンにできます。専用設定がないモデルは、共通設定のまま動きます。「共通設定に戻す」で解除できます。「初期値に戻す」は、表示中のタブだけを戻します。保存せずに閉じると、変更は捨てられます。LoRA の選択と強さは、その場で別に保存します。

1.2 以降で作った画像を開くと、実際に使ったシード、サイズ、ステップ数、LoRA と強さなどを確認できます。「この設定を使う」で画像設定を呼び出し、保存時に入力欄が空なら文章も戻します。ベースモデルと LoRA は、いま選んでいるものが残ります。同じ設定でも、端末やモデルによって結果は変わることがあります。

## LoRA

1. 「モデル管理」→「LoRA」、または生成設定の「LoRA」を開きます。
2. 「画像生成」か「チャット」を選び、対象のベースモデルを選びます。この画面で対象を変えても、会話中のモデルは切り替わりません。
3. 「LoRAを追加」からファイルを選びます。画像用は対象モデル向けの `.safetensors`、会話用は対象モデル向けの `.gguf` 形式の LoRA アダプターです。普通の GGUF や、LoRA 単体での生成には対応していません。
4. 名前と強さを決めて「追加して使う」を押します。「追加のみ」なら、あとから有効にできます。ベースモデルが未登録でも、LoRA を先に保存できます。配布元がトリガーワードを指定している場合は、プロンプトに入れてください。
5. 1 つのモデルにつき、有効にできるのは 3 件までです。強さは 0.05〜2.00 で、0.05 刻みです。スイッチを切っても、前回の強さは残ります。重ねるほどメモリが必要なので、最初は 1 件から試してください。

ファイル形式は登録時、対象モデルとの相性は生成時に確認します。形式が同じでも、別モデル向けの重みは使えないことがあります。生成に失敗したら LoRA をオフにして、対象モデルを確認してください。

## モデルの表示名を変える

起動画面の「モデル管理」→ 対象の「表示名を変更」→ 名前を入力 →「変更を保存」です。チャットも画像も、登録し直す必要はありません。空欄や、ほかと同じ名前は使えません。変わるのはアプリ内の表示名だけです。元のファイル名、内部 ID、保存先、いまの選択、履歴、お気に入りはそのままです。

## Wi-Fi・Tailscaleで計算を分ける

Android（4B 版・Lite 版）、Windows、Linux、macOS で、生成する側と、計算を貸す側を選べます。違う OS、CPU、GPU を組み合わせられます。32 ビット Android は CPU を使い、生成できるのはチャットだけです。

使う端末は、Nagi 本体と推論エンジンを同じ版に揃えてください。モデルの登録は、生成する側だけで足ります。同じネットワークに入っただけでは、共有は始まりません。

### つなぎ方

**Tailscale を使う場合**  
各端末に [公式アプリ](https://tailscale.com/download) を入れ、同じ Tailscale ネットワーク（tailnet）に接続します。違う Wi-Fi やモバイル回線でも使えます。各端末の Tailscale アプリで IP を確認します。Nagi を VPN の対象に含め、貸す側では着信接続を許可してください。Nagi に Tailscale のパスワードや認証キーを入れる必要はありません。

Tailscale の [アクセス制御](https://tailscale.com/kb/1018/acls) では、信頼できる生成側から貸す側への **TCP 45762 番** だけを許可してください。広い許可ルールが残っていると、個別の許可を足してもほかの端末を制限できません。OS のファイアウォールでも、受け取れる相手を絞ってください。ルーターのポート転送や、インターネットへの公開は不要です。

**Wi-Fi（LAN）を使う場合**  
信頼できる同じ LAN につなぎます。有線 LAN でも使えます。対象はプライベート IPv4（10.x、172.16〜31.x、192.168.x）です。ホテルや店舗など、知らない人も使う LAN での直接共有は避けてください。

### Nagi 側の設定

1. 起動画面の分散状態ボタンか、「生成設定」→「Wi-Fi・Tailscale」を開きます。
2. **リソース提供側**を選び、ネットワークと自分の IP を選びます。Tailscale では、公式アプリの IP と一致するか確認してください。「詳細設定」で、接続元をホストの IP に限定できます。IPv4 同士、または IPv6 同士で指定します。
3. 貸す機器と、重み用メモリの上限（最初は RAM と GPU の合計 1,024 MiB）を選び、「提供を開始」を押します。計算用の一時メモリは別に必要です。表示された IP と 6 桁の PIN を、生成する側へ安全に伝えます。
4. **ホスト側**で、LAN の検索結果から貸す側を選ぶか IP を入れ、6 桁の PIN を入れて「接続する」を押します。IP と PIN は `192.168.1.10/123456` の形でも貼れます。Tailscale では IP の先頭に `ts:` を付けてください。貸す側は最大 4 台で、1 台が同時に受け付ける生成は 1 件です。
5. 生成する側で「生成に使う機器」を保存し、モデルを選んで送ります。「自動で選ぶ」か GPU の機種名を選ぶと、生成する側でも対応 GPU を使えます。CPU を選んでも、貸す側の GPU 設定は変わりません。進捗の「分散 2台 128 MiB」は、貸す側 2 台に合計 128 MiB の重みを預けた例です。生成する側の GPU 使用量は「自端末GPU」に別に出ます。貸す側には、認証済みの接続元 IP、CPU の最大スレッド数、計算回数、GPU の併用回数、保持中の重みの容量を出します。
6. 終わるときは、貸す側で「提供を停止」、生成する側で「すべて切断」を押します。接続先の変更は、次の生成から有効です。デスクトップはウィンドウを閉じても残るので、完全に止めるときは「モデル管理」→「Nagiを終了」を使います。

### 使う前に知っておくこと

信頼できる端末だけを追加してください。モデルの重みと、入力内容を反映した途中データは、貸す側で復号されます。相手がデータを保存したり、誤った計算結果を返したりする可能性があります。生成する側からは、貸す側の CPU・GPU・メモリを使えます。Tailscale を使っても同じです。モデルの利用条件も確認してください。

PIN は接続画面に出ます。クリップボードの履歴や同期先に残ることがあります。ほかの人に知られたら「提供を停止」し、再開したあとに新しい PIN でつなぎ直してください。PIN を更新しただけでは、いまの接続は切れません。

Tailscale では、数値の IP（IPv4 の `100.64.0.0/10`、または IPv6 の `fd7a:115c:a1e0::/48` にある端末用アドレス）を指定します。Nagi は OS 上の仮想アダプターと通信経路を確認します。アダプター名や IP だけでは、端末の身元までは証明できません。MagicDNS 名や、OS に仮想アダプターがない構成には対応していません。Android や macOS などで汎用のトンネル名になっている場合は、同じトンネルに Tailscale の IPv6 アドレスも必要です。携帯回線の 100.x アドレスだけでは共有できません。

携帯回線などと同じ IP が付いた場合は、その IP を候補から外します。別の Tailscale の IP があれば、そちらを選べます。Tailscale の経路を確認できなくなると、その接続を打ち切ります。同じコードのまま LAN には切り替えません。残りの端末と生成する側で計算を続けます。待ち受け IP が消えた場合は、再接続したあとに共有状態を確認し、止まっていれば新しいコードで設定し直してください。中継経由では遅くなることがあり、モバイル回線では重みの転送で通信量が増えることがあります。

つながらないときは、両端末の Nagi の版、IP、接続元の制限、最新のコード、OS のローカルネットワーク許可、TCP 45762 番の受信許可を確認します。Tailscale では VPN の接続とアクセス制御、LAN ではルーターの端末間通信制限も見てください。

### 計算の分け方

最初の対象演算で、各端末の CPU と対応 GPU に小さな行列積をさせ、速さを見積もります。往復時間、転送速度、空き RAM、空き GPU メモリ、貸す側の上限も見て、1 つの行列の出力行を生成する側と貸す側に分けます。各端末の CPU コアが小さな範囲を順に取り、対応 GPU があれば別の範囲を同時に処理します。

GPU は各端末で最大 1 台です。64 ビットの Android・Windows・Linux では Vulkan、macOS では Metal を使います。GPU が使えないとき、対応しない形式、小さな分担、空き容量が少ないときは CPU を使います。内蔵 GPU の共有メモリは、RAM と二重には数えません。貸す側で GPU の計算に失敗したら、その範囲の重みを送り直し、同じ端末の CPU で一度やり直します。RAM が足りなければ、別の端末へ移します。

実際の計算時間と通信時間は、次の行列の分け方に反映します。一度割り当てた重みは再利用します。繰り返し使う行列で大きな偏りが続くと分け方を見直し、担当が変わった範囲だけ重みを送ります。大きな入力は列ごとに分けて、一時メモリを抑えます。接続切れや容量不足で計算できなかった範囲は、別の貸す側か、生成する側の CPU でやり直します。貸す側の重みは、接続が終わると解放します。

分けられるのは、読み取り専用で載せた重みを使う、対応形式・サイズの行列積です。対応する 3 次元のバッチ処理も含みます。特別な倍率や精度が指定された演算、KV キャッシュ、出力の組み立ては、生成する側のエンジンが処理します。画像生成では、分散中の自動量子化を、メモリ不足のあとの再試行まで待ちます。モデルや通信環境によっては、分担されなかったり、1 台のときより遅くなったりします。

生成する側は、送り終わったページを解放できるよう OS に伝えます。分散用の一時ファイルは SSD に作りません。モデルファイルの読み込みや再読み込み、OS によるスワップは起こり得ます。すべての端末で空きメモリが足りないときや、OS がプロセスを止めたときは、生成が終わらないことがあります。

## 生成に使う機器

「生成設定」→「生成に使う機器」で、使いたい行を押して「設定を保存」します。選べる機器は 1 つです。チャットと画像生成で共通で、次の生成から反映されます。

- **自動で選ぶ**: 使える専用 GPU、内蔵 GPU、CPU の順で選びます。優先する機種は一覧の下に出ます。最初はこの設定で使えます。
- **GPU の機種名**: その GPU を優先します。検出できた候補だけが出ます。同じ機種が複数ある PC では番号で区別します。選んだ GPU が見つからないときは CPU で処理します。
- **CPU の機種名**: CPU だけで生成します。型番が取れないときは「CPU」と出ます。

読み込み中に、実際に選ばれた機器の種類を確認できます。

- Android・Windows・Linux で GPU を使うには、64 ビット環境、Vulkan 1.2 以上、各エンジンが対応する GPU 機能とドライバーが必要です。32 ビット Android のチャットは CPU で動きます。
- macOS では、Metal が示すシステム既定の GPU を使います。Apple Silicon は内蔵 GPU として扱います。既定以外の GPU は直接指定できません。
- 自動選択で同じ種類の GPU が複数あるときは、最初の 1 台を選びます。GPU を選んでも、一部の計算は CPU で行います。ドライバーの問題などで失敗するときは、CPU を選んで試してください。

### 性能を優先

最初はオフです。「生成設定」の機器一覧の下で「性能を優先」をオンにし、「設定を保存」します。選んだ機器はそのまま使えます。

- チャットと画像生成で、CPU の通常上限（Android は 4、PC は 8 スレッド）を外し、OS がアプリに割り当てられる範囲で並列処理します。
- 64 ビット版でメモリに余裕があるときは、長いチャット入力をまとめて処理します。通常は最大 128 トークン、オンのときは最大 1,024 トークンずつ読みます。会話の長さや返答の上限は変わりません。
- 返答上限が 1,024 トークンで、空きメモリに十分な余裕があるときだけ、CPU 計算を速めるために量子化モデルの重みを追加でコピーして並べ替えることがあります。256・512 トークンではこのコピーをしません。
- 64 ビット版で大きな画像を作るとき、モデルや追加部品を差し引いても 4 GiB 以上の余裕があれば、最後の画像化で一度に扱う範囲を広げます。一時的なメモリ使用量は増え、同じシードでも色や細部が変わることがあります。
- Android では、生成開始時にメモリ不足や高温（Android 10 以降で検出）なら、通常設定を使います。機種やモデルによっては速くならず、発熱や消費電力が増えることがあります。

## 端末情報

「生成設定」→「端末情報」で、CPU（Android では CPU または SoC）、GPU、メモリの型番を確認できます。生成中は、返答欄の「端末情報」からも開けます。確認のために生成を止めたり、編集中の設定を保存したりする必要はありません。

- GPU が複数あるときは、検出した機種を一覧で出し、判別できたものに「内蔵」「専用」などを付けます。推論に使えるかどうかは、エンジンとドライバーにもよります。
- 使用量を出すのは、端末全体のメモリ（RAM）だけです。総容量から使える容量を引いた目安を GiB と使用率で示し、画面を開いているあいだ約 2 秒ごとに更新します。macOS では、空きページと非アクティブなページから使える容量を見積もります。
- Android など、OS がメモリの型番を出さない端末では「取得できません」と出ます。型番が分からなくても、容量と使用量は別に取ります。端末情報の確認に、追加の権限や外部通信は不要です。

## メモリの扱い

「性能を優先」がオフでも、生成のたびに端末の空きメモリと、モデル本体・追加部品・LoRA の容量を見ます。Android では、OS が必要とする予備のメモリを差し引きます。Linux では、アプリに設定されたメモリ上限（cgroup v2）も見ます。Linux と Android で、プロセスの仮想メモリに上限がある場合は、その残りも確認します。設定の変更やモデルの再登録は不要です。

メモリが足りなさそうなときも、事前拒否、厳しい RAM 上限、スワップ監視による自動中断はしません。OS やほかのアプリのスワップ機能はそのままです。推論エンジン側で、書き込みと一時メモリの増え方を抑えます。

- チャットでは、会話履歴を含む入力と返答に必要な分だけ作業領域を取ります。単一会話向けに、スライディングウィンドウ層のキャッシュとシーケンス数（`n_seq_max = 1`）を小さくし、空きメモリが少ないときは入力を 32〜64 トークンずつ処理します。
- チャットで一部だけ GPU に載せるときや、空きメモリが少ないときは、`no_host` と `mmap` を組み合わせ、CPU 側の重みを読み取り専用のまま参照します。書き込み可能なコピーや、SSD スワップへの書き出しを抑えるためです。Linux・Windows・macOS で、空き RAM がモデル容量の 2 倍を下回るときは、読み込み時の全ファイル先読み（`MAP_POPULATE` / `POSIX_MADV_WILLNEED` / `PrefetchVirtualMemory`）を飛ばします。
- チャットで空きメモリが少ないときは、対応モデルで KV キャッシュの 8 ビット圧縮（`Q8_0`）を先に使います。未対応なら `F16` に戻します。CPU で確保に失敗したら、処理単位を下げたうえで `Q8_0` から `Q4_0` へ段階的に圧縮してやり直します。返答内容が変わることがあります。モデルファイルや返答の長さの設定は変えません。
- 画像生成では、`enable_mmap` と `run_once` で使い終えた部品を順に解放します。Linux では、終わった段階のページキャッシュもすぐ解放します（`SD_MMAP_FLAGS=dontneed`）。拡散モデルだけでなく、テキストエンコーダや VAE でも `flash_attn_mode=auto` と `conv_direct_mode=auto` を使い、注意行列や `im2col` の一時バッファを抑えます。
- 画像生成でメモリに余裕が少ないときは、重みの先読みと同時 CFG 処理を抑え、VAE のタイル処理を使います。LoRA を重ねるときは `lora_apply_mode=forward` を選び、ベースモデルの `mmap` ページを書き換えないようにします。指定した画像サイズやステップ数は変わりません。
- CPU で並列計算するとき、ほかのスレッド待ちが長引いたら、待っているスレッドが CPU を譲ります。別のアプリも CPU を使っているときの遅れを抑えるためです。
- PC と Android の arm64 版では、行列計算に CPU のベクトル演算を使います。Windows・Linux の x86_64 版では、対応 CPU で AVX-512 と VNNI を使い、従来の AVX2 対応 CPU でも動きます。Android の arm64 版では、対応端末で量子化モデルの内積や行列計算に専用命令（Dot Product）を使います。計算の順序や機器によって、同じ設定やシードでも結果が変わることがあります。
- 画像生成でメモリが足りないときも、重みをディスクへ退避するモードは選びません。GPU のメモリ不足時は CPU でやり直し、CPU でも足りないときは 1 スレッドと 128 px の VAE タイルでやり直します。途中からの再試行では、同じシードで最初からやり直すので、進捗が戻ることがあります。
- チャットの作業領域を取れなかったときは、物理バッチを最小 1 トークンまで縮めます。入力中に KV キャッシュの空きが足りないときは、その部分の入力数を半分にしてやり直します。
- 大きな書き込み可能 CPU バッファの一部と、貸す側の重みは、OS が許す範囲でメモリに固定します。固定できなくても処理は続けます。

推論用の退避ファイルは作りません。元のモデルの読み込みと再読み込み、履歴と生成画像の保存は続けます。OS が管理するスワップやページファイル、ほかのプロセスの書き込みまでは制御できません。最小の計算に必要なメモリも取れないときや、OS がプロセスを止めたときは、最後まで生成できないことがあります。

## 容量と削除

「モデル管理」に、端末の空き容量と、アプリが保管しているモデルの容量を出します。LoRA は別に集計します。APK 本体、履歴、生成画像は含みません。

モデルの「削除」では、アプリ内のコピーと、そのモデルの設定を消します。元ファイル、会話、お気に入り、生成済み画像、LoRA の登録は残ります。LoRA を削除すると、すべてのモデルへの適用が外れます。履歴に残っている生成条件はそのままです。

Anima の 3 ファイルは、1 つのモデルとして扱います。削除の途中で終了した場合は、次の起動時に登録状態に合わせて戻します。

## 開発者向け

### 構成

| パス | 内容 |
| --- | --- |
| `src/` | Rust のアプリ本体。入力の検査、モデル選択、会話文脈、履歴、JNI |
| `native/` | llama.cpp と stable-diffusion.cpp の CPU・GPU 推論。異なる ggml のシンボルを分けています |
| `java/jp/nagi/chat/` | Android のファイル選択、ローカル WebView、別プロセスの推論、停止、ストリーミング、PNG 保存 |
| `assets/` | 同梱の HTML / CSS / JavaScript、イラスト、ライセンス。外部ページの読み込みは無効です |
| `tests/` | Rust の保存処理テストと、Playwright による画面サイズ・操作のテスト |

### 画像生成方式を追加する場合

`src/image_formats.rs` の `FORMATS` に、方式 ID、表示名、必要な部品、識別と検証の関数、エンジンへの割り当て、LoRA / CLIP の可否を登録します。登録画面、容量計算、保存と削除、生成ジョブが同じ定義を使います。古い単体モデルは、方式情報がない場合に限り SD 1.5 として扱います。

部品の先頭は `base` とし、各部品に 1〜16 字の英小文字で違う役割名を付けます。`cargo test --locked --test formats` で、登録欄、保存先、推論の入力が全方式で一致することを確認できます。新しい方式を足すときは、既存方式や未対応モデルと見分けられる識別関数とテストを追加します。

`src/tensors.rs` は Safetensors の構造を調べ、`ImageImport.java` は端末で選んだ結果を部品ごとに管理します。`Inference.java` と `native/image_options.h` は、`stable-diffusion.cpp`（`master-1254-25168e5`）の C API へ渡します。新しい入力や別エンジンが必要な場合は、ネイティブ側の許可リストと処理も追加します。登録と生成に成功するまで `verified_on` は `None` とし、成功した構成名だけを入れると「対応済み」と表示されます。

### 2.2.0 のビルド

Android・Windows・Linux の標準ビルドは、CPU 版に加えて Vulkan 版の推論エンジンも同梱します。ビルドするマシンに Vulkan SDK（Vulkan-Hpp、SPIRV-Headers の CMake 設定、glslc を含む）を用意してください。Debian 13 では `libvulkan-dev spirv-headers glslc` を使えます。llama.cpp が初回ビルド時に Shaderc 関連のソースを取得します。Windows 向けのクロスビルドでは MinGW の dlltool と Khronos のエクスポート定義を使い、アイコンは Inkscape または Chromium で書き出します。CPU 版だけを作る場合は、エンジンのビルドからパッケージ作成・検証まで `export NAGI_VULKAN=OFF` を設定してください。

#### デスクトップ

- Linux と Windows のビルドは Linux x86_64 上で行います。Rust、CMake、Ninja、C/C++ コンパイラ、Git、curl、tar、pkg-config が必要です。Debian 13 のシステム版 Vulkan SDK を使う場合は `export VULKAN_SDK=/usr` を設定できます。
- Linux は `./desktop/build-linux.sh` を実行します。
- Windows は Python 3、MinGW-w64（`g++-mingw-w64-x86-64-posix`）、Inkscape または Chromium を用意し、`rustup target add x86_64-pc-windows-gnu` のあとに `./desktop/build-windows.sh` を実行します。Windows 版は未署名です。
- macOS は Apple Silicon または Intel Mac 上で、Xcode Command Line Tools、CMake、Ninja、Rust を用意し、`./desktop/build-macos.sh` を実行します。Metal を使います。別の Mac へソースを渡す場合は `./desktop/package-macos-source.sh` でビルドキットを作れます。
- 成果物は `build/release/` 以下の、`2.2.0` を含む名前のアーカイブです。Windows と Linux の CPU 専用ビルドと Vulkan 同梱ビルドは同じファイル名なので、両方残す場合は別の場所へコピーしてください。

#### Android

JDK 21、Android Platform 35、Build Tools 35、NDK r27c、Rust 1.87、CMake 3.31、Ninja、zip、curl、GNU tar、bash を使います。署名用の鍵は配布物に含めません。次の例では各自の鍵を作ります。同じパッケージを上書き更新するには、前回と同じ署名鍵が必要です。

```bash
export ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
export BUILD_TOOLS="$ANDROID_HOME/build-tools/35.0.0"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
export ENGINES="$PWD/build/engines-src"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
./fetch-engines.sh
./engines.sh
export KEYSTORE="$PWD/build/nagi.jks"
read -rs -p "Keystore password " STOREPASS
export STOREPASS
test -f "$KEYSTORE" || keytool -genkeypair -alias nagi -keystore "$KEYSTORE" -storepass:env STOREPASS -keypass:env STOREPASS -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=Nagi Android"
FOURB=1 ./build.sh
LITE=1 ./build.sh
EDITIONS="Nagi-4B Nagi-Lite" tests/verify-apk.sh
```

生成先は `build/Nagi-4B.apk` と `build/Nagi-Lite.apk` です。4B 版だけ必要なら `ABIS="arm64-v8a x86_64" ./engines.sh` でビルドし、Lite 版を省いて `EDITIONS=Nagi-4B` で検証できます。新しい鍵を作るのは初回だけです。アップデートには既存の鍵を使ってください。

#### GitHub Pages 向けの未署名 APK

署名を別の環境で行う場合は、上の手順で `./engines.sh` まで実行します。GitHub のファイルサイズ制限に収めるため、配布版では 7-Zip の Deflate 圧縮を使っています。各 APK に対応する全アーキテクチャが入ります。

```bash
export APK_7Z=7z UNSIGNED=1
FOURB=1 ./build.sh
LITE=1 ./build.sh
tests/verify-apk.sh
unset APK_7Z UNSIGNED
```

生成先は `build/Nagi-4B-unsigned.apk` と `build/Nagi-Lite-unsigned.apk` です。配布時はファイル名にバージョンを付けます。

未署名の APK を受け取った場合は、再ビルドは不要です。Android SDK Build Tools の `apksigner` と `zipalign` を使います。ダウンロード先で `KEYSTORE` に使う鍵ストアのパスを指定し、パスワードはツールの入力画面で渡してください。旧版を更新する場合は、対象アプリと同じ署名鍵を使ってください。

```bash
for edition in 4B Lite; do
  file="Nagi-$edition-2.2.0"
  if [ ! -f "$file-unsigned.apk" ]; then file="build/Nagi-$edition"; fi
  zipalign -c -P 16 4 "$file-unsigned.apk" || exit 1
  apksigner sign --ks "$KEYSTORE" --out "$file.apk" "$file-unsigned.apk" || exit 1
  apksigner verify --verbose --print-certs "$file.apk" || exit 1
done
```

署名するとファイルの SHA-256 が変わります。公開するときは、署名後のファイルからチェックサムを作ってください。

未署名のファイルには `-unsigned.apk` を付けます。未署名のままでは Android に入れられません。

### 検証

配布前に `python3 tests/release.py`（Python 3.11 以降）で、Android のパッケージ名、Windows の製品情報、macOS の識別子、Rust とデスクトップのバージョン表記を照合できます。

```bash
cargo test --locked
cargo test --locked --manifest-path desktop/Cargo.toml
mkdir -p build
javac --release 8 -cp "$ANDROID_JAR" -d build/check-java java/jp/nagi/chat/HardwareInfo.java tests/HardwareInfoCheck.java
java -cp "build/check-java:$ANDROID_JAR" jp.nagi.chat.HardwareInfoCheck
for engine in llama sd; do
  c++ -std=c++17 -Inative -I"$ENGINES/$engine/ggml/include" tests/compute.cpp -o build/test-compute
  build/test-compute
done
cargo build --example bridge --locked
npm install --no-save --package-lock=false playwright
CHROMIUM=/usr/bin/chromium node tests/ui.cjs
FOURB=1 CHROMIUM=/usr/bin/chromium node tests/ui.cjs
CHROMIUM=/usr/bin/chromium node tests/studio.cjs
CHROMIUM=/usr/bin/chromium node tests/transfers.cjs
CHROMIUM=/usr/bin/chromium node tests/images.cjs
cargo build --locked --manifest-path desktop/Cargo.toml --target-dir target
CHROMIUM=/usr/bin/chromium node tests/desktop.cjs
CHROMIUM=/usr/bin/chromium node tests/reader.cjs
./tests/verify-apk.sh
ABIS=host ./engines.sh
# Linux のループバック限定。実モデル・他端末不要。
bash tests/wifi.sh llama
bash tests/wifi.sh sd build/host/sd build/host/llama
build/host/sd/nagi_sd
export QWEN=/path/to/chat-model.gguf
cmake --build build/host/llama --target nagi_chat_check
build/host/llama/nagi_chat_check "$QWEN"
build/host/llama/nagi_llama "$QWEN" '「ありがとう」を英語で何と言いますか？'
```

UI テストは本物の Rust 保存処理につながり、モデルの返答、ファイル選択、触覚フィードバックはテスト用の処理に置き換えます。縦横 12 種類の画面、長押しとスクロールの区別、再読み込み後のお気に入り、検索、会話の復元を確認します。`verify-apk.sh` は両版をビルドしてから実行してください。ホスト用のコマンドは、実際の GGUF を使う別の確認手段です。Android 実機の速度や、画像生成が最後まで終わることは保証しません。

`nagi_chat_check` は、GPU に載せる層数の計算を検査します。GGUF を指定すると、履歴の整理、返答上限ごとの作業領域、メモリ不足を想定した入力処理と返答の生成も確認します。ホスト用の推論コマンドでは `NAGI_AVAILABLE_MIB=0` で、空きメモリが少ない場合の処理を再現できます。この値は空き容量の見積もりに使うもので、実際のメモリ使用量の上限ではありません。

Android の arm64 版をビルドしたあと、次のコマンドで検証用の実行ファイルを作れます。arm64 端末上で実行すると、`nagi_dotprod_check` が量子化形式ごとに内積計算を検証し、`nagi_matmul_check` が行列積と各要素の内積を比較します。検証用ファイルは APK には入りません。

```sh
cmake --build build/arm64-v8a/llama --target nagi_dotprod_check nagi_matmul_check
cmake --build build/arm64-v8a/sd --target nagi_dotprod_check nagi_matmul_check
```

Windows・Linux の x86_64 版でも、各エンジンのビルド先で `nagi_matmul_check` を作れます。例として Linux 版のチャットでは `cmake --build build/desktop/linux-x86_64/llama --target nagi_matmul_check` を実行し、同じディレクトリの `nagi_matmul_check` を起動します。K・IQ 形式については、通常の行列積と、MoE で使うエキスパートごとの行列積を検査します。

学習済みの会話モデルがなくても、履歴の切り詰め、返答上限、低メモリ時のデコードを確認できます。上の `ABIS=host ./engines.sh` のあと、仮想環境で次を実行してください。できる約 33 MiB の GGUF は、固定した llama.cpp の語彙とランダムな重みを使うテスト専用ファイルです。返答の品質や、実モデルの速度は評価できません。

```bash
python3 -m pip install "$ENGINES/llama/gguf-py"
mkdir -p build/fixtures
python3 tests/chat_fixture.py build/fixtures/test.gguf
cmake --build build/host/llama --target nagi_chat_check
build/host/llama/nagi_chat_check build/fixtures/test.gguf
```

LoRA を含むエンジンの動きを見る場合は、Python 3 と NumPy でテスト専用の合成データを作れます。SD の検証用ファイルは、論理サイズ約 2.13 GB のスパースファイルです。画像の品質を評価するための学習済みモデルではありません。これらの重みは Git や APK に含めません。

```bash
python3 tests/adapters.py build/fixtures
python3 tests/sd_fixture.py build/fixtures/shape.model
javac -d build/check-java java/jp/nagi/chat/{ModelFile,QwenDownload,Transfer,GgufHeader,ImageHeader}.java tests/{ModelFileCheck,DownloadCheck,ImageHeaderCheck}.java
java -cp build/check-java jp.nagi.chat.ImageHeaderCheck
java -cp build/check-java jp.nagi.chat.DownloadCheck
java -cp build/check-java jp.nagi.chat.ModelFileCheck build/fixtures "$QWEN"
NAGI_TEST_LORA=build/fixtures/qwen-test.gguf build/host/llama/nagi_llama "$QWEN" '「ありがとう」を英語で一言だけ答えて'
build/host/sd/nagi_sd build/fixtures/shape.model 333 257 build/fixtures/off.rgb
build/host/sd/nagi_sd build/fixtures/shape.model 333 257 build/fixtures/on.rgb build/fixtures/sd-test.safetensors 0.8
for schedule in karras exponential; do
  NAGI_STEPS=1 NAGI_SCHEDULE="$schedule" build/host/sd/nagi_sd build/fixtures/shape.model 333 257 "build/fixtures/$schedule.rgb"
done
cmp build/fixtures/karras.rgb build/fixtures/exponential.rgb
sha256sum build/fixtures/*.rgb
```

#### 実モデルを使った確認

手元の重みを指定すると、普段は飛ばす外部モデルの検査を実行できます。Anima の 3 ファイルは同じディレクトリに置きます。別の Anima 本体で試す場合は、`NAGI_ANIMA_MODEL` に拡張子を含むファイル名を指定します。Linux 用の推論コマンドと、Android の操作テストは別の検証です。Android は [実機と同じシステムのファイル選択を使う手順](tests/android/README.md) を見てください。

```bash
export NAGI_SD15=/path/to/v1-5-pruned-emaonly.safetensors
export NAGI_ANIMA_DIR=/path/to/anima
export NAGI_ANIMA_MODEL=anima-aesthetic-v1.1.safetensors
cargo test --locked --test formats external_checkpoints -- --ignored
build/host/sd/nagi_sd "$NAGI_SD15" 256 256 build/sd15.rgb
build/host/sd/nagi_sd "$NAGI_ANIMA_DIR/$NAGI_ANIMA_MODEL" 256 256 build/anima.rgb \
  --anima "$NAGI_ANIMA_DIR/qwen_3_06b_base.safetensors" "$NAGI_ANIMA_DIR/qwen_image_vae.safetensors"
```

Android の生成画像を開くと、シードと設定が分かります。ホスト用テストでもその値を指定できます。下は SD 1.5 の確認結果を再現する例です。`NAGI_AUTO=1` は、サンプラー・スケジューラー・CLIP スキップを自動にします。量子化や端末、計算方法によって、見た目や画素値が変わる場合があります。

```bash
NAGI_AUTO=1 NAGI_PROMPT=cat NAGI_NEGATIVE='' NAGI_STEPS=4 NAGI_CFG=1 NAGI_SEED=717533817 \
  build/host/sd/nagi_sd "$NAGI_SD15" 256 256 build/replay.rgb

NAGI_AUTO=1 NAGI_PROMPT='a single bright red apple on a plain white background' \
  NAGI_NEGATIVE='' NAGI_STEPS=8 NAGI_CFG=4 NAGI_SEED=123 \
  build/host/sd/nagi_sd "$NAGI_ANIMA_DIR/$NAGI_ANIMA_MODEL" 256 256 build/apple.rgb \
  --anima "$NAGI_ANIMA_DIR/qwen_3_06b_base.safetensors" "$NAGI_ANIMA_DIR/qwen_image_vae.safetensors"
```

### 通常版から引き継いだ過去の検証記録

以下は過去のバージョンでの記録です。2.2.0 の検証結果とは異なります。

- Rust の通常テスト 25 件、Clippy、Java のヘッダー検査・ダウンロード再開、Chromium の登録・改名・再読み込みと画面サイズのテストに合格。モデルの構成違い、欠落、破損、分割モデルの削除と復旧を含みます。
- Linux x86_64 で SD 1.5 の実モデルから 256 × 256 px の画像を生成しました。Android 9 x86_64 エミュレーターでは旧版から更新後、同モデルの FP16 版を標準のファイル選択画面から登録し、アプリで生成・表示・PNG 保存まで確認しました。
- Android での確認条件は `cat`、256 × 256 px、4ステップ、CFG 1、シード 717533817、自動サンプラーです。PNG は 133,689 バイトです。描写は抽象的で猫の形は不明瞭です。生成経路を調べるための最小設定で、画質の推奨設定ではありません。
- 同じ FP16 の重み・シード・設定で Linux の CPU でも生成し、Android の PNG と比較しました。画素値の正規化 RMSE は 0.00128 でした。Linux で `a close up photo of a cute orange tabby cat`、384 × 384 px、16ステップ、CFG 7、シード 123 にすると猫の顔を確認できました。小さな画像で形が崩れる場合は、サイズとステップ数を上げてください。
- 同じエミュレーターで使用中の画像モデルとチャットモデルの表示名を変更し、アプリを強制終了して再起動しました。改名後の選択画面、直前の画像と履歴、お気に入りの会話とモデル名の紐づけを確認しました。
- Anima も 3 個の元ファイル名を確認してから表示名を変更し、同じ署名の APK で更新しました。起動画面と既存の会話に新しい表示名が反映され、生成済み画像が残ることを確認しました。その後、モデル管理で削除すると、3 個分の空き容量が戻り（2.39 GB → 8.02 GB）、履歴の画像は引き続き開けました。
- Android の登録画面で、SD 1.5 に対する実際の Anima 本体、エンコーダ欄への VAE、会話用 GGUF のヘッダー、SDXL の識別子、途中で切れたファイル、未知のテンソルを検査しました。方式と役割の誤り、未対応、破損を日本語で表示し、未知の形式は手動指定後も再検査されました。Anima 本体だけの場合と、エンコーダを追加して VAE が足りない場合の表示も確認しました。
- Android 9 x86_64 エミュレーターの登録画面から Anima Base v1.0 と指定の画像用 Qwen3・VAE の 3 個を選択しました。登録後の再起動を経て、`a single bright red apple on a plain white background`、256 × 256 px、4ステップ、CFG 1、シード 123、サンプラーとスケジューラーは自動で、白い背景に赤いリンゴが描かれた画像を生成しました。アプリの「PNGで保存」から書き出したファイルは 86,330 バイトです。Linux x86_64 でも同じ 3 個を読み込み、8ステップ、CFG 4 で生成を確認しました。
- Android で PNG 保存まで確認したのは 4B 版です。追加で Lite 版でも SD 1.5 の自動判定・登録・標準画質での推論開始を確認し、途中で検証を終了しました。Lite 版の 384 × 384 px、16 ステップでの生成完了は未確認です。
- Aesthetic v1.1 は配信先で HTTP 403 となり本体を取得できず、実ファイルの判定・登録・生成は未検証です。物理端末と ARM64 での動作も未検証です。
- Linux x86_64（4 CPU、RAM 15 GiB + Swap 8 GiB、`stable-diffusion.cpp` `master-1254-25168e5`＋`native/image_options.h`）で、これまで「試験中」だった 9 方式すべての実モデルに対して Rust 側の `register` / `check` / `bind` 検証と 256 × 256 px 生成（プロンプト `a single bright red apple on a plain white background`、シード 123、`auto` サンプラー／スケジューラー）を実施し、全 9 方式で白い背景に赤いリンゴの描画（低ステップの Chroma・Qwen-Image はシルエット）を確認しました。Android 上での登録・生成完了は未確認です。
  - SD 2.x（`sd_turbo.safetensors`、5.21 GB）：2 ステップ・CFG 1.0 → 24.53 秒
  - SDXL（`sd_xl_turbo_1.0_fp16.safetensors`、6.94 GB）：2 ステップ・CFG 1.0 → 原本（ヘッダー `mod8=1`）は mmap コピーフォールバックによりロード途中でハング／切断したため、ヘッダー末尾に空白 7 バイトを追加して 16 バイト境界に揃えた版で 36.12 秒
  - SD 3（`sd3.5_medium_incl_clips_t5xxlfp8scaled.safetensors`、11.64 GB）：4 ステップ・CFG 4.5 → 195.24 秒
  - SD 3.5（`sd3.5_medium.safetensors`＋`clip_l`＋`clip_g`＋`t5xxl_fp8`、11.64 GB）：4 ステップ・CFG 4.5 → 176.56 秒
  - FLUX.1（`flux1-schnell-fp8-e4m3fn.safetensors`＋`clip_l`＋`t5xxl_fp8`＋`ae`、17.37 GB）：2 ステップ・CFG 1.0 → 408.03 秒
  - FLUX.2 Klein（`flux-2-klein-4b-fp8.safetensors`＋`qwen_3_4b`＋`flux2-vae`、12.45 GB）：4 ステップ・CFG 1.0 → 361.13 秒
  - Z-Image（`z_image_turbo_bf16.safetensors`＋`qwen_3_4b`＋`ae`、20.69 GB）：4 ステップ・CFG 1.0 → 199.97 秒
  - Chroma（`Chroma1-HD-fp8mixed.safetensors`＋`t5xxl_fp8`＋`ae`、14.42 GB）：1 ステップ・CFG 1.0 → 305.98 秒（4 ステップ・CFG 4.0 は CPU で 10 分超のため 1 ステップ・CFG 1.0 で確認）
  - Qwen-Image（`qwen_image_fp8_e4m3fn.safetensors`＋`qwen_2.5_vl_7b_fp8_scaled`＋`qwen_image_vae`、30.07 GB）：1 ステップ・CFG 1.0 → 228.82 秒
  - 共有部品 `t5xxl_fp8_e4m3fn`・`qwen_3_4b`・`qwen_2.5_vl_7b_fp8_scaled` は `src/image_formats.rs` 記載の SHA-256 と一致確認済み。`z_image_turbo_int8_convrot.safetensors` と `flux-2-klein-4b.safetensors`（BF16）はヘッダー判定のみ確認。

## 権利表示

Copyright (c) 2026 Naya-Kami. All rights reserved.

このリポジトリの独自コードの使用、複製、改変、再配布などには、権利者の事前の書面による許可が必要です。詳細は [LICENSE](LICENSE) を見てください。第三者のライブラリやモデルには、それぞれのライセンスが適用されます。[第三者のライセンス表示](assets/licenses.txt) も見てください。
