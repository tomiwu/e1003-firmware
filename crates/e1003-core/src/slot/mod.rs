mod lower;
pub(crate) mod payment;
mod quote;
mod rotation;

pub use lower::{
    LowerWidgetResetReason, LowerWidgetView, NavChangeReason, NavView, lower_widget_log_line,
    nav_view_log, reset_lower_to_quote,
};
pub use rotation::{RotationStep, next_rotation_change_min, rotation_step, rotation_widget};
#[cfg(test)]
mod lower_widget_tests;
#[cfg(test)]
mod rotation_tests;
#[cfg(test)]
mod rotation_view_tests;
#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{DataSource, Date, Payment, Quote};
use crate::framebuffer::FrameBuffer;
use crate::layout::{self as layout, Rect};

pub use payment::{format_amount, format_due};
pub use quote::wrap;

pub const SLOT: Rect = layout::slot_content_rect(layout::right_column_layout(0, false).lower);
pub const LINE: i32 = 4;
pub const PREVIEW_DAYS: u8 = 7;

/// What the slot shows, highest priority first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotView {
    Clothes,
    Weather,
    PaymentCard(usize),
    PaymentPreview,
    Quote,
    Fallback,
}

/// User state of the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotState {
    pub lower: LowerWidgetView,
    /// The rotation step ([`RotationStep::start`]) in which the user chose `lower`. `None`:
    /// chosen outside the morning rotation.
    pub step: Option<u16>,
}

impl SlotState {
    /// The choice of the user that holds in the rotation step `step`. A choice holds only in
    /// the step where it was made, so it ends at the next step and when the window ends.
    #[must_use]
    pub fn choice(self, step: Option<u16>) -> Option<LowerWidgetView> {
        (self.step == step).then_some(self.lower)
    }

    /// Returns the lower widget to the quote and ends a choice made in a rotation step.
    /// Returns `true` when it changed.
    #[must_use]
    pub fn reset_lower_to_quote(&mut self, reason: LowerWidgetResetReason) -> bool {
        let pinned = self.step.take().is_some();
        if !reset_lower_to_quote(&mut self.lower, reason) && !pinned {
            return false;
        }
        log::info!("{}", nav_view_log(NavView::Quote, reason.into()));
        true
    }

    /// The weather chip selects the clothes view (issue #194). Without a dress set it falls
    /// back to the meteogram. Returns `true` when the view changed.
    pub fn select_weather(&mut self, has_dress: bool, has_weather: bool) -> bool {
        if has_dress {
            self.select(LowerWidgetView::Clothes, NavChangeReason::Tap)
        } else if has_weather {
            self.select(LowerWidgetView::Meteogram, NavChangeReason::NoDress)
        } else {
            false
        }
    }

    /// The meteogram chip selects the meteogram (issue #194). Returns `true` when the view
    /// changed.
    pub fn select_meteogram(&mut self, has_weather: bool) -> bool {
        has_weather && self.select(LowerWidgetView::Meteogram, NavChangeReason::Tap)
    }

    fn select(&mut self, next: LowerWidgetView, reason: NavChangeReason) -> bool {
        if self.lower == next {
            return false;
        }
        self.lower = next;
        log::info!("{}", nav_view_log(next.nav_view(), reason));
        true
    }
}

/// What the slot can show now.
#[derive(Debug, Clone, Copy)]
pub struct SlotInput<'a> {
    pub today: Date,
    pub payments: &'a [Payment],
    pub quote: Option<&'a Quote>,
    pub has_weather: bool,
    pub has_dress: bool,
    pub hide_due_card: bool,
    pub source: DataSource,
    /// The morning rotation step now, `None` outside the windows.
    pub rotation: Option<RotationStep<'a>>,
    /// How the QR of a payment card is chosen (#342).
    pub qr: QrSource<'a>,
}

/// How a slot payment card gets its QR.
#[derive(Debug, Clone, Copy)]
pub enum QrSource<'a> {
    /// The QR data of the payment itself, with no gate. For tests and direct callers.
    Own,
    /// The QR that belongs to the payment, after the stale, offline and expiry gate.
    Gated {
        /// The parsed body, for the block-level matrix and the stale flags.
        data: &'a crate::contract::Data,
        /// The gate of the screen.
        gate: crate::payment_qr::QrGate,
    },
}

impl QrSource<'_> {
    /// The payment `p` of `payments` with the QR that this source gives it.
    #[must_use]
    pub fn resolve(&self, payments: &[Payment], p: &Payment, today: Date) -> Payment {
        match self {
            Self::Own => p.clone(),
            Self::Gated { data, gate } => {
                crate::payment_qr::opened_payment(data, payments, p, today, gate)
            }
        }
    }
}

/// Picks the slot view (spec section 7): weather chart when opened, then a payment due today
/// or overdue, then payments in 7 days, then the quote. Without a quote the weather chart is
/// the last fallback when hourly data exists, else the date. A morning rotation step (issue
/// 330) uses its own order without the 7-day preview.
#[must_use]
pub fn slot_view(input: &SlotInput<'_>, state: SlotState) -> SlotView {
    let choice = state.choice(input.rotation.map(|r| r.start));
    match input.rotation {
        Some(step) => rotating_view(input, choice, step),
        None => normal_view(input, choice.unwrap_or_default()),
    }
}

