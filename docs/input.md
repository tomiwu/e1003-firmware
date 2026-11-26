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

The dot in the top-left corner means exactly "the screen reacts to touch now". The boot paint has no dot.

- Touch is ready after the first good GT911 read in the idle loop (`e1003_core::idle_dot::TouchReady`). A read error makes it not ready again. The firmware logs each change: `touch ready t_ms=<ms>` or `touch lost t_ms=<ms>`.
- `e1003_core::idle_dot::dot_on(touch_ready, last_input_ms, now_ms, idle_ms)` decides: off while touch is not ready, on while less than 120 s have passed since the last input.
- At each poll the loop draws or clears the dot with a partial refresh of its square and logs `dot on t_ms=<ms>` or `dot off t_ms=<ms>`. The first poll after `touch ready` draws the dot (about 20 ms later).
- The dot is cleared before each step that reads no touch for a long time: a Refresh-button fetch or OTA check, the deferred idle full GC16, and the final full refresh before deep sleep. The voice ask replaces the whole screen, so its last full refresh has no dot. The loop draws the dot again at the next poll.
- Touch starts late on a boot: the firmware sets up the GT911 only after the boot paint, Wi-Fi, the fetch and the OTA check. Until then the dot stays off.
- The `fixture-home` build reads no touch, so it has no dot.

## Tap: feedback, then one update (#335)

Every tap gives exactly two display updates. No step clears the old content, and no tap starts a full refresh.

1. Feedback: the firmware copies the frame on the panel, inverts the touched element (`Change.first` in `e1003_core::home::nav`: the day cell, Today, the month arrow, the tapped chip, a list row, the pager, Back, the payment preview, Skip, Paid) and draws the corner dot (`Home::draw_feedback`). One DU update shows it (`refresh_policy::feedback_steps`). Nothing else changes, so the old event list stays on the screen. Log: `tap to step 1 display done <ms> ms`.
2. Final frame: the firmware draws the whole new frame into the buffer, then `refresh_policy::tap_plan` gives one partial update of the changed areas: each area is loaded, and one display rectangle shows them all (`display_steps`). The final frame shows the touched element normal again; only the "paid" button stays inverted during its hold. Log: `tap to final frame done <ms> ms` and `tap latency`.

A tap that needs a full refresh (leaving the list, a new QR, the partial limit, the daily INIT) gets the same partial update; the full becomes due (`full_due`) and the idle loop runs it after 5 s without input (`idle_full_plan`). The corner dot changes in the feedback update of the tap, not in a refresh of its own.

## Tests

- Host: `cargo test -p e1003-core input`.
- Hardware: HW 030 (button and touch pin check).
