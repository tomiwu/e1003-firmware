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

## Update 2026-12-28 (issue 342): payment QR rules of the contract of 2026-12-28
- The device prefers `payments.items[].qr_payload` (unchanged ZBP text, UTF-8, ECC L, at most 160 characters). The encoder supports versions 1 to 20. 160 characters fit, also with Polish letters (2 bytes each in UTF-8).
- The block-level `payments.qr` matrix stays as a fallback. It is no longer attached at parse time. It is stored in `Widgets::payments_qr`. The old rule (first pending item without a QR) could give the matrix to the wrong payment.
- The block matrix has no item reference. The device draws it only when exactly one open payment is due today or overdue and that payment has no QR of its own. When more than one such payment exists, the matrix is not drawn.
- Proposed field: `payments.qr.item`, the 0-based index in `payments.items` of the payment that the matrix belongs to. When the server sends it, the device uses it. The item must be open and must have no QR of its own.
- Default display: the left column shows the first open payment, due today or overdue, that has a QR, in due order (overdue first, then by due date). If no such payment has a QR, it shows the first open payment due today or overdue, without a QR. So the QR, the name, the amount and the due date belong to the same payment.
- An opened payment card (07c or slot card) shows the QR of that payment only.
- `due: null` or a missing `due` is valid. The device does not invent a date. It shows "Brak terminu", or "Brak terminu MM.YYYY" when the item has `month`. A payment without a due date is not due now and not overdue. It sorts last. Days 29 to 31 are valid.
- `amount_gr: null` is read as 0. A payment with amount 0 is not open, so it is not listed.
- No QR is drawn when the data is stale (`stale`, `payments.stale`, or the stale icon), or when the device is offline and shows the cached body.
- Proposed field: `payments.items[].qr_valid_until`, UTC ISO 8601 with `Z`. At or after this time the QR is not drawn, also when no new response arrives. The check uses the device clock with minute resolution.
- Decision for a QR without `qr_valid_until`: from a live source it is not drawn, because the device cannot know if it is still valid. From a fixture source it is drawn. The block matrix has no expiry field, so it follows the same rule.
- A new response replaces the whole payments block. A response without a QR leaves no QR on the screen.
- The device adds no payment confirmation action. The logs hold only "present" or "missing" for a QR payload, never the text.
- Live QR codes stay off. Test QR codes from a live source stay hidden (issue 217).

## Update 2026-12-28 (later): agreed device format, unknown amount, local buttons
Kalendarz Rodzinny agreed the device format:
- The server sends `items[].qr_payload` with the unchanged ZBP text. Live data has no block matrix. `payments.qr.item` is not needed for live data. The device keeps the block matrix fallback for old data.
- The server sends `payments.stale` and `items[].qr_valid_until`. Each `qr_payload` comes with `qr_valid_until`, and both are removed together.
- The organizer goes in `title`. `recipient` is the recipient from the ZBP text when a QR is sent, otherwise the organizer.
- The server sends `due: null` and `items[].month`.
- The server sends `amount_gr: null` and keeps the item.

Unknown amount:
- `Payment::amount_gr` is `Option<u64>`. `null` or a missing `amount_gr` is `None` (unknown). A real 0 stays `Some(0)`.
- A pending payment with an unknown amount is open. It is listed, counted and shown as "Kwota nieznana". It never shows a QR, even if it has a `qr_payload` or the block matrix points to it.
- A pending payment with a real 0 is not open, as before.
- The firmware has no sum of amounts. The places that show an amount are the left column, the payment list, the slot preview rows, the slot card and the full card. All of them use `amount_text`, so an unknown amount is never shown as "0,00 zł".
- "Kwota nieznana" uses a font with letters: `PayName` in the left column and on the cards, `CardSub` in the list rows and slot preview rows.
- In the list rows and slot preview rows, the due text moves left when it would overlap the amount text. This also fixes the overlap of "Brak terminu" with an amount.
- The date fonts have no parentheses. So the text of a payment without a due date and with a month is "Brak terminu MM.YYYY", for example "Brak terminu 01.2031".

Recipient line:
- When `recipient` equals `title` (spaces at the ends ignored), the card does not draw the recipient line.

Local buttons:
- For live data, the slot card and the full payment card do not draw the local skip and paid buttons. Their old touch areas do nothing: no mark and no hold.
- Fixture and demo data (`DataSource::Fixture`) keeps the buttons, because this was simple: the choice depends only on the data source.
- Only the dashboard and Telegram confirm a payment.
