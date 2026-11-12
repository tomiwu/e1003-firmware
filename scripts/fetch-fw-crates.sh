#!/usr/bin/env bash
# Download crates.io deps for fw/e1003-fw so cargo-deny and cargo-audit can run offline.
# The fw crate pins the esp toolchain; use the host stable toolchain for fetch only.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUSTUP_TOOLCHAIN=stable cargo fetch --locked --manifest-path "$ROOT/fw/e1003-fw/Cargo.toml"
