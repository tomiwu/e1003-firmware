# Core: QR bit matrix render and payment views

Order: 016. Size: M.

Labels: `needs-validation`, `priority: high`

Blocked by #15

## Tool versions
Versions: stable Rust 1.99.1, edition 2024, embedded-graphics 0.8.2, embedded-graphics-core 0.4.0, image 0.25 (sim only).

## Task
Parse QR block (ADR 0005 proposal: size N 21..177, rows base64 row-major MSB first). Render with 4-module quiet zone, integer module size to fit 360 px (slot) or 540 px (full column). Payment card: QR, Skip »|, "Paid" hold button (hand in ring, progress), list of 7 days (max 2 rows) view. Test data: INVENTED QR matrix (e.g. encoding "TEST-ONLY 0000") generated in the test with qrcodegen-no-heap 1.8.0 as dev-dependency only. Never real bank data.

## Acceptance criteria
- [ ] Decoded image of the snapshot reads back the invented payload (test with rqrr 0.x dev-dependency).
- [ ] Bad matrix -> typed error, slot shows quote.

## Test plan
- Unit + snapshot. tomiwu checks that a phone scans the HW photo (needs-validation).

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
