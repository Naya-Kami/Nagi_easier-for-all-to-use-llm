#!/usr/bin/env bash
# Check the optional x86_64 emulator-only path with real Android EGL/GLES.
set -euo pipefail
: "${ANDROID_SERIAL:?select a test emulator}" "${ANDROID_NDK_HOME:?}"
[[ "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" == 1 ]]
[[ "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" == x86_64 ]]
cd "$(dirname "$0")/../.."
mkdir -p build/test-documents
compiler="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android28-clang++"
"$compiler" -O3 -std=c++17 -static-libstdc++ tests/android/gemm.cpp -lEGL -lGLESv3 \
    -o build/test-documents/nagi-gles-test
adb push build/test-documents/nagi-gles-test /data/local/tmp/nagi-gles-test
adb shell /data/local/tmp/nagi-gles-test
