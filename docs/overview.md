# Overview

## Purpose
The firmware shows the family calendar on the reTerminal E1003. It wakes, gets the month from the home server, draws it and sleeps.

## Crates
```
it8951-driver  (no_std, no alloc)   SPI protocol of the IT8951
      ^
e1003-core     (no_std + alloc)     model, parser, layout, text, icons, refresh policy
      ^                ^
e1003-fw (std, esp-idf-svc)   e1003-sim (host, PNG snapshots)
```
- `e1003-core` does not depend on `it8951-driver`. It outputs a framebuffer and a list of (area, mode). `e1003-fw` sends them to the driver.
- All side effects (SPI, GPIO, Wi-Fi, HTTP, clock, flash) are in `e1003-fw`. Core gets time and data as values.

## Wake cycle
1. Boot. Read wake cause, RTC chip time and RTC memory (shown-state hash, partial count).
2. Load cached JSON. Build state. If hash equals shown hash and cache is fresh, skip draw.
3. Start Wi-Fi. SNTP. GET `/data.json?month=YYYY-MM`.
4. Parse (typed, unknown fields ignored). Save cache. Build state.
5. Layout into back framebuffer. Diff with front. Refresh policy chooses areas and modes.
6. Driver: load areas (4bpp), display areas, wait LUT free, controller sleep.
7. Wait for input up to 120 s. Touch and buttons change the view (partial refresh).
8. Hold pins, set wake sources (timer 30 min, EXT1 buttons), deep sleep.

## Screen (mockup v6)
- Left: month grid. Right column: status bar, day list (top 60 %), info slot 1120x500 (bottom 40 %).
- No date in the top bar. No helper texts. Icons only.

## Voice ask (planned)
The right white button (GPIO 4) wakes the device and starts a recording at once. The device detects speech, streams the audio to the home server (`POST /ask`) and draws the visual answer from JSON. See `docs/prd/voice-ask.md` and ADR 0010.

## Server
`e1003-server` in repo `tomiwu/e1003-calendar`, http://<home-server>:<port>, LAN only, no auth. See ADR 0005.
