# Repo, CI, branch protection

Order: 001. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by: none

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev). cargo-deny 0.18.x, cargo-audit 0.21.x, cargo-llvm-cov 0.6.x, espup 0.15.x. Container: espressif/idf-rust (check tag for esp32s3 + ESP-IDF v5.5; else own Dockerfile in `ci/`).

## Task
Create the workspace skeleton (ADR 0008): `crates/it8951-driver`, `crates/e1003-core`, `crates/e1003-sim`, `xtask`, `fw/e1003-fw` (hello world on esp-idf-svc that logs one line). Add `rust-toolchain.toml` files, `rustfmt.toml`, `[workspace.lints]` from standards/rust.md, `deny.toml` (allow MIT, Apache-2.0, Zlib, BSD-3-Clause, Unicode-3.0, OFL-1.1 for assets), `THIRD_PARTY.md`. Add `.github/workflows/ci.yml` with jobs fmt, clippy, test (with llvm-cov >= 80 %), deny (deny + audit), privacy (`scripts/privacy-scan.sh`, already in the repo; keep it unchanged), xtensa-build (build, `espflash save-image --chip esp32s3`, size check by `xtask size --max 4MiB`, upload artifact). Owner bot (not the loop) sets branch protection: all 6 jobs required, force-push off, squash merge only.

## Acceptance criteria
- [ ] Job `privacy` runs on every PR and is a required check. A test PR with an invented `192.168.x.x` line fails it.
- [ ] Owner bot sets the repo secret `E1003_PRIVACY_NAMES` (masked field from Tomasz).
- [ ] All 5 CI jobs pass on main.
- [ ] `scripts/precommit.sh` passes locally.
- [ ] No job has a skip-if-missing step.
- [ ] Branch protection active (checked with `gh api`).

## Test plan
- Push a branch with a fmt error: CI fmt job fails.
- Push a clean branch: all jobs green.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
