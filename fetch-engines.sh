#!/usr/bin/env bash
# Pinned source snapshots, no repository credentials or build-time API keys.
set -euo pipefail
: "${ENGINES:?Set ENGINES to an absolute directory}"
for tool in curl tar; do
 command -v "$tool" >/dev/null || { echo "Install $tool before fetching Nagi engines." >&2; exit 1; }
done
mkdir -p "$ENGINES"
fetch_source() {
 local path=$1 repo=$2 ref=$3 digest=$4
 local archive="$ENGINES/${path//\//-}.tgz"
 curl -fLsS --retry 3 "https://codeload.github.com/$repo/tar.gz/$ref" -o "$archive"
 if command -v sha256sum >/dev/null 2>&1; then
  echo "$digest  $archive" | sha256sum -c -
 else
  # Stock macOS ships shasum.
  echo "$digest  $archive" | shasum -a 256 -c -
 fi
 mkdir -p "$ENGINES/$path"
 tar xzf "$archive" --strip-components=1 -C "$ENGINES/$path"
}
fetch_source llama ggml-org/llama.cpp refs/tags/v1.2.0 37b7738ab4410424bc0534720c39b9cfd0157f2ee99f971b2428f512c386f895
fetch_source sd leejet/stable-diffusion.cpp refs/tags/master-1254-25168e5 97c15c843509883b5b7097850fd0f0ec02df1bacb8c2963907193e36f57ef0f5
fetch_source sd/ggml leejet/ggml 5db9ef67837ac4595b7d1470ef8070bf6c69b0f3 9b750f9b93c1ff1e56f5d0d02a96d6800f8508601e53404b30d16f99e1b0f9f2
