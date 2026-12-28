use alloc::string::String;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::qr::QrMatrix;

use super::{
    Child, ContractError, Date, HourlyEntry, MAX_TITLE_CHARS, Month, PayStatus, Payment, Quote,
    SUPPORTED_VERSION, Time, Widgets,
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
    dress: Option<Value>,
    info_slot_schedule: Option<Value>,
}

#[derive(Deserialize)]
struct WeatherBlock {
    now: Option<NowBlock>,
    hourly: Option<Value>,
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
    #[serde(default)]
    with: Option<String>,
    location: Option<String>,
    #[serde(default)]
    exam: bool,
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
    bio: Option<Value>,
}

#[derive(Deserialize)]
struct PaymentsBlock {
    items: Vec<PaymentItem>,
    #[serde(default)]
    test: bool,
    /// The server QR matrix (`size` and hex `bits`). It has no item reference.
    qr: Option<Value>,
    #[serde(default)]
    stale: bool,
}

/// The parsed `payments` block.
struct ParsedPayments {
    items: Option<Vec<Payment>>,
    qr: Option<QrMatrix>,
    qr_item: Option<usize>,
    stale: bool,
}

#[derive(Deserialize)]
struct PaymentItem {
    recipient: String,
    title: String,
    #[serde(default)]
    due: Option<String>,
    #[serde(default)]
    month: Option<String>,
    status: Status,
    #[serde(default)]
    amount_gr: Option<u64>,
    #[serde(default)]
    qr_valid_until: Option<String>,
    qr_payload: Option<String>,
    qr: Option<Value>,
}

#[derive(Deserialize)]
struct QrBlock {
    size: u32,
    rows: Vec<String>,
}

#[derive(Deserialize)]
struct HexQrBlock {
    size: u32,
    bits: String,
    /// Proposed `payments.qr.item`: 0-based index in `payments.items` of the payment.
    #[serde(default)]
    item: Option<usize>,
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
    pub(super) fn validate(self, fetch_hour: Option<u8>) -> Result<super::Data, ContractError> {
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
        if let Some(parsed) =
            block::<PaymentsBlock>(self.payments, &mut warnings).map(|p| payments(p, &mut warnings))
        {
            take_top_level_payments(&mut widgets, parsed);
        }
        let (weather_now, weather_hourly) = weather(self.weather, &mut warnings, fetch_hour);
        let dress = super::dress::parse(self.dress, &mut warnings);
        let info_slot_schedule = super::schedule::parse(self.info_slot_schedule, &mut warnings);
        Ok(super::Data {
            v,
            month,
            events,
            stale: self.stale,
            widgets,
            weather_now,
            weather_hourly,
            dress,
            info_slot_schedule,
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
            exam: self.exam,
        })
    }
}

fn with_letters(raw: Option<&str>) -> Vec<Child> {
    raw.unwrap_or("")
        .chars()
        .filter_map(Child::from_letter)
        .collect()
}