fn normal_view(input: &SlotInput<'_>, lower: LowerWidgetView) -> SlotView {
    if let Some(view) = opened(input, lower).or_else(|| due_card(input)) {
        return view;
    }
    if !payment::upcoming(input.payments, input.today).is_empty() {
        return SlotView::PaymentPreview;
    }
    fallback(input)
}

/// A morning rotation step (issue 330): a tapped clothes or meteogram view, then a payment
/// due, then the tapped quote, then the scheduled widget or the next window widget with data,
/// then the fallbacks. The 7-day preview does not show.
fn rotating_view(
    input: &SlotInput<'_>,
    choice: Option<LowerWidgetView>,
    step: RotationStep<'_>,
) -> SlotView {
    if let Some(view) = choice
        .and_then(|w| opened(input, w))
        .or_else(|| due_card(input))
    {
        return view;
    }
    choice
        .into_iter()
        .chain(step.order())
        .find_map(|w| widget_view(input, w))
        .unwrap_or_else(|| fallback(input))
}

/// Clothes or the meteogram when that view is chosen and has data.
fn opened(input: &SlotInput<'_>, lower: LowerWidgetView) -> Option<SlotView> {
    match lower {
        LowerWidgetView::Clothes => input.has_dress.then_some(SlotView::Clothes),
        LowerWidgetView::Meteogram => input.has_weather.then_some(SlotView::Weather),
        LowerWidgetView::Quote => None,
    }
}

fn widget_view(input: &SlotInput<'_>, widget: LowerWidgetView) -> Option<SlotView> {
    match widget {
        LowerWidgetView::Quote => input.quote.map(|_| SlotView::Quote),
        _ => opened(input, widget),
    }
}

fn due_card(input: &SlotInput<'_>) -> Option<SlotView> {
    if input.hide_due_card {
        return None;
    }
    input
        .payments
        .iter()
        .position(|p| p.is_open() && p.is_due_now(input.today) && p.qr.is_some())
        .map(SlotView::PaymentCard)
}

fn fallback(input: &SlotInput<'_>) -> SlotView {
    match input.quote {
        Some(_) => SlotView::Quote,
        None if input.has_weather => SlotView::Weather,
        None => SlotView::Fallback,
    }
}

/// `date` plus `days` (calendar dates).
#[must_use]
pub fn add_days(date: Date, days: u8) -> Date {
    let mut d = date;
    for _ in 0..days {
        let last = d.month().days();
        d = if d.day < last {
            Date {
                day: d.day + 1,
                ..d
            }
        } else if d.month < 12 {
            Date {
                month: d.month + 1,
                day: 1,
                ..d
            }
        } else {
            Date {
                year: d.year + 1,
                month: 1,
                day: 1,
            }
        };
    }
    d
}

/// A touch target in the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotTarget {
    Skip,
    Paid,
    OpenPayments,
}

/// Quote, clothes and meteogram: no in-slot controls (variant B, issue #194).
#[must_use]
pub fn slot_tap_inert(view: SlotView) -> bool {
    matches!(
        view,
        SlotView::Clothes | SlotView::Weather | SlotView::Quote
    )
}

/// Maps a touch to a target of the shown view.
#[must_use]
pub fn hit(view: SlotView, area: Rect, x: i32, y: i32) -> Option<SlotTarget> {
    match view {
        SlotView::PaymentCard(_) => card_target(area, x, y),
        SlotView::PaymentPreview => area.contains(x, y).then_some(SlotTarget::OpenPayments),
        _ => None,
    }
}

fn card_target(area: Rect, x: i32, y: i32) -> Option<SlotTarget> {
    let (skip, paid) = payment::buttons(area);
    if skip.contains(x, y) {
        Some(SlotTarget::Skip)
    } else if paid.contains(x, y) {
        Some(SlotTarget::Paid)
    } else if payment::qr_box(area).contains(x, y) || !area.contains(x, y) {
        None
    } else {
        Some(SlotTarget::OpenPayments)
    }
}

/// Paints the slot: white background, the line above, then the view. The weather chart
/// draws only the background and the line here. `hold_percent` is the progress of the "paid"
/// hold on the QR card.
pub fn draw_slot<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    view: SlotView,
    input: &SlotInput<'_>,
    hold_percent: u8,
    lower: Rect,
) {
    let content = layout::slot_content_rect(lower);
    let _ = fb.fill_solid(&content.rectangle(), Gray4::WHITE);
    let _ = fb.fill_solid(
        &Rect::new(lower.x, lower.y, lower.w, LINE).rectangle(),
        Gray4::BLACK,
    );
    match (view, input.quote) {
        (SlotView::PaymentCard(i), _) => {
            if let Some(p) = input.payments.get(i) {
                let at = (input.today, input.source);
                let shown = input.qr.resolve(input.payments, p, input.today);
                payment::draw_card(
                    fb,
                    content,
                    &shown,
                    at,
                    hold_percent,
                    input.source == crate::contract::DataSource::Fixture,
                );
            }
        }
        (SlotView::PaymentPreview, _) => {
            payment::draw_preview(fb, content, input.payments, input.today);
        }
        (SlotView::Quote, Some(q)) => quote::draw_quote(fb, content, q),
        (SlotView::Fallback | SlotView::Quote, _) => {
            quote::draw_fallback(fb, content, input.today);
        }
        (SlotView::Weather | SlotView::Clothes, _) => {}
    }
}
