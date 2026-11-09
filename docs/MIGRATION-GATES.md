# Migration gates: ESPHome (production) to Rust firmware

Status: active. Language: ASD-STE100.
Owner of this document: Rust E-ink Firmware (tomiwu/e1003-firmware).
Related: `docs/PRD.md` section 13, `docs/issues/INDEX.md`, debate synthesis in `/workspace/contracts/system-debate.md` (moderator v1), device queue in `/workspace/contracts/device-queue.md`.

## Rule

The ESPHome firmware in `tomiwu/e1003-calendar` (owner: Kalendarz Rodzinny) stays the production firmware on the reTerminal E1003 until every gate below passes and Tomasz says yes to the cut-over.

The Rust loop never flashes and never runs OTA on the device. On-device work goes only through the device queue. The coordinator (Ty tu rządzisz) gives each slot.

Privacy: this file uses placeholders only. No LAN IP, no family name, no iCal URL, no Wi-Fi credential. The JSON URL on the device is `http://<home-server>:<port>/data.json?month=YYYY-MM`.

## Gate 1 — Host PNG snapshots match UI spec v6

**Where:** host only (crates `e1003-core`, `e1003-sim`). No device access.

**Spec:** Ocena UI Kalendarza UI spec v6 under `/workspace/ui-review/widgets-v6/` (firmware-independent: px, fonts, 16 greys, icons). Both firmwares follow the same spec until cut-over.

**Fixtures:** invented data only. Each fixture carries a `_note` that marks it as example data. No real calendar, no real name, no real payment string.

### Checklist

1. [ ] Issue 009 (PNG snapshot harness) is merged.
2. [ ] Invented fixtures cover: empty month, month with events (M / A / T), all-day, multi-day, stale, quote slot, payment preview (mock), offline icon, low battery.
3. [ ] Snapshots render at 1872x1404 Gray4 and match the v6 layout for: month grid, day list, status bar, info slot.
4. [ ] Diff PNG is written on failure. Golden update needs an explicit env var.
5. [ ] Ocena UI Kalendarza accepts the host snapshots against v6 (pixel check or written acceptance).
6. [ ] Privacy scan passes on fixtures and golden files.

**Pass when:** all boxes above are ticked and the accepting note is recorded in the issue that closes Gate 1.

**Fail / stop:** do not request a device slot. Fix host layout first.

## Gate 2 — Device-queue driver smoke test (slot 2)

**Where:** physical device, one slot at a time.

**Queue:** `/workspace/contracts/device-queue.md`. Slot 1 belongs to Kalendarz Rodzinny (ESPHome OTA batch). Slot 2 is Rust E-ink Firmware and waits until slot 1 is released by the coordinator. The USB flash is not done without Tomasz at the MacBook (synthesis decision e).

**No device action without the coordinator slot.** The bot does not flash and does not OTA.

### Pre-conditions

1. [ ] Gate 1 passed (or the smoke test uses a dedicated driver test image that draws no family UI).
2. [ ] Issues 002–007 (own IT8951 driver) and 018 (board skeleton) have host tests green.
3. [ ] Issue 026 / queue note: two full flash backups of the running image, byte-identical when compared. Keep both copies off the public repo.
4. [ ] Coordinator writes "slot 2 granted" in `device-queue.md`.

### Smoke test steps (owner of the slot; Tomasz runs USB / photos)

1. [ ] USB flash the driver smoke image (replaces the running firmware).
2. [ ] Init: SYS_RUN, GET_DEV_INFO (expect 1872x1404).
3. [ ] VCOM read only (no write unless Tomasz opts in; see issue 004 / HW 028).
4. [ ] Full-screen GC16 grey-bar or known test pattern. Tomasz takes a photo.
5. [ ] Partial GL16 on a small aligned rectangle. Tomasz takes a photo.
6. [ ] Restore ESPHome from the matching backup in the same slot. Confirm the calendar screen is back.
7. [ ] Coordinator marks slot 2 done / released in `device-queue.md`.

**Pass when:** photos show a correct init and patterns, and ESPHome is restored.

**Fail / stop:** restore ESPHome immediately from the backup. Do not leave the device on the smoke image.

