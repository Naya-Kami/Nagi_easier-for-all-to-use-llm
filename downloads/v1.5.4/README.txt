Nagi v1.5.4    Android / Windows / Linux / macOS
https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/

【今回の変更】
・「生成設定」から自動、内蔵GPU、専用GPU、CPUのみを選択できます。
  初期値は自動です。設定を保存すると次のチャットと画像生成から反映します。
・「端末情報」にCPU・GPU・メモリの型番と端末全体のメモリ使用量を表示します。
  生成中は返答欄からも確認可能です。型番が非公開の端末では容量と使用量だけを表示できる場合があります。
・画像モデル登録時にSafetensorsのヘッダー位置を自動調整します。

【Android 9以降・未署名APK】
v1.5.4は署名用のファイルです。そのままではインストールできません。
署名済みの旧版 v1.5.3 はダウンロードページから入手できます。
4B版はアプリ内のモデル取得に対応しています。Lite版は通信権限を持ちません。

  android/Nagi-4B-1.5.4-unsigned.apk    jp.nagi.chat
      arm64-v8a / x86_64
  android/Nagi-Lite-1.5.4-unsigned.apk  jp.nagi.chat.lite
      arm64-v8a / x86_64 / armeabi-v7a / x86

Android SDK Build Toolsのapksignerで署名します。各APKは16 KBページ対応で整列済みです。
旧版を更新する場合は同じ署名鍵を使ってください。旧版を削除するとアプリ内の履歴が消えます。
署名前のSHA-256を下のチェックサムと照合してください。署名後は値が変わります。
署名手順は https://github.com/Naya-Kami/Nagi_easier-for-all-to-use-llm#github-pages向けの未署名apk にあります。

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
