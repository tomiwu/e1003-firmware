#!/usr/bin/env bash
# Unit tests for the Sandcastle merge-verdict helpers. No network, no git writes.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
TSX="${TSX:-}"
if [ -z "$TSX" ]; then
  for c in "$ROOT/node_modules/.bin/tsx" /workspace/e1003-firmware-loop/node_modules/.bin/tsx; do
    [ -x "$c" ] && TSX=$c && break
  done
fi
[ -n "$TSX" ] || { echo "tsx is missing" >&2; exit 1; }
VERDICT_TEST=1 exec "$TSX" .sandcastle/main.mts
