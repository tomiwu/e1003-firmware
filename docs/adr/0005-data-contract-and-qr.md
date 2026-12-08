# ADR 0005: JSON data contract and QR bit matrix
Status: Proposed. Date: 2026-11-01.
## Context
Server `e1003-server` (repo tomiwu/e1003-calendar, owner Kalendarz Rodzinny) serves `GET http://<home-server>:<port>/data.json?month=YYYY-MM` and `/healthz`. Plain HTTP, LAN only, no auth, no ETag, server cache 10 min. Body <= 16384 bytes, compact JSON.
Fields today: `month` (YYYY-MM), `events[]` (`date` YYYY-MM-DD, `start` HH:MM, `end` HH:MM, `all_day`, `title` 1-120 chars, `child` "M"|"A", `location`? 1-80), `stale`?, `_note`?. Local Warsaw time strings without offset. Sorted by date then start. All-day events have start 00:00 and come first. Multi-day events are one event per day. One month per request.
Planned (names not final): `widgets` object (`weather`, `quote`, `payments`, each with `version`, `updated_at`, hash), third child letter "T", QR bit matrix made by the server.
## Decision
- Typed parser in `e1003-core` with serde + serde_json (alloc). Unknown fields are ignored. Unknown `child` values parse to `Child::Other` and draw no mark (contract rule).
- Contract version: the firmware reads optional field `v` (integer). Missing = 1. If `v` > supported major, the firmware shows the cache with the stale icon and logs the error. Kalendarz Rodzinny is asked to add `v` (open item 9).
- Body larger than 16384 bytes is rejected before parse.
- Each widget block is optional. A widget that fails to parse is dropped alone; the calendar still shows.
- QR: the device renders a bit matrix, never an image. Proposed encoding (to agree with Kalendarz Rodzinny): `{"size": N, "rows": ["<base64 of row-major bits, MSB first, rows padded to bytes>"]}` without quiet zone; the device adds a 4-module quiet zone and scales modules to whole pixels.
- Contract tests use invented copies of the server fixtures in `e1003-core/tests/fixtures/`.
## Update 2026-12-08 (issue 342): QR from the server
The server (`tomiwu/e1003-calendar`, `docs/data-contract.md`, section Payments) sends the QR in the `payments` block, not in an item:
`payments.qr = {"size": N, "bits": "<hex>"}`. `bits` has `N * N` modules, row by row, with no row padding, first module in the top bit of a byte, as hex. A set bit is a dark module. The QR is for the first payment that is due today or overdue. The server lists overdue payments first.
- The device reads `payments.qr` and gives it to the first `pending` payment (`due` in the server list) that has no QR of its own. `qr_payload` and the base64 `qr` matrix of an item stay valid and win.
- A `qr` that is not valid (wrong size, not hex, wrong byte count) is dropped. The widget warning count goes up by one. The calendar and the payment list stay.
- The 07c card draws the QR with whole-pixel modules and a quiet zone of 4 modules. When the card has no QR, it draws a grey frame with the text "Brak kodu QR" and no black pixel.
- The device never draws a QR for test data from a live source (issue 217). That rule did not change.
- Live QR data stays blocked by tomiwu/automations#301 (gates a, b, c) and tomiwu/e1003-calendar#243.

## Consequences
Old firmware survives new fields. Bank data format stays on the server.
