//! Pick the payment that collapses the calendar (issue 154, part 2 wiring).

use crate::contract::{Date, PayStatus, Payment};

/// The payment to show in collapsed mode: `pending` or contract `due`, positive amount, due on or
/// before `today`. Overdue items come first (earliest due date). Among ties, prefer `qr_payload`,
/// then a legacy QR matrix.
#[must_use]
pub fn due_payment(payments: &[Payment], today: Date) -> Option<&Payment> {
    payments
        .iter()
        .filter(|p| candidate(p, today))
        .min_by(|a, b| cmp_pick(a, b, today))
}

fn candidate(p: &Payment, today: Date) -> bool {
    p.is_drawn() && p.status == PayStatus::Pending && p.amount_gr > 0 && p.due <= today
}

fn cmp_pick(a: &Payment, b: &Payment, today: Date) -> core::cmp::Ordering {
    tier(a, today)
        .cmp(&tier(b, today))
        .then_with(|| a.due.cmp(&b.due))
        .then_with(|| qr_rank(a).cmp(&qr_rank(b)))
}

/// `0` = overdue, `1` = due today.
fn tier(p: &Payment, today: Date) -> u8 {
    u8::from(p.due >= today)
}

fn qr_rank(p: &Payment) -> u8 {
    match (p.qr_payload.is_some(), p.qr.is_some()) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    }
}
