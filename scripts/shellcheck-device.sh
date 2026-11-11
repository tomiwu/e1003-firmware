#!/usr/bin/env bash
# Runs shellcheck on scripts/device/ and on the issue-133 parts of fw/provision/make-nvs.sh.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHELLCHECK_VERSION="0.10.0"

resolve_shellcheck() {
  local sc="${SHELLCHECK:-shellcheck}"
  if [ "$sc" != shellcheck ]; then
    command -v "$sc" >/dev/null 2>&1 || {
      echo "shellcheck-device: SHELLCHECK is not a runnable command: $sc" >&2
      return 1
    }
    printf '%s\n' "$sc"
    return 0
  fi
  if command -v shellcheck >/dev/null 2>&1; then
    printf '%s\n' shellcheck
    return 0
  fi
  local arch tarball bin cache
  arch=$(uname -m)
  case "$arch" in
    x86_64) tarball="shellcheck-v${SHELLCHECK_VERSION}.linux.x86_64.tar.xz" ;;
    aarch64 | arm64) tarball="shellcheck-v${SHELLCHECK_VERSION}.linux.aarch64.tar.xz" ;;
    *)
      echo "shellcheck-device: no shellcheck and unsupported arch $arch" >&2
      return 1
      ;;
  esac
  cache="${XDG_CACHE_HOME:-$HOME/.cache}/e1003"
  bin="$cache/shellcheck-v${SHELLCHECK_VERSION}/shellcheck"
  if [ ! -x "$bin" ]; then
    mkdir -p "$cache"
    local tmp extract
    tmp=$(mktemp -d)
    extract="$tmp/shellcheck-v${SHELLCHECK_VERSION}"
    curl -fsSL "https://github.com/koalaman/shellcheck/releases/download/v${SHELLCHECK_VERSION}/$tarball" |
      tar -xJ -C "$tmp"
    mkdir -p "$(dirname "$bin")"
    cp "$extract/shellcheck" "$bin"
    chmod +x "$bin"
    rm -rf "$tmp"
  fi
  printf '%s\n' "$bin"
}

SC=$(resolve_shellcheck)
"$SC" "$ROOT/scripts/device/"*.sh "$ROOT/fw/provision/make-nvs.sh"
