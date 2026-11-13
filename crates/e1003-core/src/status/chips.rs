//! Quote, weather and meteogram view chips in the status bar (issues 191, 194). The framed
//! chip marks the active lower-widget view; the lower widget has no view controls of its own.

#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::WeatherNow;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self, METEOGRAM_CHIP, QUOTE_CHIP, Rect, RightColumnSplit, WEATHER_BUTTON};
use crate::slot::LowerWidgetView;
use crate::text::{self, Align, FontId};
use crate::weather_now::{self, GAP, ICON};

/// Which status-bar view chip is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarView {
    /// The quote chip is framed.
    Quote,
    /// The weather chip is framed (clothes view).
    Weather,
    /// The meteogram chip is framed.
    Meteogram,
}

impl LowerWidgetView {
    /// The active status-bar view chip for this lower-widget choice.
    #[must_use]
    pub const fn status_bar_view(self) -> StatusBarView {
        match self {
            Self::Quote => StatusBarView::Quote,
            Self::Clothes => StatusBarView::Weather,
            Self::Meteogram => StatusBarView::Meteogram,
        }
    }
}

/// Log line after a status-bar view change.
#[must_use]
pub const fn status_bar_view_log(view: StatusBarView) -> &'static str {
    match view {
        StatusBarView::Quote => "status: view quote",
        StatusBarView::Weather => "status: view weather",
        StatusBarView::Meteogram => "status: view meteogram",
    }
}

/// The chip rectangles that change with the lower widget view.
#[must_use]
pub fn chip_rects() -> [Rect; 3] {
    [QUOTE_CHIP, WEATHER_BUTTON, METEOGRAM_CHIP]
}

/// Both chips and the slot when the lower widget or chip framing changes.
#[must_use]
pub fn chip_and_slot_rects(slot: Rect) -> Vec<Rect> {
    let mut rects = chip_rects().to_vec();
    rects.push(slot);
    rects
}

/// Chips, lower widget and the day list when the 2/3 ↔ 3/4 split moves the rule
/// (issues #193, #212).
///
/// One rectangle per block (each chip, day list, lower widget).
/// [`crate::refresh_policy::merge_damage`] merges the list and lower into one right-column step
/// when the split moves (issue 214).
#[must_use]
pub fn chip_slot_and_list_if_split_changed(
    before_split: RightColumnSplit,
    after_list: Rect,
    after_lower: Rect,
    after_split: RightColumnSplit,
) -> Vec<Rect> {
    let mut rects = chip_and_slot_rects(after_lower);
    if before_split != after_split {
        rects.push(after_list);
    }
    rects
}

/// Draws the quote, weather and meteogram chips. Without `weather.now` the weather chip is
/// empty; without hourly weather (`has_hourly`) the meteogram chip is empty.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    now: Option<WeatherNow>,
    has_hourly: bool,
    lower: LowerWidgetView,
) {
    let view = lower.status_bar_view();
    draw_quote_chip(fb, view == StatusBarView::Quote);
    draw_weather_chip(fb, now, view == StatusBarView::Weather);
    draw_meteogram_chip(fb, has_hourly, view == StatusBarView::Meteogram);
}

fn chip_icon_style(active: bool) -> Style {
    if active {
        Style::INVERTED
    } else {
        Style::NORMAL
    }
}

fn draw_quote_chip<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, active: bool) {
    draw_icon_chip(fb, QUOTE_CHIP, Icon::QuoteMarks, active);
}

fn draw_meteogram_chip<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    has_hourly: bool,
    active: bool,
) {
    if has_hourly {
        draw_icon_chip(fb, METEOGRAM_CHIP, Icon::MeteogramCurve, active);
    } else {
        clear_chip(fb, METEOGRAM_CHIP);
    }
}

/// A chip with one centred icon: framed (filled) when `active`.
fn draw_icon_chip<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    icon: Icon,
    active: bool,
) {
    clear_chip(fb, area);
    if active {
        fill_chip(fb, area);
    }
    let (cx, cy) = area.centre();
    let half = i32::from(ICON) / 2;
    let _ = icons::draw(
        fb,
        icon,
        Point::new(cx - half, cy - half),
        ICON,
        chip_icon_style(active),
    );
}

pub(crate) fn draw_weather_chip<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    now: Option<WeatherNow>,
    active: bool,
) {
    clear_chip(fb, WEATHER_BUTTON);
    let Some(now) = now else {
        return;
    };
    if active {
        fill_chip(fb, WEATHER_BUTTON);
    }
    let label = weather_now::temp_text(now.temp_c);
    let text_w = i32::try_from(text::measure(FontId::TempTop, &label)).unwrap_or(0);
    let icon = i32::from(ICON);
    let total = icon + GAP + text_w;
    let r = WEATHER_BUTTON;
    let x = r.x + (r.w - total) / 2;
    let (_, cy) = r.centre();
    let kind = weather_now::icon_kind(now.code);
    let _ = icons::draw(
        fb,
        Icon::Weather { kind },
        Point::new(x, cy - icon / 2),
        ICON,
        chip_icon_style(active),
    );
    let baseline = text::centre_baseline(FontId::TempTop, cy);
    let colour = if active { Gray4::WHITE } else { Gray4::BLACK };
    let _ = text::draw_text(
        fb,
        FontId::TempTop,
        Point::new(x + icon + GAP, baseline),
        Align::Left,
        colour,
        &label,
    );
}

/// Wipe the chip rectangle so a partial redraw never keeps the old active fill (issue 229).
fn clear_chip<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, area: Rect) {
    let _ = fb.fill_solid(&area.rectangle(), Gray4::WHITE);
}

fn fill_chip<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, area: Rect) {
    let _ = icons::button(
        fb,
        area.rectangle(),
        layout::BUTTON_RADIUS,
        0,
        Gray4::BLACK,
        Gray4::BLACK,
    );
}
