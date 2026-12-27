#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
: "${ENGINES:?Path to pinned engine sources}"
engine=${1:-llama}
dir=${2:-build/host/$engine}
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
c++ -std=c++17 -O2 -Inative tests/network.cpp -o "$out/addresses"
"$out/addresses"
cc -O2 -c native/wifi/monocypher.c -o "$out/crypto.o"
c++ -std=c++17 -O2 -DNAGI_WIFI_TEST -Inative -I"$ENGINES/$engine/ggml/include" \
    tests/wifi.cpp native/wifi/wifi.cpp "$out/crypto.o" -L"$dir/core/ggml/src" \
    -lggml-cpu -lggml-base -lpthread -ldl -o "$out/check"
# Start a second, independent helper. When testing SD, optionally use the
# actual chat engine as the helper, matching the installed application.
helper="$out/check"
if [[ $engine == sd && -n ${3:-} ]]; then
    helper="$out/llama-helper"
    c++ -std=c++17 -O2 -DNAGI_WIFI_TEST -Inative -I"$ENGINES/llama/ggml/include" \
        tests/wifi.cpp native/wifi/wifi.cpp "$out/crypto.o" -L"$3/core/ggml/src" \
        -lggml-cpu -lggml-base -lpthread -ldl -o "$helper"
fi
coproc SUPPORT { exec "$helper" --helper; }
pid=$SUPPORT_PID
printf 'start 127.0.0.2 64\ncode\n' >&"${SUPPORT[1]}"
read -r status_json <&"${SUPPORT[0]}"
[[ $status_json == *'"host":"127.0.0.2"'* ]]
read -r code <&"${SUPPORT[0]}"
[[ $code =~ ^127\.0\.0\.2/[0-9]{6}$ ]]
NAGI_TEST_SECOND="$code" "$out/check"
printf 'status\n' >&"${SUPPORT[1]}"
read -r status_after <&"${SUPPORT[0]}"
# Three concurrent shares plus the failed first helper's last share.
[[ $status_after == *'"products":4'* ]]
NAGI_TEST_RECONNECT="$code" "$out/check"
input=${SUPPORT[1]}
exec {input}>&-
wait "$pid"
