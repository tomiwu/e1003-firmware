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

## Mode-table image (waveform timing, #138)

For refresh timing of each mode (#28) and the partial GL16 check (#34), use the mode-table image.

### Feature `mode-table`

- Crate: `fw/e1003-fw`. Build: `cargo build --release --features mode-table`.
- Boot draws the grey bars, then runs INIT, DU, GC16, GL16, GLR16, GLD16, DU4 and A2 on the full frame and on a 400×300 rectangle.
- Each run logs one line: mode, area, `update done in`, LUT busy time, `display done in`.
- The firmware logs `mode-table: done`. Then it idles and deep-sleeps.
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

## Device loop (flash, capture, timing table, issue 133)

Use these scripts on the device host (macOS or Linux). They flash the firmware, capture the serial
log until deep sleep and print a timing table. The build host makes the flash files.

### Build artifacts (`scripts/device/make-artifacts.sh`)

1. Install the esp toolchain (`~/export-esp.sh`) and `espflash` 4.x.
2. Run `scripts/device/make-artifacts.sh [OUT_DIR]`. The default output is `out/device/`.
3. The output has `boot.bin`, `ptable.bin`, `app.bin` and `SHA256SUMS`.

### NVS image (`fw/provision/make-nvs.sh --from-file`)

1. Keep a value file outside the repository. One line per key: `wifi_ssid`, `wifi_pass`,
   `server_url` and optional `ota_base` and `ota_token`.
2. Run `fw/provision/make-nvs.sh --from-file VALUES --out nvs.bin`.
3. The script prints no credential. The image has 0x6000 bytes and mode 600.
4. Store `nvs.bin` on the device host only.

### Flash and capture (`scripts/device/flash-and-capture.sh`)

1. Install `esptool` 5.x (`pip3 install esptool`) and `pyserial`.
2. Connect the device over USB. Note the serial port (for example `/dev/cu.usbmodem*` or
   `/dev/ttyACM0`).
3. Full flash:

   `scripts/device/flash-and-capture.sh --dir OUT_DIR --port PORT --nvs /path/to/nvs.bin`

4. App only (after the first full flash):

   `scripts/device/flash-and-capture.sh --dir OUT_DIR --port PORT --app-only`

5. The script checks every sha256 in `SHA256SUMS` before any write. It erases otadata, then writes
   the images. It tries baud 921600, then 460800, then 230400.
6. The capture runs at 115200 baud. It stops at the first `deep sleep for` line, or at a panic, a
   reset loop or a timeout (default 240 s). The log file has mode 600. Lines that contain `ssid`
   are masked.
7. The script prints a Markdown timing table on stdout.

### Parse an existing log (`scripts/device/parse-boot-log.py`)

`scripts/device/parse-boot-log.py CAPTURE.log`

Sample logs for host tests live in `fw/tools/testdata/`.

### Exit codes (`flash-and-capture.sh`)

| Code | Meaning |
|---|---|
| 0 | Deep sleep line seen |
| 1 | sha256 mismatch, missing file, flash error |
| 2 | Usage error |
| 3 | Capture stopped at panic, reset loop or timeout |
