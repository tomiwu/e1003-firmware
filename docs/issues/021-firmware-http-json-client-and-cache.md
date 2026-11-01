# Firmware: HTTP JSON client and cache

Order: 021. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #12
Blocked by #19

## Tool versions
Versions: toolchain `esp` (rustc 1.97.0-nightly esp fork via espup), esp-idf-svc 0.53.0, ESP-IDF v5.5.x, target xtensa-esp32s3-espidf, espflash 4.7.0, ldproxy latest.

## Task
`EspHttpConnection` GET `http://<server>/data.json?month=YYYY-MM` (server base URL in NVS key `server_url`, default `http://<home-server>:<port>`). Timeout 10 s. Reject body > 16384 B. Parse with core. Save body to storage partition cache with header `e1003 1 <month> <last_good>`. Trait `HttpGet` in core for fakes.

## Acceptance criteria
- [ ] Cache format unit tests in core.
- [ ] Errors map to offline/stale icons.

## Test plan
- Unit tests + HW 030.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
