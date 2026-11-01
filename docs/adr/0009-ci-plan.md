# ADR 0009: CI plan
Status: Proposed. Date: 2026-11-01.
## Decision
GitHub Actions, all jobs required for merge (branch protection):
1. `fmt`: `cargo fmt --all --check` (host workspace and fw).
2. `clippy`: `cargo clippy --workspace --all-targets -- -D warnings` (pedantic set in workspace lints).
3. `test`: `cargo test --workspace` + `cargo llvm-cov` 0.6.x, minimum 80 % lines for driver and core.
4. `deny`: `cargo deny check` (licences, bans, advisories, sources) and `cargo audit`.
5. `xtensa-build`: container `espressif/idf-rust` (tag pinned in issue 001 after a check; fallback own image), `cargo build --release` in `fw/`, `espflash save-image`, size check, upload artifact.
6. `privacy`: `scripts/privacy-scan.sh` (gitleaks 8.28.0 pinned + `scripts/privacy-patterns.txt` + family names from the secret `E1003_PRIVACY_NAMES` + fixture marker check). Required. It fails in CI when the name secret is empty.
No skip-if-missing steps. No network service in tests. Toolchain versions pinned in `rust-toolchain.toml`.
## Consequences
While private, the repo uses paid minutes over the free quota; after it is public (D23), Actions minutes are free. The xtensa job is cached.
