//! Which payment QR the screen draws, and for which payment (#342, contract 2026-12-28).
//!
//! Rules:
//! - A payment uses its own `qr_payload` first, then its own legacy `qr` matrix.
//! - The block-level `payments.qr` matrix has no item reference. The device uses it only
//!   when exactly one open payment is due today or overdue, and that payment has no QR of
//!   its own. With more than one such payment, the matrix cannot be tied to one payment,
//!   so it is not drawn. Proposal: `payments.qr.item`, the 0-based index in `payments.items`.
//! - Default display: one QR for the first eligible payment that is due today or overdue.
//!   If that payment has no QR, the next due payment that has a QR is used. The left column
//!   then shows that payment, so the QR and the name, amount and due date belong together.
//! - An opened payment card shows the QR of that payment only.
//! - No QR is drawn when the data is stale or offline, or when the QR is expired.
//! - Live QR codes stay off: test data from a live source has no QR (issue 217).

#[cfg(test)]
mod tests;

use alloc::borrow::Cow;
use alloc::vec::Vec;

use crate::clock::{DateTime, from_unix, is_summer_time, to_unix};
use crate::contract::{Data, DataSource, Date, Payment, Time};
use crate::qr::QrMatrix;

/// The state of the shown data that decides if a QR may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrGate {
    /// Where the data comes from.
    pub source: DataSource,
    /// The data is stale: `stale`, `payments.stale`, or older than the stale limit.
    pub stale: bool,
    /// The device is offline and shows the cached body.
    pub offline: bool,
    /// UTC Unix seconds now. `None` when the clock is not known.
    pub now_utc: Option<u64>,
}

impl QrGate {
    /// True when no QR may be drawn for any payment.
    #[must_use]
    pub fn blocks_all(&self) -> bool {
        self.stale || self.offline
    }

    /// True when the QR of `p` is expired, or its expiry cannot be checked.
    ///
    /// A QR without `qr_valid_until` is drawn only from a fixture source. From a live
    /// source it is not drawn, because the device cannot know if it is still valid.
    #[must_use]
    pub fn expired(&self, valid_until: Option<u64>) -> bool {
        match valid_until {
            Some(until) => self.now_utc.is_none_or(|now| now >= until),
            None => self.source == DataSource::Live,
        }
    }
}

/// UTC Unix seconds of a Warsaw local date and time (seconds 0).
///
/// In the repeated hour at the end of summer time, the later (winter) time is used, so an
/// expired QR is hidden, not shown longer.
#[must_use]
pub fn local_to_utc_unix(date: Date, time: Time) -> u64 {
    let local = to_unix(DateTime {
        date,
        time,
        second: 0,
    });
    let summer = local.saturating_sub(2 * 3600);
    let winter = local.saturating_sub(3600);
    let summer_fits = from_unix(summer).is_some_and(is_summer_time);
    let winter_fits = from_unix(winter).is_some_and(|utc| !is_summer_time(utc));
    match (summer_fits, winter_fits) {
        (true, false) => summer,
        _ => winter,
    }
}

/// The gate of a home screen.
#[must_use]
pub fn gate(
    data: &Data,
    source: DataSource,
    icons_stale: bool,
    offline: bool,
    today: Date,
    now: Time,
) -> QrGate {
    let payments_stale = data.widgets.as_ref().is_some_and(|w| w.payments_stale);
    QrGate {
        source,
        stale: data.stale || icons_stale || payments_stale,
        offline,
        now_utc: Some(local_to_utc_unix(today, now)),
    }
}

fn own_qr(p: &Payment, gate: &QrGate) -> Option<QrMatrix> {
    if p.amount_unknown() || gate.blocks_all() || gate.expired(p.qr_valid_until) {
        return None;
    }
    p.qr_matrix(gate.source)
}

fn has_own_qr_data(p: &Payment) -> bool {
    p.qr_payload.is_some() || p.qr.is_some()
}

fn due_now(p: &Payment, today: Date) -> bool {
    p.is_open() && p.is_due_now(today)
}

/// The payment that gets the block-level matrix, if the matrix can be tied to one payment.
///
/// With `payments.qr.item`, that item, if it is open and has no QR of its own.
/// Without it, the only open payment that is due today or overdue, if it has no QR of its own.
fn block_target(data: &Data, payments: &[Payment], today: Date) -> Option<usize> {
    match data.widgets.as_ref().and_then(|w| w.payments_qr_item) {
        Some(i) => named_target(payments, i),
        None => only_due_target(payments, today),
    }
}

