# Third-party components

The licence check is `cargo deny check` (see `deny.toml`). Allowed licences: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, Zlib, BSD-3-Clause, Unicode-3.0, OFL-1.1 (fonts and other assets only).

## Rust crates (host workspace)
| Crate | Version | Licence | Used by |
|---|---|---|---|
| embedded-hal | 1.0.0 | MIT OR Apache-2.0 | it8951-driver |

## Rust crates (firmware, `fw/e1003-fw`)
| Crate | Version | Licence | Used by |
|---|---|---|---|
| esp-idf-svc | 0.53 | MIT OR Apache-2.0 | e1003-fw |
| log | 0.4 | MIT OR Apache-2.0 | e1003-fw |
| embuild | 0.33 | MIT OR Apache-2.0 | e1003-fw (build script) |
| libloading | 0.8 | ISC (exception in deny.toml) | build time only (bindgen through clang-sys) |

ESP-IDF v5.5 (Apache-2.0) is downloaded at build time and is not in this repository.

## Assets
None yet. Issue 010 adds the fonts (DM Sans and IBM Plex Serif, OFL-1.1).

## Code not used
The ESPHome IT8951 driver by koosoli has no licence file. This project does not copy it (ADR 0002).

## Protocol constants
The command codes and register addresses in `it8951-driver` (`driver.rs`) come from the Waveshare IT8951 demo code. The demo has the MIT licence. This project copies only the numeric constants and their meaning, not the demo code.

The MIT notice of the Waveshare demo applies to these constants. See the Waveshare demo repository for the full text.
