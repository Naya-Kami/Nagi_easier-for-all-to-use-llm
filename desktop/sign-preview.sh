#!/usr/bin/env bash
set -euo pipefail
dir=${1:?Specify the preview package directory}
key=${NAGI_PREVIEW_KEY_DIR:?Set the Windows preview key directory}
cert="$(dirname "$0")/win/preview.crt"
test -f "$dir/Nagi 試験版.exe"
tmp=$(mktemp -d "$dir/.sign-XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
for exe in "$dir"/*.exe; do
  out="$tmp/${exe##*/}"
  osslsigncode sign -certs "$cert" -key "$key/key.pem" -readpass "$key/pass" \
    -h sha256 -n 'Nagi Preview' -in "$exe" -out "$out"
  osslsigncode verify -CAfile "$cert" -in "$out"
done
mv -- "$tmp"/*.exe "$dir/"
