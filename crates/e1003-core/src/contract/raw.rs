//! The JSON shape (serde) and its conversion to the typed model.
use alloc::string::String;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::qr::QrMatrix;

use super::{
    Child, ContractError, Date, HourlyEntry, MAX_HOURLY, MAX_TITLE_CHARS, Month, PayStatus,
    Payment, Quote, SUPPORTED_VERSION, Time, Widgets,
};

#[derive(Deserialize)]
pub(super) struct Data {
    v: Option<u32>,
    month: String,
    #[serde(default)]
    events: Vec<Event>,
    #[serde(default)]
    stale: bool,
    widgets: Option<RawWidgets>,
    quote: Option<Value>,
    payments: Option<Value>,
    weather: Option<Value>,
}

#[derive(Deserialize)]
struct WeatherBlock {
    now: Option<NowBlock>,
    hourly: Option<Value>,
}

#[derive(Deserialize)]
struct HourItem {
    time: String,
    temp: f64,
    precip: f64,
    icon: u8,
}

#[derive(Deserialize)]
struct NowBlock {
    temp: f64,
    icon: u8,
    wind_kmh: Option<f64>,
    #[allow(dead_code)]
    wind_deg: Option<u16>,
}

#[derive(Deserialize)]
struct Event {
    date: String,
    start: Option<String>,
    end: Option<String>,
    #[serde(default)]
    all_day: bool,
    title: String,
    child: Option<String>,
    /// Other person letters when the server merges identical events (`"A"`, `"AT"`, …).
    #[serde(default)]
    with: Option<String>,
    location: Option<String>,
}

#[derive(Deserialize)]
struct RawWidgets {
    quote: Option<Value>,
    payments: Option<Value>,
}

#[derive(Deserialize)]
struct QuoteBlock {
    text: String,
    author: String,
    /// A string in the server contract. Another shape is ignored.
    bio: Option<Value>,
}

#[derive(Deserialize)]
struct PaymentsBlock {
    items: Vec<PaymentItem>,
}

#[derive(Deserialize)]
struct PaymentItem {
    recipient: String,
    title: String,
    due: String,
    status: Status,
    amount_gr: u64,
    /// Optional scan text. An empty string is treated as absent.
    qr_payload: Option<String>,
    /// Matrix block. A block that is not valid gives no QR.
    qr: Option<Value>,
}

#[derive(Deserialize)]
struct QrBlock {
    size: u32,
    rows: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pending,
    Due,
    Paid,
    Skipped,
}

impl Data {
    pub(super) fn validate(self) -> Result<super::Data, ContractError> {
        let v = self.v.unwrap_or(1);
        if v > SUPPORTED_VERSION {
            return Err(ContractError::Version { v });
        }
        let month = Month::parse(&self.month).ok_or(ContractError::Month)?;
        let events = self
            .events
            .into_iter()
            .enumerate()
            .map(|(index, e)| e.validate(index, month))
            .collect::<Result<Vec<_>, _>>()?;
        let mut warnings = 0u8;
        let mut widgets = self.widgets.map(|w| w.parse(&mut warnings));
        // The server sends `quote` at the top level (data-contract.md); `widgets.quote` wins.
        if let Some(q) = block::<QuoteBlock>(self.quote, &mut warnings).map(quote) {
            widgets_bucket(&mut widgets).quote.get_or_insert(q);
        }
        // Top-level `payments` (calendar contract); `widgets.payments` wins.
        if let Some(list) = block::<PaymentsBlock>(self.payments, &mut warnings)
            .and_then(|p| payments(p, &mut warnings))
        {
            widgets_bucket(&mut widgets).payments.get_or_insert(list);
        }
        let (weather_now, weather_hourly) = weather(self.weather, &mut warnings);
        Ok(super::Data {
            v,
            month,
            events,
            stale: self.stale,
            widgets,
            weather_now,
            weather_hourly,
            widget_warnings: warnings,
        })
    }
}

impl Event {
    fn validate(self, index: usize, month: Month) -> Result<super::Event, ContractError> {
        let date = Date::parse(&self.date)
            .filter(|d| d.month() == month)
            .ok_or(ContractError::Date { index })?;
        let (start, end) =
            times(self.all_day, self.start, self.end).ok_or(ContractError::Time { index })?;
        let chars = self.title.chars().count();
        if !(1..=MAX_TITLE_CHARS).contains(&chars) {
            return Err(ContractError::Title { index });
        }
        Ok(super::Event {
            date,
            start,
            end,
            all_day: self.all_day,
            title: self.title,
            child: self
                .child
                .as_deref()
                .map_or(Child::Other, Child::from_badge),
            with: with_letters(self.with.as_deref()),
            location: self.location.filter(|l| !l.is_empty()),
        })
    }
}

/// Letters in `with` that are M, A or T. Other characters are ignored.
fn with_letters(raw: Option<&str>) -> Vec<Child> {
    raw.unwrap_or("")
        .chars()
        .filter_map(Child::from_letter)
        .collect()
}

type Times = (Option<Time>, Option<Time>);

/// All-day events have no times. A timed event needs a start; the end is optional.
fn times(all_day: bool, start: Option<String>, end: Option<String>) -> Option<Times> {
    if all_day {
        return Some((None, None));
    }
    let start = Time::parse(&start?)?;
    let end = match end.filter(|e| !e.is_empty()) {
        Some(e) => Some(Time::parse(&e)?),
        None => None,
    };
    Some((Some(start), end))
}

