# Android のファイル選択を実モデルで検証する

空の検証用エミュレーターに限定する。通常の端末では「ファイル」からモデルを選ぶだけでよい。
この手順はテスト専用の DocumentsProvider を別 APK として導入し、ホストの大きなモデルを
二重に保存せずに Android の標準ファイル選択画面へ渡す。Nagi の APK やソースに重みは入らない。

1. Nagi を検証用の Android 9 以降・64 ビット AVD にインストールする。
   アプリ用に最低でもモデルの合計サイズと 64 MB、画像や OS 用の空きが必要。
2. ホストで提供するファイルを列挙して起動する。

```sh
python3 tests/android/serve.py /path/to/model.safetensors /path/to/encoder.safetensors /path/to/vae.safetensors
```

3. 別の端末でビルド用の JDK、ANDROID_JAR、BUILD_TOOLS と adb を用意し、対象を明示する。

```sh
export ANDROID_SERIAL=emulator-5560
tests/android/provider.sh
```

4. Nagi で「画像モデルを登録」→「モデル本体」→ システムのファイル選択で「Nagi QA」。
   本体を選び、分割モデルでは追加欄を埋める。「登録して使う」を押す。
   ヘッダーの読み取りだけで閉じるログは正常。コピー時には全バイト受信後に Complete が出る。
5. 画像を生成して履歴を確認し、モデル管理から改名する。アプリを終了して再起動し、
   改名後の選択・会話・画像を確認する。破損、別方式、追加ファイル不足も確認する。
6. 終了時はホストのサーバーを Ctrl+C で止め、下記で取り外す。

```sh
adb reverse --remove localabstract:nagi-test-documents
adb uninstall jp.nagi.testdocs
```

サーバーは 127.0.0.1 のみで待ち受ける。ホストと AVD 内では登録したファイルを読めるので、
他の人と共有する環境や実機では使わず、検証用の重みだけを指定する。
テスト用の鍵は build/test-documents 内に作り、Nagi の署名鍵とは分ける。

## 登録を止める条件

次のコマンドで選択画面用の小さなテストファイルを新規作成できる。
上の手順 2 でサーバーの引数に `build/invalid-images/*` を追加する。

```sh
python3 tests/android/invalid_files.py build/invalid-images
```

| 操作 | 確認する表示 |
| --- | --- |
| SD 1.5 を選択して Anima 本体を指定 | 方式が異なることを案内 |
| 自動判定で Anima 本体だけを指定 | エンコーダと VAE が未選択 |
| エンコーダの欄で ChatOnly.gguf を選択 | 会話用 GGUF と画像モデルの違いを案内 |
| 本体に Broken.safetensors を選択 | ヘッダー不正またはファイル不完全 |
| 本体に SDXL.safetensors を選択 | SDXL の構成不足・UNet 入力層エラー |
| 本体に VideoModel.safetensors を選択 | 動画生成モデルが未対応 |
| 本体に Unknown.safetensors を選択 | 方式の選択を促し、選択後に構成の不一致を案内 |

どの場合も「登録して使う」が無効で、余分なコピーや生成が始まらないことを確認する。
スクリプトが出力する5個はヘッダー検査用の合成データ。生成テストには実際のモデルを使う。

## x86_64 エミュレーターでの計算チェック

アプリ内の画像エンジンは、x86_64 の Android エミュレーターでのみ OpenGL ES 3.0 の
行列積を試す。起動時に小さな入力で照合し、環境が対応していない場合や描画処理が
失敗した場合は CPU で計算する。実機と ARM64 は従来どおり CPU を使う。
テスト用のファイル提供アプリには依存せず、推論処理は端末内で完結する。

```sh
# ANDROID_SERIAL と ANDROID_NDK_HOME を設定した上で実行
tests/android/gemm.sh
adb logcat -d -s NagiGemm:I '*:S'
```

前者は FP16 と BF16 それぞれで 6 種類の行列積を Android 上で評価し、
分割した大きな行列と CLIP の 77 トークンを含めて出力の一部を CPU の参照値と比較する。
後者は実際に画像を生成した後、行列積の経路を確認するためのコマンド。
エミュレーターでこの経路が有効かつ画像の面積が 384 × 384 px 以下のときは
Flash Attention と直接畳み込みをオフにして、通常の行列積を使う。
CPU のみで調べる場合は x86_64 の sd ターゲットを CMake の
`-DNAGI_EMULATOR_GLES=OFF` で再構成してビルドする。
