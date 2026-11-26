#!/usr/bin/env bash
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
VERDICT_TEST=1 "$TSX" .sandcastle/main.mts
"$TSX" .sandcastle/loop-policy-test.mts
"$TSX" .sandcastle/loop-events-test.mts
scripts/test-stop-gate.sh
