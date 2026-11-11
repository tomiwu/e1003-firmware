//! Quote and weather view chips in the status bar (issue 191).

#[cfg(test)]
mod tests;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::WeatherNow;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self, QUOTE_CHIP, Rect, WEATHER_BUTTON};
use crate::slot::LowerWidgetView;
use crate::text::{self, Align, FontId};
use crate::weather_now::{self, GAP, ICON};

/// Which status-bar view chip is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarView {
    /// The quote chip is framed.
    Quote,
    /// The weather chip is framed.
    Weather,
}

impl LowerWidgetView {
    /// The active status-bar view chip for this lower-widget choice.
    #[must_use]
    pub const fn status_bar_view(self) -> StatusBarView {
        match self {
            Self::Quote => StatusBarView::Quote,
            Self::Clothes | Self::Meteogram => StatusBarView::Weather,
        }
    }
}

/// Log line after a status-bar view change.
#[must_use]
pub const fn status_bar_view_log(view: StatusBarView) -> &'static str {
    match view {
        StatusBarView::Quote => "status: view quote",
        StatusBarView::Weather => "status: view weather",
    }
}

/// The chip rectangles that change with the lower widget view.
#[must_use]
pub fn chip_rects() -> [Rect; 2] {
    [QUOTE_CHIP, WEATHER_BUTTON]
}

/// Draws the quote and weather chips. Without `weather.now` the weather chip is empty.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    now: Option<WeatherNow>,
    lower: LowerWidgetView,
) {
    let quote_active = matches!(lower.status_bar_view(), StatusBarView::Quote);
    let weather_active = matches!(lower.status_bar_view(), StatusBarView::Weather);
    draw_quote_chip(fb, quote_active);
    draw_weather_chip(fb, now, weather_active);
}

fn draw_quote_chip<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, active: bool) {
    if active {
        fill_chip(fb, QUOTE_CHIP);
    }
    let style = if active {
        Style::INVERTED
    } else {
        Style::NORMAL
    };
    let (cx, cy) = QUOTE_CHIP.centre();
    let half = i32::from(ICON) / 2;
    let _ = icons::draw(
        fb,
        Icon::QuoteMarks,
        Point::new(cx - half, cy - half),
        ICON,
        style,
    );
}

pub(crate) fn draw_weather_chip<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    now: Option<WeatherNow>,
    active: bool,
) {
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
    let icon_style = if active {
        Style::INVERTED
    } else {
        Style::NORMAL
    };
    let _ = icons::draw(
        fb,
        Icon::Weather { kind },
        Point::new(x, cy - icon / 2),
        ICON,
        icon_style,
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
