# Driver: transport and recording mock SPI

Order: 002. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #1

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
In `it8951-driver`: `Transport<SPI: SpiBus, CS: OutputPin, HRDY: InputPin, D: DelayNs>`. Functions: `write_cmd(u16)`, `write_word(u16)`, `write_words(&[u16])`, `read_word()`, `read_words(&mut [u16])`, `wait_ready(timeout_ms)`. Preambles 0x6000 (cmd), 0x0000 (write), 0x1000 (read + 1 dummy word). Big-endian on the wire. Wait HRDY high before the preamble and before each data phase. Error enum `Error<SE, PE>` (Spi, Pin, BusyTimeout{stage}). Add `testing` module (feature `mock`): `RecordingBus` logs `Cmd`, `Write`, `Read`, `BusyWait`; scripted HRDY and read values.

## Acceptance criteria
- [ ] Golden sequences for each function.
- [ ] HRDY stuck low gives `BusyTimeout`, never a hang.
- [ ] No unwrap/panic (clippy deny).

## Test plan
- Host unit tests with RecordingBus.
- proptest: words written equal words logged.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
