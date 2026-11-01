# Rust standards (e1003-firmware)

Sources: template `tomiwu/project-blueprint` standards/rust.md (local clone b9f94f6) and the former docs/CODING_STANDARDS.md of this repo. Where they differ, the project rules below win, and docs/REVIEW-architecture.md lists the difference.

## Template rules
### Tools
- Format: `cargo fmt --check`.
- Lint: `cargo clippy --all-targets -- -D warnings`. Add `#![forbid(unsafe_code)]` to binaries and libraries.
- Tests: unit tests and integration tests with `cargo test`. Test data in `fixtures/`.
- Coverage: `cargo llvm-cov`.
- Complexity: `rust-code-analysis-cli`.
- CRAP: a small tool (`tools/crap`) joins complexity and coverage per function. Limit: CRAP < 4. Print the score in the CI job summary.

### CI jobs
| Job | Command |
|---|---|
| format | `cargo fmt --check` |
| lint | `cargo clippy --all-targets -- -D warnings` |
| test | `cargo test` |
| crap | `cargo llvm-cov` + `rust-code-analysis-cli` + `tools/crap` (fails on CRAP >= 4) |

Containerfile: add rustup with `rustfmt`, `clippy`, `llvm-tools-preview`, and `cargo-llvm-cov`.

### Code rules
- No `unsafe`.
- Secrets come from environment variables. Never log them.
- Tests do not use the network. Use fixtures.

## Project rules
### General
- Rust edition 2024. Host toolchain: stable 1.99.1 or newer. Firmware toolchain: `esp` (espup), pinned.
- `cargo fmt` default style. `rustfmt.toml`: `max_width = 100`.
- Workspace lints (`[workspace.lints]`): `clippy::pedantic = warn` (CI uses `-D warnings`), `unsafe_code = forbid` in driver and core, `missing_docs = warn` for public items in the driver.
  Allowed exceptions (per item, with a comment): `clippy::cast_possible_truncation` where the range is checked, `clippy::module_name_repetitions`.

### Separation of concerns
- `it8951-driver`: protocol only. No board pins, no logging framework, no alloc.
- `e1003-core`: pure logic. No I/O, no clock, no random. Time, data and inputs come in as values.
- `e1003-fw`: side effects only (edges). Keep functions thin; move decisions into core.
- Dependencies come in as generic parameters with embedded-hal 1.0 traits (`SpiBus`, `OutputPin`, `InputPin`, `DelayNs`) or small own traits (`Clock`, `Store`, `HttpGet`) so tests can use fakes.

### Errors
- No `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, indexing that can panic, or `as` casts that can truncate without a check in `it8951-driver` and `e1003-core`. Clippy: `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `todo` = deny in those crates. Tests may use `unwrap`.
- Typed errors: no_std enums, `thiserror`-style (`core::fmt::Display` + `core::error::Error`), one enum per module boundary, generic over the bus error: `Error<E> { Spi(E), Pin, BusyTimeout { stage: Stage }, ... }`.
- `e1003-fw`: one top-level handler logs the error, shows the error state on screen if possible, then goes to deep sleep. Never a reboot loop.

### Data
- Domain types are structs and enums (`Child`, `Event`, `Month`, `Area`, `Mode`). No stringly typed values after parse.
- Integer pixel geometry with `u16`/`i32` and checked conversions.
- No global mutable state in core. RTC memory state is a plain struct the fw crate saves/loads.

### Tests
- Every public function in core and driver has tests. Driver: golden SPI sequences with the recording mock. Core: unit tests + snapshot PNGs in `e1003-sim`.
- Property tests with `proptest` 1.x for packing, alignment, parser round-trip.
- Golden PNG update only with `UPDATE_SNAPSHOTS=1`. Review every changed PNG.
- Coverage >= 80 % lines for driver and core.

### Logging
- fw: `log` crate, `esp_idf_svc::log`. Never log titles, locations, QR data, tokens or Wi-Fi data. Log counts and sizes only.

### Project process rules (from the former CLAUDE.md)
- Read `docs/PRD.md`, `docs/overview.md`, `ARCHITECTURE.md`, this file and the ADRs before you write code.
- Run `scripts/precommit.sh` before each commit. It must pass.
- Do not use web search. Exact versions are in the issue.
- Do not copy code from repos without a licence (koosoli ESPHome driver and its copy in e1003-calendar). See ADR 0002.
- Keep a PR at about 500 changed lines or less (golden files and generated atlases excluded).
- Do not lower the coverage limit.
