use crate::calendar::weekday;
use crate::contract::{InfoSlotSchedule, ScheduleWindow, Time};
use crate::refresh_policy::LocalTime;

use super::LowerWidgetView;

/// One step of the morning rotation: the widgets of its window and the scheduled one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotationStep<'a> {
    /// Minute of the day when the step started. A tap holds while this stays the same.
    pub start: u16,
    widgets: &'a [LowerWidgetView],
    index: usize,
}

impl RotationStep<'_> {
    /// The scheduled widget of the step.
    #[must_use]
    pub fn widget(&self) -> Option<LowerWidgetView> {
        self.widgets.get(self.index).copied()
    }

    /// The window widgets from the scheduled one on, each once, wrapping to the start.
    pub fn order(&self) -> impl Iterator<Item = LowerWidgetView> + '_ {
        self.widgets
            .iter()
            .cycle()
            .skip(self.index)
            .take(self.widgets.len())
            .copied()
    }
}

/// The info-slot widget that the morning rotation shows at `now`, or `None` outside every
/// window. The first window that contains `now` wins. `end` is not in the window. The step
/// comes from the clock (`minutes since start / dwell % widgets`), so a late wake shows the
/// correct widget.
#[must_use]
pub fn rotation_widget(now: LocalTime, schedule: &InfoSlotSchedule) -> Option<LowerWidgetView> {
    rotation_step(now, schedule)?.widget()
}

/// The rotation step at `now`, or `None` outside every window. See [`rotation_widget`].
#[must_use]
pub fn rotation_step(now: LocalTime, schedule: &InfoSlotSchedule) -> Option<RotationStep<'_>> {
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

fn step(window: &ScheduleWindow, minute: u16) -> Option<RotationStep<'_>> {
    let start = minutes(window.start);
    if !(start..minutes(window.end)).contains(&minute) {
        return None;
    }
    let elapsed = minute - start;
    let step = elapsed.checked_div(window.dwell_min)?;
    let index = usize::from(step).checked_rem(window.widgets.len())?;
    Some(RotationStep {
        start: minute - elapsed % window.dwell_min,
        widgets: &window.widgets,
        index,
    })
}

fn minutes(time: Time) -> u16 {
    u16::from(time.hour) * 60 + u16::from(time.minute)
}