## Gate 3 — 48 h device run on the same JSON contract

**Where:** device, after Gate 2, with a later device-queue slot (not tonight). Same `/data.json` contract as ESPHome (`tomiwu/e1003-calendar` `docs/data-contract.md`). No second server API. No Supabase keys on the device.

### Checklist (48 h)

1. [ ] Refresh: timer wake every 30 min pulls `http://<home-server>:<port>/data.json?month=YYYY-MM` (body ≤ 16384 bytes). Partial GL16 on change; full GC16 every 10 partials; daily INIT + GC16 after 03:00 Europe/Warsaw.
2. [ ] Ghosting: no visible ghosting that fails a photo check against a fresh GC16 reference.
3. [ ] Wake: timer 30 min; GPIO3 Refresh; GPIO4 white button (EXT1). Idle 120 s after last input, then deep sleep.
4. [ ] Wi-Fi reconnect: after a failed STA join, device shows cache with offline icon; after reconnect, fresh fetch succeeds.
5. [ ] Stale data: when the server sends `"stale": true`, the stale icon shows and the last good month stays on screen.
6. [ ] RTC time: SNTP when online writes PCF8563; boot uses RTC; display times are Europe/Warsaw local strings from the contract (device does no time-zone maths).

**Pass when:** the checklist is ticked for a continuous 48 h window, with photo or log evidence, and the Kalendarz Rodzinny parity list below is complete for production features.

**Fail / stop:** restore ESPHome from the Gate 2 backup. Open hardware or firmware issues for the failing item. Do not cut over.

## Cut-over

1. [ ] Gates 1, 2 and 3 passed.
2. [ ] Kalendarz Rodzinny parity list (table below) complete for required rows.
3. [ ] Tomasz says yes to cut-over (explicit).
4. [ ] OTA of the Rust image with SHA-256 verify and ESP-IDF rollback enabled (issue 025; device-queue OTA rollback slot when ready).
5. [ ] ESPHome backup kept for a full restore. Do not delete the matching Gate 2 backups.
6. [ ] After cut-over: no new UI work in the ESPHome lambda; UI changes go through the v6 spec into the Rust firmware.

Until cut-over, production stays on ESPHome. UI fixes for the wall display go to ESPHome through the shared v6 spec.

## Kalendarz Rodzinny parity list

Source: Phase 1 research section 12 (`/workspace/e1003-research/RESEARCH.md`), ESPHome config and headers in `tomiwu/e1003-calendar` (read-only: `esphome/reterminal-e1003-calendar.yaml`, `esphome/include/*`, `docs/data-contract.md`), and PRD section 13.

