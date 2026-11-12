#!/usr/bin/env bash
# Precommit: the same gates as CI (.github/workflows/ci.yml). Every tool is required.
# The xtensa build runs only when E1003_XTENSA=1 (it needs espup and ESP-IDF 5.5).
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== ci-local tests"; scripts/test-ci-local.sh
echo "== ci-local merge-gate record tests"; scripts/test-ci-local-merge-gate.sh
echo "== pre-commit hook tests"; scripts/test-precommit-hook.sh
echo "== pre-push hook tests"; scripts/test-prepush-hook.sh
echo "== privacy"; scripts/privacy-scan.sh
echo "== fmt"
cargo fmt --all --check
rustfmt --edition 2024 --check fw/e1003-fw/src/main.rs fw/e1003-fw/build.rs
echo "== clippy"; cargo clippy --workspace --all-targets -- -D warnings
echo "== test (coverage >= 80 % lines)"
cargo llvm-cov --workspace --fail-under-lines 80 --summary-only
scripts/test-fw-host.sh
echo "== device scripts"
scripts/test-device-scripts.sh
echo "== shellcheck (device scripts)"
scripts/shellcheck-device.sh
echo "== deny"
scripts/ensure-rustsec-db.sh
scripts/fetch-fw-crates.sh
cargo deny --offline check
cargo deny --offline --manifest-path fw/e1003-fw/Cargo.toml --config deny.toml check
echo "== audit"
cargo audit --no-fetch --deny warnings
cargo audit --no-fetch --deny warnings --file fw/e1003-fw/Cargo.lock
if command -v actionlint >/dev/null; then echo "== actionlint"; actionlint; else
  echo "actionlint is not installed (pinned 1.7.12 required)"; exit 1; fi
if [ "${E1003_XTENSA:-0}" = "1" ]; then
  echo "== xtensa build"
  # shellcheck disable=SC1091
  . "$HOME/export-esp.sh"
  (cd fw/e1003-fw && cargo build --release --locked && cargo clippy --release --locked -- -D warnings)
  (cd fw/e1003-fw && ESP_IDF_SDKCONFIG_DEFAULTS="sdkconfig.defaults;sdkconfig.self-check" \
    CARGO_TARGET_DIR=target/self-check cargo build --release --locked)
  mkdir -p out
  cp fw/e1003-fw/target/xtensa-esp32s3-espidf/release/e1003-fw out/e1003-fw.elf
  espflash save-image --chip esp32s3 --flash-size 16mb \
    fw/e1003-fw/target/xtensa-esp32s3-espidf/release/e1003-fw out/e1003-fw.bin
  cargo run --quiet -p xtask -- size --max 4MiB out/e1003-fw.bin
  ver=$(sed -n 's/^version = "\(.*\)"/\1/p' fw/e1003-fw/Cargo.toml | head -n1)
  cargo run --quiet -p xtask -- release out/e1003-fw.bin "$ver"
fi
echo "precommit OK"
