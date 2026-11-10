# OTA update (issue 025)

ADR 0007 gives the design. This page tells how the firmware does it and how to make a release.

## Partition table

`fw/e1003-fw/partitions.csv` is the default (16 MiB flash). `espflash.toml` points to it.

| Name | Type | Offset | Size |
|---|---|---|---|
| nvs | data, nvs | 0x9000 | 24K |
| otadata | data, ota | 0xF000 | 8K |
| phy_init | data, phy | 0x11000 | 4K |
| ota_0 | app | 0x20000 | 6M |
| ota_1 | app | 0x620000 | 6M |
| storage | data, nvs | 0xC20000 | 3904K |
| coredump | data, coredump | 0xFF0000 | 64K |

Differences from ADR 0007:

- `ota_0` starts at 0x20000, not 0x10000. App partitions must be 64K-aligned, and nvs, otadata
  and phy_init end at 0x12000. So the first free 64K boundary is 0x20000.
- `storage` is 3904K, not 3968K, because of the shift above. Its type is `data, nvs`, because the
  data cache is an NVS blob (issue 021).

`partitions-32mb.csv` (two 8M slots, 8M storage) is not used. Use it only after HW #27 shows
32 MiB of flash.

## Settings in NVS

Namespace `e1003`, written by `fw/provision/make-nvs.sh`:

- `ota_base`: `http://host:port/path`, at most 128 bytes.
- `ota_token`: Bearer token, 1 to 128 printable ASCII bytes. It never goes into a log line.

When a key is missing, the firmware does no OTA check.

## Flow

1. Once per local day, after the data fetch, when Wi-Fi is up. The last check day is in NVS
   (`kept/ota_day`). A long Refresh press will also start a check when input handling exists
   (issue 023).
2. GET `<ota_base>/e1003-fw.json` with `Authorization: Bearer <token>`. Body:
   `{"version": "1.2.3", "size": 123456, "sha256": "<64 hex digits>"}`. Size is 1 B to 4 MiB.
3. Nothing more when the version is not newer than the running one (`CARGO_PKG_VERSION`).
4. GET `<ota_base>/e1003-fw.bin` and stream it into the next slot with `EspOta`. The core
   `ImageCheck` counts the bytes and computes SHA-256.
5. When the length or the hash is wrong, or a read or write fails, the update is aborted. The
   boot slot does not change.
6. Else the new slot becomes the boot slot and the chip reboots.
7. Rollback is on (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`). The new image marks itself valid
   just before its first deep sleep (one good cycle). When it fails before that, the bootloader
   goes back to the old slot at the next reset.

## Make a release

```sh
E1003_XTENSA=1 scripts/precommit.sh            # builds out/e1003-fw.bin
cargo run -p xtask -- release out/e1003-fw.bin 0.2.0
```

The version must be the `version` in `fw/e1003-fw/Cargo.toml`. Put `out/e1003-fw.bin` and
`out/e1003-fw.json` under `ota_base` on the OTA host.

## Tests

- Host: `cargo test -p e1003-core ota` (manifest, version order, daily check, bad hash and
  bad length) and `cargo test -p xtask release` (manifest round trip).
- Hardware: when the OTA host exists (open item 6).
