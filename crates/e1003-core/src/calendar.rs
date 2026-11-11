//! Calendar maths: weekdays (Monday first), month steps and the week rows of a month.

use crate::contract::{Date, Month};

/// Weekday of a date, Monday = 0 ... Sunday = 6 (ISO 8601 order).
#[must_use]
pub fn weekday(date: Date) -> u8 {
    // Sakamoto's method; gives Sunday = 0.
    const T: [u16; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = date.year - u16::from(date.month < 3);
    let t = T
        .get(usize::from(date.month.saturating_sub(1)))
        .copied()
        .unwrap_or(0);
    let sunday_first = (y + y / 4 - y / 100 + y / 400 + t + u16::from(date.day)) % 7;
    u8::try_from((sunday_first + 6) % 7).unwrap_or(0)
}

/// Weekday of the first day of the month, Monday = 0.
#[must_use]
pub fn first_weekday(month: Month) -> u8 {
    weekday(Date {
        year: month.year,
        month: month.month,
        day: 1,
    })
}

/// Number of week rows (4 to 6) that the month needs in a Monday-first grid.
#[must_use]
pub fn week_rows(month: Month) -> u8 {
    (first_weekday(month) + month.days()).div_ceil(7)
}

/// The month before.
#[must_use]
pub fn prev_month(month: Month) -> Month {
    if month.month <= 1 {
        Month {
            year: month.year.saturating_sub(1),
            month: 12,
        }
    } else {
        Month {
            year: month.year,
            month: month.month - 1,
        }
    }
}

/// The month after.
#[must_use]
pub fn next_month(month: Month) -> Month {
    if month.month >= 12 {
        Month {
            year: month.year.saturating_add(1),
            month: 1,
        }
    } else {
        Month {
            year: month.year,
            month: month.month + 1,
        }
    }
}

/// The Monday of the ISO week that contains `date`.
#[must_use]
pub fn week_start(date: Date) -> Date {
    add_days(date, -i32::from(weekday(date)))
}

/// `date` plus `days` calendar days (negative `days` goes back).
#[must_use]
pub fn add_days(mut date: Date, days: i32) -> Date {
    let forward = days >= 0;
    for _ in 0..days.unsigned_abs() {
        if forward {
            let last = date.month().days();
            if date.day < last {
                date.day += 1;
            } else if date.month < 12 {
                date.month += 1;
                date.day = 1;
            } else {
                date.year += 1;
                date.month = 1;
                date.day = 1;
            }
        } else if date.day > 1 {
            date.day -= 1;
        } else if date.month > 1 {
            date.month -= 1;
            date.day = date.month().days();
        } else {
            date.year -= 1;
            date.month = 12;
            date.day = 31;
        }
    }
    date
}

/// Polish name of the month (nominative), as in the month title.
#[must_use]
pub fn month_name(month: Month) -> &'static str {
    const NAMES: [&str; 12] = [
        "Styczeń",
        "Luty",
        "Marzec",
        "Kwiecień",
        "Maj",
        "Czerwiec",
        "Lipiec",
        "Sierpień",
        "Wrzesień",
        "Październik",
        "Listopad",
        "Grudzień",
    ];
    NAMES
        .get(usize::from(month.month.saturating_sub(1)))
        .copied()
        .unwrap_or("")
}

/// Column letters of the grid header, Monday first.
pub const WEEKDAY_LETTERS: [&str; 7] = ["P", "W", "Ś", "C", "P", "S", "N"];

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: u16, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    fn m(year: u16, month: u8) -> Month {
        Month { year, month }
    }

    #[test]
    fn weekday_of_known_dates() {
        assert_eq!(weekday(d(2026, 11, 10)), 1, "Tuesday");
        assert_eq!(weekday(d(2026, 11, 1)), 6, "Sunday");
        assert_eq!(weekday(d(2000, 1, 1)), 5, "Saturday");
        assert_eq!(weekday(d(2028, 2, 29)), 1, "Tuesday, leap day");
        assert_eq!(weekday(d(2024, 3, 1)), 4, "Friday after a leap February");
        assert_eq!(weekday(d(2100, 3, 1)), 0, "Monday; 2100 is not a leap year");
    }

    #[test]
    fn week_rows_from_4_to_6() {
        assert_eq!(
            week_rows(m(2027, 2)),
            4,
            "February 2027 starts on Monday, 28 days"
        );
        assert_eq!(week_rows(m(2028, 2)), 5);
        assert_eq!(week_rows(m(2026, 11)), 6, "starts on Sunday");
        assert_eq!(week_rows(m(2026, 3)), 6, "31 days from Sunday");
    }

    #[test]
    fn month_steps_wrap_the_year() {
        assert_eq!(prev_month(m(2027, 1)), m(2026, 12));
        assert_eq!(next_month(m(2026, 12)), m(2027, 1));
        assert_eq!(prev_month(m(2026, 6)), m(2026, 5));
        assert_eq!(next_month(m(2026, 6)), m(2026, 7));
    }

    #[test]
    fn week_start_is_monday() {
        let tuesday = d(2031, 3, 11);
        assert_eq!(week_start(tuesday), d(2031, 3, 10));
    }

    #[test]
    fn month_names_are_polish() {
        assert_eq!(month_name(m(2026, 1)), "Styczeń");
        assert_eq!(month_name(m(2026, 10)), "Październik");
        assert_eq!(month_name(m(2026, 13)), "");
    }
}
