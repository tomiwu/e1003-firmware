# Issue index

Numbers are planned order. GitHub numbers can differ: the PRD is issue #1, so map `NNN` to real numbers when publishing and rewrite 'Blocked by' lines.
Labels: all issues have `needs-validation` until Tomasz accepts the list (PRD section 15). Then code issues get `Sandcastle` instead. Hardware issues never get `Sandcastle`.
Sizes: S < 200 lines, M 200-500, L > 500 (must split).

| Order | Title | Size | Priority | Blocked by | Labels |
|---|---|---|---|---|---|
| 001 | Repo, CI, branch protection | M | critical | - | needs-validation |
| 002 | Driver: transport and recording mock SPI | M | critical | #1 | needs-validation |
| 003 | Driver: init, SYS_RUN and device info | S | critical | #2 | needs-validation |
| 004 | Driver: VCOM read and guarded write | S | high | #3 | needs-validation |
| 005 | Driver: 4bpp packing and area load | M | critical | #3 | needs-validation |
| 006 | Driver: display modes and display area | S | critical | #5 | needs-validation |
| 007 | Driver: busy and LUT timeouts, power-down sequence | S | high | #6 | needs-validation |
| 008 | Core: Gray4 double framebuffer and damage regions | M | critical | #1 | needs-validation |
| 009 | Sim: PNG snapshot harness | S | critical | #8 | needs-validation |
| 010 | Core: font atlas and text renderer | M (generated atlas excluded) | critical | #9 | needs-validation |
| 011 | Core: icons as primitives | M | high | #9 | needs-validation |
| 012 | Core: data contract model and typed parser | M | critical | #1 | needs-validation |
| 013 | Core: month grid | M | critical | #10, #11, #12 | needs-validation |
| 014 | Core: day list with pages | M | critical | #13 | needs-validation |
| 015 | Core: info slot (quote and slot priority) | M | high | #14 | needs-validation |
| 016 | Core: QR bit matrix render and payment views | M | high | #15 | needs-validation |
| 017 | Core: status icons and app state hash | S | high | #11, #12 | needs-validation |
| 018 | Firmware: board skeleton, BSP pins, display bring-up | M | critical | #7, #8 | needs-validation |
| 019 | Firmware: Wi-Fi STA and NVS provisioning | S | critical | #18 | needs-validation |
| 020 | Firmware: SNTP and PCF8563 RTC | S | high | #19 | needs-validation |
| 021 | Firmware: HTTP JSON client and cache | S | critical | #12, #19 | needs-validation |
| 022 | Firmware: deep sleep and wake sources | S | critical | #18, #20 | needs-validation |
| 023 | Firmware: buttons and GT911 touch input | M | high | #22, #13, #14 | needs-validation |
| 024 | Firmware: refresh policy integration | M | critical | #17, #22 | needs-validation |
| 025 | Firmware: OTA and partition table | M | high | #21 | needs-validation |
| 026 | HW: full flash backup and first flash | S | critical | #18 | hardware, needs-validation |
| 027 | HW: photo test, nibble order and refresh timing | S | critical | #26 | hardware, needs-validation |
| 028 | HW: VCOM check | S | high | #26 | hardware, needs-validation |
| 029 | HW: button and touch pin check | S | high | #26 | hardware, needs-validation |
| 030 | HW: device smoke test after each UI merge (recurring) | S | high | #26 | hardware, needs-validation |
