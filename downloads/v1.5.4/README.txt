Nagi v1.5.4    Android / Windows / Linux / macOS
https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/

【今回の変更】
・「生成設定」から自動、内蔵GPU、専用GPU、CPUのみを選択できます。
  初期値は自動です。設定を保存すると次のチャットと画像生成から反映します。
・「端末情報」にCPU・GPU・メモリの型番と端末全体のメモリ使用量を表示します。
  生成中は返答欄からも確認可能です。型番が非公開の端末では容量と使用量だけを表示できる場合があります。
・画像モデル登録時にSafetensorsのヘッダー位置を自動調整します。

【Android 9以降・署名済みAPK】
v1.5.3・v1.5.0と同一の署名鍵で署名済みです（v3署名・16 KBページ対応で整列済み）。
そのままインストール・上書き更新できます。
4B版はアプリ内のモデル取得に対応しています。Lite版は通信権限を持ちません。

  android/Nagi-4B-1.5.4.apk    jp.nagi.chat
      arm64-v8a / x86_64
  android/Nagi-Lite-1.5.4.apk  jp.nagi.chat.lite
      arm64-v8a / x86_64 / armeabi-v7a / x86

署名証明書 SHA-256: 64810e216b31fe843d5814415c82bdab4a3689009b2b3316a1727ce997f13189
4B版とLite版はパッケージ名が異なるため、相互の上書き更新はできません。
旧版を削除するとアプリ内の履歴が消えます。

【Windows / Linux】
  windows/Nagi-1.5.4-windows-x86_64.zip       展開して Nagi.exe を起動
  linux/Nagi-1.5.4-linux-x86_64.tar.gz        展開して ./nagi を実行
Windows・LinuxにはAVX2対応のx86_64 CPUが必要です。
Linux版はglibc 2.39以降と、GLIBCXX_3.4.32に対応するlibstdc++が必要です。
推論エンジンを含むフォルダ全体を展開してください。Windows版の実行ファイルは未署名です。
前のバージョンが常駐しているときは「モデル管理」→「Nagiを終了」で終了してから起動してください。
ポータブル保存を利用している場合は、既存の data フォルダを残してください。

【macOS】
  macos/Nagi-1.5.4-macos-source.tar.gz
  macos/README-macOS.txt
展開したフォルダ内で ./build-macos-app.sh を実行します。Macでのビルド環境が必要です。

【GPUの要件】
Android・Windows・LinuxのGPU推論には64ビット環境と、Vulkan 1.2以上の対応ドライバーが必要です。
32ビットAndroidのLite版はCPUでチャットのみ利用できます。
macOSはMetalのシステム既定GPUを使用します。Apple Siliconは内蔵GPUに分類されます。
GPUのメモリ不足やドライバーの問題がある場合は「CPUのみ」を選んでください。
アプリにモデルの重みは含まれていません。会話と画像生成は端末内で実行します。

ファイルごとのSHA-256は同じ階層の SHA256SUMS.txt で確認できます。
