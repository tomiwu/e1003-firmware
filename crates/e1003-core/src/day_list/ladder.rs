//! The row-height ladder of the day list (UI spec v6, e1003-calendar #145).
//!
//! The day list has no pages. The rows get smaller until they fit: 132, 96, 84, then 72 px.
//! When the rows still do not fit at the smallest step, the last row shows `+N`.
//! When all rows fit at a step, the free room goes to the rows, up to the first step (#201).

use alloc::string::String;

/// The smallest timed row height: the last step of [`LADDER`].
const LAST: i32 = 72;

/// Timed row heights, largest first.
pub const LADDER: [i32; 4] = [132, 96, 84, LAST];

/// How the rows of one day fit in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// The step of [`LADDER`] where all rows fit.
    pub step: i32,
    /// Height of each row: the step plus its part of the free room, at most `LADDER[0]`.
    pub row_h: i32,
    /// Total height of the all-day rows; 0 when the day has no all-day events.
    pub all_day_h: i32,
    /// Number of timed events that show.
    pub shown: usize,
    /// Number of timed events that do not show. When more than 0, a `+N` row follows.
    pub more: usize,
    /// Room under the last row, in px.
    pub free: i32,
}

impl Fit {
    /// The `day list: row <h> px, free <n> px` log line.
    #[must_use]
    pub fn log_line(&self) -> String {
        alloc::format!("day list: row {} px, free {} px", self.row_h, self.free)
    }

    /// Number of all-day rows: one row for each all-day event (#175, #204).
    #[must_use]
    pub fn all_day_rows(&self) -> usize {
        self.all_day_h
            .checked_div(self.row_h)
            .and_then(|rows| usize::try_from(rows).ok())
            .unwrap_or(0)
    }

    /// The `all-day: <n> events, <rows> rows` log line for `events` all-day events (#204).
    #[must_use]
    pub fn all_day_log_line(&self, events: usize) -> String {
        alloc::format!("all-day: {events} events, {} rows", self.all_day_rows())
    }
}

/// Height of the all-day block and the number of timed rows at the step `row_h`.
fn slots(all_day: usize, row_h: i32, room: i32) -> (i32, usize) {
    let all_day_h = all_day_rows(all_day).saturating_mul(row_h);
    let count = usize::try_from((room - all_day_h) / row_h).unwrap_or(0);
    (all_day_h, count)
}

/// Fits the all-day rows and `timed` rows in `room` px. Uses the first step of [`LADDER`]
/// where all rows fit, then makes the rows taller to fill the room. Else uses the last step
/// and keeps the last row for `+N`.
#[must_use]
pub fn fit(all_day: usize, timed: usize, room: i32) -> Fit {
    LADDER
        .iter()
        .find_map(|&step| {
            let (_, count) = slots(all_day, step, room);
            (count >= timed).then(|| stretch(all_day, timed, room, step))
        })
        .unwrap_or_else(|| overflow(all_day, timed, room))
}

/// The fit at `step` with the free room shared by all rows, up to `LADDER[0]` each.
fn stretch(all_day: usize, timed: usize, room: i32, step: i32) -> Fit {
    let rows = i32::try_from(all_day + timed).unwrap_or(i32::MAX);
    let row_h = if rows == 0 {
        step
    } else {
        (room / rows).clamp(step, LADDER[0])
    };
    Fit {
        step,
        row_h,
        all_day_h: all_day_rows(all_day).saturating_mul(row_h),
        shown: timed,
        more: 0,
        free: (room - rows.saturating_mul(row_h)).max(0),
    }
}

fn all_day_rows(all_day: usize) -> i32 {
    i32::try_from(all_day).unwrap_or(i32::MAX)
}

/// The fit at the last step when the rows do not fit: the last row is `+N`.
fn overflow(all_day: usize, timed: usize, room: i32) -> Fit {
    let (all_day_h, count) = slots(all_day, LAST, room);
    let shown = count.saturating_sub(1).min(timed);
    let timed_rows = i32::try_from(shown + 1).unwrap_or(i32::MAX);
    let used = all_day_h + timed_rows * LAST;
    Fit {
        step: LAST,
        row_h: LAST,
        all_day_h,
        shown,
        more: timed - shown,
        free: (room - used).max(0),
    }
}
