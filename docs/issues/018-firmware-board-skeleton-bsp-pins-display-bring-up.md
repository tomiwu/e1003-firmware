# Firmware: board skeleton, BSP pins, display bring-up

Order: 018. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #7
Blocked by #8

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
`e1003-fw`: BSP module with pin map (PRD section 4), power on EN(11)+ITE_EN(21) 500 ms, SPI2 at 1 MHz for init then 10 MHz, DMA, manual CS 10, HRDY 13, RST 12. PSRAM framebuffers (heap_caps SPIRAM). Boot draws the grey-bar test pattern with GC16 and logs dev info, LUT string, VCOM read and timings (`esp_timer`). sdkconfig.defaults: PSRAM octal, flash 16MB (default table; 32 MiB only after HW 026), CPU 240 MHz. Log boot phases with ms since boot.

## Acceptance criteria
- [ ] CI xtensa build passes.
- [ ] Image < 4 MiB.

## Test plan
- HW 027 runs this image.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
