//! The info slot (UI spec v6.0, sections 3.5 and 7): 1120 x 500 at (716, 888), a 4 px line
//! above. Never empty. [`slot_view`] picks the view; [`draw_slot`] paints the quote, bio and
//! fallback views (the payment views come with issue 016).

mod quote;
#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, PayStatus, Payment, Quote};
use crate::framebuffer::FrameBuffer;
use crate::layout::Rect;

pub use quote::wrap;

/// The slot rectangle.
pub const SLOT: Rect = Rect::new(716, 888, 1120, 500);
/// Height of the line above the slot.
pub const LINE: i32 = 4;
/// Days ahead for the payment preview.
pub const PREVIEW_DAYS: u8 = 7;

/// What the slot shows, highest priority first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotView {
    /// The weather chart, opened from the top bar (stays over all others until closed).
    Weather,
    /// QR card of the first payment due today or overdue (index into the payments).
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
    /// The weather chart is open.
    pub weather_open: bool,
    /// The bio is open.
    pub bio_open: bool,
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
}

/// Picks the slot view (spec section 7): weather chart when opened, then a payment due today
/// or overdue, then payments in 7 days, then the quote (or its bio). Without a quote the
/// weather chart is the last fallback when hourly data exists, else the date.
#[must_use]
pub fn slot_view(input: &SlotInput<'_>, state: SlotState) -> SlotView {
    if state.weather_open && input.has_weather {
        return SlotView::Weather;
    }
    let pending = |p: &&Payment| p.status == PayStatus::Pending;
    if let Some(i) = input
        .payments
        .iter()
        .position(|p| pending(&p) && p.due <= input.today)
    {
        return SlotView::PaymentCard(i);
    }
    let limit = add_days(input.today, PREVIEW_DAYS);
    if input
        .payments
        .iter()
        .filter(pending)
        .any(|p| p.due > input.today && p.due <= limit)
    {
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
}

/// Maps a touch to a target of the shown view.
#[must_use]
pub fn hit(view: SlotView, quote: Option<&Quote>, x: i32, y: i32) -> Option<SlotTarget> {
    match view {
        SlotView::Quote if quote.is_some_and(|q| q.bio.is_some()) => quote::author_row()
            .contains(x, y)
            .then_some(SlotTarget::OpenBio),
        SlotView::Bio => quote::close_target()
            .contains(x, y)
            .then_some(SlotTarget::CloseBio),
        _ => None,
    }
}

/// Paints the slot: white background, the line above, then the view. Views of other issues
/// (weather chart, payments) draw only the background and the line here.
pub fn draw_slot<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    view: SlotView,
    quote: Option<&Quote>,
    today: Date,
) {
    let _ = fb.fill_solid(&SLOT.rectangle(), Gray4::WHITE);
    let _ = fb.fill_solid(
        &Rect::new(SLOT.x, SLOT.y - LINE, SLOT.w, LINE).rectangle(),
        Gray4::BLACK,
    );
    match (view, quote) {
        (SlotView::Quote, Some(q)) => quote::draw_quote(fb, q),
        (SlotView::Bio, Some(q)) => quote::draw_bio(fb, q),
        (SlotView::Fallback | SlotView::Quote | SlotView::Bio, _) => {
            quote::draw_fallback(fb, today);
        }
        _ => {}
    }
}
