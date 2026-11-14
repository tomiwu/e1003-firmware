//! The JSON data contract of the home server (`/data.json`) and its typed parser.
//!
//! Rules (ADR 0005): unknown fields are ignored; `v` missing = 1; `v` > [`SUPPORTED_VERSION`]
//! is an error; the body is at most [`MAX_BODY`] bytes. Each `widgets` block is parsed
//! alone: a bad block becomes `None` and adds one to [`Data::widget_warnings`].
use alloc::string::String;
use alloc::vec::Vec;

use crate::qr::QrMatrix;

mod dress;
mod hourly;
mod raw;
mod values;

pub use dress::{Dress, DressIcon, DressItem, MAX_DRESS_ITEMS, for_today as dress_for_today};
pub(crate) use hourly::cloud_percent_from_weather_code;
pub use hourly::hourly_icon;

pub use values::{Date, Month, Time};

/// Largest accepted body in bytes.
pub const MAX_BODY: usize = 16_384;
/// The newest contract version that this firmware reads.
pub const SUPPORTED_VERSION: u32 = 1;
/// Most characters in an event title.
pub const MAX_TITLE_CHARS: usize = 120;

/// The calendar that an event comes from. The contract sends one badge letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    /// Badge letter `M`.
    M,
    /// Badge letter `A`.
    A,
    /// Badge letter `T` (shared calendar).
    T,
    /// Any other value. The screen draws no badge for it.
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
    /// The day of the event (in the month of the data).
    pub date: Date,
    /// Start time. `None` for an all-day event.
    pub start: Option<Time>,
    /// End time, if the server sends one. `None` for an all-day event.
    pub end: Option<Time>,
    /// True for an all-day event.
    pub all_day: bool,
    /// Title, 1 to [`MAX_TITLE_CHARS`] characters.
    pub title: String,
    /// The calendar of the event.
    pub child: Child,
    /// Extra person letters from the optional contract field `with` (server merge).
    pub with: Vec<Child>,
    /// Place, if any.
    pub location: Option<String>,
    /// True for an exam (optional contract field `exam`, server issue 181). Missing means
    /// `false`.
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
    /// Data from the server (a normal build). Test payments show no QR (issue 217).
    Live,
    /// A fixture build or the simulator: test payments show their QR.
    Fixture,
}

/// Stored state of a payment. `overdue` is not in the contract; see [`Payment::is_overdue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayStatus {
    /// Not paid yet.
    Pending,
    /// Paid.
    Paid,
    /// Skipped. The screen does not draw it.
    Skipped,
}

/// One payment of the `payments` widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    /// Who gets the money.
    pub recipient: String,
    /// What the payment is for.
    pub title: String,
    /// Due date (local date, Europe/Warsaw).
    pub due: Date,
    /// Stored state.
    pub status: PayStatus,
    /// Amount in grosze.
    pub amount_gr: u64,
    /// QR bit matrix. `None` when the server sends none or a matrix that is not valid.
    pub qr: Option<QrMatrix>,
    /// Raw QR scan text from `qr_payload`. The device encodes it in collapsed mode (issue 155).
    pub qr_payload: Option<String>,
    /// True when the `payments` block has `test: true` (test data, issue 217).
    pub test: bool,
}

impl Payment {
    /// `pending` and due before `today`.
    #[must_use]
    pub fn is_overdue(&self, today: Date) -> bool {
        self.status == PayStatus::Pending && self.due < today
    }

    /// False for `skipped`: a skipped payment has no row, preview, counter or QR card.
    #[must_use]
    pub fn is_drawn(&self) -> bool {
        self.status != PayStatus::Skipped
    }

    /// Open: `pending` (or overdue) with an amount above 0. Only open payments get a row, a
    /// preview line, a count or a card (issue 217).
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.status == PayStatus::Pending && self.amount_gr > 0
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
    /// Quote text.
    pub text: String,
    /// Author.
    pub author: String,
    /// 2 to 3 sentences about the author, if the server sends them.
    pub bio: Option<String>,
}

/// Optional widget blocks. A block that does not parse is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Widgets {
    /// The quote of the day.
    pub quote: Option<Quote>,
    /// Payments.
    pub payments: Option<Vec<Payment>>,
}

/// The weather now (`weather.now`): WMO code and temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherNow {
    /// WMO weather code (`now.icon`).
    pub code: u8,
    /// Temperature in whole degrees Celsius (`now.temp`, rounded half away from zero).
    pub temp_c: i16,
    /// Wind speed in km/h when the server sends `wind_kmh`.
    pub wind_kmh: Option<u8>,
}

/// Most hourly entries that the firmware keeps. Extra entries are ignored.
pub const MAX_HOURLY: usize = 48;

/// One hour of `weather.hourly`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourlyEntry {
    /// Local time of the hour (`HH:MM`).
    pub time: Time,
    /// Temperature in tenths of a degree Celsius.
    pub temp_tenths: i16,
    /// Precipitation in hundredths of a millimetre.
    pub precip_hundredths: u16,
    /// WMO weather code.
    pub code: u8,
    /// Cloud cover in percent when the server sends it or it is inferred from the icon.
    pub cloud_percent: Option<u8>,
}

/// The whole contract body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    /// Contract version.
    pub v: u32,
    /// The month of the data.
    pub month: Month,
    /// Events of the month, in server order.
    pub events: Vec<Event>,
    /// True when the server sends its last good copy.
    pub stale: bool,
    /// Widget blocks, if the server sends them.
    pub widgets: Option<Widgets>,
    /// The weather now, if the server sends it (`weather.now`).
    pub weather_now: Option<WeatherNow>,
    /// Hourly weather (`weather.hourly`), at most [`MAX_HOURLY`] entries. Empty when missing.
    pub weather_hourly: Vec<HourlyEntry>,
    /// Optional dress block for today, when the server sends it.
    pub dress: Option<Dress>,
    /// Number of widget blocks that did not parse.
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
    /// The body has more than [`MAX_BODY`] bytes.
    TooBig {
        /// Body length.
        len: usize,
    },
    /// The body is not JSON of the contract shape.
    Json {
        /// Line of the error (1-based).
        line: usize,
        /// Column of the error (1-based).
        column: usize,
    },
    /// The contract version is newer than [`SUPPORTED_VERSION`].
    Version {
        /// The version in the body.
        v: u32,
    },
    /// `month` is not `YYYY-MM` with a month 1 to 12.
    Month,
    /// The date of event `index` is bad or not in the month.
    Date {
        /// Event index.
        index: usize,
    },
    /// A time of event `index` is not `HH:MM` 00:00 to 23:59, or a timed event has no start.
    Time {
        /// Event index.
        index: usize,
    },
    /// The title of event `index` is empty or too long.
    Title {
        /// Event index.
        index: usize,
    },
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

/// Logs payment counts and whether each item has a payload. Never logs payload text.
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
