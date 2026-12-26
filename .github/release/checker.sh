#!/usr/bin/env bash
set -euo pipefail
src="$(cd "$(dirname "$0")" && pwd)"
jarpath="${ANDROID_JAR:-$ANDROID_HOME/platforms/android-35/android.jar}"
cd "$1"
mkdir classes
javac --release 11 -classpath "$jarpath" -d classes "$src/Check.java"
d8 --min-api 28 --lib "$jarpath" --output . classes/jp/nagi/releasecheck/Check.class
aapt package -f -M "$src/AndroidManifest.xml" -I "$jarpath" -F check-unsigned.apk
aapt add check-unsigned.apk classes.dex
zipalign 4 check-unsigned.apk check-aligned.apk
apksigner sign --ks test-only.jks --ks-pass env:NAGI_TEMP_PASSWORD --out check.apk check-aligned.apk
apksigner verify check.apk
