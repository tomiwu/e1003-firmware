#!/usr/bin/env bash
# Merge-gate check: refuse unless a durable green ci-local record exists for the exact SHA.
# Lives in the merge script path (not a Git hook), so --no-verify cannot skip it (issue 185).
# Usage: scripts/ci-local-merge-check.sh <full-sha>
# Exit 0 = green record present; non-zero = refuse merge. Does not call gh pr merge.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=/dev/null
. "$ROOT/scripts/ci-local-record.sh"

if [ -z "${1:-}" ]; then
  echo "usage: ci-local-merge-check.sh <full-sha>" >&2
  exit 2
fi

check_green_record "$1"
exit $?
