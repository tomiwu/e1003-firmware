# OTA update (issue 025, build number in issue 139)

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
   (`kept/ota_day`). A long Refresh press (3 s) also starts a check (`ota::due(.., true)`).
2. GET `<ota_base>/e1003-fw.json` with `Authorization: Bearer <token>`. Body:
   `{"version": "1.2.3", "build": 42, "size": 123456, "sha256": "<64 hex digits>"}`.
   `build` is optional (default 0). Size is 1 B to 4 MiB.
3. Nothing more when the version and build are not newer than the running ones
   (`CARGO_PKG_VERSION` and `E1003_BUILD`). Same semver with a higher build is newer.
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
cargo run -p xtask -- release out/e1003-fw.bin 0.1.0
# or with an explicit build: cargo run -p xtask -- release out/e1003-fw.bin 0.1.0 123
```

The version must be the `version` in `fw/e1003-fw/Cargo.toml`. The build number comes from the
optional third argument, else `E1003_BUILD`, else `git rev-list --count HEAD`. Put
`out/e1003-fw.bin` and `out/e1003-fw.json` under `ota_base` on the OTA host.

## LAN test from the box (issue 139)

The box is not on the home LAN. Serve the files on the Mac (or another host that the device
reaches), then copy the release from the box.

1. On the box, build the image and write the manifest (see above). The build number in the
   manifest must be higher than the number in the running firmware (boot log: `0.1.0+N`).
2. Copy `out/e1003-fw.bin` and `out/e1003-fw.json` to the Mac project folder (CopyFromBox).
3. On the Mac, put both files in one directory that a local static HTTP server can read. Set
   NVS `ota_base` to that URL path (no trailing slash) and `ota_token` to the Bearer token.
   Use the provision tool. Do not put host names, LAN addresses or tokens in the repo.
4. On the device: long-press Refresh for 3 s. The log shows `force ota: long refresh press`,
   then the OTA result. Or wait for the daily check after a wake with a new local day.

## Tests

- Host: `cargo test -p e1003-core ota` (manifest, version order, build number, daily check, bad
  hash and bad length), `cargo test -p e1003-core refresh_hold` (short and long Refresh), and
  `cargo test -p xtask release` (manifest round trip with build).
- Hardware: issue #33 (OTA test on the device).
