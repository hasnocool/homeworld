#!/usr/bin/env bash
# run-native.sh — launch the native Bevy Galactic Navigator demo.
set -Eeuo pipefail
SCRIPT_DIR="$(cd -- "$(dirname -- "$0")" && pwd)"
cd "$SCRIPT_DIR"
if ! command -v cargo >/dev/null 2>&1; then
  printf 'ERROR: Rust/Cargo is not installed. Install the current stable Rust toolchain first.\n' >&2
  exit 127
fi
printf 'Launching Galactic Navigator (native Bevy renderer)...\n'
exec cargo run --release
