# Glossary
| Term | Meaning |
|---|---|
| E1003 | Seeed reTerminal E1003: ESP32-S3 device with a 10.3 inch e-paper panel. |
| IT8951 | ITE e-paper controller on the panel board. The firmware talks to it over SPI. |
| HRDY | Host-ready pin of the IT8951 (GPIO13). LOW means busy. |
| Preamble | First 16-bit word of an SPI frame: 0x6000 command, 0x0000 write, 0x1000 read. |
| VCOM | Common voltage of the panel. About -1.40 V on E1003. |
| LUT / waveform | Table that drives the pixels for one refresh mode. |
| INIT, DU, GC16, GL16, A2, DU4 | Refresh modes 0, 1, 2, 3, 6, 7. GC16 = full 16 greys with flash. GL16 = 16 greys, less flash. DU = fast black/white. |
| Ghosting | Rest of an old image after partial refreshes. |
| Partial refresh | Refresh of one rectangle (area), not the full panel. |
| Full refresh | GC16 refresh of the full panel. |
| Gray4 | 4-bit grey pixel, 0 = black, 15 = white. |
| 4bpp | 4 bits per pixel. Two pixels per byte. |
| Framebuffer | Memory that holds all pixels of the screen. Front = shown. Back = next. |
| Damage region | Rectangle where back and front framebuffers differ. |
| PSRAM | 8 MB external RAM of the ESP32-S3. |
| Deep sleep | ESP32-S3 low-power state. Only RTC memory and RTC GPIOs stay on. |
| EXT1 | Deep-sleep wake source from one or more RTC GPIOs. |
| RTC (chip) | PCF8563 real-time clock on I2C 0x51. |
| SNTP | Network time protocol client. |
| OTA | Over-the-air firmware update. Two app slots and rollback. |
| NVS | Non-volatile storage partition (key-value). |
| Data contract | The JSON format of `/data.json` from `e1003-server`. |
| QR bit matrix | QR code as rows of bits in JSON. The device draws the pixels. |
| Info slot | Area 1120x500 at x716-1836, y888-1388. Shows quote, payments or weather. |
| Child letter | M, A (T planned): which calendar an event belongs to. |
| Stale | Server flag: the data is the last good copy. |
| Golden file | Expected output (SPI sequence or PNG) stored in the repo. |
| Snapshot test | Render a scene and compare with a golden PNG. |
| Mock SPI | Test SPI device that records all words. |
| BSP | Board support: pins and power of the E1003. |
| Sandcastle | The agent loop that implements issues in a Podman container. |
| Smoke test | Short check on the real device after a merge. |
