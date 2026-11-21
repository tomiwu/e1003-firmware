# Third-party components

The licence check is `cargo deny check` (see `deny.toml`). Allowed licences: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, Zlib, BSD-3-Clause, Unicode-3.0, OFL-1.1 (fonts and other assets only), ISC (icon assets only).

## Rust crates (host workspace)
| Crate | Version | Licence | Used by |
|---|---|---|---|
| embedded-hal | 1.0.0 | MIT OR Apache-2.0 | it8951-driver |
| embedded-graphics-core | 0.4.0 | MIT OR Apache-2.0 | e1003-core, e1003-sim |
| image | 0.25 (png only) | MIT OR Apache-2.0 | e1003-sim (host only) |
| swash (with skrifa, read-fonts, zeno, yazi) | 0.2.10 | Apache-2.0 OR MIT | xtask (host only, makes the atlas) |
| proptest | 1.x | MIT OR Apache-2.0 | tests only |
| sha2 (with digest, block-buffer, generic-array, typenum, cpufeatures) | 0.10 | MIT OR Apache-2.0 | e1003-core (OTA image check) |

## Rust crates (firmware, `fw/e1003-fw`)
| Crate | Version | Licence | Used by |
|---|---|---|---|
| esp-idf-svc | 0.53 | MIT OR Apache-2.0 | e1003-fw |
| log | 0.4 | MIT OR Apache-2.0 | e1003-fw |
| embuild | 0.33 | MIT OR Apache-2.0 | e1003-fw (build script) |
| libloading | 0.8 | ISC (exception in deny.toml) | build time only (bindgen through clang-sys) |

ESP-IDF v5.5 (Apache-2.0) is downloaded at build time and is not in this repository.

## Assets
| Asset | Licence | Notes |
|---|---|---|
| `assets/fonts/IBMPlexSerif-Bold.ttf` | OFL-1.1 (`OFL-IBMPlexSerif.txt`) | Not changed. Reserved Font Name "Plex". |
| `assets/fonts/DMSans-*.ttf` | OFL-1.1 (`OFL-DMSans.txt`) | Static instances of the variable font, see `assets/fonts/README.md`. |
| `crates/e1003-core/src/text/atlas.4bpp` | OFL-1.1 | Glyph bitmaps rasterised from the fonts above. |
| `assets/icons/lucide-baby.svg` | ISC (`assets/icons/LICENSE-lucide.txt`) | Lucide "baby" icon, lucide-static 1.75.0. Changed: stroke width 2 to 2.6 for e-paper. Child-safe mark of the voice-ask answers (ADR 0010). |
| `crates/e1003-core/src/ask/answer/baby.4bpp` | ISC (`assets/icons/LICENSE-lucide.txt`) | 110 x 110 px 4 bpp mask rasterised from `assets/icons/lucide-baby.svg` by `cargo run -p xtask -- icons` (zeno through swash). |

## Agent instructions
| Source | Licence | Notes |
|---|---|---|
| pstack skill `no-comments` and its `comment-sicko` reviewer, by Lauren Tan (poteto) | MIT | Used for the No Comments pass (#313). The text is meant for `.claude/agents/comment-sicko.md` and `.claude/skills/no-comments/SKILL.md`. |

## Code not used
The ESPHome IT8951 driver by koosoli has no licence file. This project does not copy it (ADR 0002).

## Protocol constants
The command codes and register addresses in `it8951-driver` (`driver.rs`) come from the Waveshare IT8951 demo code. The demo has the MIT licence. This project copies only the numeric constants and their meaning, not the demo code.

The MIT notice of the Waveshare demo applies to these constants. See the Waveshare demo repository for the full text.
