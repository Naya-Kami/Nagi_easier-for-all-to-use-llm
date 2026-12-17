#!/usr/bin/env bash
# Pinned source snapshots, no repository credentials or build-time API keys.
set -euo pipefail
: "${ENGINES:?Set ENGINES to an absolute directory}"
mkdir -p "$ENGINES"
fetch_source() {
 local path=$1 repo=$2 ref=$3 digest=$4
 local archive="$ENGINES/${path//\//-}.tgz"
 mkdir -p "$ENGINES/$path"
 curl -fLsS --retry 3 "https://codeload.github.com/$repo/tar.gz/$ref" -o "$archive"
 echo "$digest  $archive" | sha256sum -c -
 tar xzf "$archive" --strip-components=1 -C "$ENGINES/$path"
}
fetch_source llama ggml-org/llama.cpp refs/tags/b6500 f2a188b194f25178460eecda7a7619b34d0b53421588faa2e6f0287a96674f28
fetch_source sd leejet/stable-diffusion.cpp refs/tags/master-1254-25168e5 97c15c843509883b5b7097850fd0f0ec02df1bacb8c2963907193e36f57ef0f5
fetch_source sd/ggml leejet/ggml 5db9ef67837ac4595b7d1470ef8070bf6c69b0f3 9b750f9b93c1ff1e56f5d0d02a96d6800f8508601e53404b30d16f99e1b0f9f2