type Times = (Option<Time>, Option<Time>);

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
        let parsed = block::<PaymentsBlock>(self.payments, warnings).map(|p| payments(p, warnings));
        Widgets {
            quote: block::<QuoteBlock>(self.quote, warnings).map(quote),
            payments: parsed.as_ref().and_then(|p| p.items.clone()),
            payments_qr: parsed.as_ref().and_then(|p| p.qr.clone()),
            payments_qr_item: parsed.as_ref().and_then(|p| p.qr_item),
            payments_stale: parsed.is_some_and(|p| p.stale),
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

fn weather(
    value: Option<Value>,
    warnings: &mut u8,
    fetch_hour: Option<u8>,
) -> (Option<super::WeatherNow>, Vec<HourlyEntry>) {
    let Some(block) = block::<WeatherBlock>(value, warnings) else {
        return (None, Vec::new());
    };
    (
        weather_now(block.now, warnings),
        super::hourly::hourly(block.hourly, fetch_hour),
    )
}

/// `value` times `factor`, rounded half away from zero. `None` outside `min..=max` (or not a
/// number).
pub(crate) fn scaled(value: f64, factor: f64, min: f64, max: f64) -> Option<i16> {
    if !(value >= min && value <= max) {
        return None;
    }
    let x = value * factor;
    let shifted = if x < 0.0 { x - 0.5 } else { x + 0.5 };
    #[allow(clippy::cast_possible_truncation)]
    Some(shifted as i16)
}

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

fn round_wind(v: f64) -> Option<u8> {
    if !(0.0..=255.0).contains(&v) {
        return None;
    }
    let shifted = v + 0.5;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let kmh = shifted as u8;
    Some(kmh)
}

fn round_temp(t: f64) -> Option<i16> {
    if !(t > -99.5 && t < 99.5) {
        return None;
    }
    let shifted = if t < 0.0 { t - 0.5 } else { t + 0.5 };
    #[allow(clippy::cast_possible_truncation)]
    Some(shifted as i16)
}

/// The server sends `payments` at the top level. `widgets.payments` wins.
fn take_top_level_payments(widgets: &mut Option<Widgets>, parsed: ParsedPayments) {
    if parsed.items.is_none() {
        return;
    }
    let w = widgets_bucket(widgets);
    if w.payments.is_none() {
        w.payments = parsed.items;
        w.payments_qr = parsed.qr;
        w.payments_qr_item = parsed.qr_item;
        w.payments_stale = parsed.stale;
    }
}

fn widgets_bucket(widgets: &mut Option<Widgets>) -> &mut Widgets {
    widgets.get_or_insert(Widgets {
        quote: None,
        payments: None,
        payments_qr: None,
        payments_qr_item: None,
        payments_stale: false,
    })
}

fn block<T: DeserializeOwned>(value: Option<Value>, warnings: &mut u8) -> Option<T> {
    let parsed = T::deserialize(value?).ok();
    if parsed.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    parsed
}

fn payments(block: PaymentsBlock, warnings: &mut u8) -> ParsedPayments {
    let test = block.test;
    let items: Option<Vec<Payment>> = block
        .items
        .into_iter()
        .map(|item| payment(item, test))
        .collect();
    if items.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    let parsed_qr = block.qr.and_then(|value| {
        let parsed = hex_qr(value);
        if parsed.is_none() {
            log::warn!("payments: qr is not valid, no QR is drawn");
            *warnings = warnings.saturating_add(1);
        }
        parsed
    });
    let (qr, qr_item) = parsed_qr.map_or((None, None), |(m, i)| (Some(m), i));
    ParsedPayments {
        items,
        qr,
        qr_item,
        stale: block.stale,
    }
}

fn hex_qr(value: Value) -> Option<(QrMatrix, Option<usize>)> {
    let block: HexQrBlock = serde_json::from_value(value).ok()?;
    let matrix = QrMatrix::from_hex_bits(block.size, &block.bits).ok()?;
    Some((matrix, block.item))
}

fn qr(value: Value) -> Option<QrMatrix> {
    let block: QrBlock = serde_json::from_value(value).ok()?;
    QrMatrix::parse(block.size, &block.rows).ok()
}

/// The longest `qr_payload` in characters (contract: at most 160).
const QR_PAYLOAD_MAX_CHARS: usize = 160;

/// `Ok(None)` for `due: null` or a missing `due`. `Err(())` for a `due` that is not a date.
fn due_date(due: Option<String>) -> Result<Option<Date>, ()> {
    match due {
        None => Ok(None),
        Some(text) => Date::parse(&text).map(Some).ok_or(()),
    }
}

fn payload(text: Option<String>) -> Option<String> {
    text.filter(|s| !s.is_empty() && s.chars().count() <= QR_PAYLOAD_MAX_CHARS)
}

fn payment(item: PaymentItem, test: bool) -> Option<Payment> {
    Some(Payment {
        recipient: item.recipient,
        title: item.title,
        due: due_date(item.due).ok()?,
        month: item.month.as_deref().and_then(Month::parse),
        status: match item.status {
            Status::Pending | Status::Due => PayStatus::Pending,
            Status::Paid => PayStatus::Paid,
            Status::Skipped => PayStatus::Skipped,
        },
        amount_gr: item.amount_gr.unwrap_or(0),
        qr_payload: payload(item.qr_payload),
        qr: item.qr.and_then(qr),
        qr_valid_until: item.qr_valid_until.as_deref().and_then(parse_utc),
        test,
    })
}

/// `HH:MM:SS` with an optional fraction, as a time and seconds.
fn split_seconds(time: &str) -> Option<(Time, u8)> {
    let time = time.split_once('.').map_or(time, |(t, _)| t);
    let (hm, sec) = time.rsplit_once(':')?;
    let second: u8 = sec.parse().ok().filter(|s| *s < 60)?;
    Some((Time::parse(hm)?, second))
}

/// Parses `YYYY-MM-DDTHH:MM:SS` with an optional fraction and a `Z` suffix, as UTC Unix seconds.
fn parse_utc(text: &str) -> Option<u64> {
    let body = text.strip_suffix('Z')?;
    let (date, time) = body.split_once('T')?;
    let date = Date::parse(date)?;
    let (time, second) = split_seconds(time)?;
    Some(crate::clock::to_unix(crate::clock::DateTime {
        date,
        time,
        second,
    }))
}
