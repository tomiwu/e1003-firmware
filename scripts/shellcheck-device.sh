#!/usr/bin/env bash
# Runs shellcheck on scripts/device/ and on the issue-133 parts of fw/provision/make-nvs.sh.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SC="${SHELLCHECK:-shellcheck}"
if ! command -v "$SC" >/dev/null 2>&1; then
  echo "shellcheck-device: shellcheck is not installed (set SHELLCHECK to a binary path)" >&2
  exit 1
fi
"$SC" "$ROOT/scripts/device/"*.sh "$ROOT/fw/provision/make-nvs.sh"