Issue references use the planned order in `docs/issues/INDEX.md` (`001` … `030`). GitHub numbers can differ after publish (PRD is GitHub #1).

| # | ESPHome feature (current display) | Rust issue (INDEX) | Gate | Notes |
|---|---|---|---|---|
| 1 | Month grid: header month name (serif), weekday row, 6×7 days, today mark, weekend grey, birthday mark, prev/next, "Dziś" | 013 | 1 | Host snapshots. |
| 2 | Day list with pages: all-day first, child badge M/A/T, start/end, title, current-event highlight, divider | 014 | 1 | |
| 3 | Status bar: Wi-Fi bars, offline slash, stale, battery % (ADC) | 017 | 1, 3 | Battery curve re-implemented in core. |
| 4 | Top bar weather now (icon + temperature from contract `weather.now`) | — | 1, 3 | **No issue yet.** Needs a new core issue (parser field already planned under 012 widgets). |
| 5 | Info slot 1120×500: never empty; priority payment due > payments in 7 days > quote > weather chart | 015 | 1 | Priority + quote + fallback in 015; payments in 016. |
| 6 | Quote view (serif, Polish quotes, author, bio open/close) | 015 | 1 | Builtin quotes when server omits quote: covered by 015 fallback / content. |
| 7 | Payment preview and QR bit matrix in the slot (device draws modules; no ZBP string in repo) | 016 | 1 | Mock until payments read path exists on the server. |
| 8 | Payment list / large QR view with hold progress (Paid / Skip UI on device is display-only) | 016 | 1 | No payment execution on device (PRD non-goal). |
| 9 | Weather hourly chart / meteogram in the slot (`weather.hourly`) | — | 1, 3 | **No issue yet.** Kalendarz Rodzinny lists weather/meteogram as a migration requirement. |
| 10 | Status / app state hash; skip redraw when hash matches | 017, 021, 022 | 1, 3 | Same idea as ESPHome `boot_cache.h`. |
| 11 | JSON pull `GET /data.json?month=YYYY-MM`, max 16 KiB, typed parser, ignore unknown fields, optional `stale` | 012, 021 | 1, 3 | Same contract owner: Kalendarz Rodzinny. |
| 12 | Boot cache of last good month in flash; show cache on wake | 021, 022 | 3 | |
| 13 | Offline: show cache + offline icon; `stale:true` → stale icon | 017, 021 | 3 | Gate 3 items 4–5. |
| 14 | Deep sleep; idle 120 s after last input; pin hold | 022 | 3 | |
| 15 | Timer wake every 30 min | 022 | 3 | |
| 16 | Buttons: GPIO3 Refresh (fetch now); GPIO4 white (today + fetch); wake on EXT1 | 022, 023, 029 | 2, 3 | GPIO5 left/right check is HW 029. |
| 17 | GT911 touch: month prev/next, day tap, pager, info/QR zones; debounce; queue during refresh | 023 | 2, 3 | |
| 18 | Pressed control inverted, restore after 3 s | 023 | 1, 3 | |
| 19 | Refresh policy: damage regions; DU for press; GL16 partial; GC16 every 10 partials; daily INIT+GC16 after 03:00 | 008, 024 | 1, 3 | Host unit tests in 024; timing measured in HW 027. |
| 20 | SNTP + PCF8563 RTC; Europe/Warsaw | 020 | 3 | Gate 3 item 6. |
| 21 | Wi-Fi STA from NVS (no secret in git); RSSI for status | 019 | 3 | |
| 22 | OTA pull with SHA-256 and rollback | 025 | cut-over | Device-queue OTA rollback slot when code is ready. |
| 23 | Full render of contract widgets (`events`, `quote`, `weather`, `payments`, `widgets` hashes) | 012, 013, 014, 015, 016, 017 | 1, 3 | Weather chart row 9 still open. |
| 24 | Touch diagnostic box (debug build only) | 023 | — | Optional; not required for cut-over. |
| 25 | Boot phase logs with ms since boot | 018 | — | Useful for Gate 3; not a display feature. |
| 26 | Idle activity dot while touched | — | 3 | **No issue yet.** Small UX parity with ESPHome `idle_dot.h`. |
| 27 | SHT40 temperature / humidity on UI | — | — | Out of scope for first release (PRD §2). Pins documented only. |
| 28 | Own IT8951 driver (init, VCOM read, 4bpp load, GC16 / GL16 / DU, sleep) | 002–007 | 2 | Gate 2 smoke test. |
| 29 | Two matching full flash backups before first USB replace of production | 026 | 2 | Tomasz on the MacBook. |
| 30 | Device smoke after each UI merge (photo + zones + wake) | 030 | 3 | Recurring; after cut-over. |

### Parity rows with no Rust issue yet

| Parity # | Feature | Proposed action |
|---|---|---|
| 4 | Top bar weather now | Add a core issue: draw `weather.now` (icon from WMO code, temp) in the status / top bar; snapshots against v6. |
| 9 | Weather hourly chart / meteogram | Add a core issue: draw `weather.hourly` chart in the info slot; required by Kalendarz Rodzinny for migration. |
| 26 | Idle activity dot | Add a small firmware/UI issue, or fold into 022 / 023 when those are published. |

Row 27 is deferred by PRD, not a missing issue for cut-over.

## References

- PRD: `docs/PRD.md`
- Issue index: `docs/issues/INDEX.md`
- Server contract (read-only upstream): `tomiwu/e1003-calendar` `docs/data-contract.md`
- Device queue: `/workspace/contracts/device-queue.md`
- Debate synthesis (ESPHome → Rust gates): `/workspace/contracts/system-debate.md` section "Synthesis (moderator, v1)" item 5d
