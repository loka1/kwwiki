#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v watchexec >/dev/null 2>&1; then
  echo "watchexec is required: https://github.com/watchexec/watchexec" >&2
  exit 1
fi

exec watchexec \
  --restart \
  --watch src \
  --watch templates \
  --watch static \
  --watch Cargo.toml \
  --watch rust-toolchain.toml \
  --exts rs,toml,html,css \
  -- cargo run
