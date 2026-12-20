#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$BUILD_TOOLS:$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
mkdir -p build
out=$(mktemp -d build/apk-XXXXXX)
trap 'rm -rf -- "$out"' EXIT
mkdir -p "$out"/{classes,dex,lib}
name=Nagi
manifest=AndroidManifest.xml
if [[ ${FOURB:-0} == 1 || ( ${LITE:-0} != 1 && ${BUNDLE_LEGACY_QWEN:-0} != 1 ) ]]; then
 name=Nagi-4B
 ABIS="arm64-v8a x86_64"
 manifest="$out/AndroidManifest.xml"
 sed '/<uses-sdk/i\ <uses-permission android:name="android.permission.INTERNET"/>' AndroidManifest.xml > "$manifest"
elif [[ ${LITE:-0} == 1 ]]; then
 name=Nagi-Lite
 manifest="$out/AndroidManifest.xml"
 sed 's/package="jp.nagi.chat"/package="jp.nagi.chat.lite"/;s/android:label="Nagi"/android:label="Nagi Lite"/;s/android:name="\.Main"/android:name="jp.nagi.chat.Main"/;s/android:name="\.Inference"/android:name="jp.nagi.chat.Inference"/;s/android:name="\.TransferService"/android:name="jp.nagi.chat.TransferService"/' AndroidManifest.xml > "$manifest"
else
test "$(sha256sum "$QWEN" | cut -d' ' -f1)" = ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a
mkdir -p "$out/assets"
ln -s "$(realpath "$QWEN")" "$out/assets/qwen.gguf"
fi
version=$(sed -n 's/.*android:versionName="\([^"]*\)".*/\1/p' "$manifest")
test -n "$version"
cat > "$out/BuildInfo.java" <<EOF
package jp.nagi.chat;
final class BuildInfo {
    static final boolean FOUR_B = "$name".equals("Nagi-4B");
    static final String VERSION = "$version";
}
EOF
build_native() {
 [[ " ${ABIS:-x86_64 arm64-v8a armeabi-v7a x86} " == *" $3 "* ]] || return 0
 local triple=$1 clang=$2 abi=$3
 local var="CARGO_TARGET_${triple^^}_LINKER"
 export "${var//-/_}=${clang}28-clang"
 cargo build --release --locked --target "$triple"
 mkdir -p "$out/lib/$abi"
 llvm-strip -o "$out/lib/$abi/libnagi.so" "target/$triple/release/libnagi.so"
 for engine in ${TYPES:-llama sd}; do
  if [[ "$engine" == sd && ( "$abi" == x86 || "$abi" == armeabi-v7a ) ]]; then continue; fi
  llvm-strip -o "$out/lib/$abi/libnagi_$engine.so" "build/$abi/$engine/libnagi_$engine.so"
  if [[ ${NAGI_VULKAN:-ON} == ON && ( $abi == arm64-v8a || $abi == x86_64 ) ]]; then
   llvm-strip -o "$out/lib/$abi/libnagi_${engine}_vk.so" "build/$abi/$engine-vk/libnagi_${engine}_vk.so"
  fi
 done
}
build_native x86_64-linux-android x86_64-linux-android x86_64
build_native aarch64-linux-android aarch64-linux-android arm64-v8a
build_native armv7-linux-androideabi armv7a-linux-androideabi armeabi-v7a
build_native i686-linux-android i686-linux-android x86
aapt2 compile --dir res -o "$out/res.zip"
aapt2 link -I "$ANDROID_JAR" --manifest "$manifest" -A assets -o "$out/base.apk" "$out/res.zip"
javac --release 8 -encoding UTF-8 -cp "$ANDROID_JAR" -d "$out/classes" "$out/BuildInfo.java" java/jp/nagi/chat/*.java
jar cf "$out/classes.jar" -C "$out/classes" .
d8 --min-api 28 --lib "$ANDROID_JAR" --output "$out/dex" "$out/classes.jar"
(
 cd "$out"
 # A denser standard Deflate stream keeps the universal Lite APK below
 # GitHub's per-file limit, including the CPU and Vulkan libraries.
 if [[ -n ${APK_7Z:-} ]]; then
  "$APK_7Z" a -tzip -mm=Deflate -mx=9 -mfb=258 -mpass=5 -bd base.apk lib
 else
  zip -q -r base.apk lib
 fi
 if [[ -f assets/qwen.gguf ]]; then zip -q -0 base.apk assets/qwen.gguf; fi
 cd dex
 zip -q ../base.apk classes.dex
)
zipalign -f -P 16 4 "$out/base.apk" "$out/aligned.apk"
if [[ ${UNSIGNED:-0} == 1 ]]; then
 apk="build/$name-unsigned.apk"
 mv "$out/aligned.apk" "$apk"
 zipalign -c -P 16 4 "$apk"
 echo "Unsigned APK for signing: $apk"
else
 apk="build/$name.apk"
 apksigner sign --ks "$KEYSTORE" --ks-pass env:STOREPASS --out "$apk" "$out/aligned.apk"
 apksigner verify --verbose "$apk"
fi
