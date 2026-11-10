//! The JSON shape (serde) and its conversion to the typed model.
use alloc::string::String;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{
    Child, ContractError, Date, MAX_TITLE_CHARS, Month, PayStatus, Payment, Quote,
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
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pending,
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
            let w = widgets.get_or_insert(Widgets {
                quote: None,
                payments: None,
            });
            w.quote.get_or_insert(q);
        }
        Ok(super::Data {
            v,
            month,
            events,
            stale: self.stale,
            widgets,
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
            location: self.location.filter(|l| !l.is_empty()),
        })
    }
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

fn payment(item: PaymentItem) -> Option<Payment> {
    Some(Payment {
        recipient: item.recipient,
        title: item.title,
        due: Date::parse(&item.due)?,
        status: match item.status {
            Status::Pending => PayStatus::Pending,
            Status::Paid => PayStatus::Paid,
            Status::Skipped => PayStatus::Skipped,
        },
        amount_gr: item.amount_gr,
    })
}
