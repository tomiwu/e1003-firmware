//! The info slot (UI spec v6.0, sections 3.5 and 7): 1120 x 500 at (716, 888), a 4 px line
//! above. Never empty. [`slot_view`] picks the view; [`draw_slot`] paints the quote, bio,
//! fallback and payment views.

mod lower;
pub(crate) mod payment;
mod quote;

pub use lower::{
    LowerWidgetResetReason, LowerWidgetView, lower_widget_log_line, reset_lower_to_quote,
};
#[cfg(test)]
mod lower_widget_tests;
#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, PayStatus, Payment, Quote};
use crate::framebuffer::FrameBuffer;
use crate::layout::{self as layout, Rect};
use crate::status::chips::{StatusBarView, status_bar_view_log};

pub use payment::{format_amount, format_due};
pub use quote::wrap;

/// Content area of the slot on a normal (2/3) day.
pub const SLOT: Rect = layout::slot_content_rect(layout::right_column_layout(0, false).lower);
/// Height of the line above the slot.
pub const LINE: i32 = 4;
/// Days ahead for the payment preview.
pub const PREVIEW_DAYS: u8 = 7;

/// What the slot shows, highest priority first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotView {
    /// Icon-only dress view, opened from the weather chip (issue #192).
    Clothes,
    /// The weather chart, opened from the top bar (stays over all others until closed).
    Weather,
    /// QR card of the first payment due today or overdue that has a valid QR (index into the
    /// payments).
    PaymentCard(usize),
    /// Preview of payments due in the next 7 days.
    PaymentPreview,
    /// Quote of the day.
    Quote,
    /// Bio of the quote author.
    Bio,
    /// Date only: no widget data.
    Fallback,
}

/// User state of the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotState {
    /// The lower widget view the user picked (issue 190).
    pub lower: LowerWidgetView,
    /// The bio is open.
    pub bio_open: bool,
}

impl SlotState {
    /// Returns the lower widget to the quote. Returns `true` when it changed.
    #[must_use]
    pub fn reset_lower_to_quote(&mut self, reason: LowerWidgetResetReason) -> bool {
        let before = self.lower.status_bar_view();
        if !reset_lower_to_quote(&mut self.lower, reason) {
            return false;
        }
        Self::log_status_view(before, self.lower.status_bar_view());
        true
    }

    /// Cycles quote, dress and meteogram from the weather status chip (issue #192).
    pub fn toggle_weather_lower(&mut self, has_dress: bool, has_weather: bool) {
        let before = self.lower.status_bar_view();
        match self.lower {
            LowerWidgetView::Quote => {
                if has_dress {
                    self.lower = LowerWidgetView::Clothes;
                } else if has_weather {
                    self.lower = LowerWidgetView::Meteogram;
                }
            }
            LowerWidgetView::Clothes => {
                if has_weather {
                    self.lower = LowerWidgetView::Meteogram;
                } else {
                    let _ = reset_lower_to_quote(&mut self.lower, LowerWidgetResetReason::Tap);
                }
            }
            LowerWidgetView::Meteogram => {
                let _ = reset_lower_to_quote(&mut self.lower, LowerWidgetResetReason::Tap);
            }
        }
        Self::log_status_view(before, self.lower.status_bar_view());
    }

    fn log_status_view(before: StatusBarView, after: StatusBarView) {
        if before != after {
            log::info!("{}", status_bar_view_log(after));
        }
    }
}

/// What the slot can show now.
#[derive(Debug, Clone, Copy)]
pub struct SlotInput<'a> {
    /// Local date.
    pub today: Date,
    /// Payments, if any.
    pub payments: &'a [Payment],
    /// Quote, if any.
    pub quote: Option<&'a Quote>,
    /// True when hourly weather exists.
    pub has_weather: bool,
    /// True when the dress block is for today.
    pub has_dress: bool,
    /// When true, the due payment QR card is not shown (it is on the left column).
    pub hide_due_card: bool,
}

/// Picks the slot view (spec section 7): weather chart when opened, then a payment due today
/// or overdue, then payments in 7 days, then the quote (or its bio). Without a quote the
/// weather chart is the last fallback when hourly data exists, else the date.
#[must_use]
pub fn slot_view(input: &SlotInput<'_>, state: SlotState) -> SlotView {
    if state.lower == LowerWidgetView::Clothes && input.has_dress {
        return SlotView::Clothes;
    }
    if state.lower.is_meteogram() && input.has_weather {
        return SlotView::Weather;
    }
    if !input.hide_due_card
        && let Some(i) = input
            .payments
            .iter()
            .position(|p| p.status == PayStatus::Pending && p.due <= input.today && p.qr.is_some())
    {
        return SlotView::PaymentCard(i);
    }
    if !payment::upcoming(input.payments, input.today).is_empty() {
        return SlotView::PaymentPreview;
    }
    match input.quote {
        Some(q) if state.bio_open && q.bio.is_some() => SlotView::Bio,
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
    /// ⓘ or the author row: open the bio.
    OpenBio,
    /// ✕: close the bio.
    CloseBio,
    /// »|: skip the payment.
    Skip,
    /// "Paid" hold button.
    Paid,
    /// The card (outside the buttons and the code) or the preview: open the payment list.
    OpenPayments,
}

/// Maps a touch to a target of the shown view.
#[must_use]
pub fn hit(
    view: SlotView,
    quote: Option<&Quote>,
    area: Rect,
    x: i32,
    y: i32,
) -> Option<SlotTarget> {
    match view {
        SlotView::Quote if quote.is_some_and(|q| q.bio.is_some()) => quote::author_row(area)
            .contains(x, y)
            .then_some(SlotTarget::OpenBio),
        SlotView::Bio => quote::close_target(area)
            .contains(x, y)
            .then_some(SlotTarget::CloseBio),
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
                payment::draw_card(fb, content, p, input.today, hold_percent);
            }
        }
        (SlotView::PaymentPreview, _) => {
            payment::draw_preview(fb, content, input.payments, input.today);
        }
        (SlotView::Quote, Some(q)) => quote::draw_quote(fb, content, q),
        (SlotView::Bio, Some(q)) => quote::draw_bio(fb, content, q),
        (SlotView::Fallback | SlotView::Quote | SlotView::Bio, _) => {
            quote::draw_fallback(fb, content, input.today);
        }
        (SlotView::Weather | SlotView::Clothes, _) => {}
    }
}
