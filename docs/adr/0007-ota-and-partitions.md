# ADR 0007: OTA and partition table
Status: Proposed. Date: 2026-11-01.
## Decision
- Partition table for 32 MB flash (`partitions.csv`): nvs 24K, otadata 8K, phy_init 4K, ota_0 8M, ota_1 8M, storage 8M (data cache), coredump 64K. `CONFIG_ESPTOOLPY_FLASHSIZE_32MB` and flash size override (stock header says 16 MiB).
- ESP-IDF app rollback enabled. New image marks itself valid after one good wake cycle (Wi-Fi + fetch + draw).
- OTA pull: on the timer wake once per day (and on a long press of Refresh) the device GETs `<ota_base>/e1003-fw.json` (version, size, sha256) and then `<ota_base>/e1003-fw.bin`. Header `Authorization: Bearer <token>`. `ota_base` and token are in NVS. SHA-256 is checked before switch.
- OTA host: default = static files on the home NVR (small nginx container or a route in e1003-server, decided by Tomasz, open item 6).
- First flash over USB with espflash 4.7.0 after a full backup.
## Consequences
Box cannot push to the device; release files go via GitHub Releases and a LAN copy step.
