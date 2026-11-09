# ADR 0009: CI plan
Status: Accepted (issue 001). Date: 2026-11-09.

## Decision
GitHub Actions in `.github/workflows/ci.yml`. The job id is also the check name. Branch protection requires all 8 jobs:

1. `format`: `cargo fmt --all --check` (host workspace) and `rustfmt --check` on the fw crate files.
2. `lint`: `cargo clippy --workspace --all-targets -- -D warnings`. Workspace lints: `clippy::pedantic`, `clippy::cognitive_complexity` (threshold 10 in `clippy.toml`). Driver and core also deny `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `todo`.
3. `test`: `cargo llvm-cov --workspace --fail-under-lines 80` (cargo-llvm-cov 0.9.1). Then `scripts/test-fw-host.sh` runs the host unit tests of the pure fw modules.
4. `deny`: `cargo deny check` (licences, bans, advisories, sources; cargo-deny 0.20.2) and `cargo audit --deny warnings` (cargo-audit 0.22.2).
5. `build-xtensa`: espup 0.19.0 installs the esp toolchain 1.97.0.0 (cached). esp-idf-sys downloads ESP-IDF v5.5 into `fw/e1003-fw/.embuild` (cached). Then `cargo build --release --locked`, `cargo clippy --release -- -D warnings`, `espflash save-image --chip esp32s3`, `xtask size --max 4MiB`, and upload of the image artifact.
6. `actionlint`: actionlint 1.7.12 (pinned) on all workflow files.
7. `privacy`: `scripts/privacy-scan.sh` (gitleaks 8.28.0 pinned, `scripts/privacy-patterns.txt`, family names from the secret `E1003_PRIVACY_NAMES`, fixture marker check). It fails in CI when the name secret is empty.
8. `secrets`: gitleaks 8.28.0 on the full git history.

`scripts/precommit.sh` runs the same gates locally. The xtensa build runs only when `E1003_XTENSA=1`.

### No CRAP gate for Rust
The template asks for a CRAP gate (`rust-code-analysis-cli` + `tools/crap`, CRAP < 4). This project does not use it. Reason: no maintained CRAP tool exists for Rust, and a home-made tool adds code that itself needs tests. The project uses two gates in its place:
- Coverage: at least 80 % lines on the host workspace (job `test`).
- Complexity: `clippy::cognitive_complexity` with threshold 10, as an error through `-D warnings` (job `lint`).
`scripts/crap.sh` from the template is not called by CI.

No skip-if-missing steps: a missing tool, file or secret is a failure. No network service in tests. Toolchain versions are pinned in `rust-toolchain.toml` (host 1.99.1) and in the workflow (esp 1.97.0.0). The workspace `rust-version` is 1.97, so that the esp toolchain can build the driver crate.

## Consequences
While private, the repo uses paid minutes over the free quota; after it is public (D23), Actions minutes are free. The first `build-xtensa` run is slow (ESP-IDF download and build); later runs use the cache.
