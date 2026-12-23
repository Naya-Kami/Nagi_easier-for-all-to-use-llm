#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
: "${ENGINES:?Set ENGINES and run ./fetch-engines.sh first}"
export CMAKE_BUILD_PARALLEL_LEVEL="${CMAKE_BUILD_PARALLEL_LEVEL:-${JOBS:-3}}"
for abi in ${ABIS:-arm64-v8a x86_64 armeabi-v7a x86}; do
 for engine in ${TYPES:-llama sd}; do
  if [[ "$engine" == sd && ( "$abi" == x86 || "$abi" == armeabi-v7a ) ]]; then continue; fi
  path="$PWD/build/$abi/$engine"
  mkdir -p "$path"
  extra=()
  if [[ $abi != host ]]; then
    if [[ ! -f "${ANDROID_NDK_HOME:-}/build/cmake/android.toolchain.cmake" ]]; then
      echo "Android NDK r27c が見つかりません。ANDROID_NDK_HOME に展開先を設定してください。" >&2
      exit 1
    fi
    extra=(-DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" -DANDROID_ABI="$abi" -DANDROID_PLATFORM=android-28 -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON)
  fi
  cmake -DNAGI_VULKAN=OFF -S native -B "$path" -G Ninja -DENGINE="$engine" -DENGINES="$ENGINES" -DCMAKE_BUILD_TYPE=Release "${extra[@]}"
  cmake --build "$path" --target "nagi_$engine" -j"${JOBS:-3}"
  if [[ ${NAGI_VULKAN:-ON} == ON && ( $abi == arm64-v8a || $abi == x86_64 ) ]]; then
    cmake -DNAGI_VULKAN=ON -S native -B "$path-vk" -G Ninja -DENGINE="$engine" -DENGINES="$ENGINES" -DCMAKE_BUILD_TYPE=Release "${extra[@]}"
    cmake --build "$path-vk" --target "nagi_$engine" -j"${JOBS:-3}"
  fi
 done
done
