use crate::calendar::weekday;
use crate::contract::{InfoSlotSchedule, ScheduleWindow, Time};
use crate::refresh_policy::LocalTime;

use super::LowerWidgetView;

/// The info-slot widget that the morning rotation shows at `now`, or `None` outside every
/// window. The first window that contains `now` wins. `end` is not in the window. The step
/// comes from the clock (`minutes since start / dwell % widgets`), so a late wake shows the
/// correct widget.
#[must_use]
pub fn rotation_widget(now: LocalTime, schedule: &InfoSlotSchedule) -> Option<LowerWidgetView> {
    let day = weekday(now.date);
    let minute = minutes(Time {
        hour: now.hour,
        minute: now.minute,
    });
    schedule
        .windows
        .iter()
        .filter(|w| w.days.contains(day))
        .find_map(|w| step(w, minute))
}

fn step(window: &ScheduleWindow, minute: u16) -> Option<LowerWidgetView> {
    let start = minutes(window.start);
    if !(start..minutes(window.end)).contains(&minute) {
        return None;
    }
    let index = (minute - start)
        .checked_div(window.dwell_min)?
        .checked_rem(u16::try_from(window.widgets.len()).ok()?)?;
    window.widgets.get(usize::from(index)).copied()
}

fn minutes(time: Time) -> u16 {
    u16::from(time.hour) * 60 + u16::from(time.minute)
}
