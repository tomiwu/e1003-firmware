# e1003-firmware

![Rust](https://img.shields.io/badge/Rust-no__std%20core-dea584)
![Platform: ESP32--S3](https://img.shields.io/badge/platform-ESP32--S3-informational)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

e1003-firmware is Rust firmware for the Seeed reTerminal E1003, a 10.3 inch e-paper display (ESP32-S3, IT8951 controller, 1872x1404, 16 grey levels, touch). It shows a wall calendar: a month grid, the day list, weather, a clothes guide, quotes and payment cards with a QR code.

The device draws all pixels itself. It pulls calendar data as JSON from a small server on the local network, then sleeps to save the battery.

![The calendar screen in the host simulator, with invented test data](docs/media/hero-screen.png)

## Key features

- **Clean-room IT8951 driver.** The crate `it8951-driver` is `no_std` and uses no allocation. Tests use a recording mock SPI.
- **Device-side rendering.** A 4 bits-per-pixel double framebuffer, damage regions and a refresh policy that selects partial or full updates.
- **Fast taps.** Each tap keeps the old content and uses one partial update, with no full flash.
- **Calendar views.** Month grid with touch selection, day list with badges for exams and cancelled events, and an info slot that shows payments, quotes, weather charts or clothes icons.
- **Morning rotation.** The info slot rotates between the quote, the clothes guide and the weather chart on a morning schedule.
- **Offline safe.** The last good JSON stays in flash. The screen shows an offline or stale icon when the server is not available.
- **Power saving.** Deep sleep between wakes, a 30-minute timer wake, and button wakes.
- **Updates over the air (OTA)** with rollback.
- **Voice ask (in progress).** A button starts a microphone recording. The device sends the audio to the server and draws the answer: text, a number, a chart or a picture.
- **Host simulator.** `e1003-sim` renders the screens as PNG snapshots, so the UI is tested without the device.
- **Privacy guard.** `scripts/privacy-scan.sh` checks the repository for personal data in CI.

## Quick start

Run the host tests and the snapshot tests with stable Rust:

```sh
cargo test
```

Run all local checks:

```sh
scripts/precommit.sh
```

The firmware build for the ESP32-S3 needs the Espressif Rust toolchain. See [docs/ci.md](docs/ci.md).

## How it was built

The planning started on 1 November 2026. The code grew in 156 commits. Each change was one GitHub issue, built by an automated agent loop, and merged only when all gates were green.

1. **Plan and guards (1 Nov).** PRD, ADRs, a parity list against the ESPHome firmware, and a privacy guard from the first commit.
2. **Driver and core on the host (10 Nov).** The clean-room IT8951 driver with a mock SPI, a grey-level double framebuffer, the typed JSON parser, fonts, icons, and the PNG snapshot harness.
3. **Board bring-up (10 to 11 Nov).** Display bring-up, Wi-Fi provisioning, the clock chip, the HTTP client with cache, OTA, and device fixes found on the real panel.
4. **Parity with the ESPHome UI (11 to 14 Nov).** Day list layout, font and contrast fixes, payments, weather chart, and a tap latency target of 2 seconds or less.
5. **Voice ask (18 to 21 Nov).** A microphone driver, voice activity detection, an ask session state machine, a streamed ask client, and answer screens.
6. **Polish (25 to 26 Nov).** Tap feedback without a full flash, and the morning rotation of the info slot.

```mermaid
flowchart TB
  SRV["Home server: /data.json"] -- "JSON over LAN" --> FW
  subgraph FW["e1003-fw (ESP-IDF, side effects only)"]
    NET["Wi-Fi, HTTP, clock, OTA, deep sleep"]
  end
  FW --> CORE["e1003-core: parser, layout, text, icons, refresh policy"]
  CORE -- "framebuffer + (area, mode) list" --> FW
  FW --> DRV["it8951-driver: clean-room SPI protocol"] --> PANEL["IT8951 e-paper panel"]
  SIM["e1003-sim: PNG snapshots on the host"] --> CORE
```

## Documentation

| Document | Content |
| --- | --- |
| [docs/PRD.md](docs/PRD.md) | Product requirements, decisions, parity checklist |
| [docs/overview.md](docs/overview.md) | Architecture overview and wake cycle |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Architecture diagrams |
| [docs/adr/](docs/adr/) | Architecture decisions (stack, clean-room driver, framebuffer, refresh policy, OTA, voice ask) |
| [docs/MIGRATION-GATES.md](docs/MIGRATION-GATES.md) | Gates from the ESPHome firmware to this firmware |
| [docs/power.md](docs/power.md) | Power and sleep |
| [docs/ota.md](docs/ota.md) | Updates over the air |
| [THIRD_PARTY.md](THIRD_PARTY.md) | Third-party licences |

## Licence

MIT. See [LICENSE](LICENSE). Third-party parts keep their licences. See [THIRD_PARTY.md](THIRD_PARTY.md).
