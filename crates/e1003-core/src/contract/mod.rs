use alloc::string::String;
use alloc::vec::Vec;

use crate::qr::QrMatrix;

mod dress;
mod hourly;
mod raw;
mod schedule;
mod values;

pub use dress::{Dress, DressIcon, DressItem, MAX_DRESS_ITEMS, for_today as dress_for_today};
pub(crate) use hourly::cloud_percent_from_weather_code;
pub use hourly::hourly_icon;
pub use schedule::{DEFAULT_DWELL_MIN, InfoSlotSchedule, ScheduleWindow, Weekdays};

pub use values::{Date, Month, Time};

pub const MAX_BODY: usize = 16_384;
pub const SUPPORTED_VERSION: u32 = 1;
pub const MAX_TITLE_CHARS: usize = 120;

/// The calendar that an event comes from. The contract sends one badge letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    M,
    A,
    T,
    Other,
}

impl Child {
    /// Parses one person letter (`M`, `A`, or `T`). Any other character is `None`.
    #[must_use]
    pub fn from_letter(letter: char) -> Option<Self> {
        match letter {
            'M' => Some(Self::M),
            'A' => Some(Self::A),
            'T' => Some(Self::T),
            _ => None,
        }
    }

    /// Parses a badge letter. An unknown value gives [`Child::Other`].
    #[must_use]
    pub fn from_badge(badge: &str) -> Self {
        let mut chars = badge.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Self::from_letter(c).unwrap_or(Self::Other),
            _ => Self::Other,
        }
    }

    /// The badge letter that the screen shows, or `None` for [`Child::Other`].
    #[must_use]
    pub fn badge(self) -> Option<char> {
        match self {
            Self::M => Some('M'),
            Self::A => Some('A'),
            Self::T => Some('T'),
            Self::Other => None,
        }
    }
}

/// One calendar event on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub date: Date,
    pub start: Option<Time>,
    pub end: Option<Time>,
    pub all_day: bool,
    pub title: String,
    pub child: Child,
    pub with: Vec<Child>,
    pub location: Option<String>,
    pub exam: bool,
}

impl Event {
    /// Person markers for the day list, in order M, A, T. [`Child::Other`] is skipped.
    #[must_use]
    pub fn markers(&self) -> Vec<Child> {
        [Child::M, Child::A, Child::T]
            .into_iter()
            .filter(|&c| self.child == c || self.with.contains(&c))
            .collect()
    }
}

/// Where the shown data comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Live,
    Fixture,
}

/// Stored state of a payment. `overdue` is not in the contract; see [`Payment::is_overdue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayStatus {
    Pending,
    Paid,
    Skipped,
}

/// One payment of the `payments` widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    pub recipient: String,
    pub title: String,
    /// `None` when the server sends `due: null`. The device does not invent a date.
    pub due: Option<Date>,
    /// Billing month `YYYY-MM` of the payment, if the server sends `month`.
    pub month: Option<Month>,
    pub status: PayStatus,
    /// The amount in grosze. `None` when the server sends `amount_gr: null` or no `amount_gr`
    /// (unknown amount). A real 0 stays `Some(0)`.
    pub amount_gr: Option<u64>,
    pub qr: Option<QrMatrix>,
    pub qr_payload: Option<String>,
    /// `qr_valid_until` as UTC Unix seconds. `None` when the field is missing or not valid.
    pub qr_valid_until: Option<u64>,
    pub test: bool,
}

impl Payment {
    /// `pending` and due before `today`.
    #[must_use]
    pub fn is_overdue(&self, today: Date) -> bool {
        self.status == PayStatus::Pending && self.due.is_some_and(|due| due < today)
    }

    /// Due today or overdue. False when the payment has no due date.
    #[must_use]
    pub fn is_due_now(&self, today: Date) -> bool {
        self.due.is_some_and(|due| due <= today)
    }

    /// Sort key: by due date, payments without a due date last.
    #[must_use]
    pub fn due_order(&self) -> (bool, Option<Date>) {
        (self.due.is_none(), self.due)
    }

    /// False for `skipped`: a skipped payment has no row, preview, counter or QR card.
    #[must_use]
    pub fn is_drawn(&self) -> bool {
        self.status != PayStatus::Skipped
    }

    /// Open: `pending` (or overdue) with an amount that is not 0. Only open payments get a row,
    /// a preview line, a count or a card (issue 217). A payment with an unknown amount is open
    /// and is listed as "Kwota nieznana".
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.status == PayStatus::Pending && self.amount_gr != Some(0)
    }

    /// True when the amount is unknown (`amount_gr: null` or missing).
    #[must_use]
    pub fn amount_unknown(&self) -> bool {
        self.amount_gr.is_none()
    }

    /// The QR to draw: encoded from `qr_payload`, else the legacy matrix. `None` for test
    /// data from a [`DataSource::Live`] source, so that nobody can scan it (issue 217).
    #[must_use]
    pub fn qr_matrix(&self, source: DataSource) -> Option<QrMatrix> {
        if self.test && source == DataSource::Live {
            return None;
        }
        crate::qr::matrix_for_payment_draw(self.qr_payload.as_deref(), self.qr.as_ref())
    }
}

