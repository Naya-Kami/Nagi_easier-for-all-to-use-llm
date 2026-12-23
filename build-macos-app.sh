#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
for cmd in git cmake ninja cargo clang; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "必要なツールが見つかりません: $cmd" >&2
    echo "Xcode Command Line Tools（xcode-select --install）、Homebrew（brew install cmake ninja）、Rust（rustup）を用意してください。" >&2
    exit 1
  fi
done
exec ./desktop/build-macos.sh
