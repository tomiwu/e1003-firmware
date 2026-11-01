# Driver: init, SYS_RUN and device info

Order: 003. Size: S.

Labels: `needs-validation`, `priority: critical`

Blocked by #2

## Tool versions
Versions: stable Rust 1.99.1 (host), edition 2024, embedded-hal 1.0.0, embedded-hal-mock 0.11.1 (dev), proptest 1.x (dev).

## Task
`It8951::new(transport)`, `reset(rst, delay)` (RST low 10 ms, high, wait HRDY), `sys_run()` (0x0001), `standby()` (0x0002), `sleep()` (0x0003), `dev_info()` via GET_DEV_INFO 0x0302: 20 words -> `DevInfo{width,height,img_buf_addr,fw:[u8;16],lut:[u8;16]}`. Validate width/height 1..=10000 else `BadDevInfo`. `write_reg(addr,val)` (0x0011), `read_reg(addr)` (0x0010). `init()` = sys_run, dev_info, I80CPCR(0x0004)=1. Register constants as named consts with doc comments (source: Waveshare demo, MIT notice in THIRD_PARTY.md).

## Acceptance criteria
- [ ] Golden sequence for init.
- [ ] Bad dev info gives typed error.
- [ ] LUT string decoded with byte order test.

## Test plan
- Mock returns invented dev info 1872x1404, addr 0x00123456 (invented).

## Rules
- No personal data. Invented test data only.
- Follow standards/rust.md. Run scripts/precommit.sh.
