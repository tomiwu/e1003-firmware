#!/usr/bin/env bash
# Precommit: format, lint, host tests. The xtensa build is optional (set E1003_XTENSA=1).
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== privacy"; scripts/privacy-scan.sh
echo "== fmt";    cargo fmt --all --check
echo "== clippy"; cargo clippy --workspace --all-targets -- -D warnings
echo "== test";   cargo test --workspace
if command -v cargo-deny >/dev/null; then echo "== deny"; cargo deny check; fi
if [ "${E1003_XTENSA:-0}" = "1" ]; then
  echo "== xtensa build"
  (cd fw/e1003-fw && cargo fmt --check && cargo build --release)
fi
echo "precommit OK"
