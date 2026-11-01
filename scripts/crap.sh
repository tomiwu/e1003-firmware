#!/usr/bin/env bash
# CRAP gate. Replace the body with the project command (see standards/<language>.md).
# The script must exit with a code that is not 0 when a unit has CRAP >= LIMIT,
# and also when it analyzed 0 units (crap4s rule: an empty report is a failure).
set -euo pipefail
LIMIT="${CRAP_LIMIT:-4}"
echo "PROJECT: scripts/crap.sh is not set up. Limit: CRAP < $LIMIT." >&2
exit 1
