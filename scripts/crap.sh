#!/usr/bin/env bash
set -euo pipefail
LIMIT="${CRAP_LIMIT:-4}"
echo "PROJECT: scripts/crap.sh is not set up. Limit: CRAP < $LIMIT." >&2
exit 1
