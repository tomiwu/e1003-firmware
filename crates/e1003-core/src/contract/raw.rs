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
    /// The server QR of the first payment that is due now (`size` and hex `bits`).
    qr: Option<Value>,
}

#[derive(Deserialize)]
struct PaymentItem {
    recipient: String,
    title: String,
    due: String,
    status: Status,
    amount_gr: u64,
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
        if let Some(list) = block::<PaymentsBlock>(self.payments, &mut warnings)
            .and_then(|p| payments(p, &mut warnings))
        {
            widgets_bucket(&mut widgets).payments.get_or_insert(list);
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

fn widgets_bucket(widgets: &mut Option<Widgets>) -> &mut Widgets {
    widgets.get_or_insert(Widgets {
        quote: None,
        payments: None,
    })
}

fn block<T: DeserializeOwned>(value: Option<Value>, warnings: &mut u8) -> Option<T> {
    let parsed = T::deserialize(value?).ok();
    if parsed.is_none() {
        *warnings = warnings.saturating_add(1);
    }
    parsed
}

fn payments(block: PaymentsBlock, warnings: &mut u8) -> Option<Vec<Payment>> {
    let test = block.test;
    let items: Option<Vec<Payment>> = block
        .items
        .into_iter()
        .map(|item| payment(item, test))
        .collect();
    let Some(mut items) = items else {
        *warnings = warnings.saturating_add(1);
        return None;
    };
    if let Some(value) = block.qr {
        if let Some(matrix) = hex_qr(value) {
            give_qr_to_due_payment(&mut items, matrix);
        } else {
            log::warn!("payments: qr is not valid, no QR is drawn");
            *warnings = warnings.saturating_add(1);
        }
    }
    Some(items)
}

/// The server sends one QR for the first open payment. Items come in server order: overdue
/// first. A payment that has its own QR keeps it.
fn give_qr_to_due_payment(items: &mut [Payment], matrix: QrMatrix) {
    let due = items
        .iter_mut()
        .find(|p| p.status == PayStatus::Pending && p.qr.is_none() && p.qr_payload.is_none());
    if let Some(p) = due {
        p.qr = Some(matrix);
    }
}

fn hex_qr(value: Value) -> Option<QrMatrix> {
    let block: HexQrBlock = serde_json::from_value(value).ok()?;
    QrMatrix::from_hex_bits(block.size, &block.bits).ok()
}

fn qr(value: Value) -> Option<QrMatrix> {
    let block: QrBlock = serde_json::from_value(value).ok()?;
    QrMatrix::parse(block.size, &block.rows).ok()
}

fn payment(item: PaymentItem, test: bool) -> Option<Payment> {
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
        test,
    })
}
