# Gate 1: host PNG snapshots against UI spec v6

Status: first result. Language: ASD-STE100.
Related: `docs/MIGRATION-GATES.md` (Gate 1), issue #35.

## What the tests do
- `e1003-sim` renders the full screen (1872x1404, 16 grey levels) from invented fixtures in `crates/e1003-sim/fixtures/`. Each fixture has the `_note` marker.
- The golden PNGs are in `crates/e1003-sim/snapshots/` (`v6_*.png`). `cargo test` compares each render with its golden PNG. One different pixel fails the test and writes a `.diff.png` file.
- The golden update needs `UPDATE_SNAPSHOTS=1`. Look at every changed PNG before you commit it.
- The tap script test (`gate1::day_change_by_touch_leaves_no_residue`) starts on today, taps another day, then taps "Dziś". The sim keeps the old pixels outside the partial rectangles. After each step the panel must equal a full render of the same state. A frame that stays after a day change fails the test. Test `a_partial_that_misses_the_today_button_leaves_a_frame` proves that the check finds such a frame.
- More residue tests: view changes (weather, bio, pager, month), payment list and card, and the full refresh after five partial refreshes.

The v6 comparison is by the numbers of the spec (rectangles, greys, fonts, icons) and by the mock-up pictures of the spec folder, which stays outside this repo. The folder `/workspace/ui-review/widgets-v6/` was not on the build host. The comparison used the read-only mount `/home/agent/ui-spec-v6/`. The date format, the font roles and the icons come from earlier issues and are not changed here.

## Result per state
| State (spec mock-up) | Golden PNG | v6 comparison |
|---|---|---|
| 01 default without payment | `v6_01_default_no_payment.png` | Match for the geometry: top bar line (y110, 4 px), divider (x680, grey 170), month buttons, weekday row, 89x152 cells, today disc (88 px), "Dziś" button, day list rows (132 px), badges M/A/T, "now" row grey, slot line, quote and author row, ⓘ only with a bio. Differences: no birthday cake in the grid (cake data is not in the contract); "now" row has no black 14 px bar (open question O3 of the spec); the quote mark glyph is the core font glyph and looks different from the mock-up. |
| 02 pending QR | `v6_02_pending_qr.png` | Match for the card layout: QR in the slot, status icon with date, title, amount, recipient, skip button and "Zapłacone" button with the hold ring. Difference: the invented QR has 21 modules (12 px in the 360 px box); the spec uses 37 modules and 8 px. The module size follows the fixture. The date has a trailing dot ("10.03."), the mock-up has none. |
| 03 payment preview | `v6_03_payment_preview.png` | Match: card icon with count, ›, two rows of 104 px with clock, title, due date and amount, separators. Same date dot difference as 02. |
| 04 weather in slot | `v6_04_weather_in_slot.png` | Partial match: chart with bars, line, hour ticks, min and max label, ✕ in the slot, weather button inverted. Differences: no header text line with wind and rain (the contract of the sim fixture has no wind text in the core chart); no "now" marker (triangle and vertical line); the hour labels are 0/6/12/18 and not 09/15/21/03 because the fixture starts at 00:00. |
| 05 slot states with 6 events | `v6_05_six_events.png` | Match for the v6 rule of e1003-calendar #145: no pager. The all-day row and six events fit on one page with rows of 96 px. |
| 05b dense day | `v6_05b_dense_day.png` | Match for e1003-calendar #145: no pager, no dots, no ">". The all-day row and 11 events use rows of 84 px. The last row is "+4". Difference: the compact 240 px slot step is not implemented, so the slot keeps 500 px. |
| 06 bio in slot | `v6_06_bio_in_slot.png` | Match: bio header with name, ✕ at the right edge, body text in the slot. |
| 07 payment list | `v6_07_payment_list.png` | Match: header 112 px with ← and card icon, rows of 132 px with status icon, title, due date, amount and ›, paid row grey without ›, skipped payment not shown, pager band with page dots (the payment list keeps its pager). Order: overdue, pending, paid. Same date dot difference. |
| 07b other day selected | `v6_07b_other_day.png` | Match: header with weekday and day only, ring (6 px) on the selected day, today disc stays, "Dziś" button black with white text. |
| 07c payment QR | `v6_07c_payment_qr.png` | Match: QR box 540 px at the left edge, information column from x1296, buttons 120 px high at the bottom (skip 300 px, "Zapłacone" in the rest). Difference: QR module size follows the 21-module fixture (18 px). |
| 07c payment QR from the server contract | `v6_07c_payment_server_qr.png` | Fixture `payment-server-qr.json` has `payments.qr` (`size` 37, hex `bits`), as the server sends it. The first payment (overdue) gets the QR. QR 540 px, 12 px modules. A QR reader decodes both codes on the panel (small card and 07c card) to the same invented transfer text. |
| 07c without a valid QR | `v6_07c_payment_qr_fallback.png` | `payments.qr` has a wrong size. The card shows a grey frame and "Brak kodu QR". No black pixel in the QR box. No code on the panel. |

## Tap script snapshots
`v6_script_0_today.png`, `v6_script_1_other_day.png` and `v6_script_2_back_to_today.png` show the panel after each step of the residue test. The last PNG equals state 01 on the data of the screen.

## Open points
- Date format `DD.MM.` against `DD.MM` of the mock-up (core, issue 016 output).
- Birthday cake in the grid, wind text in the weather header and the "now" marker in the chart need data or a later issue.
- Ocena UI Kalendarza must accept the host snapshots (checklist item 5 of Gate 1). This file is the input for that review.
