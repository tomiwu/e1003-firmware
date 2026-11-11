//! The home weather block above the info slot (issue #145).
//!
//! The block shrinks when the day list is dense. Mode selection is a pure function.
//! The firmware and the simulator use the same code.

#[cfg(test)]
mod tests;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Data, HourlyEntry, Time, WeatherNow};
use crate::day_list::fit;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style, WeatherKind};
use crate::layout::{self as l, Rect};
use crate::text::{self, Align, FontId};
use crate::weather_now::{GAP, icon_kind, temp_text};

/// How much vertical space the block uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WeatherMode {
    /// Now and the next 6 hours.
    Full,
    /// Now and the next 3 hours.
    Compact,
    /// One summary line.
    Line,
    /// No block.
    Hidden,
}

impl WeatherMode {
    /// Block height in px.
    #[must_use]
    pub const fn height(self) -> i32 {
        match self {
            Self::Full => 264,
            Self::Compact => 168,
            Self::Line => 72,
            Self::Hidden => 0,
        }
    }

    /// Name for logs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Compact => "compact",
            Self::Line => "line",
            Self::Hidden => "hidden",
        }
    }
}

/// Modes to try, largest first.
const TRY: [WeatherMode; 3] = [WeatherMode::Full, WeatherMode::Compact, WeatherMode::Line];

/// Picks the largest mode that keeps the same day-list fit as with no block.
#[must_use]
pub fn weather_mode(all_day: bool, timed: usize, room: i32) -> WeatherMode {
    let base = fit(all_day, timed, room);
    TRY.into_iter()
        .find_map(|mode| {
            let h = mode.height();
            (room >= h).then(|| {
                let trial = fit(all_day, timed, room - h);
                (trial.shown == base.shown && trial.more == base.more).then_some(mode)
            })?
        })
        .unwrap_or(WeatherMode::Hidden)
}

/// Picks the mode for `data` and the day list in `room` px.
#[must_use]
pub fn weather_mode_for_data(data: &Data, all_day: bool, timed: usize, room: i32) -> WeatherMode {
    if data.weather_now.is_none() || data.weather_hourly.is_empty() {
        return WeatherMode::Hidden;
    }
    weather_mode(all_day, timed, room)
}

/// The block rectangle when `mode` is not [`WeatherMode::Hidden`].
#[must_use]
pub fn block_rect(mode: WeatherMode) -> Rect {
    let h = mode.height();
    Rect::new(l::RIGHT_X, l::LIST_BOTTOM - h, l::RIGHT_W, h)
}

/// First hourly index to show at local `now`.
#[must_use]
pub fn hourly_start(hourly: &[HourlyEntry], now: Time) -> usize {
    hourly
        .iter()
        .position(|e| e.time.hour >= now.hour)
        .unwrap_or(0)
}

/// Values for the `weather block:` log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherBlockLog {
    /// The mode.
    pub mode: WeatherMode,
    /// Timed events on the selected day.
    pub timed: usize,
}

fn precip_text(hundredths: u16) -> String {
    if hundredths == 0 {
        return String::from("0");
    }
    let mm = f64::from(hundredths) / 100.0;
    format!("{mm:.1}")
}

fn hour_temp(entry: HourlyEntry) -> String {
    format!("{}", entry.temp_tenths.div_euclid(10))
}

fn wind_text(now: WeatherNow) -> String {
    match now.wind_kmh {
        Some(kmh) => format!("{kmh} km/h"),
        None => String::new(),
    }
}

fn fill<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, r: Rect, colour: Gray4) {
    let _ = fb.fill_solid(&r.rectangle(), colour);
}

fn column_icon(code: u8, precip: u16) -> WeatherKind {
    if precip > 0 {
        WeatherKind::Rain
    } else {
        icon_kind(code)
    }
}

fn draw_icon<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    kind: WeatherKind,
    cx: i32,
    cy: i32,
    size: u16,
) {
    let half = i32::from(size) / 2;
    let _ = icons::draw(
        fb,
        Icon::Weather { kind },
        Point::new(cx - half, cy - half),
        size,
        Style::NORMAL,
    );
}

fn draw_now_row<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    r: Rect,
    now: WeatherNow,
    temp_font: FontId,
    icon_size: u16,
) {
    let kind = icon_kind(now.code);
    let icon = i32::from(icon_size);
    let label = temp_text(now.temp_c);
    let wind = wind_text(now);
    let wind_w = i32::try_from(text::measure(FontId::Wind, &wind)).unwrap_or(0);
    let y = r.y + 16;
    let cy = y + icon / 2;
    let mut x = r.x + l::MARGIN;
    draw_icon(fb, kind, x + icon / 2, cy, icon_size);
    x += icon + GAP;
    let base = text::centre_baseline(temp_font, cy);
    x += i32::try_from(text::draw_text(
        fb,
        temp_font,
        Point::new(x, base),
        Align::Left,
        Gray4::BLACK,
        &label,
    ))
    .unwrap_or(0);
    if !wind.is_empty() {
        let wind_base = text::centre_baseline(FontId::Wind, cy);
        let _ = text::draw_text(
            fb,
            FontId::Wind,
            Point::new(r.x + r.w - l::MARGIN - wind_w, wind_base),
            Align::Left,
            Gray4::BLACK,
            &wind,
        );
    }
    let _ = x;
}

