# Power: wake, boot plan and deep sleep (issue 022)

## Wake sources
- Timer: every 30 min (`power::WAKE_EVERY_S`), or earlier in the morning rotation (issue 331):
  `power::next_wake_s(now, &schedule)` gives the seconds to the next window start, step change
  or window end of the last parsed `info_slot_schedule` (default window when the server sent
  none), at most 30 min and at least 1 s. `windows: []` gives 30 min. Minute resolution.
- EXT1 on GPIO4 (right white button, voice ask / deep-sleep wake, active low). esp-idf-hal
  has only the EXT1 modes "all low" and "any high". With one pin, "all low" is the same as
  "any low". At boot, `ext1_wake.rs` reads `esp_sleep_get_ext1_wakeup_status` (PRD VA-D2) and
  core `power::ext1_wake_reason` maps bit 4 to the log line `wake: ask-button`.
- GPIO3 (Refresh) is not a wake source yet: two pins need EXT1 "any low", which only the raw
  `esp_sleep_enable_ext1_wakeup` call gives (`unsafe`, see open points). GPIO5 after HW 029.

## Boot plan (core `power::boot_plan`, as the old `boot_cache`)
1. No valid RTC time, no valid cache, `last_good` 0 or a cache of another month: wait for the network.
2. Not a power-on wake, the kept shown hash equals the state hash, and the cache is younger than 1 h: no draw, wait for touch.
3. Else: draw the cache at once, then fetch.

## Kept counters
`RefreshCounters` (partials since full, day of the last INIT, shown hash) as 16 bytes
(`power::encode_state`). They are in NVS (namespace `kept`), not in RTC memory: an RTC memory
static needs `link_section`, which `forbid(unsafe_code)` blocks. About 50 writes of 16 bytes a day.

## Power-down order
1. The last refresh ends; `finish()` waits for the LUT and puts the IT8951 to sleep.
2. ITE_EN (GPIO21) low, then panel EN (GPIO11) low. The firmware keeps both `PinDriver`s
   until deep sleep, because a dropped driver resets the pin.
3. Idle: 120 s after the last input (`power::IDLE_S`; no input handling before issue 023, so from boot).
4. Wi-Fi stops (driver dropped).
5. Deep sleep with the wake sources above.

## Open points (need a decision)
- `gpio_deep_sleep_hold_en` and EXT1 "any low" are raw ESP-IDF calls (`unsafe`). The rule is "no unsafe".
  Options: one small audited module with `#[allow(unsafe_code)]`, or a safe wrapper upstream in esp-idf-hal.
- Without the hold, the enable pins are not held in deep sleep. HW 030 must measure the sleep current
  and check that the panel power stays off.
