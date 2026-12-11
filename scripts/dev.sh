#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v cargo-watch >/dev/null 2>&1; then
  echo "cargo-watch is required: cargo install cargo-watch" >&2
  exit 1
fi

exec cargo watch \
  --delay 0.2 \
  --watch src \
  --watch templates \
  --watch static \
  --watch data \
  --watch Cargo.toml \
  --watch rust-toolchain \
  --ignore 'data/*.db*' \
  --exec run
