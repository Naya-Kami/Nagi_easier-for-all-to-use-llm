#!/usr/bin/env bash
set -euo pipefail
: "${QWEN:?Set QWEN to the destination path of Qwen3-0.6B-Q4_K_M.gguf}"
mkdir -p "$(dirname "$QWEN")"
# The mirror splits the pinned Unsloth weights. Extract bytes only, no npm lifecycle scripts.
tmp=$(mktemp "${QWEN}.XXXXXXXX")
for i in {1..5}; do
  p="tripilot-model-qwen-part-$i"
  curl -fsSL --retry 3 "https://registry.npmjs.org/$p/-/$p-0.1.0-alpha.1.tgz" | tar xOz package/artifacts/weights.part >> "$tmp"
done
echo "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a  $tmp" | sha256sum -c -
mv "$tmp" "$QWEN"
