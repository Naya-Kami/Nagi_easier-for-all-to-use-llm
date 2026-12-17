# Nagi-easier-for-all-to-use

**Nagi 1.3.0 for Android**

Android 9（API 28）以上を対象にしたオフラインのチャット・画像生成アプリです。4B版は初回モデル取得用にインターネット権限を持ちます。会話と画像生成は端末上で実行し、入力や履歴を送信しません。写真や端末全体へのアクセス許可も不要です。

## インストールと使い方

- **Nagi-4B.apk** は64ビット版（arm64-v8a / x86_64）です。通常版に上書きできます。最初の候補は Qwen3.5 4B です。モデルは同梱せず「ダウンロードして使う」を選ぶと [Unsloth](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) から Q4_K_M を取得します。空き容量は約3 GB以上を確保してください。ダウンロードを中止すると次回は最初から取得します。GGUFを自分で登録する場合は通信不要です。旧通常版から更新すると、展開済みの0.6Bは残ります。削除後の再登録には元ファイルが必要です。
- **Nagi.apk** は会話用の Qwen3 0.6B Q4_K_M を同梱しています。初回送信時に約397 MBをアプリ領域へ展開します。インストール時の一時ファイルを含め、1.5 GB以上の空きを推奨します。
- **Nagi-Lite.apk** はモデルなしの別アプリです。初回は「チャットモデルを登録」または「画像モデルを登録」から端末内のファイルを選びます。通常版とは履歴や設定を共有しません。
- **1.0 / 1.1 から更新する場合**は、同じ版の署名済み APK を上書きインストールしてください。旧版の履歴、お気に入り、追加モデル、返答の長さと画像サイズを引き継ぎます。アンインストールすると履歴が消えます。

## メニューとお気に入り

- 起動時にモデルを選ぶと、新しい会話が始まります。最初の送信で履歴が作られます。「＋ 登録」でモデルを追加し、「モデル管理」で登録済みのモデルやLoRAを管理できます。
- 「前回の会話を続ける」または「お気に入り」のタイトルから、過去の会話を直接開けます。最後に使ったモデルが登録されていれば、そのモデルも復元します。前回の会話がお気に入り欄にあるときは一度だけ表示します。
- 左上のメニューか右スワイプで履歴を開き、会話名を約0.5秒長押しすると、お気に入りの追加・解除を切り替えられます。履歴の「…」や会話画面右上の星でも操作できます。星を外しても会話は残ります。
- 起動画面には最後に送信した日時が新しいお気に入りを最大3件表示します。「すべて見る」か履歴の「お気に入り」で全件を検索できます。履歴は20件ずつ読み込み、星を付けても日付順を保ちます。「…」から名前の変更や削除もできます。
- チャット右上の作成ボタンや Android の戻る操作でメニューに戻れます。アプリの実行中、直前の会話に戻ると入力途中の文章とスクロール位置を引き継ぎます。新規会話の下書きはモデルごとにメモリ内だけで保持し、アプリの終了時に破棄します。

## モデルと生成
- 追加できる会話モデルは llama.cpp v1.2.0 対応の単体 GGUF v2/v3 です。Instruct/Chat 用の軽い量子化モデルから試してください。モデルによって会話テンプレートの対応状況が異なります。Qwen3.5、Gemma 4、Llama、Mistral 等のテキスト生成を対象とし、機種のメモリや量子化形式によっては読み込めません。分割GGUFは事前に結合してください。画像認識用プロジェクター、HFのモデルディレクトリ、ONNX、MLXには対応していません。
- 画像生成は64ビット端末のみです。どちらの APK にも画像用の重みは含みません。上部のモデル名 →「登録」→「画像生成」で Stable Diffusion 1.5 の単体チェックポイント（.safetensors、UNet・CLIP・VAE 一式）を選びます。LoRAはベースモデルの登録後に重ねて使用します。分割ファイルは対象外です。英語の指示を推奨します。CPUで処理するため端末によっては数分以上かかり、メモリが足りない場合は失敗します。
- OSのファイル選択画面で選んだモデルはアプリ内にコピーします。信頼できる配布元のファイルだけを使い、利用許諾を確認してください。登録時にヘッダーを検査し、実際の推論互換性は初回生成時に判明します。
- 上部のモデル名から切り替え、下部の入力欄に指示を入れて ↑ で送信します。入力例はタップ後に編集できます。送信中の ■ で停止します。左下の設定で返答の上限と画像サイズを指定できます。
- チャットでは直近の同一モデルの発言のみを扱います。最大16往復分（今回の入力を含む）、合計最大2,048トークンです。画像は毎回の指示のみを使います。
- 履歴は端末内のアプリ専用領域に保存し、自動バックアップは無効です。追加モデルの削除では元ファイルや過去の会話は消えません。履歴を削除すると関連画像も削除します。アンインストールでアプリ内のデータは失われます。残す画像は「画像を保存」からPNGで書き出してください。クリップボードや外部保存先は端末の設定に従います。
- 内蔵モデルは軽量で、日本語の表記揺れや事実誤認が起こります。重要な内容は必ず確認してください。

