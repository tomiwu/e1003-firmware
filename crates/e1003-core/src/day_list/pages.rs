//! Paging of the day list rows (spec 3.4, decision 90).

use alloc::vec::Vec;

use crate::layout as l;

/// The rows of one page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The page starts with the all-day row.
    pub all_day: bool,
    /// Index of the first timed event.
    pub first: usize,
    /// Number of timed events.
    pub count: usize,
}

/// Splits the rows into pages of `capacity` px: the all-day row (96 px, first page only)
/// and `timed` rows of 132 px. Always gives at least one page.
#[must_use]
pub fn paginate(all_day: bool, timed: usize, capacity: i32) -> Vec<Page> {
    let per_page = usize::try_from(capacity / l::ROW_H).unwrap_or(0).max(1);
    let first_room = if all_day {
        capacity - l::ALL_DAY_H
    } else {
        capacity
    };
    let on_first = usize::try_from(first_room / l::ROW_H)
        .unwrap_or(0)
        .min(timed);
    let mut pages = alloc::vec![Page {
        all_day,
        first: 0,
        count: on_first
    }];
    let mut next = on_first;
    while next < timed {
        let count = per_page.min(timed - next);
        pages.push(Page {
            all_day: false,
            first: next,
            count,
        });
        next += count;
    }
    pages
}
