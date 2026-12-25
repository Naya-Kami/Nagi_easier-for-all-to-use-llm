#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$BUILD_TOOLS:$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
version=$(sed -n 's/.*android:versionName="\([^"]*\)".*/\1/p' AndroidManifest.xml)
code=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' AndroidManifest.xml)
[[ -n $version && -n $code ]]
for name in ${EDITIONS:-Nagi-4B Nagi-Lite}; do
 apk="build/$name.apk"
 case $name in
  Nagi-4B|Nagi) pkg=jp.nagi.chat.preview; label='Nagi 4B 試験版' ;;
  Nagi-Lite) pkg=jp.nagi.chat.lite.preview; label='Nagi Lite 試験版' ;;
  *) echo "Unknown preview edition: $name" >&2; exit 1 ;;
 esac
 if [[ ${UNSIGNED:-0} == 1 ]]; then
  apk="${apk%.apk}-unsigned.apk"
  if signature=$(apksigner verify --min-sdk-version 28 "$apk" 2>&1); then
   echo "Expected an unsigned APK: $apk" >&2
   exit 1
  fi
  grep -Fq 'Missing META-INF/MANIFEST.MF' <<< "$signature" || { echo "$signature" >&2; exit 1; }
 else
  apksigner verify --min-sdk-version 28 --verbose "$apk"
 fi
 zipalign -c -P 16 4 "$apk"
 unzip -tq "$apk"
 info=$(aapt dump badging "$apk")
 grep -E '^(package|sdkVersion|targetSdkVersion|native-code|launchable-activity)' <<< "$info"
 # Both preview packages use a different application ID while all Java
 # classes and JNI symbols remain in jp.nagi.chat.
 grep -Fq "package: name='$pkg' versionCode='$code' versionName='$version'" <<< "$info" || {
  echo "Expected $pkg $version ($code) in $apk" >&2; exit 1
 }
 grep -Fqx "application-label:'$label'" <<< "$info"
 grep -Fq "launchable-activity: name='jp.nagi.chat.Main'" <<< "$info"
 manifest=$(aapt dump xmltree "$apk" AndroidManifest.xml)
 for service in Inference TransferService WifiService; do
  grep -Fq "=\"jp.nagi.chat.$service\"" <<< "$manifest"
 done
 for asset in assets/{index.html,app.js,images.js,transfers.js,wifi.js,hardware.js,studio.js,lora.js,style.css,studio.css,images.css,nagi.webp,licenses.txt}; do
  unzip -p "$apk" "$asset" | cmp "$asset" -
 done
 abis=(arm64-v8a x86_64 armeabi-v7a x86)
 bg_perms=$'uses-permission: name=\'android.permission.FOREGROUND_SERVICE\'\nuses-permission: name=\'android.permission.FOREGROUND_SERVICE_DATA_SYNC\'\nuses-permission: name=\'android.permission.FOREGROUND_SERVICE_SPECIAL_USE\'\nuses-permission: name=\'android.permission.POST_NOTIFICATIONS\'\nuses-permission: name=\'android.permission.WAKE_LOCK\''
 actual_perms=$(aapt dump permissions "$apk" | grep '^uses-permission:' | sort || true)
 if [[ $name == Nagi-4B ]]; then
  abis=(arm64-v8a x86_64)
 fi
 expected_perms=$(printf '%s\n%s\n' "uses-permission: name='android.permission.INTERNET'" "$bg_perms" | sort)
 test "$actual_perms" = "$expected_perms"
 actual_abis=$(unzip -Z1 "$apk" | awk -F/ '/^lib\/[^/]+\/.*\.so$/ {print $2}' | sort -u)
 test "$actual_abis" = "$(printf '%s\n' "${abis[@]}" | sort)"
 if [[ $name == Nagi ]]; then
  test "$(unzip -p "$apk" assets/qwen.gguf|sha256sum|cut -d' ' -f1)" = ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a
 else
  if unzip -Z1 "$apk" | grep -Ei '\.(gguf|safetensors|model|ckpt|lora)$'; then
    echo "Unexpected bundled model"; exit 1
  fi
 fi
 work=$(mktemp -d build/check-XXXXXX)
 trap 'rm -rf -- "$work"' EXIT
 unzip -q "$apk" 'lib/*' -d "$work"
 for abi in "${abis[@]}"; do
  path="$work/lib/$abi"
  # CPU-only installations must work even without a Vulkan loader.
  for library in "$path"/*.so; do
   deps=$(llvm-readelf -d "$library")
   # API 28 and 29 require DT_ANDROID_RELR when packing relative relocations.
   if grep -Fq '(RELR)' <<< "$deps"; then
    echo "Standard RELR tags need Android 11 or later in $library" >&2
    exit 1
   fi
   if [[ $library == *_vk.so ]]; then
    grep -Fq '[libvulkan.so]' <<< "$deps"
   elif grep -Fq '[libvulkan.so]' <<< "$deps"; then
    echo "Unexpected Vulkan dependency in $library" >&2
    exit 1
   fi
  done
  llvm-nm -D "$path/libnagi.so" | grep ' T Java_jp_nagi_chat_Main_core$'
  llvm-nm -D "$path/libnagi.so" | grep ' T Java_jp_nagi_chat_Main_probeImage$'
  llvm-nm -D "$path/libnagi_llama.so" | grep ' T Java_jp_nagi_chat_Inference_wifi$'
  llvm-nm -D "$path/libnagi_llama.so" | grep ' T Java_jp_nagi_chat_Inference_chat$'
  if [[ $abi == arm64-v8a || $abi == x86_64 ]]; then
   llvm-nm -D "$path/libnagi_sd.so" | grep ' T Java_jp_nagi_chat_Inference_image$'
   if [[ ${NAGI_VULKAN:-ON} == ON ]]; then
    llvm-nm -D "$path/libnagi_llama_vk.so" | grep ' T Java_jp_nagi_chat_Inference_wifi$'
    llvm-nm -D "$path/libnagi_llama_vk.so" | grep " T Java_jp_nagi_chat_Inference_chat$"
    llvm-nm -D "$path/libnagi_sd_vk.so" | grep " T Java_jp_nagi_chat_Inference_image$"
   fi
   for f in "$path"/*.so; do
    llvm-readelf -l "$f" |awk '/^  LOAD/{if ($NF != "0x4000" && $NF != "0x10000") exit 1}'
   done
  fi
 done
 rm -rf -- "$work"
 trap - EXIT
done
