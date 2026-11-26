# PRD: e1003-firmware (Rust firmware for reTerminal E1003 family calendar)

Status: ACTIVE (first release done; voice ask in progress). Issue plan: GitHub issues (see section 15). Date: 2026-11-01, updated 2026-11-25 for blueprint v0.2. Language: ASD-STE100.
This file is also GitHub issue #1.
Source of facts: Phase 1 research (`RESEARCH.md`, kept outside the repo), the server repo `tomiwu/e1003-calendar` (read-only), mockup v6.

## 1. Goals
1. Replace the ESPHome firmware with a firmware written in Rust.
2. Write an own IT8951 display driver in Rust (crate `it8951-driver`). Do not use the `it8951` crate.
3. The device renders all pixels. The server sends data only (JSON). No images from the server.
4. Keep all features of the current ESPHome firmware (see section 13, parity checklist).
5. Make all logic testable on the host: driver with mock SPI, layout with PNG snapshots.
6. Battery life equal to or better than ESPHome (target: 90 days or more at 48 wakes per day; to be measured).
7. Update the firmware over the air (OTA) after the first USB flash.

## 2. Non-goals
- No server-side rendering. No PNG service.
- No change to the server `e1003-server` in this repo. Server changes go to `tomiwu/e1003-calendar` through Kalendarz Rodzinny.
- No Home Assistant or ESPHome API compatibility.
- No support for other reTerminal models (E1001/E1002) or other IT8951 panels in the first release.
- No microphone, buzzer melodies, SD card or SHT4x UI in the first release (pins documented only). The microphone comes later with the voice-ask feature (section 16).
- No payment execution. The device shows a QR code only.

## 3. Users
- Family members (adults and children): read the month and the day list on the wall. Touch to change month or day.
- tomiwu: owner, flashes the first time, approves decisions, does physical tests (photos).
- Agents: the owner bot (this project) and Kalendarz Rodzinny (server side, data contract).

## 4. Hardware facts (from research, sources in RESEARCH.md section 2)
| Item | Value |
|---|---|
| SoC | ESP32-S3R8: 512 KB SRAM, 8 MB octal PSRAM, 32 MB QSPI flash (vendor data; stock header says 16 MiB; HW 026 checks) |
| Panel | ED103TC2, 10.3 inch, 1872x1404, 16 greys, controller ITE IT8951, SPI |
| SPI2 | SCLK 7, MISO 8, MOSI 9; IT8951 CS 10; HRDY 13 (LOW = busy); RST 12; EN 11; ITE_EN 21 |
| microSD | shares SPI2; CS 14 |
| I2C0 | SDA 19, SCL 20, 400 kHz: GT911 touch 0x5D (INT 2, RST 48), RTC PCF8563 0x51, SHT4x 0x44, charger SY6974B 0x6B |
| Buttons | 3 = Refresh (green); 4 and 5 = white buttons (left/right CONFLICT in sources; ESPHome uses GPIO4 as wake button) |
| Battery | 3000 mAh LiPo; ADC GPIO1, divider x2, divider enable GPIO40 |
| LED | GPIO16 green, active low |
| USB | CH34x USB-UART, UART0 115200 |
| Display params | VCOM about -1.40 V (Zephyr DTS); LUT on 10.3 inch firmware: INIT 0, DU 1, GC16 2, GL16 3, GLR16 4, GLD16 5, A2 6, DU4 7 |

## 5. Architecture
Cargo workspace with four crates (ADR 0008):
- `it8951-driver`: no_std, no alloc, embedded-hal 1.0. Own clean-room IT8951 driver.
- `e1003-core`: no_std + alloc. Data model (typed JSON parser), app state, layout, text, icons, QR bit matrix render, refresh policy, damage regions. No I/O.
- `e1003-sim`: host only. Renders `e1003-core` scenes to PNG. Snapshot tests.
- `e1003-fw`: std, esp-idf-svc 0.53.0 on ESP-IDF v5.5.x. Board glue: pins, Wi-Fi, HTTP, SNTP, RTC, touch, buttons, deep sleep, OTA, NVS.
Data flow: wake -> read RTC -> show cache if valid -> Wi-Fi -> GET `/data.json?month=YYYY-MM` -> parse -> layout into back framebuffer -> diff with front -> choose mode -> driver loads areas and refreshes -> controller sleep -> deep sleep.
See `docs/overview.md`.

## 6. Decisions (veto allowed)
Each decision has a default. The work continues with the default until tomiwu vetoes it.

