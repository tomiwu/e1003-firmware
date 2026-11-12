//! Fixed local time for the `fixture-home` build. Host-tested (see `scripts/test-fw-host.sh`).

use e1003_core::clock::DateTime;
use e1003_core::contract::{Date, Time};

/// Invented fixture calendar day (Europe/Warsaw local).
pub const FIXTURE_DAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};
/// Invented fixture wall time (Europe/Warsaw local).
pub const FIXTURE_TIME: Time = Time {
    hour: 10,
    minute: 30,
};

/// UTC [`DateTime`] for the fixture boot view. March uses CET (UTC+1) in the invented fixtures.
#[must_use]
pub fn fixture_utc() -> DateTime {
    let date = FIXTURE_DAY;
    let time = FIXTURE_TIME;
    DateTime {
        date,
        time: Time {
            hour: time.hour.saturating_sub(1),
            minute: time.minute,
        },
        second: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_utc_uses_nested_date_time_fields() {
        let utc = fixture_utc();
        assert_eq!(utc.date, FIXTURE_DAY);
        assert_eq!(utc.time.hour, 9);
        assert_eq!(utc.time.minute, 30);
        assert_eq!(utc.second, 0);
    }
}
