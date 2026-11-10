//! Date and time values of the contract, parsed from fixed-format strings.

/// A month: `YYYY-MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    /// Year.
    pub year: u16,
    /// Month 1 to 12.
    pub month: u8,
}

/// A local date: `YYYY-MM-DD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    /// Year.
    pub year: u16,
    /// Month 1 to 12.
    pub month: u8,
    /// Day 1 to the length of the month.
    pub day: u8,
}

/// A local time: `HH:MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    /// Hour 0 to 23.
    pub hour: u8,
    /// Minute 0 to 59.
    pub minute: u8,
}

/// Digits only, then the number.
fn number<T: core::str::FromStr>(text: &str) -> Option<T> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// Two parts with exactly `a` and `b` characters, split at the last `sep`.
fn split2(text: &str, sep: char, a: usize, b: usize) -> Option<(&str, &str)> {
    let (x, y) = text.rsplit_once(sep)?;
    (x.len() == a && y.len() == b).then_some((x, y))
}

impl Month {
    /// Parses `YYYY-MM`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (y, m) = split2(text, '-', 4, 2)?;
        let month: u8 = number(m)?;
        (1..=12).contains(&month).then_some(Self {
            year: number(y)?,
            month,
        })
    }

    /// Number of days in the month.
    #[must_use]
    pub fn days(self) -> u8 {
        match self.month {
            2 if self.is_leap() => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    fn is_leap(self) -> bool {
        let y = self.year;
        y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))
    }
}

impl Date {
    /// Parses `YYYY-MM-DD` and checks the day against the month length.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (ym, d) = split2(text, '-', 7, 2)?;
        let month = Month::parse(ym)?;
        let day: u8 = number(d)?;
        (1..=month.days()).contains(&day).then_some(Self {
            year: month.year,
            month: month.month,
            day,
        })
    }

    /// The month of the date.
    #[must_use]
    pub fn month(self) -> Month {
        Month {
            year: self.year,
            month: self.month,
        }
    }
}

impl Time {
    /// Parses `HH:MM`, 00:00 to 23:59.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (h, m) = split2(text, ':', 2, 2)?;
        let hour: u8 = number(h).filter(|h| *h < 24)?;
        let minute: u8 = number(m).filter(|m| *m < 60)?;
        Some(Self { hour, minute })
    }
}
