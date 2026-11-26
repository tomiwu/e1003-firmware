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
    let minute = minute_of_day(now);
    schedule
        .windows
        .iter()
        .filter(|w| w.days.contains(day))
        .find_map(|w| step(w, minute))
}

const DAY_MIN: u16 = 24 * 60;

/// Minutes from `now` to the next rotation boundary of any window: a window start, a step
/// change or a window end. A window of the next day counts too. `None` when no window is on
/// today or tomorrow.
#[must_use]
pub fn next_rotation_change_min(now: LocalTime, schedule: &InfoSlotSchedule) -> Option<u16> {
    let today = weekday(now.date);
    let tomorrow = (today + 1) % 7;
    let minute = minute_of_day(now);
    schedule
        .windows
        .iter()
        .flat_map(|w| {
            let later = w.days.contains(today).then(|| change_in(w, minute));
            let next_day = w
                .days
                .contains(tomorrow)
                .then(|| (DAY_MIN + minutes(w.start)).checked_sub(minute));
            [later.flatten(), next_day.flatten()]
        })
        .flatten()
        .min()
}

/// Minutes from `minute` to the next boundary of `window` on the same day.
fn change_in(window: &ScheduleWindow, minute: u16) -> Option<u16> {
    let start = minutes(window.start);
    if minute < start {
        return Some(start - minute);
    }
    let to_end = minutes(window.end).checked_sub(minute).filter(|&m| m > 0)?;
    let to_step = (minute - start)
        .checked_rem(window.dwell_min)
        .map_or(to_end, |r| window.dwell_min - r);
    Some(to_step.min(to_end))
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

fn minute_of_day(now: LocalTime) -> u16 {
    minutes(Time {
        hour: now.hour,
        minute: now.minute,
    })
}

fn minutes(time: Time) -> u16 {
    u16::from(time.hour) * 60 + u16::from(time.minute)
}
