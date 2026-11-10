# ADR 0002: Own IT8951 driver, clean-room
Status: Accepted (tomiwu decision). Date: 2026-11-01.
## Context
tomiwu wants his own Rust driver. The ESPHome driver (koosoli, also copied in e1003-calendar) has no licence.
## Decision
- Crate `it8951-driver`: no_std, no alloc, embedded-hal 1.0 (`SpiBus` + manual CS `OutputPin`, HRDY `InputPin`, RST `OutputPin`, `DelayNs`). Manual CS, because HRDY must be polled between words inside one frame.
- No dependency on the `it8951` crate.
- Sources allowed: Waveshare IT8951 demo (MIT notice), ITE documentation, public facts (command numbers, register addresses, timings). The ESPHome code is read for facts only; no code is copied or translated line by line.
- Every wait has a timeout and returns a typed error. The driver never continues after a timeout.
- VCOM: `init()` never writes VCOM. The start reads VCOM (`vcom_ensure`). When the value is 0 or not in 500..=5000 mV, it writes the board value of 1400 mV with the `Confirm::Yes` token and reads it back (issue 90). A valid value stays as it is.
- Board power (EN GPIO11, ITE_EN GPIO21) is in the BSP, not in the driver.
## Consequences
More work than a crate dependency. Full control of timeouts, modes and partial refresh. Fully host-tested with a mock SPI.