| # | Question | Options | Default | Reason |
|---|---|---|---|---|
| D1 | Firmware stack | esp-idf-svc (std) / esp-hal (no_std) | esp-idf-svc 0.53.0, ESP-IDF v5.5.x | Mature Wi-Fi, TLS, OTA with rollback, SNTP, deep sleep. Proven on E1003 (andymac repo). Driver and core stay no_std, so a later move to esp-hal is possible. |
| D2 | Display driver | `it8951` crate / own crate | Own `it8951-driver`, no_std, embedded-hal 1.0 | tomiwu decision. |
| D3 | Code reuse | Copy ESPHome C++ / clean-room | Clean-room from Waveshare demo (MIT) and ITE docs | The koosoli ESPHome driver (also the copy in e1003-calendar) has no licence. Facts only, no code. |
| D4 | SPI clock | 4 / 10 / 20 MHz | 1 MHz init, 10 MHz image data, DMA | 20 MHz gives tearing (measured by others). |
| D5 | Pixel format | 1 / 4 / 8 bpp | 4 bpp | Half the data of 8 bpp, all 16 greys. |
| D6 | Refresh policy | full only / partial | Partial GL16 per changed region; DU for touch feedback; full GC16 every 10 partials (ESPHome uses 10; research said 20); daily INIT + GC16 at the first wake after 03:00 | Ghosting control, speed. Value of N is measured in HW issue 027. |
| D7 | Data | JSON / hybrid | JSON only. QR codes come as a bit matrix in JSON (when the server adds it). Device renders | No images from the server. Bank data format stays on the server. |
| D8 | Skip refresh | always / on change | Skip when the hash of the shown state is equal (as ESPHome `boot_cache.h`) | Battery. |
| D9 | Fonts | runtime TTF / pre-rasterised | Pre-rasterised 4-bit glyph atlas, made at build time with fontdue 0.9.5 | Deterministic snapshots, no runtime parse, small flash. |
| D10 | Font files | | DM Sans + IBM Plex Serif (OFL 1.1), charset ASCII + Polish + „ ” – — ° ✓ | Mockup v6. |
| D11 | Icons | MDI font / primitives | Draw icons with primitives in code (as ESPHome `status_icons.h`); MDI subset only if a primitive icon is too complex | No extra licence or atlas; exact pixels; small. |
| D12 | Framebuffers | 1 / 2 | 2 x 4 bpp in PSRAM (2.5 MiB of 8 MiB) | Damage diff. |
| D13 | Wake | 30 min / adaptive | Timer 30 min + Refresh button + white button (EXT1) ; touch INT wake only if HW issue 029 proves it | Same as today. |
| D14 | Idle | | Stay awake 120 s after the last input, then deep sleep | Same as ESPHome `idle_timeout`. |
| D15 | Time | SNTP / RTC | SNTP when online, write PCF8563; PCF8563 at boot; time zone Europe/Warsaw (POSIX TZ string) | Offline robustness. |
| D16 | Partitions | | Default 16 MiB: nvs, otadata, phy_init, ota_0 6 MiB, ota_1 6 MiB, storage 3968 KiB, coredump 64 KiB. 32 MiB table (8/8/8 MiB) only after the hardware read in HW 026 (decision 2026-11-10) | Rollback, room for fonts and cache; safe on the 16 MiB stock header. |
| D17 | First flash | | Full 32 MiB backup two times and compare, then espflash via tomiwu's Mac | Recovery path. |
| D18 | Later updates | serial / OTA | OTA pull: device downloads firmware file + SHA-256 from a LAN host (see open item 6) with ESP-IDF rollback | Box is not on the LAN. |
| D19 | Wi-Fi credentials | build-time / NVS via serial / captive portal | NVS, written once over serial from tomiwu's Mac with a small `provision` tool; never in git | No secret in the binary or repo. |
| D20 | Cache | none / NVS / storage partition | Last good JSON in the storage partition, state hash in RTC memory | Fast wake, offline view (same as ESPHome). |
| D21 | Contract parsing | serde_json / serde-json-core / own | `serde` + `serde_json` (alloc) with `deny_unknown_fields` OFF; contract version check | Unknown fields ignored, future widgets do not break old firmware. |
| D22 | CI | | fmt, clippy -D warnings, host tests, cargo-deny + cargo-audit, privacy guard, xtensa build in container | Blueprint. |
| D23 | Repo visibility | private / public | tomiwu decision: PUBLIC later. Private until the privacy guard (`scripts/privacy-scan.sh`, CI job `privacy`) is tested on GitHub and the git history is clean. No family data, no LAN addresses, no account numbers ever enter the repo. | tomiwu decision 2026-11-01. |
| D24 | Privacy guard | | gitleaks 8.28.0 + own patterns (`scripts/privacy-patterns.txt`) + family name list outside the repo (`~/.config/e1003-privacy-names.txt`, CI secret `E1003_PRIVACY_NAMES`) + fixture `_note` marker; pre-commit hook (`scripts/install-hooks.sh`) and `scripts/precommit.sh` | Repo will be public. |
| D25 | Licence | MIT / Apache-2.0 / none | Proposed MIT (open item 10) | Public repo needs a licence. |
| D26 | Merge gate | GitHub Actions / local ci-local | Local `scripts/ci-local-gate.sh` on the rebased PR head, then squash-merge. GitHub Actions is skipped | tomiwu 2026-11-10: Actions minutes and speed. |
| D27 | Loop events webhook (blueprint v0.2 A5.1, #325) | every event / selected events | POST pr_opened, ci_failed, loop_idle, loop_crashed, done. No issue_started. loop_idle one time per idle streak. ci_failed one time per PR and reason kind | Each POST wakes the owner bot and costs tokens. |
| D28 | `done` event | only at project end / at each normal loop exit | At each normal loop exit (MAX_IDLE idle cycles or MAX_ITERATIONS). The routine then deletes both loop routines; the owner bot makes them again at the next loop start | Blueprint: no routines while no loop is expected to run. |
| D29 | Status file | lastOutputAt only / plus state | `/tmp/e1003-firmware-loop.status.json` has `state` (running, idle, paused, stopped, done) and `lastOutputAt` (ISO, never null). `paused` is a planned agent-limit wait | The loop-health routine can tell a planned wait from a dead loop. |
| D30 | Webhook secret names | package prefix / blueprint names | `LOOP_WEBHOOK_URL` and `LOOP_WEBHOOK_KEY` in the gitignored `.sandcastle/.env` only (the file is per project, so no prefix) | Blueprint A5.1 names. |

## 7. Limits (A0.3)
- GitHub: box GH_TOKEN is read-only. A fine-grained PAT for `tomiwu/e1003-firmware` (Contents, Issues, Pull requests, Workflows, Administration: read/write) is needed before repo creation.
- GitHub Actions on a private repo: free minutes are limited (2000 min/month on the Free plan). The xtensa build with ESP-IDF is slow (estimate 10-20 min cold). Use a cache and a pre-built container image.
- Box disk: 53 GB free (2026-11-01), 14 GB free (2026-11-25). The loop and ci-local stop below 8 GiB free (disk guard). Image for the loop needs about 5-6 GB. `esp` toolchain is installed (rustc 1.97.0-nightly esp fork); host stable rustc 1.99.1.
- Box is not on the home LAN. It cannot reach <home-server> or the device.
- Grok Bot usage: the loop agent must not use web search (600 s idle timeout). Versions are in the issues.
- Device: 16384 bytes max JSON response; 8 MB PSRAM; SPI max 10 MHz in practice.
- Cron of any routine is in UTC.
- GitHub Actions is not the merge gate (D26). The box GH_TOKEN is read-only: the loop start script sets GH_TOKEN to the repo PAT.
- Claude Code subscription: one shared 5-hour limit for all Claude models. On a limit the loop goes to Composer 2.5, then Grok, then waits until the reset time (state `paused`).
- Kody: 2500 fetches per week for all routines of the owner. The loop-events routine runs only on a POST; the loop-health routine runs one time per hour.
- Grok Bot tokens: limited. Each webhook POST wakes the owner bot (D27). tomiwu paused all work on 2026-11-21 for low tokens; keep events few.
- Hardware tests need tomiwu (USB, device, photos). The box cannot flash the device.

## 8. Access plan (A0.4)
- Build: on the box (and CI). Artifact: `.bin` app image + merged factory image.
- First flash: the box copies files with CopyFromBox to tomiwu's Mac folder `<mac-project-dir>`. tomiwu runs `espflash` 4.7.0 there (backup first, see HW issue 026). The bot never reads tomiwu's terminal. tomiwu sends results (text or photo) in chat.
- Logs: `espflash monitor` on the Mac, tomiwu pastes the relevant lines.
- Later updates: OTA from a LAN host (open item 6). The box puts the release file on GitHub Releases; a LAN step copies it to the OTA host.
- Secrets (Wi-Fi password, OTA token) never go into chat or git. They go into NVS with the provision tool, entered by tomiwu on the Mac.

## 9. Legal (A0.5)
- koosoli ESPHome driver and its copy in `e1003-calendar/esphome/components/it8951_reterminal_e1003`: no licence. Do not copy code. Facts (command numbers, timings) only.
- Waveshare IT8951 demo: MIT-style notice. Constants may be reused with the notice.
- `it8951` crate (MIT) and andymac `reterminal-e1003-rs` (MIT): reference only. If any code is copied, keep the notice in `THIRD_PARTY.md`.
- Zephyr DTS (Apache-2.0): facts only.
- Fonts DM Sans, IBM Plex Serif: SIL OFL 1.1. Ship the OFL text in `assets/fonts/`.
- ITE IT8951 datasheet: do not commit the PDF.
- ESP-IDF (Apache-2.0) and Wi-Fi blobs (Espressif licence): OK for own device.
- Warranty effect of a firmware change: UNKNOWN. Full backup makes the stock firmware recoverable.
- Personal data: none in the repo. Fixtures are invented (`_note` marks them). No real names except the calendar letters M, A, T.

## 10. Memory and flash budget
| Item | Where | Size |
|---|---|---|
| Front framebuffer 4 bpp | PSRAM | 1,314,144 B |
| Back framebuffer 4 bpp | PSRAM | 1,314,144 B |
| JSON body | PSRAM | <= 16,384 B |
| Parsed model | PSRAM heap | < 64 KiB (estimate) |
| SPI DMA bounce buffer | internal SRAM | 4,096 B |
| Glyph atlas | flash (app image, memory-mapped) | < 1 MiB (measure in issue 010) |
| App image | ota_0 / ota_1 | budget 4 MiB of 8 MiB |
| JSON cache | storage partition | 16 KiB |
| Free PSRAM after start | | > 4 MiB |
CI checks the app image size against the budget (issue 001 adds the check, issue 025 sets it).

## 11. Risks
| Risk | Effect | Mitigation |
|---|---|---|
| Wrong VCOM write | Bad contrast or panel damage | Read VCOM only; write only with explicit config (issue 004, HW 028). |
| Nibble order or mirror wrong | Image mirrored or noise | Golden test pattern on device (HW 027). |
| Bricked device | No calendar | Full backup, ESP32-S3 ROM bootloader cannot be overwritten. |
| ESP-IDF build in CI too slow | Long feedback | Container image with ESP-IDF, cache. |
| Ghosting | Bad image | Refresh policy D6, measured in HW 029. |
| Touch wake not possible | Need button to wake | Default uses buttons (D13). |
| Server contract change | Parse fail | Unknown fields ignored, version check, cache shown with stale icon. |
| Battery life lower than ESPHome | More charging | Measure; skip refresh on same hash; controller sleep. |

## 12. Test decisions
Fixed before issues exist.
1. Host unit tests for `e1003-core`: pure functions (calendar math, layout geometry, parser, refresh policy, state hash). Run with `cargo test` on stable.
2. Mock-SPI golden tests for `it8951-driver`: a recording mock logs `Cmd(u16)`, `Write(u16)`, `Read`, `BusyWait`. Each command has a golden sequence as a Rust array. Timeouts tested with a busy pin that stays low. Packing tested with property tests (proptest).
3. Snapshot PNG tests in `e1003-sim`: fixed scenes from invented fixtures, rendered to 1872x1404 Gray4 PNG, compared byte-for-byte with golden files. On failure a diff PNG is written. Update with an explicit env var only.
4. Contract tests: the firmware parser reads copies of the server fixtures (invented data) and the invalid fixtures; valid must parse, invalid must give a typed error.
5. Firmware crate: no host tests; logic sits in core. CI builds it for `xtensa-esp32s3-espidf`.
6. Device smoke test checklist after each UI merge (HW issue 030): flash, photo of the full screen, tap each touch zone, press each button, wake from sleep, compare with the snapshot PNG. tomiwu does the physical steps.
7. Coverage: `cargo llvm-cov` on driver and core; minimum 80 % lines (fail in CI below).

## 13. Feature-parity checklist (ESPHome port)
Source: `e1003-calendar/esphome/*` (read-only). Tick when a merged issue covers the item and HW 030 confirms it.
- [ ] Wake every 30 min (timer) and by GPIO4 (white button, EXT1 ANY_LOW).
- [ ] Refresh button GPIO3: fetch month now, restart idle timer.
- [ ] White button GPIO4: reset view to today, fetch month.
- [ ] Idle timeout 120 s after last input, then hold pins (`gpio_deep_sleep_hold_en`) and deep sleep.
- [ ] SNTP with time zone Europe/Warsaw.
- [ ] Boot cache: last month JSON in flash, header `e1003 1 <month> <last_good>`; state hash in RTC memory; no redraw when the screen already shows the state.
- [ ] Fetch `/data.json?month=YYYY-MM`, max 16 KiB body.
- [ ] Month grid with today mark, selected day, weekend grey, event marks per child (M heart, A star; T planned).
- [ ] Month change by touch (previous/next), "today" button.
- [ ] Day list with pages (pager), all-day events first, current event highlight.
- [ ] Status icons: Wi-Fi signal bars, offline (slash), stale, battery percent from voltage (ADC GPIO1 x2, enable GPIO40).
- [ ] Info slot 1120x500 at x716-1836, y888-1388 with 4 px line above; never empty; priority: payment due > payments in 7 days > quote > weather chart (v6 slot rules).
- [ ] Touch flow: debounce, one tap queued during a refresh, handled after the refresh if not too old.
- [ ] Pressed button shows inverted, back to normal after 3 s.
- [ ] Window update: small rectangle, x and w aligned to 4, DU for press feedback, GC16 full every 10th update.
- [ ] Touch diagnostic box (debug build feature only).
- [ ] Logs of boot phases with milliseconds since boot.
- [ ] Offline: show cache with offline icon; server stale:true -> stale icon.

## 14. Open items that need tomiwu
See the list in the Phase 2 report and in `docs/issues/INDEX.md`. Short form:
1. PAT for the private repo (masked field).
2. Mac folder name (default `<mac-project-dir>`).
3. First backup and flash on the Mac.
4. Wi-Fi provisioning method (default D19).
5. VCOM value on the panel FPC (default: keep controller value).
6. OTA host (default: firmware file on the home server, HTTP with bearer token, small nginx container or route in e1003-server).
7. Photo tests after each UI merge.
8. Which white button is left/right (HW issue 029 checks).
9. Contract version field in the server JSON (Kalendarz Rodzinny adds it, default `"v":1`).
10. Licence for the public repo (proposed MIT).
11. Secret `E1003_PRIVACY_NAMES` for CI (masked field, one family name per line).

## 15. Issue labels (blueprint v0.2 A2.2, A2.3)
1. Each code issue gets `Sandcastle` and one `priority: ...` label. No `Sandcastle` label: the loop does not take the issue.
2. Hardware issues get `hardware` and never `Sandcastle`. tomiwu does the physical steps.
3. `needs-validation` marks an issue that needs tomiwu's check. The loop does not take it.
4. Changes to `.sandcastle/`, `.github/`, `.claude/` and `docs/PRD.md` are host changes: the owner bot makes the PR and merges it through ci-local. These issues have no `Sandcastle` label.
5. Every issue and every PR has a `## Verification` section.
6. Product decisions happen in the grill. The breakdown goes to tomiwu as information; the `Sandcastle` label does not wait for a second acceptance.

## 16. Feature: voice ask (after the first release)
Status: ACCEPTED by tomiwu, 2026-11-18. The right white button (GPIO 5) starts a voice question in Polish. The device records, detects speech and streams the audio to the home server. The home server does speech-to-text, speaker recognition and the answer. The device shows a visual answer on the full screen. Unknown voices get a child-safe answer.
- Requirements, contract, decisions, test decisions, open items and the proposed issues: `docs/prd/voice-ask.md`.
- Architecture decision: `docs/adr/0010-voice-ask.md`.

## 17. Loop monitoring (blueprint v0.2 A5.1)
- Start: `/workspace/bin/e1003-firmware-start-loop.sh` (box only, flock + pidfile + pgrep, sets GH_TOKEN to the PAT, own log `/workspace/e1003-firmware-loopN.log`).
- Routine `e1003-firmware: loop events` (webhook): the loop POSTs `{source:"sandcastle-loop", project, event, issue?, pr?, at}` with `Authorization: Bearer <key>` (D27, D28).
- Routine `e1003-firmware: loop health` (cron `0 * * * *`): reads `/tmp/e1003-firmware-loop.pid` (kill -0) and `/tmp/e1003-firmware-loop.status.json` (`state`, `lastOutputAt`). Dead, or `lastOutputAt` older than 90 min while `state` is running: wake the owner bot one time. `paused`: healthy. `done` or `stopped`: the loop is not expected to run.
