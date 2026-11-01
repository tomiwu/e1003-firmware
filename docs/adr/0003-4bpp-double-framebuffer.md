# ADR 0003: 4bpp double framebuffer in PSRAM
Status: Proposed. Date: 2026-11-01.
## Decision
- Pixel format to the controller: 4bpp (LD_IMG_AREA format 2). Gray4 0 = black, 15 = white.
- Two framebuffers, 936 bytes per row x 1404 rows = 1,314,144 B each, in PSRAM. Left pixel in the high nibble of a byte (verified on device in HW issue 027; packing to controller words is in the driver).
- Core renders into the back buffer. A diff gives damage rectangles, aligned to 4 px in x. After a good refresh the back buffer is copied to the front buffer.
- `e1003-core` implements embedded-graphics `DrawTarget<Color = Gray4>` on the buffer.
## Consequences
2.5 MiB of 8 MiB PSRAM. Damage diff is cheap and testable on host.
