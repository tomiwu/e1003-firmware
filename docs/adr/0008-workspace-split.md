# ADR 0008: Workspace split
Status: Proposed. Date: 2026-11-01.
## Decision
Cargo workspace, resolver 3, edition 2024:
- `crates/it8951-driver` no_std, no alloc.
- `crates/e1003-core` no_std + alloc.
- `crates/e1003-sim` host only (image 0.25 for PNG).
- `fw/e1003-fw` std, own `rust-toolchain.toml` (channel `esp`) and `.cargo/config.toml` (target `xtensa-esp32s3-espidf`). Excluded from the host workspace so `cargo test` on stable works.
- `xtask` host helper (fonts, image size check).
## Consequences
Host CI runs on stable Rust without the esp toolchain. Firmware CI job runs in a container.