/// The item named by `payments.qr.item`, if it is open and has no QR of its own.
fn named_target(payments: &[Payment], i: usize) -> Option<usize> {
    let p = payments.get(i)?;
    (p.is_open() && !has_own_qr_data(p)).then_some(i)
}

/// The only open payment due today or overdue, if it has no QR of its own.
fn only_due_target(payments: &[Payment], today: Date) -> Option<usize> {
    let mut due = payments
        .iter()
        .enumerate()
        .filter(|(_, p)| due_now(p, today));
    let (index, only) = due.next()?;
    let more = due.next().is_some();
    (!more && !has_own_qr_data(only)).then_some(index)
}

fn block_qr(data: &Data, gate: &QrGate) -> Option<QrMatrix> {
    if gate.blocks_all() || gate.expired(None) {
        return None;
    }
    let w = data.widgets.as_ref()?;
    if test_hidden(w, gate.source) {
        return None;
    }
    w.payments_qr.clone()
}

/// Test data from a live source has no QR (issue 217).
fn test_hidden(w: &crate::contract::Widgets, source: DataSource) -> bool {
    let test = w
        .payments
        .as_deref()
        .is_some_and(|list| list.iter().any(|p| p.test));
    test && source == DataSource::Live
}

/// The QR of the payment at `index` in `payments`, with the block matrix if it belongs there.
#[must_use]
pub fn qr_of(
    data: &Data,
    payments: &[Payment],
    index: usize,
    today: Date,
    gate: &QrGate,
) -> Option<QrMatrix> {
    let p = payments.get(index)?;
    if p.amount_unknown() {
        return None;
    }
    if let Some(m) = own_qr(p, gate) {
        return Some(m);
    }
    block_fallback(data, payments, index, today, gate)
}

/// The block matrix for the payment at `index`, if the block matrix belongs to it and the
/// payment has no QR data of its own.
fn block_fallback(
    data: &Data,
    payments: &[Payment],
    index: usize,
    today: Date,
    gate: &QrGate,
) -> Option<QrMatrix> {
    let p = payments.get(index)?;
    if has_own_qr_data(p) || block_target(data, payments, today) != Some(index) {
        return None;
    }
    block_qr(data, gate)
}

/// A copy of `p` that draws `matrix` (or no QR when `matrix` is `None`).
#[must_use]
pub fn with_qr(p: &Payment, matrix: Option<QrMatrix>) -> Payment {
    Payment {
        qr: matrix,
        qr_payload: None,
        ..p.clone()
    }
}

/// The payment shown in the left column with its QR, for the default display.
///
/// The first open payment due today or overdue that has a QR, in due order. When no such
/// payment has a QR, the first open payment due today or overdue, without a QR.
#[must_use]
pub fn default_payment<'a>(
    data: &Data,
    payments: &'a [Payment],
    today: Date,
    gate: &QrGate,
) -> Option<Cow<'a, Payment>> {
    let mut order: Vec<usize> = (0..payments.len())
        .filter(|&i| payments.get(i).is_some_and(|p| due_now(p, today)))
        .collect();
    order.sort_by_key(|&i| {
        payments
            .get(i)
            .map(|p| (p.due.is_none_or(|d| d >= today), p.due_order()))
    });
    let first = *order.first()?;
    for &i in &order {
        if let Some(m) = qr_of(data, payments, i, today, gate)
            && let Some(p) = payments.get(i)
        {
            return Some(Cow::Owned(with_qr(p, Some(m))));
        }
    }
    payments.get(first).map(|p| Cow::Owned(with_qr(p, None)))
}

/// The opened payment `p` (from `payments`) with the QR that belongs to it, or no QR.
#[must_use]
pub fn opened_payment(
    data: &Data,
    payments: &[Payment],
    p: &Payment,
    today: Date,
    gate: &QrGate,
) -> Payment {
    if p.amount_unknown() {
        return with_qr(p, None);
    }
    if let Some(m) = own_qr(p, gate) {
        return with_qr(p, Some(m));
    }
    let index = payments.iter().position(|q| core::ptr::eq(q, p));
    let matrix = index
        .filter(|_| !has_own_qr_data(p))
        .filter(|&i| block_target(data, payments, today) == Some(i))
        .and_then(|_| block_qr(data, gate));
    with_qr(p, matrix)
}
