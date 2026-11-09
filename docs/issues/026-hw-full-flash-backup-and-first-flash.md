# HW: full flash backup and first flash

Order: 026. Size: S.

Labels: `hardware`, `needs-validation`, `priority: critical`

Blocked by #18

## Tool versions
Tools on tomiwu's Mac: espflash 4.7.0 (`cargo install espflash@4.7.0` or brew), CH34x driver.

## Task
tomiwu, on the Mac in `<mac-project-dir>`: switch ON, press Refresh to wake, connect USB-C. 1) `espflash board-info`. 2) `espflash read-flash 0 0x2000000 backup1.bin` and `backup2.bin`, `shasum -a 256` both, must be equal. Keep backups OFF git (they contain Wi-Fi secrets). 3) `espflash partition-table` read of stock table (paste output). 4) Flash the skeleton image from issue 018: `espflash flash --monitor e1003-fw.bin`. Paste the log lines (dev info, VCOM, timings).

## Acceptance criteria
- [ ] Two equal backups stored on the Mac.
- [ ] Log shows dev info 1872x1404.

## Test plan
- Checklist above. Restore test: `espflash write-bin 0 backup1.bin` documented (do not run unless needed).

## Rules
- No personal data. Invented test data only.
- Hardware issue: tomiwu does the physical steps. Not for the Sandcastle loop. Never read the terminal; tomiwu pastes results.
