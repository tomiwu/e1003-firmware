# Hardware tests

## Test-pattern image (bring-up smoke test, #34)

The default firmware draws the calendar UI. It cannot show the grey bars.
For the smoke test of the own IT8951 driver (#34), use the test-pattern image.

### Feature `test-pattern`

- Crate: `fw/e1003-fw`. Build: `cargo build --release --features test-pattern`.
- Boot draws `e1003_core::pattern::grey_bars` with one GC16 refresh.
- The firmware logs `test-pattern: done`. Then it idles and deep-sleeps as the default build does.
- The firmware starts no Wi-Fi and no HTTP.
- The default build does not change.

### Script `fw/tools/build-test-image.sh`

1. Install the esp toolchain (`~/export-esp.sh`) and `espflash`.
2. Run `fw/tools/build-test-image.sh`.
3. The script writes `out/e1003-fw-test-pattern.bin`. This is a merged image: flash it from address 0x0.
4. The script writes `out/e1003-fw-test-pattern.bin.sha256`. Compare the hash before you flash.

### What the screen must show

- 16 vertical grey bars from black (left) to white (right).
- The bars match `crates/e1003-sim/snapshots/grey_bars.png`.
- Equal bar widths, no ghosting, no colour cast.
- The serial log shows `test-pattern: done`.
