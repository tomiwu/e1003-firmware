# Buttons and touch (issue 023)

## Pins

| Input | Pin | Use |
|---|---|---|
| Refresh button (green) | GPIO3, active low | short press: fetch now; long press (3 s): forced OTA (#139) |
| Right white button | GPIO4, active low | voice ask (wake or press) when NVS has `ask_token` (#289), else show today, then fetch; mic-test record (#300) |
| Left white button | GPIO5, active low | none in the calendar build yet |
| GT911 touch | I2C0 0x5D, INT GPIO2, RST GPIO48 | taps |

The GT911 shares I2C0 with the RTC. The firmware resets it with INT low, so it takes address
0x5D. Only the first touch point is read.

## Core rules (`e1003_core::input`)

- `Mirror` maps the raw GT911 point to panel pixels. HW 029 gives the axis order and flips;
  until then the firmware uses the raw frame.
- `TouchFlow`: one tap per press; taps closer than `DEBOUNCE_MS` (150 ms) are dropped. During
  a panel refresh only the first tap is kept. After the refresh it is used when it is younger
  than `QUEUE_MAX_AGE_MS` (1.5 s).
- `route` maps a tap to the month grid (month buttons, day, "today"), the weather button or
  the info slot. The day list has no pager (#116). Hidden buttons and empty space give no
  target.
- `Highlight` keeps the pressed target inverted for `INVERT_MS` (3 s).
- `ButtonEdge` gives one press per low edge, with the same debounce (Home, Third).
- `RefreshHold` turns a Refresh press into `Refresh` on a short release, or `ForceOta` when
  the button stays down for `FORCE_OTA_MS` (3 s).

## Firmware now

The idle loop polls every 20 ms. Every input restarts the 120 s idle time. A tap is routed
and logged. The panel inversion and the view changes come with the screen issues, because the
panel shows the grey bars until then.

## Corner dot (#319)

The dot in the top-left corner means exactly "the screen reacts to touch now". The boot paint has no dot. When the GT911 and the RTC are ready, the loop logs `touch ready t_ms=<ms>` and draws the dot with a partial refresh of its square (`dot on t_ms=<ms>`). `e1003_core::idle_dot::dot_on(touch_ready, last_input_ms, now_ms, idle_ms)` decides: off until touch is ready, on while less than 120 s have passed since the last input. The dot is cleared (`dot off`) before a Refresh-button fetch, and before the final full refresh that goes to deep sleep. The voice ask replaces the whole screen, so its last full refresh has no dot. The loop draws the dot again at the next poll.

## Tapped place first (#318)

Every tap refreshes the tapped place first. Step 1 is DU on the tapped control and the old selection (`Change.first` in `e1003_core::home::nav`): the day cell and the old cell, the Today button and the cells, the month arrow, the chips, a list row, the pager, Back, the payment preview, Skip. Step 2 is the other changed areas (day list, grid, slot) with the usual waveform. `refresh_policy::tap_plan` makes the plan. When the tap needs a full refresh (leaving the list, a new QR, the partial limit, the daily INIT), the DU step comes before it and the full refresh cleans it. The firmware shows each step before it loads the next one, and logs `tap to step 1 display done <ms> ms` from the start of the tap refresh.

## Tests

- Host: `cargo test -p e1003-core input`.
- Hardware: HW 030 (button and touch pin check).
