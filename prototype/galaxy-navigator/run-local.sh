#!/usr/bin/env bash
# run-local.sh — serve the Galactic Navigator prototype over HTTP.
set -Eeuo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "$0")" && pwd)"
HOST="$(printenv HOST 2>/dev/null || printf '127.0.0.1')"
PORT="$(printenv PORT 2>/dev/null || printf '8080')"

if ! command -v python3 >/dev/null 2>&1; then
  printf 'ERROR: python3 is required to serve this static prototype.\n' >&2
  exit 1
fi

printf 'Starting Galactic Navigator at http://%s:%s\n' "$HOST" "$PORT"
printf 'Press Ctrl+C to stop.\n'
cd "$SCRIPT_DIR"
exec python3 -m http.server "$PORT" --bind "$HOST"
