# Issue index

Order is the draft number. GitHub number = order + 1 (the PRD is issue #1) up to order 034. Orders 035-037 are #38-#40 (PRs #36 and #37 took two numbers). See the GitHub column. In the draft files, 'Blocked by #N' uses the order number; on GitHub it uses the GitHub number.
Labels: tomiwu accepted the list on 2026-11-09. Code issues have `Sandcastle`. Hardware issues have `hardware` and never `Sandcastle`. Issue 001 is done by hand (no `Sandcastle`). GitHub #1 is the PRD tracking issue.
After publish, the GitHub issue body is the source of truth. Later edits (UI spec v6, payment states, tap script) are only on GitHub.
Sizes: S < 200 lines, M 200-500, L > 500 (must split).

| Order | GitHub | Title | Size | Priority | Blocked by (GitHub) | Labels |
|---|---|---|---|---|---|---|
| 001 | #2 | Repo, CI, branch protection | M | critical | - | - |
| 002 | #3 | Driver: transport and recording mock SPI | M | critical | #2 | Sandcastle |
| 003 | #4 | Driver: init, SYS_RUN and device info | S | critical | #3 | Sandcastle |
| 004 | #5 | Driver: VCOM read and guarded write | S | high | #4 | Sandcastle |
| 005 | #6 | Driver: 4bpp packing and area load | M | critical | #4 | Sandcastle |
| 006 | #7 | Driver: display modes and display area | S | critical | #6 | Sandcastle |
| 007 | #8 | Driver: busy and LUT timeouts, power-down sequence | S | high | #7 | Sandcastle |
| 008 | #9 | Core: Gray4 double framebuffer and damage regions | M | critical | #2 | Sandcastle |
| 009 | #10 | Sim: PNG snapshot harness | S | critical | #9 | Sandcastle |
| 010 | #11 | Core: font atlas and text renderer | M (generated atlas excluded) | critical | #10 | Sandcastle |
| 011 | #12 | Core: icons as primitives | M | high | #10 | Sandcastle |
| 012 | #13 | Core: data contract model and typed parser | M | critical | #2 | Sandcastle |
| 013 | #14 | Core: month grid | M | critical | #11, #12, #13 | Sandcastle |
| 014 | #15 | Core: day list with pages | M | critical | #14 | Sandcastle |
| 015 | #16 | Core: info slot (quote and slot priority) | M | high | #15 | Sandcastle |
| 016 | #17 | Core: QR bit matrix render and payment views | M | high | #16 | Sandcastle |
| 017 | #18 | Core: status icons and app state hash | S | high | #12, #13 | Sandcastle |
| 018 | #19 | Firmware: board skeleton, BSP pins, display bring-up | M | critical | #8, #9 | Sandcastle |
| 019 | #20 | Firmware: Wi-Fi STA and NVS provisioning | S | critical | #19 | Sandcastle |
| 020 | #21 | Firmware: SNTP and PCF8563 RTC | S | high | #20 | Sandcastle |
| 021 | #22 | Firmware: HTTP JSON client and cache | S | critical | #13, #20 | Sandcastle |
| 022 | #23 | Firmware: deep sleep and wake sources | S | critical | #19, #21 | Sandcastle |
| 023 | #24 | Firmware: buttons and GT911 touch input | M | high | #23, #14, #15 | Sandcastle |
| 024 | #25 | Firmware: refresh policy integration | M | critical | #18, #23, #32 | Sandcastle |
| 025 | #26 | Firmware: OTA and partition table | M | high | #22 | Sandcastle |
| 026 | #27 | HW: full flash backup and first flash | S | critical | #19 | hardware |
| 027 | #28 | HW: photo test, nibble order and refresh timing | S | critical | #27 | hardware |
| 028 | #29 | HW: VCOM check | S | high | #27 | hardware |
| 029 | #30 | HW: button and touch pin check | S | high | #27 | hardware |
| 030 | #31 | HW: device smoke test after each UI merge (recurring) | S | high | #27 | hardware |
| 031 | #32 | Core: refresh policy pure function (host-tested) | M | critical | #9, #18 | Sandcastle |
| 032 | #33 | HW: OTA update and rollback test | S | high | #26, #27 | hardware |
| 033 | #34 | Device test: own IT8951 driver smoke test | S | critical | #8, #19, #27 | hardware |
| 034 | #35 | Gate 1: PNG snapshot tests of the v6 layout with invented fixtures | M | high | #10, #14, #15, #16, #17, #18 | Sandcastle |
| 035 | #38 | Core: top bar current weather from weather.now | S | high | #13, #14 | Sandcastle |
| 036 | #39 | Core: hourly weather chart (meteogram) from weather.hourly | M | high | #13, #14, #16 | Sandcastle |
| 037 | #40 | Core: idle activity dot | S | medium | #13, #14 | Sandcastle |
