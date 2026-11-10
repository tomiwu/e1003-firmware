# ADR 0004: Refresh policy
Status: Proposed. Date: 2026-11-01.
## Decision
A pure function in `e1003-core`: input = damage rectangles, counters (partials since full, last full date), reason (timer, data, touch, button, boot), local time. Output = list of (area, mode).
- Touch press feedback: DU on the button rectangle.
- View change (day, page): GL16 on the changed rectangles.
- New month, new data in more than 50 % of the screen, leaving the payment list, idle return, a new QR, or every 5th partial: full GC16 (UI spec v6, section 9).
- First wake after 03:00 local per day: INIT then GC16 (removes ghosting, Waveshare asks for a refresh every 24 h).
- No damage and same state hash: no refresh.
- After refresh: wait LUT free, controller SLEEP.
Counters live in RTC memory. N=5 follows UI spec v6; HW issue 027 measures ghosting and can change N.
## Consequences
All rules unit-tested on host. Mode numbers are constants in the driver (`Mode::GC16` etc.).