## 画像の画質とサイズ

起動画面の「画像生成」横の「画質・サイズ」または画像入力欄の上の設定ボタンから開きます。設定は両版で共通の機能です。画像用モデルの重みは同梱していません。

| 項目 | 選べる設定 |
| --- | --- |
| 画質 | 下書き 8、標準 16、高画質 28 ステップ。詳細設定では 4〜50 ステップ |
| 画像サイズ | 正方形、縦長 3対4、横長 4対3、壁紙 9対16、ワイド 16対9。幅と高さはそれぞれ 256〜1,024 px の整数で指定可能 |
| 指示の強さ | CFG 1.0〜15.0（0.5刻み） |
| シード | 空欄で毎回ランダム。0〜2,147,483,647 を指定して固定可能 |
| 除外したい要素 | ネガティブプロンプトを600文字まで指定 |
| サンプラー | 自動、Euler a、Euler、DPM++ 2M、DPM++ 2M SDE、Heun |
| スケジューラー | 自動、Discrete、Karras、Exponential |
| CLIPスキップ | 自動、1、2 |

- 最初は 384 × 384 px、16ステップ、CFG 7 が目安です。画質は描き込む工程数を変えます。PNGはどの画質でも可逆圧縮です。ステップ数を増やしても絵の良さが必ず上がるわけではありません。
- SD 1.5の内部サイズは各辺を64の倍数に切り上げます。端数がある場合、中央を切り出して指定サイズで保存します。大きな画像では省メモリ用にVAEのタイル処理を使います。サイズやステップ数を増やすほど処理が重くなります。メモリ不足の場合はまず384 px程度まで小さくしてください。
- 「設定を保存」で確定します。「初期値に戻す」は表示中のタブの値だけを初期化します。保存前に閉じると変更は破棄されます。LoRAの選択と強さは別途その場で保存します。
- 1.2以降で生成した画像を開くと、実際に使ったシード、サイズ、ステップ数、LoRAと強さなどを確認できます。「この設定を使う」で画像設定を呼び出し、保存時に画像入力欄が空なら文章も戻します。ベースモデルとLoRAは現在の選択が維持されます。同じ設定でも端末やモデルによって結果が異なる場合があります。

## LoRAを重ねて使う

1. 「モデル管理」→「LoRA」または生成設定の「LoRA」を開きます。
2. 「画像生成」か「チャット」を選び、適用したいベースモデルを選択します。この画面の対象変更では、会話中のモデルは切り替わりません。
3. 「LoRAを追加」から端末内のファイルを選びます。画像用は **SD 1.5 向け .safetensors**、会話用は **対象モデルに対応する .gguf 形式のLoRAアダプター** を使います。通常のGGUF、SDXL、FLUX、LoRA単体での生成には対応しません。
4. 名前と強さを決めて「追加して使う」を押します。「追加のみ」なら後から有効にできます。ベースモデルが未登録でもLoRAを先に保存できます。配布元が指定するトリガーワードがあればプロンプトに入力してください。
5. 1モデルにつき3件まで有効にできます。強さは0.05〜2.00の範囲で0.05刻みです。スイッチを切っても前回の強さを記憶します。重ねるほどメモリが必要になるため、最初は1件から試してください。

ファイルの形式は登録時、対象モデルとの互換性は生成時に確認します。形式が同じでも異なるモデル向けの重みは使用できない場合があります。生成に失敗したらLoRAをオフにし、対象モデルを確認してください。

## 容量と削除

- 「モデル管理」に、端末の空き容量とアプリが保管しているモデルの容量を表示します。LoRAは別集計で、APK本体・履歴・生成画像は含みません。
- モデルの「削除」ではアプリ内のコピーとそのモデルの設定を削除します。元ファイルや会話、お気に入り、生成済み画像、LoRAの登録は残ります。LoRAの削除は全モデルへの適用を解除します。履歴の生成条件は保持します。
- 通常版の内蔵Qwenは展開データを消して一覧から外せます。署名済みAPK内の本体は残ります。「戻す」で再登録でき、次回使用時に再び約397 MBを展開します。軽量版にはこの操作はありません。

## 構成