impl RawWidgets {
    fn parse(self, warnings: &mut u8) -> Widgets {
        Widgets {
            quote: block::<QuoteBlock>(self.quote, warnings).map(quote),
            payments: block::<PaymentsBlock>(self.payments, warnings)
                .and_then(|p| payments(p, warnings)),
        }
    }
}

fn quote(q: QuoteBlock) -> Quote {
    Quote {
        text: q.text,
        author: q.author,
        bio: q
            .bio
            .and_then(|b| b.as_str().map(String::from))
            .filter(|b| !b.is_empty()),
    }
}

/// The `weather` block: `now` and `hourly`. A bad block gives nothing and one warning.
fn weather(
    value: Option<Value>,
    warnings: &mut u8,
) -> (Option<super::WeatherNow>, Vec<HourlyEntry>) {
    let Some(block) = block::<WeatherBlock>(value, warnings) else {
        return (None, Vec::new());
    };
    (weather_now(block.now, warnings), hourly(block.hourly))
}

/// `weather.hourly`. A value that is not a list is missing. An entry that does not parse is
/// skipped. The list keeps the first [`MAX_HOURLY`] good entries.
fn hourly(value: Option<Value>) -> Vec<HourlyEntry> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| HourItem::deserialize(v).ok().and_then(|i| hour(&i)))
        .take(MAX_HOURLY)
        .collect()
}

fn hour(item: &HourItem) -> Option<HourlyEntry> {
    Some(HourlyEntry {
        time: Time::parse(&item.time)?,
        temp_tenths: scaled(item.temp, 10.0, -99.9, 99.9)?,
        precip_hundredths: u16::try_from(scaled(item.precip, 100.0, 0.0, 99.99)?).ok()?,
        code: item.icon,
    })
}

/// `value` times `factor`, rounded half away from zero. `None` outside `min..=max` (or not a
/// number).
fn scaled(value: f64, factor: f64, min: f64, max: f64) -> Option<i16> {
    if !(value >= min && value <= max) {
        return None;
    }
    let x = value * factor;
    let shifted = if x < 0.0 { x - 0.5 } else { x + 0.5 };
    // In range (checked above), so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    Some(shifted as i16)
}

/// `weather.now`. A temperature outside -99..=99 °C is `None` with a warning.
fn weather_now(now: Option<NowBlock>, warnings: &mut u8) -> Option<super::WeatherNow> {
    let now = now?;
    let temp_c = round_temp(now.temp);
    if temp_c.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    let wind_kmh = now.wind_kmh.and_then(round_wind);
    Some(super::WeatherNow {
        code: now.icon,
        temp_c: temp_c?,
        wind_kmh,
    })
}

/// Whole km/h, half away from zero. `None` outside 0..=255.
fn round_wind(v: f64) -> Option<u8> {
    if !(0.0..=255.0).contains(&v) {
        return None;
    }
    let shifted = v + 0.5;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let kmh = shifted as u8;
    Some(kmh)
}

/// Whole degrees, half away from zero. `None` outside -99..=99 (or not a number).
fn round_temp(t: f64) -> Option<i16> {
    if !(t > -99.5 && t < 99.5) {
        return None;
    }
    let shifted = if t < 0.0 { t - 0.5 } else { t + 0.5 };
    // In range, so the cast cannot truncate; `as` rounds toward zero, which gives half away
    // from zero after the shift.
    #[allow(clippy::cast_possible_truncation)]
    Some(shifted as i16)
}

/// Ensures `widgets` exists so a top-level block can merge in. Parsed `widgets.*` still wins.
fn widgets_bucket(widgets: &mut Option<Widgets>) -> &mut Widgets {
    widgets.get_or_insert(Widgets {
        quote: None,
        payments: None,
    })
}

/// Parses one block. A bad block is `None` and adds a warning.
fn block<T: DeserializeOwned>(value: Option<Value>, warnings: &mut u8) -> Option<T> {
    let parsed = T::deserialize(value?).ok();
    if parsed.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    parsed
}

/// The payments, or `None` with a warning when one due date is bad.
fn payments(block: PaymentsBlock, warnings: &mut u8) -> Option<Vec<Payment>> {
    let items: Option<Vec<Payment>> = block.items.into_iter().map(payment).collect();
    if items.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    items
}

/// The matrix of a payment, or `None` when the block or the matrix is not valid.
fn qr(value: Value) -> Option<QrMatrix> {
    let block: QrBlock = serde_json::from_value(value).ok()?;
    QrMatrix::parse(block.size, &block.rows).ok()
}

fn payment(item: PaymentItem) -> Option<Payment> {
    Some(Payment {
        recipient: item.recipient,
        title: item.title,
        due: Date::parse(&item.due)?,
        status: match item.status {
            Status::Pending | Status::Due => PayStatus::Pending,
            Status::Paid => PayStatus::Paid,
            Status::Skipped => PayStatus::Skipped,
        },
        amount_gr: item.amount_gr,
        qr_payload: item.qr_payload.filter(|s| !s.is_empty()),
        qr: item.qr.and_then(qr),
    })
}
