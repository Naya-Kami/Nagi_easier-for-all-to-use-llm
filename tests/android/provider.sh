#!/usr/bin/env bash
# Build an isolated SAF test source. This script never packages model weights.
set -eu
: "${ANDROID_SERIAL:?select a test emulator}" "${ANDROID_JAR:?}" "${BUILD_TOOLS:?}"
test "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" = 1 || {
    echo 'Only run with an isolated Android emulator' >&2
    exit 1
}
cd "$(dirname "$0")/../.."
export PATH="$BUILD_TOOLS:$PATH"
out=build/test-documents
mkdir -p "$out"/{classes,dex}
javac --release 8 -encoding UTF-8 -cp "$ANDROID_JAR" -d "$out/classes" tests/android/Documents.java
jar cf "$out/provider.jar" -C "$out/classes" .
d8 --min-api 28 --lib "$ANDROID_JAR" --output "$out/dex" "$out/provider.jar"
aapt2 link -I "$ANDROID_JAR" --manifest tests/android/AndroidManifest.xml -o "$out/base.apk"
(cd "$out/dex"; zip -q ../base.apk classes.dex)
zipalign -f -P 16 4 "$out/base.apk" "$out/aligned.apk"
if [[ ! -f "$out/test.jks" ]]; then
    keytool -genkeypair -alias test -dname 'CN=Nagi Test Documents' -keyalg RSA \
        -keystore "$out/test.jks" -storepass android -keypass android -validity 365
fi
apksigner sign --ks "$out/test.jks" --ks-pass pass:android --out "$out/provider.apk" "$out/aligned.apk"
adb install -r "$out/provider.apk"
adb reverse localabstract:nagi-test-documents tcp:39492
