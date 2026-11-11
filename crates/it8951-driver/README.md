# it8951-driver

Clean-room `no_std` driver for the ITE IT8951 e-paper controller over SPI, on embedded-hal 1.0.
It is written for the Seeed reTerminal E1003 (10.3 inch, 1872 x 1404, 16 grey levels).
No code is copied from other drivers (ADR 0002).

## Sources
- Waveshare IT8951 demo code (MIT): command codes and register addresses only. See `THIRD_PARTY.md`.
- ITE IT8951 datasheet: SPI preambles, HRDY handshake, image load format.

## Commands and registers
| Name | Code | Module | Use |
|---|---|---|---|
| `SYS_RUN` | `0x0001` | `driver` | Leave standby or sleep. |
| `STANDBY` | `0x0002` | `driver` | Standby. |
| `SLEEP` | `0x0003` | `driver` | Sleep (power-down, `finish()`). |
| `REG_RD` | `0x0010` | `driver` | Read a register. |
| `REG_WR` | `0x0011` | `driver` | Write a register. |
| `LD_IMG_AREA` | `0x0021` | `image` | Start an area load. |
| `LD_IMG_END` | `0x0022` | `image` | End a load. |
| `DPY_AREA` | `0x0034` | `display` | Show an area. |
| `DPY_BUF_AREA` | `0x0037` | `display` | Show an area from a buffer address. |
| `VCOM` | `0x0039` | `vcom` | Read (arg 0) or write (arg 1) VCOM. Writes need `Confirm::Yes`. |
| `FORCE_SET_TEMP` | `0x0040` | `vcom` | Force the temperature (arg 1). |
| `GET_DEV_INFO` | `0x0302` | `driver` | Panel size, buffer address, FW and LUT text. |
| `I80CPCR` (register) | `0x0004` | `driver` | Packed mode on (`init()`). |
| `LISAR` (register) | `0x0208` | `image` | Load address (low, high at +2). |
| `LUTAFSR` (register) | `0x1224` | `image`, `power` | LUT engine busy flags. 0 = idle. |

SPI preambles (`transport`): command `0x6000`, write `0x0000`, read `0x1000` (one dummy word).

## Time-outs
`power::Timeouts` (defaults): `hrdy_ms` 3000 (reset), `lut_ms` 30000 (`wait_display_done()`), `poll_ms` 10.
`start_ms` 100 is the expected waveform start, `start_max_ms` 1000 is the longest wait for the start.
`wait_display_done()` polls HRDY and `LUTAFSR` and returns the measured start and end times
(`LutTiming`). A late LUT start is not an error; `LutTiming::started_late()` tells the caller to
log a warning.
Each stage has its own error: `transport::Error::BusyTimeout { stage }` for HRDY,
`Error::LutBusy` before an image load, `Error::LutBusyTimeout` after a display command.

## Power-down
`finish()` sends `SLEEP`. Call `wait_display_done()` after each display command first. After an
error it does not send `SLEEP`.

## Tests
The `mock` feature adds `testing::RecordingBus`, a recording fake for the bus, pins and delay.
Tests compare golden event sequences. `cargo doc` must build with `-D warnings`.
