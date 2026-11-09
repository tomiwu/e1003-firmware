# Architecture

This file shows the design of PRD and ADRs 0001-0009 as diagrams. It adds no new decision. If this file and an ADR differ, the ADR wins.

## 1. Components (crates)
ADR 0008. Arrows point from the user of a crate to the crate it uses.

```mermaid
flowchart TB
  subgraph host["Host workspace (stable Rust)"]
    drv["it8951-driver<br/>no_std, no alloc<br/>IT8951 SPI protocol"]
    core["e1003-core<br/>no_std + alloc<br/>model, parser, layout, text,<br/>icons, QR render, refresh policy"]
    sim["e1003-sim<br/>host only<br/>PNG snapshots"]
    xtask["xtask<br/>fonts atlas, image size check"]
  end
  subgraph fwws["Firmware (esp toolchain, xtensa-esp32s3-espidf)"]
    fw["e1003-fw<br/>std, esp-idf-svc 0.53, ESP-IDF 5.5<br/>side effects only"]
  end
  eh["embedded-hal 1.0 traits"]
  eg["embedded-graphics (Gray4 DrawTarget)"]
  fw --> core
  fw --> drv
  sim --> core
  drv --> eh
  core --> eg
  xtask -. "generated glyph atlas (committed)" .-> core
  fw --> idf["ESP-IDF: Wi-Fi, HTTP, SNTP, NVS, OTA, deep sleep"]
```

`e1003-core` does not use `it8951-driver`. Core gives a framebuffer and a list of (area, mode). `e1003-fw` sends them to the driver.

## 2. Boot and wake sequence
PRD section 5, docs/overview.md, ADR 0004, ADR 0007.

```mermaid
sequenceDiagram
  autonumber
  participant HW as Wake source (timer 30 min / Refresh GPIO3 / white GPIO4)
  participant FW as e1003-fw
  participant RTC as PCF8563 + RTC memory
  participant ST as storage partition (JSON cache)
  participant NET as Wi-Fi + e1003-server
  participant CORE as e1003-core
  participant DRV as it8951-driver + panel
  HW->>FW: boot, read wake cause
  FW->>RTC: read time, shown-state hash, partial counter
  FW->>ST: load last good JSON
  FW->>CORE: build state from cache
  alt hash equals shown hash and cache fresh
    FW-->>FW: skip draw
  end
  FW->>NET: connect Wi-Fi, SNTP (write PCF8563)
  FW->>NET: GET /data.json?month=YYYY-MM
  NET-->>FW: JSON (<= 16384 B) or error
  alt valid JSON
    FW->>ST: save cache
    FW->>CORE: parse + build state
  else error or offline
    FW->>CORE: state from cache + offline/stale icon
  end
  CORE-->>FW: back framebuffer, damage areas, (area, mode) list
  FW->>DRV: load areas 4bpp, display areas, wait LUT free, controller sleep
  FW->>RTC: save hash and counters
  loop up to 120 s after last input
    HW->>FW: touch / button -> new view
    FW->>CORE: new state -> (area, mode)
    FW->>DRV: partial refresh
  end
  opt once per day, or long press Refresh
    FW->>NET: OTA check (ADR 0007)
  end
  FW->>HW: hold pins, set timer + EXT1, deep sleep
```

## 3. Data flow: device and e1003-server
ADR 0005, ADR 0007. The box is not on the LAN.

```mermaid
flowchart LR
  gcal["Google Calendars (M, A; T planned)"] -- "secret iCal URLs (CAL_ICAL_URLS, server only)" --> srv
  subgraph lan["Home LAN"]
    srv["e1003-server (repo e1003-calendar)<br/>http://home-server:port<br/>/data.json?month=YYYY-MM, /healthz<br/>no auth, no ETag, cache 10 min"]
    dev["reTerminal E1003<br/>e1003-fw"]
    ota["OTA host (open item 6)<br/>e1003-fw.json + e1003-fw.bin<br/>Bearer token"]
  end
  dev -- "GET JSON (HTTP)" --> srv
  srv -- "month, events[], stale?, widgets? (planned), QR bit matrix (planned)" --> dev
  dev -- "GET manifest + bin (daily)" --> ota
  gh["GitHub Releases (private repo)"] -. "LAN copy step" .-> ota
  mac["tomiwu's Mac (USB-C, espflash)"] -- "first flash, NVS provisioning (Wi-Fi, OTA token)" --> dev
```

## 4. Refresh state machine
ADR 0004. The decision is a pure function in `e1003-core`. Counters are in RTC memory.

```mermaid
stateDiagram-v2
  [*] --> Decide
  Decide --> NoRefresh: no damage and same state hash
  Decide --> DailyClean: first wake after 03:00 local today
  Decide --> Full: new month, or damage > 50 % of screen, or partials since full >= 10
  Decide --> Feedback: touch press
  Decide --> Partial: view change or small data change
  DailyClean --> Full: INIT, then GC16
  Feedback --> Partial: DU on button rectangle, then GL16 of the new view
  Partial --> Sleep: GL16 per damage area, partials += 1
  Full --> Sleep: GC16 full screen, partials = 0
  NoRefresh --> [*]
  Sleep --> [*]: wait LUT free, controller SLEEP
```

All four diagrams render with mermaid-cli 12.0.0 (checked 2026-11-01).
