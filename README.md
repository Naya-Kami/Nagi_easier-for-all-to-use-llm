# Nagi-easier-for-all-to-use

**Nagi 2.2.0（ビルド27）**　Android / Windows / Linux / macOS

ホームからモデルの選択、会話の再開、端末情報の確認ができます。ライト・ダークの切り替え、文字サイズの調整、プロンプトの保存、会話内検索を追加しました。[使い方](#表示と入力)を参照してください。

チャットと画像生成の計算を Wi-Fi・Tailscale 経由で最大4台の提供側と分担できます。分散は初期状態でオフです。使う端末をすべて 2.2.0 に更新し、[接続方法](#nagiの設定)を確認してください。

[ダウンロードとチェックサム](https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/) ・ [ソースコード](https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/tree/v2.2.0)

**Android の配布について**　4B版・Lite版は従来の署名鍵で署名済みAPKを配布しています。ソースから自前ビルドする場合の署名手順は[こちら](#github-pages向けの未署名apk)を参照してください。

## 更新時の注意

2.0.0（ビルド20）と同じアプリIDと保存先を使用します。「生成設定」の下部で現在のビルド番号を確認できます。デスクトップ版は「モデル管理」→「Nagiを終了」で常駐を終了し、新しいフォルダに展開します。Windows は `Nagi.exe`、Linux は `./nagi`、macOS は `Nagi.app` から起動してください。

試験版の履歴やモデルは自動移行しません。デスクトップで試験版のデータを使う場合は両方を終了し、試験版の保存フォルダをバックアップして、コピーしたフォルダを `--data-dir` で指定してください。既存の通常版のデータに上書きしないでください。Android は試験版と別のアプリです。必要な画像やモデルを確認するまで旧アプリを削除しないでください。

「生成設定」では、端末で検出したCPU・GPUを機種名の一覧から選べます。迷ったときは「自動で選ぶ」のまま使えます。端末の性能を引き出したいときは「性能を優先」をオンにしてください。

Android 9以降（API 28）およびデスクトップ向けのチャット・画像生成アプリです。4B版とデスクトップ版ではモデルをダウンロードできます。Wi-Fi・Tailscaleによる端末間の分散は初期状態でオフです。オフのままなら、モデル取得後の生成はオフラインで行えます。

## 動作環境と保存先

- Windows 10 / 11 と Linux の x86_64 版は AVX2 対応 CPU が必要です。Linux は配布ページ記載の glibc と libstdc++ を確認してください。macOS は Apple Silicon または Intel Mac 向けです。
- デスクトップ版の保存先: Windows `%LOCALAPPDATA%\Nagi` / Linux `~/.local/share/nagi` / macOS `~/Library/Application Support/Nagi`（実行ファイルと同じフォルダに書き込み可能な `data` フォルダを置くとポータブル保存になります。`/Applications` 内の `Nagi.app` では通常こちらを使います）。

## Android 版のインストールと使い方

- **Nagi 4B**（`jp.nagi.chat`）は arm64-v8a と x86_64 に対応します。最初の候補は Qwen3.5 4B です。「ダウンロードして使う」で [Unsloth の Q4_K_M](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) を取得できます。空きを約 3 GB 以上確保してください。中断時は再開でき、モデル管理で一時データも削除できます。自分の GGUF を選べば通信は不要です。
- **Nagi Lite**（`jp.nagi.chat.lite`）にも端末間の分散のためネットワーク権限があります。手元のファイルを登録して使います。32 ビットの armeabi-v7a と x86 ではチャットのみ利用できます。4B版と履歴・設定を共有しません。
- 配布APKにモデルの重みは含まれません。いずれも16 KBページに対応しています。
- 更新には同じパッケージ名・同じ署名で、インストール済み以上のバージョンコードが必要です。別の鍵で署名した APK は上書きできません。アンインストールすると履歴やアプリ内データが消えるので注意してください。

## メニューとお気に入り

- 起動時にモデルを選ぶと、新しい会話が始まります。最初の送信で履歴が作られます。「＋ 登録」でモデルを追加し、「管理」（PCでは「モデル管理」）で登録済みのモデルやLoRAを管理できます。モデルを4件以上登録すると、ホームと切り替え画面の両方で名前・ファイル名・形式を検索できます。
- 「前回の会話を続ける」または「お気に入り」のタイトルから、過去の会話を直接開けます。最後に使ったモデルが登録されていれば、そのモデルも復元します。前回の会話がお気に入り欄にあるときは一度だけ表示します。
- 左上のメニューか右スワイプで履歴を開き、会話名を約0.5秒長押しすると、お気に入りの追加・解除を切り替えられます。履歴の「…」や会話画面右上の星でも操作できます。星を外しても会話は残ります。
- 起動画面には最後に送信した日時が新しいお気に入りを最大3件表示します。「すべて見る」か履歴の「お気に入り」で全件を検索できます。履歴は20件ずつ読み込み、星を付けても日付順を保ちます。「…」から名前の変更や削除もできます。
- チャット右上の作成ボタンや Android の戻る操作でメニューに戻れます。アプリの実行中、直前の会話に戻ると入力途中の文章とスクロール位置を引き継ぎます。新規会話の下書きはモデルごとにメモリ内だけで保持し、アプリの終了時に破棄します。

### 表示と入力

- ホーム右上の画面アイコンか「生成設定」→「表示と入力」から、テーマ（端末に合わせる・ライト・ダーク）と会話の文字サイズ（4段階）を選びます。変更を確認して「設定を保存」で確定します。
- 入力欄の本のアイコンでプロンプト集を開きます。例文や保存済みの文章を選ぶと、送信前に編集できます。下書きがあるときは追記・置き換え・キャンセルを選べます。
- 「入力中の文章を保存」または「プロンプトを作成」から、よく使う文章を60件まで保存できます。保存済みの文章は端末内の `prompts.json` に保管されます。会話を削除しても、別途保存したプロンプトは消えません。「保存済み」の鉛筆ボタンから編集・削除できます。
- チャットの入力上限は8,192文字かつUTF-8で16,000バイト、画像生成は12,000文字です。入力が長くなると文字数と、必要に応じてバイト数を表示します。実際に処理できる量はモデルのトークン数にも左右されます。
- 会話右上の虫眼鏡から、質問と回答の本文を検索します。上下の矢印で一致箇所を移動できます。生成中も過去の発言を読み続けられ、画面下の下向き矢印で最新の発言へ戻れます。
- 回答は見出し、太字、リスト、引用、表、コードを表示できます。「回答をコピー」で元の文章全体を、「コードをコピー」でコード部分をコピーします。HTMLや外部画像の指定は文字として扱います。
- 生成画像を開くと、その画像のプロンプトと生成設定を確認できます。画像をもう一度押すと拡大画面を開き、同じ会話内の画像を左右の矢印で切り替えられます。

### デスクトップ版の操作

- ウィンドウ幅が 960 px 以上のときは、左に履歴、右にモデル選択や会話を表示します。履歴は左上のボタンで開閉できます。幅を狭めたときはメニューから開きます。
- `Ctrl+K`（Mac は `⌘K`）で履歴を検索できます。サイドバーでは上下の矢印キーで会話を選び、`Enter` で開けます。「…」からお気に入りの変更、改名、削除ができます。
- 初期設定では `Enter` で改行し、`Ctrl+Enter`（Mac は `⌘Enter`）で送信します。「表示と入力」で `Enter` による送信に切り替えた場合は、`Shift+Enter` で改行できます。日本語の変換中は送信されません。
- `Ctrl+F`（Mac は `⌘F`）で開いている会話を検索し、`Enter` で次、`Shift+Enter` で前の一致箇所へ移動します。`Esc` で検索を閉じます。

### バックグラウンド実行（全媒体対応）

- **Android（4B 版 / Lite 版）**: 生成とダウンロード・ファイルコピーはフォアグラウンドサービスと `PARTIAL_WAKE_LOCK` で実行するため、別アプリへの切り替えや画面消灯中も処理を継続します。通知欄から進捗確認・停止ができ、アプリ画面が再作成・終了されても結果を保存して再開時に復元します。
- **Windows / Linux / macOS**: ウィンドウを閉じても本体がバックグラウンドに常駐し、生成やダウンロードを継続します（処理中はディスプレイ消灯を妨げない範囲でスリープを抑止します）。もう一度起動すると実行中の画面に再接続でき、完全に終了するには「モデル管理」→「Nagiを終了」または `--quit` を使います（`--exit-on-close` で従来の自動終了に切り替えられます）。

## モデルと生成
- 追加できる会話モデルは llama.cpp v1.2.0 対応の単体 GGUF v2/v3 です。Instruct/Chat 用の軽い量子化モデルから試してください。モデルによって会話テンプレートの対応状況が異なります。Qwen3.5、Gemma 4、Llama、Mistral 等のテキスト生成を対象とし、機種のメモリや量子化形式によっては読み込めません。分割GGUFは事前に結合してください。画像認識用プロジェクター、HFのモデルディレクトリ、ONNX、MLXには対応していません。
- 画像生成は SD 1.5・SD 2.x・SDXL・SD 3 / 3.5・FLUX.1・FLUX.2 Klein・Z-Image・Chroma・Anima・Qwen-Image の登録欄を用意しています。下の「画像モデルの登録」で方式ごとの必要ファイルを確認してください。

- OSのファイル選択画面で選んだモデルはアプリ内にコピーします。信頼できる配布元のファイルだけを使い、利用許諾を確認してください。登録時にヘッダーを検査し、実際の推論互換性は初回生成時に判明します。
- 上部のモデル名から切り替え、下部の入力欄に指示を入れて ↑ で送信します。入力例はタップ後に編集できます。送信中の ■ で停止します。左下の設定で返答の上限と画像サイズを指定できます。
- チャットでは直近の同一モデルの発言のみを扱います。最大16往復分（今回の入力を含む）です。作業領域は空きメモリに応じて最大2,048〜8,192トークンまで自動調整されます。画像は毎回の指示のみを使います。
- 「生成設定」の「じっくり考える（思考モード）」は Qwen3 / Gemma 4 系で使えます。回答前に短い思考を行い、思考文は会話内の「思考過程」に折りたたんで表示します。返答上限とは別に思考用のトークンを確保するため、応答が少し長くなります。
- 履歴は端末内のアプリ専用領域に保存し、自動バックアップは無効です。追加モデルの削除では元ファイルや過去の会話は消えません。履歴を削除すると関連画像も削除します。アンインストールでアプリ内のデータは失われます。残す画像は「画像を保存」からPNGで書き出してください。クリップボードや外部保存先は端末の設定に従います。
- モデルは誤った内容を出力することがあります。重要な情報は必ず確認してください。

## Wi-Fi・Tailscaleで計算とメモリを分ける

Android（4B版・Lite版）、Windows、Linux、macOSで、生成側と計算を提供する側を選べます。異なるOS、CPU、GPUを組み合わせられます。32ビットAndroidはCPUを使い、生成できるのはチャットのみです。**全端末のNagi本体と推論エンジンをこの変更を含む同じ版に更新してください。** モデルの登録は生成側だけで済みます。同じネットワークに入っただけでは共有は始まりません。

### 接続方法を選ぶ

- **Tailscale** を使う場合は、各端末に[公式アプリ](https://tailscale.com/download)を入れ、同じTailscaleネットワーク（tailnet）に接続します。異なるWi-Fiやモバイル回線でも使えます。各端末のTailscaleアプリでIPを確認します。NagiをVPNの対象に含め、提供側で着信接続を許可してください。NagiへのTailscaleのパスワードや認証キーの入力は不要です。
- Tailscaleの[アクセス制御](https://tailscale.com/kb/1018/acls)で、Nagi用には**信頼できる生成側から提供側へのTCP 45762番**だけを許可することをおすすめします。広い許可ルールが残っていると、個別の許可を追加してもほかの端末を制限できません。OSのファイアウォールでも受信元を絞ってください。ルーターのポート転送やインターネットへの公開は不要です。
- **Wi-Fi（LAN）** を使う場合は、信頼できる同じLANにつなぎます。有線LANでも使えます。対象はプライベートIPv4（10.x、172.16～31.x、192.168.x）です。ホテルや店舗など不特定多数が使うLANでの直接共有は避けてください。

### Nagiの設定

1. 起動画面の分散状態ボタンか「生成設定」→「Wi-Fi・Tailscale」を開きます。
2. **リソース提供側**を選び、ネットワークと自分のIPを選択します。Tailscaleでは公式アプリのIPと一致するか確認してください。「詳細設定」で接続元をホストのIPに限定できます。IPv4同士またはIPv6同士で指定します。
3. 提供する機器と重み用メモリ上限（初期値はRAMとGPUの合計1,024 MiB）を選び、「提供を開始」を押します。計算用の一時メモリは別に必要です。表示されたIPと6桁のPINをホストに安全に伝えます。
4. **ホスト側**でLAN検索結果から提供側を選ぶかIPを入力し、6桁のPINを入れて「接続する」を押します。IPとPINは `192.168.1.10/123456` の形式でも貼り付けられます。TailscaleではIPの先頭に `ts:` を付けてください。提供側は最大4台で、1台が同時に受け付ける生成は1件です。
5. 生成側で「生成に使う機器」を保存し、モデルを選んで送信します。「自動で選ぶ」かGPUの機種名を選ぶと生成側でも対応GPUを使えます。CPUを選んでも提供側のGPU設定は変わりません。進捗の「分散 2台 128 MiB」は提供側2台に合計128 MiBの重みを預けた例です。生成側のGPUの使用量は「自端末GPU」に別表示します。提供側には認証済みの接続元IP、CPUの最大スレッド数、計算回数、GPUの併用回数、保持中の重みの容量を表示します。
6. 終了時は提供側で「提供を停止」、生成側で「すべて切断」を押します。接続先の変更は次の生成から有効です。デスクトップはウィンドウを閉じても常駐するため、完全終了には「モデル管理」→「Nagiを終了」を使います。

### セキュリティと接続時の注意

- **信頼できる端末だけを追加してください。** モデルの重みと入力内容を反映した中間データは提供側で復号されます。相手がデータを保存したり、誤った計算結果を返したりする可能性があります。生成側からは提供側のCPU・GPU・メモリを消費できます。Tailscaleを使う場合もこの点は同じです。モデルの利用条件も確認してください。
- PINは接続画面に表示されます。クリップボードの履歴や同期先に残る可能性があります。第三者に知られた場合は「提供を停止」し、再開後に新しいPINで接続してください。PINを更新するだけでは既存の接続は切れません。
- Tailscaleでは数値IP（IPv4 `100.64.0.0/10` またはIPv6 `fd7a:115c:a1e0::/48` の端末用アドレス）を指定します。NagiはOS上の仮想アダプターと通信経路を確認します。アダプター名やIPだけでは端末の身元を証明できません。MagicDNS名や、OSに仮想アダプターがない構成には対応していません。AndroidやmacOSなどで汎用のトンネル名の場合、同じトンネルにTailscaleのIPv6アドレスも必要です。携帯回線の100.xアドレスだけでは共有できません。
- 携帯回線などと同じIPが割り当てられた場合は、そのIPを候補から外します。別のTailscaleのIPがあればそちらを選べます。Tailscaleの経路を確認できなくなると、その接続を打ち切ります。同じコードでLANには切り替えません。残りの端末と生成側で計算を続けます。待ち受けIPが消えた場合は、再接続後に共有状態を確認し、停止していれば新しいコードで設定し直してください。中継経由では遅くなることがあり、モバイル回線では重みの転送が大きな通信量になることがあります。
- 接続できない場合は、両端末のNagiの版、IP、接続元の制限、最新のコード、OSのローカルネットワーク許可、TCP 45762番の受信許可を確認します。TailscaleではVPNの接続とアクセス制御、LANではルーターの端末間通信制限を確認してください。

### 自動分配の仕組み

- 最初の対象演算で、各端末のCPUと対応GPUで小さな行列積を計算し、処理速度を見積もります。各接続の往復時間・転送速度、空きRAM、空きGPUメモリ、提供側の上限も考慮し、1つの行列の出力行を生成側と提供側に分けます。各端末の複数のCPUコアが小さな範囲を順に取り、対応GPUがあれば別の範囲を並行して処理します。
- GPUは各端末で最大1台です。64ビットのAndroid・Windows・LinuxではVulkan、macOSではMetalを使います。GPUが使えない場合や、対応しない形式、小さな分担、空き容量が少ない場合はCPUを使います。内蔵GPUの共有メモリはRAMと重複して数えません。提供側でGPUの計算に失敗した場合は、その範囲の重みを送り直して同じ端末のCPUで一度再試行します。RAMが足りなければ別の端末に移します。
- 実際のCPU・GPUの計算時間と通信時間を次の行列の分配に反映します。割り当て済みの重みは再利用します。繰り返し使う行列で大きな偏りが続いた場合は分配を見直し、担当が変わった範囲だけ重みを転送します。大きな入力は列ごとに分けて一時メモリを抑えます。接続切れや容量不足で計算できなかった範囲は、別の提供側か生成側のCPUで再計算します。提供側の重みは接続終了時に解放します。
- 分担できるのは読み取り専用でマッピングした重みを使う、対応形式・サイズの行列積（対応する3次元のバッチ処理を含む）です。特別な倍率や精度が指定された演算、KVキャッシュ、出力の組み立ては生成側のエンジンが処理します。画像生成では分散時の自動量子化をメモリ不足後の再試行まで保留します。モデルや通信環境によっては分担されず、または単体より遅くなる場合があります。
- 生成側は転送済みのページを解放できるようOSに通知します。分散用の一時ファイルをSSDに作りません。モデルファイルの読み込みや再読み込み、OSによるスワップは起こり得ます。すべての端末で空きメモリが不足した場合やOSがプロセスを終了させた場合は、生成が完了しないことがあります。

## 生成に使う機器の選び方

「生成設定」→「生成に使う機器」で、使いたい行をタップして「設定を保存」を押してください。機器は1つだけ選べます。チャットと画像生成で共通の設定で、次の生成から反映されます。

- **自動で選ぶ（おすすめ）** は、使える専用GPU、内蔵GPU、CPUの順で選びます。優先する機種が一覧の下に表示されます。
- **GPUの機種名** を選ぶと、そのGPUを優先します。検出できた候補だけが表示され、同じ機種が複数あるPCでは番号で区別できます。選んだGPUが見つからないときはCPUで処理します。
- **CPUの機種名** を選ぶと、CPUだけで生成します。型番を取得できない場合の表示は「CPU」です。

読み込み中に、実際に選ばれた機器の種類を確認できます。

- Android・Windows・LinuxでGPUを使うには64ビット環境、Vulkan 1.2以上と、各エンジンが対応するGPU機能・ドライバーが必要です。32ビットAndroidのチャットはCPUで実行します。
- macOSではMetalが公開するシステム既定のGPUを使います。Apple Siliconは内蔵GPU扱いです。既定以外のGPUを直接指定することはできません。
- 自動選択で同種のGPUが複数ある場合は最初の1台を選びます。GPUを選んでも一部の計算はCPUで行います。ドライバーの問題などで生成に失敗する場合は、CPUを選んで試してください。

### 自動でメモリ使用量とSSDスワップ圧を抑える仕組み

「性能を優先」がオフでも、生成のたびに端末の空きメモリと、モデル本体・追加部品・LoRAの容量を確認します。AndroidではOSが必要とする予備のメモリを差し引きます。Linuxではアプリに設定されたメモリ上限（cgroup v2）も考慮します。LinuxとAndroidでプロセスの仮想メモリに上限がある場合は、その残りも確認します。設定の変更やモデルの再登録は不要です。

- **強制中断なしで完走を優先**: OSや他アプリのスワップ機能自体は変更せず、メモリ不足が見込まれても事前拒否・厳格なRAM上限・スワップ監視による自動中断は行いません（設定不要）。代わりに、推論エンジン側のメモリ処理を改善して書き込みと一時メモリ増大を抑えます。
- チャットでは、会話履歴を含む入力と返答に必要な分だけ作業領域を確保します。単一会話向けにスライディングウィンドウ層のキャッシュとシーケンス数（`n_seq_max = 1`）を最小化し、空きメモリが少ないときは入力を32～64トークンずつに分けて処理します。
- チャットで部分GPUオフロード時や空きメモリが少ないときは、`no_host` と `mmap` を組み合わせてCPU側の重みを読み取り専用のまま直接参照し、書き込み可能な匿名RAMコピーやSSDスワップへの書き出しを防ぎます。また、Linux・Windows・macOSのいずれでも空きRAMがモデル容量の2倍を下回るときは、読み込み時の全ファイル先読み（`MAP_POPULATE` / `POSIX_MADV_WILLNEED` / `PrefetchVirtualMemory`）をスキップします。
- チャットで空きメモリが少ないときは、対応モデルでKVキャッシュの8ビット圧縮（`Q8_0`）を先行適用し（未対応時は自動で `F16` に戻ります）、CPUで確保に失敗した場合は処理単位を下げたうえで `Q8_0` → `Q4_0` へ段階的に圧縮して再試行します。返答内容が変わることがありますが、モデルファイルや返答の長さの設定は変更しません。
- 画像生成では、`enable_mmap` と `run_once` で使い終えた部品を順に解放し、Linuxでは完了ステージのページキャッシュも即時解放（`SD_MMAP_FLAGS=dontneed`）します。拡散モデルだけでなくテキストエンコーダやVAEも含めて `flash_attn_mode=auto` と `conv_direct_mode=auto` を有効にし、注意行列や `im2col` の一時バッファを抑えます。
- 画像生成でメモリに余裕が少ないときは、重みの先読み・同時CFG処理を抑え、VAEタイル処理を有効にします。さらにLoRA併用時は `lora_apply_mode=forward` を選んでベースモデルの `mmap` ページを書き換えないようにし、コピーオンライトによる匿名RAM・SSDスワップ増大を防ぎます。指定した画像サイズやステップ数は変わりません。
- CPUで並列計算をするとき、他のスレッドを待つ時間が長引いた場合は、待機中のスレッドがCPUを譲ります。別のアプリもCPUを使っているときの処理の遅れを抑えます。
- PCとAndroidのarm64版では、行列計算にCPUのベクトル演算を使います。Windows・Linuxのx86_64版では、対応するCPUでAVX-512とVNNIを利用し、従来のAVX2対応CPUでも動作します。Androidのarm64版では、対応端末で量子化モデルの内積や行列計算に専用命令（Dot Product）を使います。計算の順序や機器により、同じ設定やシードでも結果が変わることがあります。
- 画像生成でメモリが不足した場合も、重みのディスク退避モードを選択しません。GPUのメモリ不足時はCPUで再試行し、CPUでもメモリ不足が報告された場合は、1スレッドと128 pxのVAEタイルで再試行します。生成途中の再試行では同じシードで先頭からやり直すため、進捗が戻ることがあります。
- チャットの作業領域確保に失敗した場合は物理バッチを最小1トークンまで縮めます。入力中にKVキャッシュの空きが足りない場合は、該当部分の入力数を半分にして再試行します。
- 大きな書き込み可能CPUバッファの一部と提供側の重みは、OSが許す範囲でメモリに固定します。固定できなくても処理を続けます。

**SSDアクセスの範囲**　推論用の退避ファイルは作りません。元のモデルの読み込み・再読み込み、履歴・生成画像の保存は引き続き行います。OSが管理するスワップやページファイル、他のプロセスの書き込みまでは制御できません。最小の計算に必要なメモリも確保できない場合や、OSがプロセスを終了した場合は完走できないことがあります。

### 性能を優先（初期設定はオフ）

「生成設定」の機器一覧の下で「性能を優先」をオンにし、「設定を保存」を押します。選んだ機器はそのまま使えます。

- チャットと画像生成で、CPUの通常の上限（Androidは4、PCは8スレッド）を外し、OSがアプリに割り当てられる範囲で並列処理します。
- 64ビット版ではメモリに余裕がある場合、長いチャット入力をまとめて処理します。通常は最大128トークン、オンの場合は最大1,024トークンずつ読み込みます。会話の長さや返答の上限は変わりません。
- v1.5.7では、返答上限が1,024トークンで空きメモリに十分な余裕があるときだけ、CPUでの計算を速めるために量子化モデルの重みを追加でコピーして並べ替えることがあります。256・512トークンではこのコピーを省きます。
- v1.5.7の64ビット版では、大きな画像の生成時にモデルや追加部品を差し引いても4 GiB以上の余裕があれば、最後の画像化で一度に扱う範囲を広げ、重複する計算を減らします。通常時より一時的なメモリ使用量が増え、同じシードでも色や細部が変わることがあります。
- Androidでは、生成開始時にメモリ不足や高温（Android 10以降で検出）なら通常設定を使います。機種やモデルによっては速くならず、発熱や消費電力が増えることがあります。

## 端末情報

「生成設定」→「端末情報」で、CPU（AndroidではCPUまたはSoC）、GPU、メモリの型番を確認できます。生成中は返答欄の「端末情報」からも開けます。確認のために生成を止めたり、編集中の設定を保存したりする必要はありません。

- GPUが複数ある場合は検出した機種を一覧表示し、判別できたものに「内蔵」「専用」などの表示を付けます。推論に使えるかどうかはエンジンとドライバーにも依存します。
- 使用量を表示するのは端末全体のメモリ（RAM）だけです。総容量から利用可能な容量を引いた目安をGiBと使用率で示し、画面を表示している間だけ約2秒ごとに更新します。macOSでは空きページと非アクティブなページから利用可能な容量を推定します。
- Androidなど、OSがメモリの型番を公開していない端末では「取得できません」と表示します。型番が不明でも容量と使用量は個別に取得します。端末情報の確認に追加の権限や外部通信は必要ありません。

## 画像モデルの登録

画像生成は 64 ビットの Android とデスクトップ版で実行します。重みは利用条件を確認した上で端末に用意してください。

| 方式 | 状態 | 登録欄と選ぶファイル（`.safetensors`） |
| --- | --- | --- |
| SD 1.5 | 対応済み | 単体モデル: UNet・CLIP・VAE を含む SD 1.4 / 1.5（例 `v1-5-pruned-emaonly.safetensors`） |
| SD 2.x | Linux 検証済（SD-Turbo） | 単体モデル: SD 2.0 / 2.1・SD-Turbo（例 `v2-1_512-ema-pruned.safetensors`、`sd_turbo.safetensors`） |
| SDXL | Linux 検証済（SDXL-Turbo） | 単体モデル: SDXL 1.0・Turbo・SSD-1B・Vega 等（例 `sd_xl_base_1.0.safetensors`）※ヘッダー非アラインの公式版は下記注記を参照 |
| SD 3 | Linux 検証済（3.5M 一体） | 単体モデル: CLIP 内蔵の SD 3 / 3.5（例 `sd3_medium_incl_clips_t5xxlfp8.safetensors`） |
| SD 3.5 | Linux 検証済（3.5M 分割） | 本体（例 `sd3.5_medium.safetensors`）＋ CLIP-L ＋ CLIP-G ＋ T5-XXL の4個 |
| FLUX.1 | Linux 検証済（schnell） | FLUX.1 dev / schnell 本体 ＋ CLIP-L ＋ T5-XXL ＋ FLUX VAE（`ae.safetensors`）の4個 |
| FLUX.2 Klein | Linux 検証済（4B FP8） | FLUX.2 Klein 4B / 9B 本体 ＋ 画像用 Qwen3（4B / 8B）＋ FLUX.2 VAE（`flux2-vae.safetensors`）の3個 |
| Z-Image | Linux 検証済（Turbo） | Z-Image / Turbo 本体 ＋ 画像用 Qwen3 4B ＋ FLUX VAE（`ae.safetensors`）の3個 |
| Chroma | Linux 検証済（HD FP8） | Chroma 本体 ＋ T5-XXL ＋ FLUX VAE（`ae.safetensors`）の3個 |
| Anima | Base v1.0 対応済み | Anima 本体（`anima-base-v1.0.safetensors` 等）＋ `qwen_3_06b_base.safetensors` ＋ `qwen_image_vae.safetensors` の3個 |
| Qwen-Image | Linux 検証済（FP8） | Qwen-Image 本体 ＋ Qwen2.5-VL 7B ＋ `qwen_image_vae.safetensors` の3個 |

1. 起動画面の「画像モデルを登録」か、「＋ 登録」→「画像生成」を開きます。
2. 「モデル本体」を押して端末のファイルを選びます。Safetensors のヘッダーを読み、テンソル名と形状から方式を判定します。自動判定できない場合は方式を選んで再確認できます。手動選択でも検証は省略されません。
3. 分割モデル（SD 3.5・FLUX.1・FLUX.2 Klein・Z-Image・Chroma・Anima・Qwen-Image）は各部品の `.safetensors` を選びます。画像用 Qwen3 / Qwen2.5-VL は画像モデル用の部品です。チャット用の GGUF とは別に用意してください。
   - **共有部品（VAE・テキストエンコーダ）のダウンロード**: 4B 版・デスクトップ版では、各部品欄から Hugging Face の公開・非ゲート版（固定コミット・SHA-256 検証・中断再開・ハードリンク再利用対応）を直接取得できます。Git や APK には重み本体を同梱せず、Nagi-Lite には表示しません。不要になった共有部品は「モデル管理」から削除できます。
   - **収録プリセット**: VAE（検閲機能なし）は `ae.safetensors` / `flux2-vae.safetensors` / `qwen_image_vae.safetensors`、テキストエンコーダは `clip_l` / `clip_g` / `t5xxl_fp8` / `qwen_3_06b_base` / `qwen_3_4b`（標準＋Heretic 無検閲版 `BennyDaBall/Qwen3-4b-Z-Image-Turbo-AbliteratedV1`）/ `qwen_3_8b`（8.19 GB FP8 無検閲版・FP8 標準版＋16.38 GB BF16 標準版）/ `qwen_2.5_vl_7b`（FP8 標準＋BF16 Heretic 無検閲版 `martossien/qwen_2.5_vl_7b_uncensored_comfy_ready`）です。
4. 表示名と合計容量を確認し「登録して使う」を押します。アプリ内のコピー用に、元ファイルとは別に合計サイズと 64 MB 以上の空きが必要です（ダウンロード済みの共有部品は同一ファイルシステム上でハードリンクし、追加容量を消費しません）。指定の Anima 3個は合計約 5.63 GB です。画像保存用の空きも確保してください。
5. 生成設定を開き、画質とサイズを選んで「設定を保存」します。入力欄に英語などで絵の内容を入力し、↑ を押します。まずは 256 × 256 px の「下書き」で動作を確認できます。端末のメモリや設定によって生成できない場合があります。

- ファイルの役割違い、足りない部品、ヘッダーの破損、重みの範囲・サイズ不整合は日本語で案内します。生成前にもアプリ内のファイルを再検査します。全要素の内容や配布元の真正性までは判定できません。
- 動画生成モデル（SVD・Wan・HunyuanVideo 等）、修復用（Inpaint）・編集専用（Pix2Pix / FLUX Fill / Control / SDXL Refiner 単体）、FLUX.2 dev（24B）、LoRA 単体での生成は未対応です。Anima では LoRA と CLIP スキップを使用せず、FLUX.2 Klein・Z-Image・Chroma・Qwen-Image では CLIP スキップを使用しません。
- SD 2.x〜Qwen-Image の 9 方式は Linux x86_64（`stable-diffusion.cpp` `master-1254-25168e5`＋`native/image_options.h`）で実モデルの登録・検証・256 × 256 px 生成を確認したため UI の「試験中」表示を解除し、カード上に `· Linux` を付けて Android 確認済みの SD 1.5 / Anima と区別しています。Android 上での登録・生成完了は未確認です。
- 公式配布の `sd_xl_turbo_1.0_fp16.safetensors`（ヘッダー末尾 `mod8=1`）と `sd_xl_base_1.0.safetensors`（`mod8=4`）は非アラインのため、そのままでは `enable_mmap=true` 時にコピーフォールバックが発生します。Android 版・デスクトップ版とも、モデル取り込み時にヘッダー末尾へ空白を追加して 16 バイト境界へ自動パディングするようになりました（元ファイルは変更しません）。
- 対応範囲と未検証のモデルは下の「検証結果」を参照してください。

## モデルの表示名を変える

起動画面の「モデル管理」→ 対象の「表示名を変更」→ 名前を入力 →「変更を保存」を選びます。チャットと画像のどちらも再登録は不要です。空欄や重複した名前は使えません。アプリ内の表示名だけが変わり、元ファイル名、内部 ID、保存先、現在の選択、履歴、お気に入りは維持されます。

## 画像の画質とサイズ

起動画面の「画像生成」横の「画質・サイズ」または画像入力欄の上の設定ボタンから開きます。設定は両版で共通の機能です。画像用モデルの重みは同梱していません。

| 項目 | 選べる設定 |
| --- | --- |
| 画質 | 方式やモデル名に応じた 3 段階（例：SD 1.5 は 8 / 16 / 28、FLUX.2 Klein は 4 / 6 / 8）。詳細設定では 1〜100 ステップをスライダー・数値入力・−/＋ボタン・プリセットで指定可能 |
| 画像サイズ | 正方形、縦長 3対4、横長 4対3、壁紙 9対16、ワイド 16対9。幅と高さはそれぞれ 256〜2,048 px の整数で指定可能 |
| 指示の強さ | CFG 1.0〜15.0（0.5刻み） |
| シード | 空欄で毎回ランダム。0〜2,147,483,647 を指定して固定可能 |
| 除外したい要素 | ネガティブプロンプトを600文字まで指定 |
| サンプラー | 自動、Euler a、Euler、DPM++ 2M、DPM++ 2M v2、DPM++ 2M SDE、DPM++ 2M SDE (Brownian)、DPM++ 2S a、DPM2、Heun、RES Multistep、RES 2S、ER-SDE、Euler a CFG++、Euler CFG++、Euler GE、LCM、TCD、DDIM Trailing、iPNDM、iPNDM-v、LMS |
| スケジューラー | 自動、Discrete、Karras、Exponential、AYS (Align Your Steps)、Simple、SGM Uniform、Beta、SmoothStep、KL Optimal、Bong Tangent、GITS、LCM、Flux、Flux2、Logit-Normal |
| CLIPスキップ | CLIP を用いる方式のみ（SD 1.5 / SD 2.x / SDXL / SD 3 / SD 3.5 / FLUX.1）。自動、1、2 |
| 予測方式（Prediction） | 自動、EPS、V-pred、EDM V-pred、Flow、FLUX Flow（モデル名および `v_pred` / `edm_v` テンソルから自動検出対応） |
| 乱数生成器（RNG / サンプラーRNG） | 自動、CUDA、CPU、標準（std） |
| ETA（任意） | 0.0（自動）〜2.0（0.1刻み、SDE / DDIM 系向け） |
| Flow Shift（任意） | 0.0（自動）〜20.0（0.5刻み、Flow 系モデル選択時のみ表示・プリセットチップ付き） |
| Distilled Guidance（任意） | 0.0（自動）〜15.0（0.5刻み、FLUX.1 dev 等の蒸留ガイダンス向け） |
| 高速化キャッシュ（任意） | オフ、高速キャッシュ（UNet系は UCache、DiT系は EasyCache を自動適用）、Spectrum |
| 重みの軽量化（任意） | 自動（空きメモリやCPU環境で Q8_0 / Q5_K / Q4_K を選択）、そのまま（無量子化）、Q8_0、Q5_K、Q4_K、Q4_0 |

- 最初は 384 × 384 px、16ステップ、CFG 7 が目安です。画質は描き込む工程数を変えます。PNGはどの画質でも可逆圧縮です。ステップ数を増やしても絵の良さが必ず上がるわけではありません。
- 生成時の内部サイズは各辺を64の倍数に切り上げます。端数がある場合、中央を切り出して指定サイズで保存します。大きな画像では省メモリ用にVAEのタイル処理を使います。サイズやステップ数を増やすほど処理が重くなります。メモリ不足の場合はまず384 px程度まで小さくしてください。
- 「設定を保存」で確定します。画像モデル選択中は任意で「このモデル専用として保存」をオンにでき、未保存のモデルは共通設定のまま動きます。専用設定は「共通設定に戻す」でいつでも解除できます。「初期値に戻す」は表示中のタブの値だけを初期化します。保存前に閉じると変更は破棄されます。LoRAの選択と強さは別途その場で保存します。
- 1.2以降で生成した画像を開くと、実際に使ったシード、サイズ、ステップ数、LoRAと強さなどを確認できます。「この設定を使う」で画像設定を呼び出し、保存時に画像入力欄が空なら文章も戻します。ベースモデルとLoRAは現在の選択が維持されます。同じ設定でも端末やモデルによって結果が異なる場合があります。

## LoRAを重ねて使う

1. 「モデル管理」→「LoRA」または生成設定の「LoRA」を開きます。
2. 「画像生成」か「チャット」を選び、適用したいベースモデルを選択します。この画面の対象変更では、会話中のモデルは切り替わりません。
3. 「LoRAを追加」から端末内のファイルを選びます。画像用は **対象の画像モデルに対応する .safetensors**、会話用は **対象モデルに対応する .gguf 形式のLoRAアダプター** を使います。通常のGGUFやLoRA単体での生成には対応しません。
4. 名前と強さを決めて「追加して使う」を押します。「追加のみ」なら後から有効にできます。ベースモデルが未登録でもLoRAを先に保存できます。配布元が指定するトリガーワードがあればプロンプトに入力してください。
5. 1モデルにつき3件まで有効にできます。強さは0.05〜2.00の範囲で0.05刻みです。スイッチを切っても前回の強さを記憶します。重ねるほどメモリが必要になるため、最初は1件から試してください。

ファイルの形式は登録時、対象モデルとの互換性は生成時に確認します。形式が同じでも異なるモデル向けの重みは使用できない場合があります。生成に失敗したらLoRAをオフにし、対象モデルを確認してください。

## 容量と削除

- 「モデル管理」に、端末の空き容量とアプリが保管しているモデルの容量を表示します。LoRAは別集計で、APK本体・履歴・生成画像は含みません。
- モデルの「削除」ではアプリ内のコピーとそのモデルの設定を削除します。元ファイルや会話、お気に入り、生成済み画像、LoRAの登録は残ります。LoRAの削除は全モデルへの適用を解除します。履歴の生成条件は保持します。
- Anima の 3 ファイルは 1 モデルとして管理します。削除の途中で終了した場合は次回起動時に登録状態に合わせて復旧します。

## 構成

| パス | 内容 |
| --- | --- |
| src/ | Rust のアプリロジック。入力検証、モデル選択、会話文脈の構築、履歴の索引・本文・ファイル管理、JNI |
| native/ | llama.cpp と stable-diffusion.cpp の CPU・GPU 推論ラッパー。異なる ggml のシンボルを分離 |
| java/jp/nagi/chat/ | Android のファイル選択、ローカル WebView、別プロセスの推論サービス、停止・ストリーミング・PNG保存 |
| assets/ | 同梱 HTML / CSS / JavaScript とイラスト、ライセンス。外部ページの読み込みは無効 |
| tests/ | Rust の永続化テストと Playwright によるサイズ・操作テスト |

### 画像生成方式を追加する場合

`src/image_formats.rs` の `FORMATS` に方式 ID、表示名、必要な部品、識別・検証関数、エンジンへの割り当て、LoRA/CLIP の可否を登録します。登録画面、容量計算、保存・削除、生成ジョブが同じ定義を使います。旧単体モデルは方式情報がない場合に限り SD 1.5 として扱います。

部品の先頭は `base` とし、各部品に 1～16 字の英小文字で異なる役割名を付けます。`cargo test --locked --test formats` で、登録欄、保存先、推論の入力が全方式で一致することを確認できます。新しい方式を追加するときは既存方式や未対応モデルと見分けられる識別関数とテストを追加します。

`src/tensors.rs` は Safetensors の構造を検査し、`ImageImport.java` は端末の選択結果を部品ごとに管理します。`Inference.java` と `native/image_options.h` は `stable-diffusion.cpp`（`master-1254-25168e5`）の C API へ渡します。新しい入力や別エンジンが要る場合は、ネイティブ側の許可リストと処理も追加します。登録・生成に成功するまで `verified_on` は `None` とし、成功した構成名だけを設定すると「対応済み」と表示されます。

## 2.2.0 のビルド

Android・Windows・Linuxの標準ビルドは、CPU版に加えてVulkan版の推論エンジンも同梱します。ビルドホストにVulkan SDK（Vulkan-Hpp、SPIRV-HeadersのCMake設定、glslcを含む）を用意してください。Debian 13では `libvulkan-dev spirv-headers glslc` を使用できます。llama.cppが初回ビルド時にShaderc関連のソースを取得します。Windows向けのクロスビルドではMinGWのdlltoolとKhronosのエクスポート定義を使用し、アイコンをInkscapeまたはChromiumで書き出します。CPU版だけを作る場合は、エンジンのビルドからパッケージ作成・検証まで `export NAGI_VULKAN=OFF` を設定してください。

### デスクトップ

- Linux と Windows のビルドは Linux x86_64 上で行います。Rust、CMake、Ninja、C/C++ コンパイラ、Git、curl、tar、pkg-config が必要です。Debian 13 のシステム版 Vulkan SDK を使う場合は `export VULKAN_SDK=/usr` を設定できます。
- Linux は `./desktop/build-linux.sh` を実行します。
- Windows は Python 3、MinGW-w64（`g++-mingw-w64-x86-64-posix`）、Inkscape または Chromium を用意し、`rustup target add x86_64-pc-windows-gnu` のあとに `./desktop/build-windows.sh` を実行します。Windows 版は未署名です。
- macOS は Apple Silicon または Intel Mac 上で、Xcode Command Line Tools、CMake、Ninja、Rust を用意し、`./desktop/build-macos.sh` を実行します。Metal を使用します。別の Mac へソースを渡す場合は `./desktop/package-macos-source.sh` でビルドキットを作成できます。
- 成果物は `build/release/` 以下の `2.2.0` を含む名前のアーカイブです。Windows と Linux の CPU 専用ビルドと Vulkan 同梱ビルドは同じファイル名を使うため、両方を残す場合は別の場所にコピーしてください。

### Android

JDK 21、Android Platform 35、Build Tools 35、NDK r27c、Rust 1.87、CMake 3.31、Ninja、zip、curl、GNU tar、bash を利用します。署名用鍵は配布物に含めません。以下の例では各自の鍵を生成します。同じパッケージを上書き更新するには前回と同じ署名鍵が必要です。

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

生成先は `build/Nagi-4B.apk` と `build/Nagi-Lite.apk` です。4B 版だけ必要なら `ABIS="arm64-v8a x86_64" ./engines.sh` でビルドし、Lite 版のビルドを省いて `EDITIONS=Nagi-4B` で検証できます。新しい鍵を作るのは初回だけです。アップデートには既存の鍵を使用してください。

### GitHub Pages向けの未署名APK

署名を別の環境で行う場合は、上の手順で `./engines.sh` まで実行します。GitHubのファイルサイズ制限に収めるため、配布版では7-ZipのDeflate圧縮を使っています。各APKに対応する全アーキテクチャが入ります。

```bash
export APK_7Z=7z UNSIGNED=1
FOURB=1 ./build.sh
LITE=1 ./build.sh
tests/verify-apk.sh
unset APK_7Z UNSIGNED
```

生成先は `build/Nagi-4B-unsigned.apk` と `build/Nagi-Lite-unsigned.apk` です。配布時はファイル名にバージョンを付けます。

未署名のAPKを受け取った場合は再ビルド不要です。Android SDK Build Toolsの `apksigner` と `zipalign` を使用します。ダウンロード先で `KEYSTORE` に使用する鍵ストアのパスを指定し、パスワードはツールの入力画面で渡してください。旧版を更新する場合は、対象のアプリと同じ署名鍵を使ってください。

```bash
for edition in 4B Lite; do
  file="Nagi-$edition-2.2.0"
  if [ ! -f "$file-unsigned.apk" ]; then file="build/Nagi-$edition"; fi
  zipalign -c -P 16 4 "$file-unsigned.apk" || exit 1
  apksigner sign --ks "$KEYSTORE" --out "$file.apk" "$file-unsigned.apk" || exit 1
  apksigner verify --verbose --print-certs "$file.apk" || exit 1
done
```

署名するとファイルのSHA-256が変わります。公開時は署名後のファイルからチェックサムを作成してください。

未署名のファイルには `-unsigned.apk` を付けます。未署名のままでは Android にインストールできません。

## 検証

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

UI テストは本物の Rust 保存処理に接続し、モデルの返答、ファイル選択、触覚フィードバックはテスト用の処理に置き換えます。縦横12種類の画面、長押しとスクロールの区別、再読み込み後のお気に入り、検索、会話の復元を確認します。verify-apk.sh は両版をビルドしてから実行してください。ホスト用のコマンドは実際の GGUF を用いる別の確認手段です。Android 実機の速度や画像生成の完走を保証するものではありません。

`nagi_chat_check` はGPUに載せる層数の計算を検査します。GGUFを指定すると履歴の整理、返答上限ごとの作業領域、メモリ不足を想定した入力処理と返答の生成も確認します。ホスト用の推論コマンドでは `NAGI_AVAILABLE_MIB=0` で空きメモリが少ない場合の処理を再現できます。この値は空き容量の見積もりに使うもので、実際のメモリ使用量の上限ではありません。

Androidのarm64版をビルドした後、次のコマンドで検証用の実行ファイルを作れます。arm64端末上で実行すると、`nagi_dotprod_check` が量子化形式ごとに内積計算を検証し、`nagi_matmul_check` が行列積と各要素の内積を比較します。検証用ファイルはAPKには入りません。

```sh
cmake --build build/arm64-v8a/llama --target nagi_dotprod_check nagi_matmul_check
cmake --build build/arm64-v8a/sd --target nagi_dotprod_check nagi_matmul_check
```

Windows・Linuxのx86_64版でも、各エンジンのビルド先で `nagi_matmul_check` を作れます。例としてLinux版のチャットでは `cmake --build build/desktop/linux-x86_64/llama --target nagi_matmul_check` を実行し、同じディレクトリの `nagi_matmul_check` を起動します。K・IQ形式については、通常の行列積とMoEで使うエキスパートごとの行列積を検査します。

学習済みの会話モデルを用意せずに、履歴の切り詰め、返答上限、低メモリ時のデコードを確認できます。上の `ABIS=host ./engines.sh` の後に、仮想環境で次のコマンドを実行してください。生成される約33 MiBのGGUFは、固定した llama.cpp の語彙とランダムな重みを使うテスト専用ファイルです。返答の品質や実モデルの速度は評価できません。

```bash
python3 -m pip install "$ENGINES/llama/gguf-py"
mkdir -p build/fixtures
python3 tests/chat_fixture.py build/fixtures/test.gguf
cmake --build build/host/llama --target nagi_chat_check
build/host/llama/nagi_chat_check build/fixtures/test.gguf
```

LoRAを含むエンジンの動作を調べる場合は、Python 3 と NumPy でテスト専用の合成データを作れます。SDの検証用ファイルは論理サイズ約2.13 GBのスパースファイルです。画像の品質を評価するための学習済みモデルではありません。これらの重みはGitやAPKに含めません。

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

### 実モデルを使った確認

手元の重みを指定すると通常はスキップする外部モデルの検査を実行できます。Anima の3個は同一ディレクトリに置きます。別の Anima 本体で試す場合は `NAGI_ANIMA_MODEL` に拡張子を含むファイル名を指定します。Linux 用の推論コマンドと Android の操作テストは別の検証です。Android は [実機と同じシステムのファイル選択を使う手順](tests/android/README.md) を参照してください。

```bash
export NAGI_SD15=/path/to/v1-5-pruned-emaonly.safetensors
export NAGI_ANIMA_DIR=/path/to/anima
export NAGI_ANIMA_MODEL=anima-aesthetic-v1.1.safetensors
cargo test --locked --test formats external_checkpoints -- --ignored
build/host/sd/nagi_sd "$NAGI_SD15" 256 256 build/sd15.rgb
build/host/sd/nagi_sd "$NAGI_ANIMA_DIR/$NAGI_ANIMA_MODEL" 256 256 build/anima.rgb \
  --anima "$NAGI_ANIMA_DIR/qwen_3_06b_base.safetensors" "$NAGI_ANIMA_DIR/qwen_image_vae.safetensors"
```

Android の生成画像を開くとシードと設定が分かります。ホスト用テストでもその値を指定できます。下は SD 1.5 の確認結果を再現する例です。`NAGI_AUTO=1` はサンプラー・スケジューラー・CLIP スキップを自動にします。量子化や端末、計算方法によって見た目や画素値が変わる場合があります。

```bash
NAGI_AUTO=1 NAGI_PROMPT=cat NAGI_NEGATIVE='' NAGI_STEPS=4 NAGI_CFG=1 NAGI_SEED=717533817 \
  build/host/sd/nagi_sd "$NAGI_SD15" 256 256 build/replay.rgb

NAGI_AUTO=1 NAGI_PROMPT='a single bright red apple on a plain white background' \
  NAGI_NEGATIVE='' NAGI_STEPS=8 NAGI_CFG=4 NAGI_SEED=123 \
  build/host/sd/nagi_sd "$NAGI_ANIMA_DIR/$NAGI_ANIMA_MODEL" 256 256 build/apple.rgb \
  --anima "$NAGI_ANIMA_DIR/qwen_3_06b_base.safetensors" "$NAGI_ANIMA_DIR/qwen_image_vae.safetensors"
```

## 通常版から引き継いだ過去の検証記録

以下は過去のバージョンでの記録です。2.2.0 の検証結果とは異なります。

- Rust の通常テスト 25 件、Clippy、Java のヘッダー検査・ダウンロード再開、Chromium の登録・改名・再読み込みと画面サイズのテストに合格。モデルの構成違い、欠落、破損、分割モデルの削除と復旧を含みます。
- Linux x86_64 で SD 1.5 の実モデルから 256 × 256 px の画像を生成しました。Android 9 x86_64 エミュレーターでは旧版から更新後、同モデルの FP16 版を標準のファイル選択画面から登録し、アプリで生成・表示・PNG 保存まで確認しました。
- Android での確認条件は `cat`、256 × 256 px、4ステップ、CFG 1、シード 717533817、自動サンプラーです。PNG は 133,689 バイトです。描写は抽象的で猫の形は不明瞭です。生成経路を調べるための最小設定で、画質の推奨設定ではありません。
- 同じ FP16 の重み・シード・設定で Linux の CPU でも生成し、Android の PNG と比較しました。画素値の正規化 RMSE は 0.00128 でした。Linux で `a close up photo of a cute orange tabby cat`、384 × 384 px、16ステップ、CFG 7、シード 123 にすると猫の顔を確認できました。小さな画像で形が崩れる場合は、サイズとステップ数を上げてください。
- 同じエミュレーターで使用中の画像モデルとチャットモデルの表示名を変更し、アプリを強制終了して再起動しました。改名後の選択画面、直前の画像と履歴、お気に入りの会話とモデル名の紐づけを確認しました。
- Anima も3個の元ファイル名を確認してから表示名を変更し、同じ署名の APK で更新しました。起動画面と既存の会話に新しい表示名が反映され、生成済み画像が残ることを確認しました。その後、モデル管理で削除すると、3個分の空き容量が戻り（2.39 GB → 8.02 GB）、履歴の画像は引き続き開けました。
- Android の登録画面で、SD 1.5 に対する実際の Anima 本体、エンコーダ欄への VAE、会話用 GGUF のヘッダー、SDXL の識別子、途中で切れたファイル、未知のテンソルを検査しました。方式と役割の誤り、未対応、破損を日本語で表示し、未知の形式は手動指定後も再検査されました。Anima 本体だけの場合と、エンコーダを追加して VAE が足りない場合の表示も確認しました。
- Android 9 x86_64 エミュレーターの登録画面から Anima Base v1.0 と指定の画像用 Qwen3・VAE の3個を選択しました。登録後の再起動を経て、`a single bright red apple on a plain white background`、256 × 256 px、4ステップ、CFG 1、シード 123、サンプラーとスケジューラーは自動で、白い背景に赤いリンゴが描かれた画像を生成しました。アプリの「PNGで保存」から書き出したファイルは 86,330 バイトです。Linux x86_64 でも同じ3個を読み込み、8ステップ、CFG 4 で生成を確認しました。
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

このリポジトリの独自コードの使用、複製、改変、再配布などには権利者の事前の書面による許可が必要です。詳細は [LICENSE](LICENSE) を参照してください。第三者のライブラリやモデルには、それぞれのライセンスが適用されます。[第三者のライセンス表示](assets/licenses.txt) を参照してください。