| パス | 内容 |
| --- | --- |
| src/ | Rust のアプリロジック。入力検証、モデル選択、会話文脈の構築、履歴の索引・本文・ファイル管理、JNI |
| native/ | llama.cpp と stable-diffusion.cpp の CPU 推論ラッパー。異なる ggml のシンボルを分離 |
| java/jp/nagi/chat/ | Android のファイル選択、ローカル WebView、別プロセスの推論サービス、停止・ストリーミング・PNG保存 |
| assets/ | 同梱 HTML / CSS / JavaScript とイラスト、ライセンス。外部ページの読み込みは無効 |
| tests/ | Rust の永続化テストと Playwright によるサイズ・操作テスト |

## Linux x86-64 でのビルド

JDK 21、Android Platform 35、Build Tools 35、NDK r27c、Rust 1.87、CMake 3.31、Ninja、zip、curl、GNU tar、bash を利用します。署名用鍵は配布物に含めません。以下の例では各自の鍵を生成します。同じパッケージを上書き更新するには前回と同じ署名鍵が必要です。

```bash
export ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
export BUILD_TOOLS="$ANDROID_HOME/build-tools/35.0.0"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
export ENGINES="$PWD/build/engines-src"
export QWEN="$PWD/build/qwen.gguf"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
./fetch-engines.sh
./engines.sh
./fetch-model.sh
export KEYSTORE="$PWD/build/nagi.jks"
read -rs -p "Keystore password " STOREPASS
export STOREPASS
keytool -genkeypair -alias nagi -keystore "$KEYSTORE" -storepass:env STOREPASS -keypass:env STOREPASS -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=Nagi Android"
./build.sh
LITE=1 ./build.sh
FOURB=1 ./build.sh
EDITIONS=Nagi-4B tests/verify-apk.sh
```

4B版だけ作る場合は ABIS="arm64-v8a x86_64" ./engines.sh の後、モデル取得を省略して署名を設定し FOURB=1 ./build.sh を実行します。生成先は build/Nagi-4B.apk です。軽量版のみの場合は fetch-model.sh と通常版のビルドを省けます。依存ソース、モデルは SHA-256 を照合します。モデルの原典は [Unsloth Qwen3 0.6B GGUF](https://huggingface.co/unsloth/Qwen3-0.6B-GGUF/tree/50968a4468ef4233ed78cd7c3de230dd1d61a56b) です。取得用スクリプトは同一ファイルの TriPilot 分割配布を使用します。

## 検証

```bash
cargo test --locked
cargo build --example bridge --locked
npm install --no-save --package-lock=false playwright
CHROMIUM=/usr/bin/chromium node tests/ui.cjs
FOURB=1 CHROMIUM=/usr/bin/chromium node tests/ui.cjs
CHROMIUM=/usr/bin/chromium node tests/studio.cjs
./tests/verify-apk.sh
ABIS=host ./engines.sh
build/host/sd/nagi_sd
build/host/llama/nagi_llama "$QWEN" '「ありがとう」を英語で何と言いますか？'
```

UI テストは本物の Rust 保存処理に接続し、モデルの返答、ファイル選択、触覚フィードバックはテスト用の処理に置き換えます。縦横12種類の画面、長押しとスクロールの区別、再読み込み後のお気に入り、検索、会話の復元を確認します。verify-apk.sh は両版をビルドしてから実行してください。ホスト用のコマンドは実際の GGUF を用いる別の確認手段です。Android 実機の速度や画像生成の完走を保証するものではありません。


LoRAを含むエンジンの動作を調べる場合は、Python 3 と NumPy でテスト専用の合成データを作れます。SDの検証用ファイルは論理サイズ約2.13 GBのスパースファイルです。画像の品質を評価するための学習済みモデルではありません。これらの重みはGitやAPKに含めません。

```bash
python3 tests/adapters.py build/fixtures
python3 tests/sd_fixture.py build/fixtures/shape.model
javac -d build/check-java java/jp/nagi/chat/{ModelFile,QwenDownload}.java tests/{ModelFileCheck,DownloadCheck}.java
java -cp build/check-java jp.nagi.chat.DownloadCheck
java -cp build/check-java jp.nagi.chat.ModelFileCheck build/fixtures "$QWEN"
NAGI_TEST_LORA=build/fixtures/qwen-test.gguf build/host/llama/nagi_llama "$QWEN" '「ありがとう」を英語で一言だけ答えて'
build/host/sd/nagi_sd build/fixtures/shape.model 333 257 build/fixtures/off.rgb
build/host/sd/nagi_sd build/fixtures/shape.model 333 257 build/fixtures/on.rgb build/fixtures/sd-test.safetensors 0.8
sha256sum build/fixtures/*.rgb
```

## 権利表示

Copyright (c) 2026 Naya-Kami. All rights reserved.

このリポジトリの独自コードの使用、複製、改変、再配布などには権利者の事前の書面による許可が必要です。詳細は [LICENSE](LICENSE) を参照してください。第三者のライブラリやモデルには、それぞれのライセンスが適用されます。[第三者のライセンス表示](assets/licenses.txt) を参照してください。
