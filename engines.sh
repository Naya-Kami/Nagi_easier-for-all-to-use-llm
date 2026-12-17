#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
for abi in ${ABIS:-arm64-v8a x86_64 armeabi-v7a x86}; do
 for engine in ${TYPES:-llama sd}; do
  if [[ "$engine" == sd && ( "$abi" == x86 || "$abi" == armeabi-v7a ) ]]; then continue; fi
  path="$PWD/build/$abi/$engine"
  mkdir -p "$path"
  extra=()
  if [[ $abi != host ]]; then
    extra=(-DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" -DANDROID_ABI="$abi" -DANDROID_PLATFORM=android-28 -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON)
  fi
  cmake -S native -B "$path" -G Ninja -DENGINE="$engine" -DENGINES="$ENGINES" -DCMAKE_BUILD_TYPE=Release "${extra[@]}"
  cmake --build "$path" --target "nagi_$engine" -j${JOBS:-3}
 done
done
