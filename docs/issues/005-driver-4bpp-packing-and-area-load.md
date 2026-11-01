# Driver: 4bpp packing and area load

Order: 005. Size: M.

Labels: `needs-validation`, `priority: critical`

Blocked by #3

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
`Area{x,y,w,h}` with checks: x and w multiple of 4, inside panel -> else `Misaligned`/`OutOfBounds`. `load_area(addr, area, src: &[u8] stride 936, endian, rotation)`: wait LUTAFSR(0x1224)==0, write LISAR(0x0208)+2 high and low addr, LD_IMG_AREA 0x0021 args `(endian<<8)|(2<<4)|rot, x,y,w,h`, stream rows as words in chunks (default 4096 B, configurable), LD_IMG_END 0x0022. Packing function `pack_row(src_nibbles, out_words, endian)` is pure and public. Nibble order: left pixel high nibble in source; word order per endian flag (to verify in HW 027).

## Acceptance criteria
- [ ] Alignment rules tested.
- [ ] Packing proptest round-trip.
- [ ] Chunk boundary tests (row 936 B, chunk 4096 B).

## Test plan
- Golden sequence for 8x2 area; property tests.

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
