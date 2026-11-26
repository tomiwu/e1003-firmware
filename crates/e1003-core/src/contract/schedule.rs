use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use serde::Deserialize;
use serde_json::Value;

use super::Time;
use crate::slot::LowerWidgetView;

/// Dwell time when a valid window does not send `dwell_min`.
pub const DEFAULT_DWELL_MIN: u16 = 15;

/// A set of weekdays. Bit `n` is the weekday `n` of [`crate::calendar::weekday`] (Monday = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Weekdays(u8);

impl Weekdays {
    /// Monday to Friday.
    pub const WORKDAYS: Self = Self(0b001_1111);

    /// True when `weekday` (Monday = 0) is in the set.
    #[must_use]
    pub fn contains(self, weekday: u8) -> bool {
        weekday < 7 && self.0 & (1 << weekday) != 0
    }

    fn with(self, weekday: u8) -> Self {
        Self(self.0 | (1 << weekday))
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// One same-day rotation window of the info slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleWindow {
    pub days: Weekdays,
    pub start: Time,
    pub end: Time,
    pub dwell_min: u16,
    pub widgets: Vec<LowerWidgetView>,
}

/// The info-slot rotation schedule (`info_slot_schedule`). No windows: no rotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoSlotSchedule {
    pub windows: Vec<ScheduleWindow>,
}

impl Default for InfoSlotSchedule {
    /// Monday to Friday, 06:30 to 08:30, 15 minutes each: quote, clothes, meteogram.
    fn default() -> Self {
        Self {
            windows: vec![ScheduleWindow {
                days: Weekdays::WORKDAYS,
                start: Time {
                    hour: 6,
                    minute: 30,
                },
                end: Time {
                    hour: 8,
                    minute: 30,
                },
                dwell_min: DEFAULT_DWELL_MIN,
                widgets: vec![
                    LowerWidgetView::Quote,
                    LowerWidgetView::Clothes,
                    LowerWidgetView::Meteogram,
                ],
            }],
        }
    }
}

#[derive(Deserialize)]
struct ScheduleBlock {
    windows: Vec<Value>,
}

#[derive(Deserialize)]
struct WindowBlock {
    days: Vec<String>,
    start: String,
    end: String,
    dwell_min: Option<u16>,
    widgets: Vec<String>,
}

/// Parses `info_slot_schedule`. A missing or bad block gives the default schedule. A bad
/// window is dropped. When no window of a non-empty list is valid, the default is used.
pub(super) fn parse(value: Option<Value>, warnings: &mut u8) -> InfoSlotSchedule {
    let Some(value) = value else {
        return InfoSlotSchedule::default();
    };
    let Ok(block) = ScheduleBlock::deserialize(value) else {
        *warnings = warnings.saturating_add(1);
        return InfoSlotSchedule::default();
    };
    let sent = block.windows.len();
    let windows: Vec<ScheduleWindow> = block.windows.into_iter().filter_map(window).collect();
    if windows.len() < sent {
        *warnings = warnings.saturating_add(1);
    }
    if windows.is_empty() && sent > 0 {
        return InfoSlotSchedule::default();
    }
    InfoSlotSchedule { windows }
}

fn window(value: Value) -> Option<ScheduleWindow> {
    let block = WindowBlock::deserialize(value).ok()?;
    let start = Time::parse(&block.start)?;
    let end = Time::parse(&block.end).filter(|end| start < *end)?;
    let dwell_min = block.dwell_min.unwrap_or(DEFAULT_DWELL_MIN);
    let days = block
        .days
        .iter()
        .filter_map(|d| day(d))
        .fold(Weekdays::default(), Weekdays::with);
    let widgets: Vec<LowerWidgetView> = block.widgets.iter().filter_map(|w| widget(w)).collect();
    let valid = dwell_min >= 1 && !days.is_empty() && !widgets.is_empty();
    valid.then_some(ScheduleWindow {
        days,
        start,
        end,
        dwell_min,
        widgets,
    })
}

fn day(id: &str) -> Option<u8> {
    ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
        .iter()
        .position(|d| *d == id)
        .and_then(|i| u8::try_from(i).ok())
}

fn widget(id: &str) -> Option<LowerWidgetView> {
    match id {
        "quote" => Some(LowerWidgetView::Quote),
        "clothes" => Some(LowerWidgetView::Clothes),
        "meteogram" => Some(LowerWidgetView::Meteogram),
        _ => None,
    }
}