fn draw_hour_columns<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    r: Rect,
    hourly: &[HourlyEntry],
    start: usize,
    count: usize,
    top: i32,
    col_h: i32,
) {
    let slice = hourly.get(start..).unwrap_or(&[]);
    let n = count.min(slice.len());
    if n == 0 {
        return;
    }
    let Ok(divisor) = i32::try_from(count) else {
        return;
    };
    let col_w = r.w / divisor;
    for (i, entry) in slice.iter().take(n).enumerate() {
        let cx = r.x + col_w * i32::try_from(i).unwrap_or(0) + col_w / 2;
        let hour = format!("{:02}", entry.time.hour);
        let hour_base = text::centre_baseline(FontId::ChartHour, top + 20);
        let _ = text::draw_text(
            fb,
            FontId::ChartHour,
            Point::new(cx, hour_base),
            Align::Center,
            Gray4::BLACK,
            &hour,
        );
        let icon_y = top + 56;
        draw_icon(
            fb,
            column_icon(entry.code, entry.precip_hundredths),
            cx,
            icon_y,
            40,
        );
        let temp = hour_temp(*entry);
        let temp_base = text::centre_baseline(FontId::ChartHour, icon_y + 52);
        let _ = text::draw_text(
            fb,
            FontId::ChartHour,
            Point::new(cx, temp_base),
            Align::Center,
            Gray4::BLACK,
            &temp,
        );
        let precip = precip_text(entry.precip_hundredths);
        let precip_base = text::centre_baseline(FontId::ChartMinmax, top + col_h - 16);
        let _ = text::draw_text(
            fb,
            FontId::ChartMinmax,
            Point::new(cx, precip_base),
            Align::Center,
            Gray4::BLACK,
            &precip,
        );
    }
}

fn line_summary(hourly: &[HourlyEntry], start: usize, hours: usize) -> (i16, i16, u16) {
    let slice = hourly.get(start..).unwrap_or(&[]);
    let n = hours.min(slice.len());
    let mut min = i16::MAX;
    let mut max = i16::MIN;
    let mut rain = 0u16;
    for entry in slice.iter().take(n) {
        let t = entry.temp_tenths.div_euclid(10);
        min = min.min(t);
        max = max.max(t);
        rain = rain.saturating_add(entry.precip_hundredths);
    }
    if n == 0 {
        return (0, 0, 0);
    }
    (min, max, rain)
}

/// Paints the weather block. `Hidden` draws nothing.
pub fn draw_weather_block<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    mode: WeatherMode,
    now: Time,
    weather_now: WeatherNow,
    hourly: &[HourlyEntry],
) {
    if mode == WeatherMode::Hidden {
        return;
    }
    let r = block_rect(mode);
    fill(fb, r, Gray4::WHITE);
    fill(fb, Rect::new(r.x, r.y, r.w, 4), Gray4::BLACK);
    let start = hourly_start(hourly, now);
    match mode {
        WeatherMode::Full => {
            let now_row = Rect::new(r.x, r.y + 4, r.w, 112);
            draw_now_row(fb, now_row, weather_now, FontId::WeatherNowFull, 64);
            draw_hour_columns(fb, r, hourly, start, 6, r.y + 120, 140);
        }
        WeatherMode::Compact => {
            let now_row = Rect::new(r.x, r.y + 4, r.w, 88);
            draw_now_row(fb, now_row, weather_now, FontId::WeatherNowCompact, 56);
            draw_hour_columns(fb, r, hourly, start, 3, r.y + 96, 68);
        }
        WeatherMode::Line => {
            let kind = icon_kind(weather_now.code);
            let icon = 48i32;
            let cy = r.centre().1;
            let mut x = r.x + l::MARGIN;
            draw_icon(fb, kind, x + icon / 2, cy, 48);
            x += icon + GAP;
            let label = temp_text(weather_now.temp_c);
            let base = text::centre_baseline(FontId::WeatherNowLine, cy);
            x += i32::try_from(text::draw_text(
                fb,
                FontId::WeatherNowLine,
                Point::new(x, base),
                Align::Left,
                Gray4::BLACK,
                &label,
            ))
            .unwrap_or(0);
            x += 24;
            let (min_t, max_t, rain) = line_summary(hourly, start, 12);
            let range = format!("{min_t}° / {max_t}°");
            let rain_mm = format!("{:.1} mm", f64::from(rain) / 100.0);
            let range_base = text::centre_baseline(FontId::ChartMinmax, cy);
            x += i32::try_from(text::draw_text(
                fb,
                FontId::ChartMinmax,
                Point::new(x, range_base),
                Align::Left,
                Gray4::BLACK,
                &range,
            ))
            .unwrap_or(0);
            x += 24;
            let _ = text::draw_text(
                fb,
                FontId::ChartMinmax,
                Point::new(x, range_base),
                Align::Left,
                Gray4::BLACK,
                &rain_mm,
            );
        }
        WeatherMode::Hidden => {}
    }
}

/// Layout rectangles for overlap tests: day-list rows, the weather block and the slot line.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn layout_regions(list_top: i32, fit: crate::day_list::Fit, mode: WeatherMode) -> Vec<Rect> {
    let mut out = Vec::new();
    let row_h = fit.row_h;
    let mut y = list_top;
    if fit.all_day_h > 0 {
        out.push(Rect::new(l::RIGHT_X, y, l::RIGHT_W, fit.all_day_h));
        y += fit.all_day_h;
    }
    for _ in 0..fit.shown {
        out.push(Rect::new(l::RIGHT_X, y, l::RIGHT_W, row_h));
        y += row_h;
    }
    if fit.more > 0 {
        out.push(Rect::new(l::RIGHT_X, y, l::RIGHT_W, row_h));
    }
    if mode != WeatherMode::Hidden {
        out.push(block_rect(mode));
    }
    out.push(Rect::new(l::RIGHT_X, l::LIST_BOTTOM, l::RIGHT_W, 4));
    let slot = crate::slot::SLOT;
    out.push(Rect::new(slot.x, slot.y, slot.w, slot.h));
    out
}