/// The quote widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub text: String,
    pub author: String,
    pub bio: Option<String>,
}

/// Optional widget blocks. A block that does not parse is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Widgets {
    pub quote: Option<Quote>,
    pub payments: Option<Vec<Payment>>,
    /// The block-level `payments.qr` matrix. It has no item reference. See [`crate::payment_qr`].
    pub payments_qr: Option<QrMatrix>,
    /// Proposed `payments.qr.item`: the 0-based index in `payments.items` that the block
    /// matrix belongs to. `None` when the server does not send it.
    pub payments_qr_item: Option<usize>,
    /// `payments.stale`: the server kept the last list after a failed download.
    pub payments_stale: bool,
}

/// The weather now (`weather.now`): WMO code and temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherNow {
    pub code: u8,
    pub temp_c: i16,
    pub wind_kmh: Option<u8>,
}

pub const MAX_HOURLY: usize = 48;

/// One hour of `weather.hourly`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourlyEntry {
    pub time: Time,
    pub temp_tenths: i16,
    pub precip_hundredths: u16,
    pub code: u8,
    pub cloud_percent: Option<u8>,
}

/// The whole contract body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    pub v: u32,
    pub month: Month,
    pub events: Vec<Event>,
    pub stale: bool,
    pub widgets: Option<Widgets>,
    pub weather_now: Option<WeatherNow>,
    pub weather_hourly: Vec<HourlyEntry>,
    pub dress: Option<Dress>,
    pub info_slot_schedule: InfoSlotSchedule,
    pub widget_warnings: u8,
}

impl Data {
    /// The `widgets.payments` list when the server sent that block.
    #[must_use]
    pub fn payments(&self) -> Option<&[Payment]> {
        self.widgets.as_ref()?.payments.as_deref()
    }
}

/// Why a body is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractError {
    TooBig { len: usize },
    Json { line: usize, column: usize },
    Version { v: u32 },
    Month,
    Date { index: usize },
    Time { index: usize },
    Title { index: usize },
}

impl core::fmt::Display for ContractError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooBig { len } => write!(f, "body has {len} bytes, limit {MAX_BODY}"),
            Self::Json { line, column } => write!(f, "bad JSON at {line}:{column}"),
            Self::Version { v } => write!(f, "contract version {v} is not supported"),
            Self::Month => f.write_str("bad month"),
            Self::Date { index } => write!(f, "event {index}: bad date"),
            Self::Time { index } => write!(f, "event {index}: bad time"),
            Self::Title { index } => write!(f, "event {index}: bad title"),
        }
    }
}

impl core::error::Error for ContractError {}

/// Parses and validates a contract body. An object-shaped `weather.hourly` needs
/// [`parse_with_fetch_hour`] or [`parse_cached_body`].
///
/// # Errors
/// A [`ContractError`] that tells the first problem.
pub fn parse(body: &[u8]) -> Result<Data, ContractError> {
    parse_with_fetch_hour(body, None)
}

/// Parses a body and builds object-shaped hourly rows from `fetch_hour` (Europe/Warsaw local).
///
/// # Errors
/// A [`ContractError`] that tells the first problem.
pub fn parse_with_fetch_hour(body: &[u8], fetch_hour: Option<u8>) -> Result<Data, ContractError> {
    if body.len() > MAX_BODY {
        return Err(ContractError::TooBig { len: body.len() });
    }
    let raw: raw::Data = serde_json::from_slice(body).map_err(|e| ContractError::Json {
        line: e.line(),
        column: e.column(),
    })?;
    let data = raw.validate(fetch_hour)?;
    log_summary(&data);
    Ok(data)
}

/// Parses a cached body. `last_good` is the UTC fetch time from the cache header.
///
/// # Errors
/// A [`ContractError`] that tells the first problem.
pub fn parse_cached_body(body: &[u8], last_good: u64) -> Result<Data, ContractError> {
    let hour = crate::clock::local_hour_at_unix(last_good);
    parse_with_fetch_hour(body, hour)
}

fn log_summary(data: &Data) {
    let Some(items) = data.payments() else {
        return;
    };
    log::debug!("payments: {} items", items.len());
    for (index, pay) in items.iter().enumerate() {
        let hint = if pay.qr_payload.is_some() {
            "present"
        } else {
            "missing"
        };
        log::debug!("payment {index}: qr_payload {hint}");
    }
}

#[cfg(test)]
mod tests;
