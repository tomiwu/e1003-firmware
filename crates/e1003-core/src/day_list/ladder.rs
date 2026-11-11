//! The row-height ladder of the day list (UI spec v6, e1003-calendar #145).
//!
//! The day list has no pages. The rows get smaller until they fit: 132, 96, 84, then 72 px.
//! When the rows still do not fit at the smallest step, the last row shows `+N`.

use crate::layout as l;

/// The smallest timed row height: the last step of [`LADDER`].
const LAST: i32 = 72;

/// Timed row heights, largest first.
pub const LADDER: [i32; 4] = [132, 96, 84, LAST];

/// How the rows of one day fit in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// Height of a timed row (one step of [`LADDER`]).
    pub row_h: i32,
    /// Height of the all-day row; 0 when the day has no all-day events.
    pub all_day_h: i32,
    /// Number of timed events that show.
    pub shown: usize,
    /// Number of timed events that do not show. When more than 0, a `+N` row follows.
    pub more: usize,
}

/// Height of the all-day row and the number of timed rows at the step `row_h`.
fn slots(all_day: bool, row_h: i32, room: i32) -> (i32, usize) {
    let all_day_h = if all_day { row_h.min(l::ALL_DAY_H) } else { 0 };
    let count = usize::try_from((room - all_day_h) / row_h).unwrap_or(0);
    (all_day_h, count)
}

/// Fits the all-day row and `timed` rows in `room` px. Uses the first step of [`LADDER`]
/// where all rows fit. Else uses the last step and keeps the last row for `+N`.
#[must_use]
pub fn fit(all_day: bool, timed: usize, room: i32) -> Fit {
    LADDER
        .iter()
        .find_map(|&row_h| {
            let (all_day_h, count) = slots(all_day, row_h, room);
            (count >= timed).then_some(Fit {
                row_h,
                all_day_h,
                shown: timed,
                more: 0,
            })
        })
        .unwrap_or_else(|| overflow(all_day, timed, room))
}

/// The fit at the last step when the rows do not fit: the last row is `+N`.
fn overflow(all_day: bool, timed: usize, room: i32) -> Fit {
    let (all_day_h, count) = slots(all_day, LAST, room);
    let shown = count.saturating_sub(1).min(timed);
    Fit {
        row_h: LAST,
        all_day_h,
        shown,
        more: timed - shown,
    }
}
