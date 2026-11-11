# e1003-firmware

Rust firmware for the Seeed reTerminal E1003 (ESP32-S3, 10.3 inch IT8951 e-paper, 1872x1404, 16 grey levels).
The device shows a family calendar. The device renders all pixels. It pulls calendar data as JSON from a home server on the LAN.

## Repository visibility
This repository will be PUBLIC. It stays private until the privacy guard is tested (PRD D23).
The repository never contains personal or family data, LAN addresses, account numbers or secrets. Test data is invented.
Privacy guard: `scripts/privacy-scan.sh` (CI job `privacy`).
Pre-commit (fast, seconds): `.githooks/pre-commit` runs `scripts/privacy-scan.sh --staged`, then `cargo fmt --check` and Clippy on touched Rust only.
Pre-push (full local CI): `.githooks/pre-push` runs `scripts/ci-local-gate.sh` for each tip SHA (SHA-keyed green cache). A red result blocks the push. Branch deletes skip the gate.
Install with `scripts/install-hooks.sh` (sets `core.hooksPath=.githooks` on the common repo config so worktrees inherit it). `scripts/start-loop.sh` runs the installer. Do not use `git commit --no-verify` or `git push --no-verify`.

## Licence
Open item: the owner chooses the licence (proposed: MIT). Third-party parts keep their licences (see `THIRD_PARTY.md`, created in issue 001):
fonts DM Sans and IBM Plex Serif (SIL OFL 1.1), crates (MIT / Apache-2.0 / Zlib).
The display driver `it8951-driver` is a clean-room implementation (see `docs/adr/0002-own-driver-clean-room.md`).

## Start here
- `docs/PRD.md` - product requirements and decisions.
- `docs/overview.md` - architecture overview.
- `GLOSSARY.md` - terms.
- `docs/issues/INDEX.md` - the planned issues.
- `docs/MIGRATION-GATES.md` - gates from ESPHome (production) to this Rust firmware, plus the Kalendarz Rodzinny parity list.
- `AGENTS.md` - process rules for agents. `standards/rust.md` - coding standards. `ARCHITECTURE.md` - diagrams.
