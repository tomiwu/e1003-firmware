#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUSTUP_TOOLCHAIN=stable cargo fetch --locked --manifest-path "$ROOT/fw/e1003-fw/Cargo.toml"
