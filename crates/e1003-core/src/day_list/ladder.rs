use alloc::string::String;

const LAST: i32 = 72;

pub const LADDER: [i32; 4] = [132, 96, 84, LAST];

/// How the rows of one day fit in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub step: i32,
    pub row_h: i32,
    pub all_day_h: i32,
    pub shown: usize,
    pub more: usize,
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
