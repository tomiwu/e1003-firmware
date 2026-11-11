//! The weather now in the top bar (UI spec v6.0, sections 3.1 and 6.14): a 64 px picture from
//! the WMO code and the temperature (`temp_top`, 60 px), 12 px apart, centred in the weather
//! button ([`crate::layout::WEATHER_BUTTON`]). Without `weather.now` nothing is drawn there.

#[cfg(test)]
mod tests;

use alloc::format;
use alloc::string::String;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::WeatherNow;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style, WeatherKind};
use crate::layout as l;
use crate::text::{self, Align, FontId};

/// Picture size in the top bar.
pub const ICON: u16 = 64;
/// Space between the picture and the temperature.
pub const GAP: i32 = 12;

/// WMO code ranges and their pictures (as `kCodeRanges` of the old firmware).
const CODE_RANGES: [(u8, u8, WeatherKind); 8] = [
    (0, 1, WeatherKind::Clear),
    (2, 2, WeatherKind::PartlyCloudy),
    (45, 48, WeatherKind::Fog),
    (51, 67, WeatherKind::Rain),
    (71, 77, WeatherKind::Snow),
    (80, 82, WeatherKind::Rain),
    (85, 86, WeatherKind::Snow),
    (95, 99, WeatherKind::Thunder),
];

/// The picture of a WMO code. Overcast (3) and unknown codes give a cloud.
#[must_use]
pub fn icon_kind(code: u8) -> WeatherKind {
    CODE_RANGES
        .iter()
        .find(|(first, last, _)| (*first..=*last).contains(&code))
        .map_or(WeatherKind::Cloudy, |(_, _, kind)| *kind)
}

/// The temperature text, for example `-3°`.
#[must_use]
pub fn temp_text(temp_c: i16) -> String {
    format!("{temp_c}°")
}

/// Draws the weather now into the weather button. `None` draws nothing.
pub fn draw_weather_now<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    now: Option<WeatherNow>,
) {
    let Some(now) = now else {
        return;
    };
    let r = l::WEATHER_BUTTON;
    let label = temp_text(now.temp_c);
    let text_w = i32::try_from(text::measure(FontId::TempTop, &label)).unwrap_or(0);
    let icon = i32::from(ICON);
    let total = icon + GAP + text_w;
    let x = r.x + (r.w - total) / 2;
    let (_, cy) = r.centre();
    let kind = icon_kind(now.code);
    let _ = icons::draw(
        fb,
        Icon::Weather { kind },
        Point::new(x, cy - icon / 2),
        ICON,
        Style::NORMAL,
    );
    let baseline = text::centre_baseline(FontId::TempTop, cy);
    text::draw_text(
        fb,
        FontId::TempTop,
        Point::new(x + icon + GAP, baseline),
        Align::Left,
        Gray4::BLACK,
        &label,
    );
}
